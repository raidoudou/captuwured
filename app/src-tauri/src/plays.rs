//! The time played: the play of the game that runs, written to the index as
//! it goes ([`PlayRecorder`]), and when a session is announced after a game
//! ([`Teller`]).
//!
//! The play is written every minute rather than at its end: a crash or a
//! power cut loses a minute. Its length is added up from one tick to the
//! next, so that neither the PC asleep nor a clock changed counts as played.
//! What fails goes to the log: no message over a game for that.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clipper_library::sessions::{BREAK_S, Session, local_seconds};
use tauri::{AppHandle, Manager};

use crate::commands::sessions::{SessionSummary, all_sessions, summary_of};
use crate::i18n::{tr, tr_count};
use crate::state::{AppState, lock};
use crate::status::Toast;

/// How often the play in progress is written.
const TICK: Duration = Duration::from_secs(60);
/// More than this between two ticks: the PC was asleep.
const ASLEEP_MS: i64 = 5 * 60 * 1000;
/// How long after a game its session is announced: time to start it again
/// after a crash, or to start another one.
pub(crate) const TELL_AFTER: Duration = Duration::from_secs(120);

/// An instant: the local time written, and what measures the lengths.
#[derive(Debug, Clone)]
pub(crate) struct Moment {
    pub local: String,
    pub unix_ms: i64,
}

impl Moment {
    pub(crate) fn now() -> Moment {
        let t = clipper_core::library::local_now();
        Moment {
            local: format!(
                "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
                t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
            ),
            unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as i64),
        }
    }
}

/// The game that runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Running {
    pub game: String,
    pub exe: String,
}

/// The play being recorded.
struct Open {
    id: i64,
    running: Running,
    last_ms: i64,
    played_ms: u64,
}

/// Records the play in progress. Its lock is taken before that of the
/// library, never the other way round.
#[derive(Default)]
pub struct PlayRecorder {
    open: Mutex<Option<Open>>,
}

impl PlayRecorder {
    /// `running` started. `on`: the play time is kept.
    pub(crate) fn started(&self, state: &AppState, on: bool, running: Running, now: &Moment) {
        let mut open = lock(&self.open);
        if on {
            // The end of the previous one was not told (engine restarted).
            advance(state, &mut open, now);
        }
        *open = if on { begin(state, running, now) } else { None };
    }

    /// Once a minute; `running`: the game that runs now, asked under the
    /// lock. Read before it, a game started meanwhile would be closed.
    pub(crate) fn tick(
        &self,
        state: &AppState,
        on: bool,
        running: impl FnOnce() -> Option<Running>,
        now: &Moment,
    ) {
        let mut open = lock(&self.open);
        let Some(running) = running().filter(|_| on) else {
            // Turned off, or the game went without a word: the play ends
            // where it was last written.
            *open = None;
            return;
        };
        if open.as_ref().is_some_and(|o| o.running.exe != running.exe) {
            *open = None;
        }
        if !advance(state, &mut open, now) {
            *open = begin(state, running, now);
        }
    }

    /// The game stopped, or the app quits.
    pub(crate) fn stopped(&self, state: &AppState, on: bool, now: &Moment) {
        let mut open = lock(&self.open);
        if on {
            advance(state, &mut open, now);
        }
        *open = None;
    }
}

fn begin(state: &AppState, running: Running, now: &Moment) -> Option<Open> {
    let id = state
        .with_library(|library| library.start_play(&running.game, &running.exe, &now.local))
        .and_then(|started| started.map_err(|e| e.to_string()));
    match id {
        Ok(id) => Some(Open {
            id,
            running,
            last_ms: now.unix_ms,
            played_ms: 0,
        }),
        Err(e) => {
            tracing::warn!("play not recorded: {e}");
            None
        }
    }
}

/// The play in progress lasts until `now`. `false`: there is none to go on
/// with (none open, the PC was asleep, erased since).
fn advance(state: &AppState, open: &mut Option<Open>, now: &Moment) -> bool {
    let Some(play) = open.as_mut() else {
        return false;
    };
    let elapsed = now.unix_ms - play.last_ms;
    if elapsed > ASLEEP_MS {
        *open = None;
        return false;
    }
    play.last_ms = now.unix_ms;
    if elapsed < 0 {
        // The clock was set back: nothing to add, nothing to write.
        return true;
    }
    play.played_ms += elapsed as u64;
    let (id, seconds) = (play.id, play.played_ms / 1000);
    let written = state
        .with_library(|library| library.extend_play(id, &now.local, seconds))
        .and_then(|written| written.map_err(|e| e.to_string()));
    match written {
        Ok(true) => true,
        Ok(false) => {
            *open = None;
            false
        }
        Err(e) => {
            tracing::warn!("play not extended: {e}");
            true
        }
    }
}

/// Writes the play in progress every minute, for as long as the app runs.
pub(crate) fn start(app: &AppHandle) {
    let app = app.clone();
    crate::spawn("clipper-app-plays", move || {
        loop {
            std::thread::sleep(TICK);
            let state = app.state::<AppState>();
            let running = || {
                let status = state.host.status();
                status
                    .game
                    .zip(status.game_exe)
                    .map(|(game, exe)| Running { game, exe })
            };
            let on = state.host.sessions_config().play_time;
            state.plays.tick(&state, on, running, &Moment::now());
        }
    });
}

/// Says when the session of a game that stopped is announced, once.
#[derive(Default)]
pub struct Teller {
    /// Changes at each start and stop of a game.
    turn: AtomicU64,
    /// The media of the session last announced. With their times: the index
    /// gives the id of a deleted media again.
    told: Mutex<HashSet<(i64, String)>>,
}

impl Teller {
    /// What waited to be announced is not any more.
    pub(crate) fn game_started(&self) {
        self.turn.fetch_add(1, Ordering::SeqCst);
    }

    /// A ticket for [`Teller::due`].
    pub(crate) fn game_stopped(&self) -> u64 {
        self.turn.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// No game started nor stopped since `ticket`.
    pub(crate) fn due(&self, ticket: u64) -> bool {
        self.turn.load(Ordering::SeqCst) == ticket
    }

    /// Whether `session` is to be announced (then it counts as such): not
    /// twice without more media.
    pub(crate) fn tell(&self, session: &Session) -> bool {
        let media: HashSet<_> = session
            .media
            .iter()
            .map(|item| (item.id, item.taken_at.clone()))
            .collect();
        let mut told = lock(&self.told);
        if media.is_subset(&told) {
            return false;
        }
        *told = media;
        true
    }
}

/// The session to announce at `now`: the last one, if it is that of the
/// game that just stopped.
fn just_ended<'a>(sessions: &'a [Session], now: &Moment) -> Option<&'a Session> {
    let last = sessions.first()?;
    let since = local_seconds(&now.local)? - local_seconds(&last.end)?;
    (since < BREAK_S).then_some(last)
}

/// A game stopped: its session is announced in a while, if nothing starts.
pub(crate) fn announce_later(app: &AppHandle) {
    let ticket = app.state::<AppState>().teller.game_stopped();
    let app = app.clone();
    crate::spawn("clipper-app-session", move || {
        std::thread::sleep(TELL_AFTER);
        let state = app.state::<AppState>();
        if !state.teller.due(ticket)
            || state.host.status().game.is_some()
            || !state.host.sessions_config().notify
        {
            return;
        }
        let sessions = match all_sessions(&state) {
            Ok(sessions) => sessions,
            Err(e) => return tracing::warn!("session not announced: {e}"),
        };
        if let Some(session) = just_ended(&sessions, &Moment::now())
            && state.teller.tell(session)
        {
            crate::host::notify(&app, session_toast(&summary_of(&state, session)));
        }
    });
}

/// `2 h 43 min · 4 clips · 7 screenshots`.
pub(crate) fn session_toast(summary: &SessionSummary) -> Toast {
    let mut parts = Vec::new();
    if let Some(played) = summary.seconds.and_then(played) {
        parts.push(played);
    }
    if summary.clips > 0 {
        parts.push(tr_count("common.clip_count", summary.clips.into(), &[]));
    }
    if summary.screenshots > 0 {
        parts.push(tr_count(
            "sessions.screenshot_count",
            summary.screenshots.into(),
            &[],
        ));
    }
    Toast::session(
        &tr("toast.session_title", &[]),
        parts.join(" · "),
        &summary.id,
    )
}

/// A time played, `None` under a minute.
fn played(seconds: u64) -> Option<String> {
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    match (hours, minutes) {
        (0, 0) => None,
        (0, _) => Some(tr("sessions.played.minutes", &[("minutes", &minutes)])),
        _ => Some(tr(
            "sessions.played.hours",
            &[("hours", &hours), ("minutes", &format!("{minutes:02}"))],
        )),
    }
}

#[cfg(test)]
mod tests {
    use clipper_library::sessions::Play;
    use clipper_library::{Library, MediaItem};

    use super::*;

    fn state(temp: &std::path::Path) -> AppState {
        let library = Library::open(&temp.join("library.db"), temp.join("lib")).unwrap();
        AppState::for_tests(temp, Ok(library))
    }

    fn plays(state: &AppState) -> Vec<Play> {
        state
            .with_library(|library| library.plays().unwrap())
            .unwrap()
    }

    /// `seconds` after 21:00:00 on 2026-12-20 (before 24 h).
    fn at(seconds: i64) -> Moment {
        let t = 21 * 3600 + seconds;
        let (day, t) = (20 + t.div_euclid(86_400), t.rem_euclid(86_400));
        Moment {
            local: format!(
                "2026-12-{day:02} {:02}:{:02}:{:02}",
                t / 3600,
                t / 60 % 60,
                t % 60
            ),
            unix_ms: 1_797_800_000_000 + seconds * 1000,
        }
    }

    fn game(name: &str) -> Running {
        Running {
            game: name.into(),
            exe: format!("{name}.exe"),
        }
    }

    #[test]
    fn a_play_is_written_every_minute() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path());
        let recorder = PlayRecorder::default();
        recorder.started(&state, true, game("A"), &at(0));
        recorder.tick(&state, true, || Some(game("A")), &at(60));
        assert_eq!(plays(&state)[0].seconds, 60);
        recorder.tick(&state, true, || Some(game("A")), &at(120));
        recorder.stopped(&state, true, &at(150));
        let plays = plays(&state);
        assert_eq!(plays.len(), 1);
        assert_eq!(
            (plays[0].game.as_str(), plays[0].exe.as_str()),
            ("A", "A.exe")
        );
        assert_eq!(plays[0].started_at, "2026-12-20 21:00:00");
        assert_eq!(plays[0].ended_at, "2026-12-20 21:02:30");
        assert_eq!(plays[0].seconds, 150);
    }

    #[test]
    fn the_night_asleep_is_not_played() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path());
        let recorder = PlayRecorder::default();
        let morning = 9 * 3600;
        recorder.started(&state, true, game("A"), &at(0));
        recorder.tick(&state, true, || Some(game("A")), &at(60));
        recorder.tick(&state, true, || Some(game("A")), &at(morning));
        recorder.stopped(&state, true, &at(morning + 60));
        let plays = plays(&state);
        assert_eq!(
            plays.iter().map(|p| p.seconds).collect::<Vec<_>>(),
            [60, 60]
        );
        assert_eq!(plays[0].ended_at, "2026-12-20 21:01:00");
        assert_eq!(plays[1].started_at, "2026-12-21 06:00:00");
    }

    #[test]
    fn a_clock_set_back_counts_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path());
        let recorder = PlayRecorder::default();
        recorder.started(&state, true, game("A"), &at(0));
        recorder.tick(&state, true, || Some(game("A")), &at(60));
        recorder.tick(&state, true, || Some(game("A")), &at(-3600));
        assert_eq!(plays(&state)[0].seconds, 60);
        assert_eq!(plays(&state)[0].ended_at, "2026-12-20 21:01:00");
        recorder.tick(&state, true, || Some(game("A")), &at(-3540));
        assert_eq!((plays(&state).len(), plays(&state)[0].seconds), (1, 120));
    }

    #[test]
    fn erased_while_playing_goes_on() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path());
        let recorder = PlayRecorder::default();
        recorder.started(&state, true, game("A"), &at(0));
        recorder.tick(&state, true, || Some(game("A")), &at(60));
        state
            .with_library(|library| library.erase_plays().unwrap())
            .unwrap();
        recorder.tick(&state, true, || Some(game("A")), &at(120));
        recorder.stopped(&state, true, &at(150));
        let plays = plays(&state);
        assert_eq!(plays.len(), 1);
        assert_eq!(plays[0].started_at, "2026-12-20 21:02:00");
        assert_eq!(plays[0].seconds, 30);
    }

    #[test]
    fn turned_off_nothing_is_written() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path());
        let recorder = PlayRecorder::default();
        recorder.started(&state, false, game("A"), &at(0));
        recorder.tick(&state, false, || Some(game("A")), &at(60));
        recorder.stopped(&state, false, &at(90));
        assert!(plays(&state).is_empty());
        // Turned off, then on again, during a play.
        recorder.started(&state, true, game("A"), &at(100));
        recorder.tick(&state, true, || Some(game("A")), &at(160));
        recorder.tick(&state, false, || Some(game("A")), &at(220));
        recorder.tick(&state, true, || Some(game("A")), &at(280));
        recorder.stopped(&state, true, &at(300));
        let seconds: Vec<u64> = plays(&state).iter().map(|p| p.seconds).collect();
        assert_eq!(seconds, [60, 20]);
    }

    #[test]
    fn a_second_start_closes_the_first() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path());
        let recorder = PlayRecorder::default();
        recorder.started(&state, true, game("A"), &at(0));
        recorder.started(&state, true, game("B"), &at(40));
        // The game went without an event.
        recorder.tick(&state, true, || None, &at(100));
        recorder.tick(&state, true, || None, &at(160));
        let plays = plays(&state);
        assert_eq!(plays.iter().map(|p| p.seconds).collect::<Vec<_>>(), [40, 0]);
    }

    #[test]
    fn a_game_started_during_a_tick_is_kept() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path());
        let recorder = PlayRecorder::default();
        recorder.started(&state, true, game("A"), &at(0));
        std::thread::scope(|scope| {
            let before = || {
                scope.spawn(|| recorder.started(&state, true, game("B"), &at(61)));
                // Time for it to get there.
                std::thread::sleep(Duration::from_millis(200));
                Some(game("A"))
            };
            recorder.tick(&state, true, before, &at(60));
        });
        recorder.stopped(&state, true, &at(100));
        let plays: Vec<_> = plays(&state)
            .into_iter()
            .map(|p| (p.game, p.seconds))
            .collect();
        assert_eq!(plays, [("A".to_string(), 61), ("B".to_string(), 39)]);
    }

    #[test]
    fn without_an_index_nothing_breaks() {
        let temp = tempfile::tempdir().unwrap();
        let state = AppState::for_tests(temp.path(), Err("no index".into()));
        let recorder = PlayRecorder::default();
        recorder.started(&state, true, game("A"), &at(0));
        recorder.tick(&state, true, || Some(game("A")), &at(60));
        recorder.stopped(&state, true, &at(90));
    }

    #[test]
    fn a_game_started_again_drops_the_notification() {
        let teller = Teller::default();
        teller.game_started();
        let first = teller.game_stopped();
        assert!(teller.due(first));
        teller.game_started();
        assert!(!teller.due(first));
        let second = teller.game_stopped();
        assert!(!teller.due(first));
        assert!(teller.due(second));
    }

    /// `media`: the ids of its captures.
    fn session(id: &str, end: &str, media: &[i64]) -> Session {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        crate::commands::testing::write_png(&root.join("A").join("a.png"));
        let state = crate::commands::testing::state_with_library(temp.path(), &root);
        let item = crate::commands::testing::indexed(&state).remove(0);
        Session {
            id: id.into(),
            start: id.into(),
            end: end.into(),
            seconds: None,
            stretches: Vec::new(),
            media: media
                .iter()
                .map(|&id| MediaItem {
                    id,
                    // Not that of the file, which changes from one call to the next.
                    taken_at: "2026-12-20 20:00:00".into(),
                    ..item.clone()
                })
                .collect(),
            copies: Vec::new(),
        }
    }

    #[test]
    fn a_session_is_told_again_only_with_new_media() {
        let teller = Teller::default();
        let evening = |media: &[i64]| session("2026-12-20 19:00:00", "2026-12-20 21:00:00", media);
        assert!(teller.tell(&evening(&[1, 2, 3])));
        assert!(!teller.tell(&evening(&[1, 2, 3])));
        assert!(!teller.tell(&evening(&[1, 2])));
        assert!(teller.tell(&evening(&[1, 2, 3, 4])));
        let next = session("2026-12-21 19:00:00", "2026-12-21 20:00:00", &[5, 6]);
        assert!(teller.tell(&next));
    }

    #[test]
    fn new_media_are_told_after_a_clean_up() {
        let teller = Teller::default();
        let evening = |media: &[i64]| session("2026-12-20 19:00:00", "2026-12-20 21:00:00", media);
        assert!(teller.tell(&evening(&[1, 2, 3])));
        // Two deleted, one taken since: fewer than before, but one is new.
        assert!(teller.tell(&evening(&[1, 4])));
    }

    #[test]
    fn a_session_whose_start_moved_is_not_told_again() {
        let teller = Teller::default();
        let end = "2026-12-20 21:00:00";
        assert!(teller.tell(&session("2026-12-20 19:00:00", end, &[1, 2, 3])));
        // Its first media deleted: it starts later, with another id.
        assert!(!teller.tell(&session("2026-12-20 19:20:00", end, &[2, 3])));
    }

    #[test]
    fn a_media_with_the_id_of_a_deleted_one_is_new() {
        let teller = Teller::default();
        let evening = session("2026-12-20 19:00:00", "2026-12-20 21:00:00", &[1, 2]);
        assert!(teller.tell(&evening));
        // SQLite gives the last id again.
        let mut after = evening.clone();
        after.media[1].taken_at = "2026-12-20 20:50:00".into();
        assert!(teller.tell(&after));
    }

    #[test]
    fn only_the_session_just_played_is_told() {
        let sessions = [session(
            "2026-12-20 19:00:00",
            "2026-12-20 20:30:00",
            &[1, 2],
        )];
        assert!(just_ended(&sessions, &at(0)).is_some());
        assert!(just_ended(&sessions, &at(3600)).is_none());
        assert!(just_ended(&[], &at(0)).is_none());
    }

    #[test]
    fn the_text_of_a_session() {
        let text = |seconds, clips, screenshots| {
            let toast = session_toast(&SessionSummary {
                id: "2026-12-20 19:00:00".into(),
                start: String::new(),
                end: String::new(),
                seconds,
                games: Vec::new(),
                clips,
                screenshots,
                covers: Vec::new(),
            });
            assert_eq!(toast.title, "Your session");
            assert_eq!(toast.session.as_deref(), Some("2026-12-20 19:00:00"));
            toast.body
        };
        assert_eq!(
            text(Some(2 * 3600 + 43 * 60 + 12), 4, 7),
            "2 h 43 min · 4 clips · 7 screenshots"
        );
        assert_eq!(
            text(Some(3600 + 5 * 60), 1, 1),
            "1 h 05 min · 1 clip · 1 screenshot"
        );
        assert_eq!(text(Some(12 * 60), 2, 0), "12 min · 2 clips");
        assert_eq!(text(None, 0, 3), "3 screenshots");
        assert_eq!(text(Some(20), 0, 3), "3 screenshots");
    }
}
