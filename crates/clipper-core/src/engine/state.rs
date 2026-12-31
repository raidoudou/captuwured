//! The session's decisions, apart from their effects: when the buffer
//! starts, stops, restarts, and which buffer a clip is saved from. Pure
//! logic: the engine ([`super`]) brings what happened and carries out the
//! [`Action`]s.

use std::time::{Duration, Instant};

use crate::game::{DetectedGame, GameEvent};
use crate::recorder::TARGET_CLOSED;

use super::{EngineEvent, GAME_NOT_READY, StopReason};

/// How long the buffer of a stopped recorder stays saveable (crash clip).
pub(crate) const LAST_BUFFER_KEPT: Duration = Duration::from_secs(60);
/// Delay between two attempts at starting the recorder of a game whose
/// window cannot be captured yet (minimized, no size).
pub(crate) const START_RETRY: Duration = Duration::from_secs(2);
/// Delay before trying again to record the screen that the buffer left on
/// records on its own (screen unplugged, Windows still starting).
pub(crate) const DESKTOP_RETRY: Duration = Duration::from_secs(10);
/// Delays between the attempts at starting again a recorder that was
/// running and failed, when it cannot start at once.
const RECOVERY: [Duration; 4] = [
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(10),
    Duration::from_secs(20),
];
/// Restarts after failures allowed within [`FAILURE_WINDOW`].
const MAX_RESTARTS: usize = 3;
const FAILURE_WINDOW: Duration = Duration::from_secs(60);

/// What the engine records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecordTarget {
    Game(DetectedGame),
    /// A monitor, with the default profile: the one under the cursor, or
    /// the main one when asked from another device (a touch there takes the
    /// cursor away).
    Desktop {
        main_monitor: bool,
    },
    /// The monitor last recorded, with the default profile: the buffer was
    /// left on, and nobody asks for it just now (the app starts, a game
    /// ended), so the cursor says nothing.
    LastDesktop,
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Input {
    /// A game started; `auto_buffer` comes from its profile.
    /// `recorder_live`: see [`Input::Game`].
    GameStarted {
        game: DetectedGame,
        auto_buffer: bool,
        recorder_live: bool,
    },
    /// A detector event. `Started` is taken as a game with `auto_buffer`
    /// (the default): the engine sends [`Input::GameStarted`] instead.
    ///
    /// `recorder_live`: whether the current recorder, if any, still
    /// records something that exists (it runs, and the game window it is
    /// about is still there). One that is replaced then is stopped; one
    /// that is not (its window is gone, its buffer frozen) is kept.
    Game {
        event: GameEvent,
        recorder_live: bool,
    },
    /// The buffer hotkey, or [`super::EngineAction::ToggleBuffer`].
    Toggle,
    /// [`super::EngineAction::SetBuffer`]: on or off, nothing if it is
    /// already so.
    SetBuffer(bool),
    /// [`super::EngineAction::PauseBuffer`]: off for now, but still left on.
    Pause,
    /// The app starts, and the buffer was left on when it last ran. The next
    /// [`Input::Tick`] records the screen, unless a game started before it.
    Resume,
    /// The recorder asked by the last [`Action::StartRecorder`] runs.
    RecorderStarted,
    /// It could not start. `retry`: the game window cannot be captured
    /// yet (minimized, no size), a later attempt may succeed; otherwise
    /// trying again the same way would fail the same way.
    RecorderStartFailed { message: String, retry: bool },
    /// The running recorder stopped on its own (`"target closed"` when its
    /// window or monitor went away).
    RecorderFailed(String),
    /// Once per second.
    Tick,
}

/// What to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Action {
    /// Start a recorder; answer with [`Input::RecorderStarted`] or
    /// [`Input::RecorderStartFailed`].
    StartRecorder(RecordTarget),
    /// Drop the recorder, and its buffer.
    StopRecorder(StopReason),
    /// The recorder stops capturing and becomes the last buffer: no longer
    /// the current one, still saveable (for [`LAST_BUFFER_KEPT`]). In place
    /// of an older last buffer, unless it holds a few seconds only and that
    /// one more (see [`keeps_older_buffer`]): the older one then stays.
    KeepLastBuffer,
    /// Drop the last buffer.
    DropLastBuffer,
    Emit(EngineEvent),
}

/// Where a clip asked for now comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClipSource {
    /// The running recorder.
    Active,
    /// The last buffer kept (the game ended or the recorder failed less
    /// than 60 s ago).
    Last,
    /// Both: the one holding more video, see [`pick_clip_source`].
    Either,
    None,
}

/// Below this much video (10 s), a recorder kept does not take the place
/// of a longer last buffer.
pub(crate) const MIN_REPLACING_BUFFER_US: i64 = 10_000_000;

/// Whether the last buffer kept, holding `older_us` of video, stays when a
/// recorder holding `newer_us` is kept: a recorder of a few seconds (a crash
/// dialog started after the game window closed) never replaces a longer
/// buffer.
pub(crate) fn keeps_older_buffer(older_us: i64, newer_us: i64) -> bool {
    newer_us < MIN_REPLACING_BUFFER_US && older_us > newer_us
}

/// Between the running recorder and the last buffer kept, the one that
/// holds more video (`buffered_us`); the running recorder on a tie.
/// `left_behind`: the last buffer is of another game, which still runs: the
/// user moved on, and the running recorder is chosen as soon as it holds
/// enough for a clip.
pub(crate) fn pick_clip_source(active_us: i64, last_us: i64, left_behind: bool) -> ClipSource {
    if last_us > active_us && !(left_behind && active_us >= MIN_REPLACING_BUFFER_US) {
        ClipSource::Last
    } else {
        ClipSource::Active
    }
}

/// What a screenshot asked for now shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShotSubject {
    /// The game's window, saved in the game's folder.
    Game,
    /// The monitor under the cursor, saved in the desktop's folder.
    Desktop,
}

/// The game only while its window is in front: `foreground_pid` is the
/// process of the foreground window (`None` without one). With the game in
/// the background (alt-tab), the user is looking at something else, and
/// that is what the screenshot shows.
pub(crate) fn screenshot_subject(
    game: Option<&DetectedGame>,
    foreground_pid: Option<u32>,
) -> ShotSubject {
    match (game, foreground_pid) {
        (Some(game), Some(pid)) if game.pid == pid => ShotSubject::Game,
        _ => ShotSubject::Desktop,
    }
}

/// What a screenshot asked from another device shows: the game wherever the
/// focus is, since touching the other device may have taken it. A game that
/// is not there, or minimized, has no picture (`game_visible`).
pub(crate) fn remote_subject(game_visible: bool) -> ShotSubject {
    if game_visible {
        ShotSubject::Game
    } else {
        ShotSubject::Desktop
    }
}

/// Which screenshot hotkey asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShotKind {
    /// At the size of the screen, whatever the profile.
    Normal,
    /// Larger than the screen (hotsampling), at this factor (2, 3 or 4: the
    /// hotkey pressed).
    Enlarged(u32),
    /// Asked from another device ([`remote_subject`]), enlarged by this
    /// factor if there is one.
    Remote(Option<u32>),
}

/// The hotsampling factor of a screenshot of `kind` showing `subject`: only
/// an enlarged one, of the game. `None`: a normal screenshot (of the
/// desktop, an enlarged one is that).
pub(crate) fn hotsample_factor(kind: ShotKind, subject: ShotSubject) -> Option<u32> {
    match (kind, subject) {
        (ShotKind::Enlarged(factor), ShotSubject::Game) => Some(factor),
        (ShotKind::Remote(factor), ShotSubject::Game) => factor,
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Recording {
    Idle,
    /// Asked, not yet answered.
    Starting(RecordTarget),
    Running(RecordTarget),
}

/// The state of a session: the game running, the recorder, the last
/// buffer, the restarts.
#[derive(Debug)]
pub(crate) struct SessionState {
    game: Option<DetectedGame>,
    /// The user turned the buffer on and has not turned it off since: it
    /// runs for every game, on the screen between games, and again when the
    /// app starts.
    left_on: bool,
    /// Whether the buffer should run for the current game: its
    /// `auto_buffer`, then whatever the last [`Input::Toggle`] said.
    wanted: bool,
    recording: Recording,
    /// Until when the last buffer is kept, if there is one.
    last_until: Option<Instant>,
    /// The last buffer was kept because another game took the foreground:
    /// its own still runs.
    left_behind: bool,
    /// Failed attempts at starting again since a running recorder failed;
    /// `None` when the last one started.
    recovering: Option<usize>,
    /// Recent recorder failures that led to a restart.
    failures: Vec<Instant>,
    /// Too many failures: no restart until the next toggle or game.
    gave_up: bool,
    /// When to try starting the game's recorder again.
    retry_at: Option<Instant>,
    /// A failed start was already reported since the last success.
    start_warned: bool,
    /// Another device asked for the buffer and waits for the outcome.
    asked: bool,
    /// The game window closed at this time and the process has not ended
    /// yet: a normal exit if it ends within [`EXIT_GRACE`], else a
    /// failure (`BufferStopped` waits until then).
    closed_at: Option<Instant>,
}

/// How long after its window closes a game's process may take to end for
/// the closing to count as a normal exit.
const EXIT_GRACE: Duration = Duration::from_secs(2);

impl SessionState {
    pub(crate) fn new() -> Self {
        SessionState {
            game: None,
            left_on: false,
            wanted: false,
            recording: Recording::Idle,
            last_until: None,
            left_behind: false,
            recovering: None,
            failures: Vec::new(),
            gave_up: false,
            retry_at: None,
            start_warned: false,
            asked: false,
            closed_at: None,
        }
    }

    /// The game running, if any.
    pub(crate) fn game(&self) -> Option<&DetectedGame> {
        self.game.as_ref()
    }

    /// Whether the buffer was left on: to be remembered for the next start.
    pub(crate) fn left_on(&self) -> bool {
        self.left_on
    }

    /// Whether the last buffer kept is of a game left for another one
    /// (see [`pick_clip_source`]).
    pub(crate) fn left_behind(&self) -> bool {
        self.left_behind
    }

    /// The game running takes the name `name` (its profile was renamed).
    pub(crate) fn rename_game(&mut self, name: String) {
        if let Some(game) = &mut self.game {
            game.name = name;
        }
    }

    /// Where a clip asked at `now` is saved from.
    pub(crate) fn clip_source(&self, now: Instant) -> ClipSource {
        let active = matches!(self.recording, Recording::Running(_));
        let last = self.last_until.is_some_and(|until| now < until);
        match (active, last) {
            (true, true) => ClipSource::Either,
            (true, false) => ClipSource::Active,
            (false, true) => ClipSource::Last,
            (false, false) => ClipSource::None,
        }
    }

    /// What to do about `input`, received at `now`.
    pub(crate) fn on(&mut self, input: Input, now: Instant) -> Vec<Action> {
        let mut actions = Vec::new();
        match input {
            Input::GameStarted {
                game,
                auto_buffer,
                recorder_live,
            } => self.game_started(game, auto_buffer, recorder_live, now, &mut actions),
            Input::Game {
                event,
                recorder_live,
            } => match event {
                GameEvent::Started(game) => {
                    self.game_started(game, true, recorder_live, now, &mut actions);
                }
                GameEvent::Stopped(game) => {
                    self.game_stopped(&game, recorder_live, now, &mut actions);
                }
                GameEvent::WindowChanged(game) => {
                    self.window_changed(game, recorder_live, now, &mut actions);
                }
            },
            Input::Toggle => self.toggle(false, now, &mut actions),
            Input::SetBuffer(on) => {
                self.asked = on && !matches!(self.recording, Recording::Running(_));
                if on != self.is_on() {
                    self.toggle(true, now, &mut actions);
                } else if on && self.retry_at.is_some() {
                    // Waiting for the game: tried now, for an answer.
                    self.retry_at = Some(now);
                    self.tick(now, &mut actions);
                }
            }
            Input::Pause => {
                if self.is_on() {
                    self.turn_off(now, &mut actions);
                }
            }
            Input::Resume => {
                self.left_on = true;
                self.retry_at = Some(now);
            }
            Input::RecorderStarted => {
                if let Recording::Starting(target) = &self.recording {
                    self.recording = Recording::Running(target.clone());
                    self.start_warned = false;
                    self.asked = false;
                    self.recovering = None;
                }
            }
            Input::RecorderStartFailed { message, retry } => {
                self.start_failed(message, retry, now, &mut actions);
            }
            Input::RecorderFailed(message) => self.failed(message, now, &mut actions),
            Input::Tick => self.tick(now, &mut actions),
        }
        actions
    }

    fn game_started(
        &mut self,
        game: DetectedGame,
        auto_buffer: bool,
        recorder_live: bool,
        now: Instant,
        actions: &mut Vec<Action>,
    ) {
        actions.push(Action::Emit(EngineEvent::GameStarted {
            name: game.name.clone(),
            exe: game.exe.clone(),
            pid: game.pid,
        }));
        // The buffer never runs on the desktop while a game is there.
        self.replace(recorder_live, now, actions);
        self.game = Some(game.clone());
        self.wanted = auto_buffer || self.left_on;
        self.reset_attempts();
        if self.wanted {
            self.start(RecordTarget::Game(game), actions);
        }
    }

    fn game_stopped(
        &mut self,
        game: &DetectedGame,
        recorder_live: bool,
        now: Instant,
        actions: &mut Vec<Action>,
    ) {
        if self
            .game
            .as_ref()
            .is_none_or(|current| current.pid != game.pid)
        {
            return;
        }
        let game = self.game.take().expect("checked above");
        actions.push(Action::Emit(EngineEvent::GameStopped { name: game.name }));
        self.wanted = false;
        self.reset_attempts();
        if self.closed_at.take().is_some() {
            // Its window closed just before: a normal exit, already kept.
            actions.push(Action::Emit(EngineEvent::BufferStopped {
                reason: StopReason::GameExited,
            }));
        } else if matches!(&self.recording, Recording::Running(RecordTarget::Game(_))) {
            if recorder_live {
                // Its window is still there: another game took the
                // foreground, this one lives on. What was just played may
                // still be wanted.
                self.keep_last(StopReason::Replaced, now, actions);
                self.left_behind = true;
            } else {
                self.keep_last(StopReason::GameExited, now, actions);
            }
        }
        if self.left_on {
            // Back to the screen, at the tick that ends this poll: another
            // game may start before it.
            self.retry_at = Some(now);
        }
    }

    fn window_changed(
        &mut self,
        changed: DetectedGame,
        recorder_live: bool,
        now: Instant,
        actions: &mut Vec<Action>,
    ) {
        // Only the window changes: the name stays the one the game started
        // with (the engine may have renamed it from a fresh profile).
        let Some(game) = self.game.as_mut().filter(|game| game.pid == changed.pid) else {
            return;
        };
        game.hwnd = changed.hwnd;
        let game = game.clone();
        if self.closed_at.take().is_some() {
            // The closed window had a successor: replaced (display mode
            // change, or a crash dialog), its buffer already kept.
            actions.push(Action::Emit(EngineEvent::BufferStopped {
                reason: StopReason::Replaced,
            }));
        }
        if !self.wanted || self.gave_up {
            return;
        }
        self.replace(recorder_live, now, actions);
        self.start(RecordTarget::Game(game), actions);
    }

    /// Another recording takes the place of the current one, if any: its
    /// buffer is kept, halted. Only a screen still recorded is dropped: the
    /// clips asked at the start of a game are of the game.
    fn replace(&mut self, recorder_live: bool, now: Instant, actions: &mut Vec<Action>) {
        if self.recording == Recording::Idle {
            return;
        }
        let of_a_game = matches!(&self.recording, Recording::Running(RecordTarget::Game(_)));
        if recorder_live && !of_a_game {
            self.stop(StopReason::Replaced, actions);
        } else {
            self.keep_last(StopReason::Replaced, now, actions);
        }
    }

    /// The buffer runs, starts, or is about to be tried again.
    fn is_on(&self) -> bool {
        self.recording != Recording::Idle || self.retry_at.is_some()
    }

    /// `main_monitor`: what is recorded without a game, see
    /// [`RecordTarget::Desktop`].
    fn toggle(&mut self, main_monitor: bool, now: Instant, actions: &mut Vec<Action>) {
        if self.is_on() {
            self.left_on = false;
            self.turn_off(now, actions);
            return;
        }
        self.left_on = true;
        self.reset_attempts();
        match self.game.clone() {
            Some(game) => {
                self.wanted = true;
                self.start(RecordTarget::Game(game), actions);
            }
            None => self.start(RecordTarget::Desktop { main_monitor }, actions),
        }
    }

    /// The buffer, which is on, stops at the user's request. What it holds
    /// stays saveable for a while: the key of the buffer is next to the one
    /// of the clip.
    fn turn_off(&mut self, now: Instant, actions: &mut Vec<Action>) {
        if matches!(self.recording, Recording::Running(_)) {
            self.keep_last(StopReason::Toggled, now, actions);
        } else if self.recording != Recording::Idle {
            self.stop(StopReason::Toggled, actions);
        } else {
            actions.push(Action::Emit(EngineEvent::BufferStopped {
                reason: StopReason::Toggled,
            }));
        }
        self.wanted = false;
        self.retry_at = None;
    }

    fn start_failed(
        &mut self,
        message: String,
        retry: bool,
        now: Instant,
        actions: &mut Vec<Action>,
    ) {
        let Recording::Starting(target) = std::mem::replace(&mut self.recording, Recording::Idle)
        else {
            return;
        };
        let asked = std::mem::take(&mut self.asked);
        match target {
            RecordTarget::Game(_) if retry && self.game.is_some() && self.wanted => {
                // Minimized, no size yet: tried again while the game lives.
                self.retry_at = Some(now + START_RETRY);
                if !self.start_warned {
                    self.start_warned = true;
                    actions.push(Action::Emit(EngineEvent::Warning(format!(
                        "cannot record the game yet ({message}); trying again every {} s",
                        START_RETRY.as_secs()
                    ))));
                }
                if asked {
                    actions.push(Action::Emit(EngineEvent::Warning(GAME_NOT_READY.into())));
                }
            }
            // It was recording a moment ago: the graphics driver restarts,
            // for example. Tried again, later and later.
            RecordTarget::Game(_)
                if self.game.is_some()
                    && self.wanted
                    && self.recovering.is_some_and(|n| n < RECOVERY.len()) =>
            {
                let attempt = self.recovering.unwrap_or(0);
                self.retry_at = Some(now + RECOVERY[attempt]);
                self.recovering = Some(attempt + 1);
            }
            // Not tried again until the game shows a new window
            // (`WindowChanged`) or the next toggle.
            RecordTarget::Game(_) => actions.push(Action::Emit(EngineEvent::Error(format!(
                "cannot start the buffer: {message}; it stays off until the game shows a new window or the next toggle"
            )))),
            // It was recording a moment ago, and was left on: like the one
            // below.
            RecordTarget::Desktop { .. } if self.left_on && self.recovering.is_some() => {
                self.retry_at = Some(now + DESKTOP_RETRY);
            }
            RecordTarget::Desktop { .. } => actions.push(Action::Emit(EngineEvent::Error(format!(
                "cannot start the buffer: {message}"
            )))),
            // Nobody is there to ask again: tried until it works, told once.
            RecordTarget::LastDesktop => {
                self.retry_at = Some(now + DESKTOP_RETRY);
                if !self.start_warned {
                    self.start_warned = true;
                    actions.push(Action::Emit(EngineEvent::Error(format!(
                        "cannot start the buffer: {message}"
                    ))));
                }
            }
        }
    }

    fn failed(&mut self, message: String, now: Instant, actions: &mut Vec<Action>) {
        let Recording::Running(target) = self.recording.clone() else {
            return;
        };
        let reason = StopReason::Failed(message.clone());
        if message == TARGET_CLOSED {
            // A crash closes the window before the process ends: keep the
            // buffer (crash clip). A game that recreates its window gets a
            // new recorder on `WindowChanged`.
            if matches!(target, RecordTarget::Game(_)) {
                // Also what a normal exit looks like at first: reported
                // once the process has ended, or not, in time.
                self.keep_quietly(now, actions);
                self.closed_at = Some(now);
            } else {
                self.keep_last(reason, now, actions);
                if self.left_on {
                    // The monitor went away: it, or the main one.
                    self.retry_at = Some(now + DESKTOP_RETRY);
                }
            }
            return;
        }
        self.failures
            .retain(|t| now.saturating_duration_since(*t) < FAILURE_WINDOW);
        self.failures.push(now);
        if self.failures.len() > MAX_RESTARTS {
            self.gave_up = true;
            self.keep_last(reason, now, actions);
            actions.push(Action::Emit(EngineEvent::Error(format!(
                "the buffer failed {} times in {} s ({message}); it stays off until the next toggle or game",
                self.failures.len(),
                FAILURE_WINDOW.as_secs()
            ))));
            return;
        }
        // Kept and restarted at once: until the new recorder holds more,
        // clips come from the failed one.
        self.keep_last(reason, now, actions);
        self.recovering = Some(0);
        self.start(target, actions);
    }

    fn tick(&mut self, now: Instant, actions: &mut Vec<Action>) {
        if self
            .closed_at
            .is_some_and(|at| now.saturating_duration_since(at) >= EXIT_GRACE)
        {
            self.report_closed(actions);
        }
        if self.last_until.is_some_and(|until| now >= until) {
            self.last_until = None;
            actions.push(Action::DropLastBuffer);
        }
        if self.retry_at.is_some_and(|at| now >= at) {
            self.retry_at = None;
            if self.recording == Recording::Idle {
                match self.game.clone() {
                    Some(game) if self.wanted => self.start(RecordTarget::Game(game), actions),
                    None if self.left_on => self.start(RecordTarget::LastDesktop, actions),
                    _ => {}
                }
            }
        }
    }

    /// Starts recording `target`. A buffer kept stays for its 60 s.
    fn start(&mut self, target: RecordTarget, actions: &mut Vec<Action>) {
        // Its stop is reported before the new start.
        self.report_closed(actions);
        self.retry_at = None;
        self.recording = Recording::Starting(target.clone());
        actions.push(Action::StartRecorder(target));
    }

    /// Stops the recorder, dropping its buffer.
    fn stop(&mut self, reason: StopReason, actions: &mut Vec<Action>) {
        self.recording = Recording::Idle;
        actions.push(Action::StopRecorder(reason.clone()));
        actions.push(Action::Emit(EngineEvent::BufferStopped { reason }));
    }

    /// Stops the recorder, keeping its buffer for [`LAST_BUFFER_KEPT`] (in
    /// place of an older one, unless [`keeps_older_buffer`] says otherwise;
    /// the 60 s start again either way).
    fn keep_last(&mut self, reason: StopReason, now: Instant, actions: &mut Vec<Action>) {
        self.keep_quietly(now, actions);
        actions.push(Action::Emit(EngineEvent::BufferStopped { reason }));
    }

    /// [`keep_last`](Self::keep_last) without reporting the stop.
    fn keep_quietly(&mut self, now: Instant, actions: &mut Vec<Action>) {
        self.recording = Recording::Idle;
        self.left_behind = false;
        self.last_until = Some(now + LAST_BUFFER_KEPT);
        actions.push(Action::KeepLastBuffer);
    }

    /// Reports a closed game window not yet reported: the game lives on
    /// without it.
    fn report_closed(&mut self, actions: &mut Vec<Action>) {
        if self.closed_at.take().is_some() {
            actions.push(Action::Emit(EngineEvent::BufferStopped {
                reason: StopReason::Failed(TARGET_CLOSED.into()),
            }));
        }
    }

    /// A new game or a toggle: failures and retries start afresh.
    fn reset_attempts(&mut self) {
        self.failures.clear();
        self.gave_up = false;
        self.retry_at = None;
        self.start_warned = false;
        self.recovering = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(pid: u32, hwnd: isize) -> DetectedGame {
        DetectedGame {
            pid,
            exe: "Game.exe".into(),
            name: "Game".into(),
            hwnd,
        }
    }

    /// What the buffer hotkey records without a game.
    const UNDER_CURSOR: RecordTarget = RecordTarget::Desktop {
        main_monitor: false,
    };

    /// A game starts; any recorder running before has lost its target.
    fn started(pid: u32, auto_buffer: bool) -> Input {
        Input::GameStarted {
            game: game(pid, 100),
            auto_buffer,
            recorder_live: false,
        }
    }

    /// A game starts while the current recorder still records.
    fn started_live(pid: u32, auto_buffer: bool) -> Input {
        Input::GameStarted {
            game: game(pid, 100),
            auto_buffer,
            recorder_live: true,
        }
    }

    /// A detector event; the current recorder, if any, has lost its target.
    fn ev(event: GameEvent) -> Input {
        Input::Game {
            event,
            recorder_live: false,
        }
    }

    /// A detector event while the current recorder still records.
    fn ev_live(event: GameEvent) -> Input {
        Input::Game {
            event,
            recorder_live: true,
        }
    }

    fn kept(actions: &[Action]) -> bool {
        actions.contains(&Action::KeepLastBuffer)
    }

    fn starts(actions: &[Action]) -> Vec<RecordTarget> {
        actions
            .iter()
            .filter_map(|a| match a {
                Action::StartRecorder(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    }

    fn errors(actions: &[Action]) -> usize {
        actions
            .iter()
            .filter(|a| matches!(a, Action::Emit(EngineEvent::Error(_))))
            .count()
    }

    fn warnings(actions: &[Action]) -> usize {
        actions
            .iter()
            .filter(|a| matches!(a, Action::Emit(EngineEvent::Warning(_))))
            .count()
    }

    fn emitted(actions: &[Action], event: &EngineEvent) -> bool {
        actions.contains(&Action::Emit(event.clone()))
    }

    /// A state recording game 1 (window 100) since `t0`.
    fn recording_game(t0: Instant) -> SessionState {
        let mut s = SessionState::new();
        s.on(started(1, true), t0);
        assert_eq!(s.on(Input::RecorderStarted, t0), vec![]);
        s
    }

    #[test]
    fn a_game_with_auto_buffer_starts_the_recorder() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        let actions = s.on(started(1, true), t0);
        assert!(emitted(
            &actions,
            &EngineEvent::GameStarted {
                name: "Game".into(),
                exe: "Game.exe".into(),
                pid: 1
            }
        ));
        assert_eq!(starts(&actions), vec![RecordTarget::Game(game(1, 100))]);
        s.on(Input::RecorderStarted, t0);
        assert_eq!(s.clip_source(t0), ClipSource::Active);
    }

    #[test]
    fn a_game_without_auto_buffer_waits_for_the_toggle() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        let actions = s.on(started(1, false), t0);
        assert!(starts(&actions).is_empty());
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(5))).is_empty());
        assert_eq!(s.clip_source(t0), ClipSource::None);
        let actions = s.on(Input::Toggle, t0 + Duration::from_secs(6));
        assert_eq!(starts(&actions), vec![RecordTarget::Game(game(1, 100))]);
    }

    #[test]
    fn toggle_without_a_game_records_the_desktop() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        assert_eq!(
            s.on(Input::Toggle, t0),
            vec![Action::StartRecorder(UNDER_CURSOR)]
        );
        s.on(Input::RecorderStarted, t0);
        let actions = s.on(Input::Toggle, t0 + Duration::from_secs(1));
        assert!(kept(&actions));
        assert!(emitted(
            &actions,
            &EngineEvent::BufferStopped {
                reason: StopReason::Toggled
            }
        ));
    }

    #[test]
    fn a_buffer_turned_off_stays_saveable_for_60_s() {
        // The key of the buffer pressed instead of the one of the clip.
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        assert!(kept(&s.on(Input::Toggle, t0)));
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(59)),
            ClipSource::Last
        );
        assert!(
            s.on(Input::Tick, t0 + Duration::from_secs(60))
                .contains(&Action::DropLastBuffer)
        );
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(60)),
            ClipSource::None
        );
    }

    #[test]
    fn a_recorder_that_failed_is_started_again_later_and_later() {
        // The graphics driver restarts: nothing can start for some seconds.
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        let failed = || Input::RecorderStartFailed {
            message: "device removed".into(),
            retry: false,
        };
        assert_eq!(
            starts(&s.on(Input::RecorderFailed("device removed".into()), t0)).len(),
            1
        );
        let mut now = t0;
        for wait in RECOVERY {
            let actions = s.on(failed(), now);
            assert_eq!(errors(&actions), 0);
            assert!(starts(&s.on(Input::Tick, now + wait / 2)).is_empty());
            now += wait;
            assert_eq!(starts(&s.on(Input::Tick, now)).len(), 1);
        }
        // Given up, and told, after the last one.
        assert_eq!(errors(&s.on(failed(), now)), 1);
        assert!(starts(&s.on(Input::Tick, now + Duration::from_secs(60))).is_empty());
        // A screen left on: until it works.
        let mut s = SessionState::new();
        s.on(Input::Toggle, t0);
        s.on(Input::RecorderStarted, t0);
        s.on(Input::RecorderFailed("device removed".into()), t0);
        assert_eq!(errors(&s.on(failed(), t0)), 0);
        assert_eq!(
            starts(&s.on(Input::Tick, t0 + DESKTOP_RETRY)),
            vec![RecordTarget::LastDesktop]
        );
        // One that starts puts an end to it.
        let mut s = recording_game(t0);
        s.on(Input::RecorderFailed("device removed".into()), t0);
        s.on(failed(), t0);
        s.on(Input::Tick, t0 + RECOVERY[0]);
        s.on(Input::RecorderStarted, t0 + RECOVERY[0]);
        assert_eq!(s.recovering, None);
    }

    #[test]
    fn toggle_off_during_a_game_does_not_restart_until_it_ends() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        let actions = s.on(Input::Toggle, t0);
        assert!(kept(&actions));
        // New window, ticks: still off.
        assert!(starts(&s.on(ev(GameEvent::WindowChanged(game(1, 200))), t0)).is_empty());
        for i in 1..10 {
            assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(i))).is_empty());
        }
        // The game ends and comes back: auto_buffer applies again.
        s.on(ev(GameEvent::Stopped(game(1, 200))), t0);
        assert_eq!(
            starts(&s.on(started(2, true), t0)),
            vec![RecordTarget::Game(game(2, 100))]
        );
    }

    #[test]
    fn toggle_on_during_a_game_records_the_game() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        s.on(Input::Toggle, t0);
        assert_eq!(
            starts(&s.on(Input::Toggle, t0)),
            vec![RecordTarget::Game(game(1, 100))]
        );
    }

    #[test]
    fn a_game_replaces_the_desktop_recording_and_its_clips_come_from_the_game() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(Input::Toggle, t0);
        s.on(Input::RecorderStarted, t0);
        // The desktop recorder still runs: stopped, not kept.
        let actions = s.on(started_live(1, true), t0);
        assert!(!kept(&actions));
        let stop = actions
            .iter()
            .position(|a| *a == Action::StopRecorder(StopReason::Replaced))
            .expect("the desktop recording stops");
        let start = actions
            .iter()
            .position(|a| *a == Action::StartRecorder(RecordTarget::Game(game(1, 100))))
            .expect("the game recording starts");
        assert!(stop < start);
        assert!(emitted(
            &actions,
            &EngineEvent::BufferStopped {
                reason: StopReason::Replaced
            }
        ));
        s.on(Input::RecorderStarted, t0);
        // A clip right after: from the game, nothing else to choose from.
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(1)),
            ClipSource::Active
        );
        assert!(
            !s.on(Input::Tick, t0 + Duration::from_secs(61))
                .contains(&Action::DropLastBuffer)
        );
    }

    #[test]
    fn a_buffer_left_on_records_a_game_without_auto_buffer() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(Input::Toggle, t0);
        s.on(Input::RecorderStarted, t0);
        let actions = s.on(started_live(1, false), t0);
        assert!(actions.contains(&Action::StopRecorder(StopReason::Replaced)));
        assert!(!kept(&actions));
        // Its clips go to the game's folder.
        assert_eq!(starts(&actions), vec![RecordTarget::Game(game(1, 100))]);
    }

    #[test]
    fn a_buffer_left_on_goes_back_to_the_screen_after_the_game() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(Input::Toggle, t0);
        s.on(Input::RecorderStarted, t0);
        s.on(started_live(1, true), t0);
        s.on(Input::RecorderStarted, t0);
        let actions = s.on(ev(GameEvent::Stopped(game(1, 100))), t0);
        assert!(kept(&actions));
        assert!(starts(&actions).is_empty());
        assert_eq!(
            starts(&s.on(Input::Tick, t0)),
            vec![RecordTarget::LastDesktop]
        );
        s.on(Input::RecorderStarted, t0);
        // The end of the game can still be saved, from its own buffer.
        assert_eq!(s.clip_source(t0), ClipSource::Either);
        assert!(s.left_on());
    }

    #[test]
    fn a_buffer_left_on_goes_from_a_game_to_the_next_without_the_screen() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(Input::Resume, t0);
        s.on(started(1, true), t0);
        s.on(Input::RecorderStarted, t0);
        assert!(starts(&s.on(ev_live(GameEvent::Stopped(game(1, 100))), t0)).is_empty());
        assert_eq!(
            starts(&s.on(started(2, true), t0)),
            vec![RecordTarget::Game(game(2, 100))]
        );
        s.on(Input::RecorderStarted, t0);
        assert!(starts(&s.on(Input::Tick, t0)).is_empty());
    }

    #[test]
    fn a_buffer_left_on_starts_with_the_app() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        assert!(!s.left_on());
        assert_eq!(s.on(Input::Resume, t0), vec![]);
        assert_eq!(
            s.on(Input::Tick, t0),
            vec![Action::StartRecorder(RecordTarget::LastDesktop)]
        );
        s.on(Input::RecorderStarted, t0);
        // Turned off: it stays off, after a game too.
        s.on(Input::Toggle, t0);
        assert!(!s.left_on());
        s.on(started(1, false), t0);
        s.on(ev(GameEvent::Stopped(game(1, 100))), t0);
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(60))).is_empty());
    }

    #[test]
    fn a_buffer_left_on_waits_for_the_screen_and_says_so_once() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(Input::Resume, t0);
        let failed = || Input::RecorderStartFailed {
            message: "no monitor".into(),
            retry: false,
        };
        let mut told = 0;
        for i in 0..3 {
            let t = t0 + DESKTOP_RETRY * i;
            assert_eq!(
                starts(&s.on(Input::Tick, t)),
                vec![RecordTarget::LastDesktop]
            );
            told += errors(&s.on(failed(), t));
            assert!(starts(&s.on(Input::Tick, t + Duration::from_secs(9))).is_empty());
        }
        assert_eq!(told, 1);
        // It starts, then its monitor goes away.
        let t = t0 + DESKTOP_RETRY * 3;
        s.on(Input::Tick, t);
        s.on(Input::RecorderStarted, t);
        assert!(kept(&s.on(Input::RecorderFailed(TARGET_CLOSED.into()), t)));
        assert_eq!(
            starts(&s.on(Input::Tick, t + DESKTOP_RETRY)),
            vec![RecordTarget::LastDesktop]
        );
    }

    #[test]
    fn a_paused_buffer_is_off_but_still_left_on() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        assert_eq!(s.on(Input::Pause, t0), vec![]);
        assert!(!s.left_on());
        s.on(Input::Toggle, t0);
        s.on(Input::RecorderStarted, t0);
        let actions = s.on(Input::Pause, t0);
        assert!(kept(&actions));
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(60))).is_empty());
        assert!(s.left_on());
        // On again by hand, or with the next game.
        assert_eq!(starts(&s.on(Input::Toggle, t0)), vec![UNDER_CURSOR]);
        assert!(s.left_on());
    }

    #[test]
    fn a_game_still_running_when_another_takes_over_keeps_its_buffer() {
        // Game 1 lives on in the background, its window still there; game
        // 2 comes to the foreground.
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        let actions = s.on(ev_live(GameEvent::Stopped(game(1, 100))), t0);
        assert!(kept(&actions));
        assert!(emitted(
            &actions,
            &EngineEvent::BufferStopped {
                reason: StopReason::Replaced
            }
        ));
        assert_eq!(
            starts(&s.on(started(2, true), t0)),
            vec![RecordTarget::Game(game(2, 100))]
        );
        s.on(Input::RecorderStarted, t0);
        assert_eq!(s.clip_source(t0), ClipSource::Either);
        assert!(s.left_behind());
        // A game that ended is not left behind: its end is wanted.
        s.on(ev(GameEvent::Stopped(game(2, 100))), t0);
        assert!(!s.left_behind());
    }

    #[test]
    fn a_new_window_while_the_old_one_exists_keeps_the_old_buffer() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        let actions = s.on(ev_live(GameEvent::WindowChanged(game(1, 200))), t0);
        assert!(kept(&actions));
        assert_eq!(starts(&actions), vec![RecordTarget::Game(game(1, 200))]);
    }
    #[test]
    fn a_game_that_exits_leaves_its_buffer_saveable_for_60_s() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        let t1 = t0 + Duration::from_secs(30);
        let actions = s.on(ev(GameEvent::Stopped(game(1, 100))), t1);
        assert!(actions.contains(&Action::KeepLastBuffer));
        assert!(emitted(
            &actions,
            &EngineEvent::GameStopped {
                name: "Game".into()
            }
        ));
        assert!(emitted(
            &actions,
            &EngineEvent::BufferStopped {
                reason: StopReason::GameExited
            }
        ));
        // A clip within the 60 s uses the last buffer.
        assert_eq!(
            s.clip_source(t1 + Duration::from_secs(59)),
            ClipSource::Last
        );
        assert!(
            !s.on(Input::Tick, t1 + Duration::from_secs(59))
                .contains(&Action::DropLastBuffer)
        );
        // After 61 s it is gone.
        assert!(
            s.on(Input::Tick, t1 + Duration::from_secs(61))
                .contains(&Action::DropLastBuffer)
        );
        assert_eq!(
            s.clip_source(t1 + Duration::from_secs(61)),
            ClipSource::None
        );
        assert!(s.on(Input::Tick, t1 + Duration::from_secs(62)).is_empty());
    }

    #[test]
    fn a_new_recorder_leaves_the_last_buffer_for_its_60_s() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        s.on(ev(GameEvent::Stopped(game(1, 100))), t0);
        let t1 = t0 + Duration::from_secs(5);
        let actions = s.on(started(2, true), t1);
        assert!(!actions.contains(&Action::DropLastBuffer));
        assert_eq!(starts(&actions).len(), 1);
        // Both can give the clip until the 60 s are over.
        s.on(Input::RecorderStarted, t1);
        assert_eq!(s.clip_source(t1), ClipSource::Either);
        assert!(
            !s.on(Input::Tick, t0 + Duration::from_secs(59))
                .contains(&Action::DropLastBuffer)
        );
        assert!(
            s.on(Input::Tick, t0 + Duration::from_secs(60))
                .contains(&Action::DropLastBuffer)
        );
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(60)),
            ClipSource::Active
        );
        assert!(
            !s.on(Input::Tick, t0 + Duration::from_secs(70))
                .contains(&Action::DropLastBuffer)
        );
    }

    #[test]
    fn a_newer_kept_buffer_replaces_the_older_one() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        s.on(Input::RecorderFailed("encoder error".into()), t0);
        s.on(Input::RecorderStarted, t0);
        let t1 = t0 + Duration::from_secs(30);
        assert!(
            s.on(Input::RecorderFailed("encoder error".into()), t1)
                .contains(&Action::KeepLastBuffer)
        );
        s.on(Input::RecorderStarted, t1);
        // 60 s after the second one, not the first.
        assert!(
            !s.on(Input::Tick, t0 + Duration::from_secs(61))
                .contains(&Action::DropLastBuffer)
        );
        assert!(
            s.on(Input::Tick, t1 + Duration::from_secs(60))
                .contains(&Action::DropLastBuffer)
        );
    }

    #[test]
    fn the_clip_comes_from_the_longer_buffer() {
        let pick = |active, last| pick_clip_source(active, last, false);
        assert_eq!(pick(10_000_000, 50_000_000), ClipSource::Last);
        assert_eq!(pick(50_000_000, 10_000_000), ClipSource::Active);
        // A tie: the running recorder.
        assert_eq!(pick(7, 7), ClipSource::Active);
        assert_eq!(pick(0, 0), ClipSource::Active);
        // Another game was left for this one: this one, once it holds 10 s.
        assert_eq!(
            pick_clip_source(9_999_999, 50_000_000, true),
            ClipSource::Last
        );
        assert_eq!(
            pick_clip_source(10_000_000, 50_000_000, true),
            ClipSource::Active
        );
    }

    #[test]
    fn a_short_buffer_never_replaces_a_longer_kept_one() {
        // A crash dialog recorded for 3 s after 120 s of game: the game's.
        assert!(keeps_older_buffer(120_000_000, 3_000_000));
        // 10 s or more is a recording of its own.
        assert!(!keeps_older_buffer(120_000_000, 10_000_000));
        // The older one holds less: the newer one.
        assert!(!keeps_older_buffer(2_000_000, 3_000_000));
        assert!(!keeps_older_buffer(5_000_000, 5_000_000));
    }

    #[test]
    fn alt_tab_changes_nothing() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        // No game event while the game is in the background: only ticks.
        for i in 1..5 {
            assert_eq!(s.on(Input::Tick, t0 + Duration::from_secs(i)), vec![]);
        }
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(5)),
            ClipSource::Active
        );
    }

    #[test]
    fn a_new_window_after_the_old_one_was_destroyed_keeps_its_buffer() {
        // Alt+Enter, display mode change: the buffer of the old window
        // stays saveable.
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        let actions = s.on(ev(GameEvent::WindowChanged(game(1, 200))), t0);
        assert!(!actions.iter().any(|a| matches!(a, Action::StopRecorder(_))));
        assert!(actions.contains(&Action::KeepLastBuffer));
        assert!(emitted(
            &actions,
            &EngineEvent::BufferStopped {
                reason: StopReason::Replaced
            }
        ));
        assert_eq!(starts(&actions), vec![RecordTarget::Game(game(1, 200))]);
        s.on(Input::RecorderStarted, t0);
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(5)),
            ClipSource::Either
        );
    }

    #[test]
    fn a_crash_window_does_not_lose_the_crash_buffer() {
        // The game crashes (its window closes) and shows a dialog of its
        // own: the detector sees a new window.
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        s.on(Input::RecorderFailed("target closed".into()), t0);
        let t1 = t0 + Duration::from_secs(1);
        let actions = s.on(ev(GameEvent::WindowChanged(game(1, 300))), t1);
        assert!(!actions.contains(&Action::DropLastBuffer));
        assert_eq!(starts(&actions), vec![RecordTarget::Game(game(1, 300))]);
        // The dialog cannot be recorded: the crash buffer alone.
        s.on(
            Input::RecorderStartFailed {
                message: "no size".into(),
                retry: true,
            },
            t1,
        );
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(59)),
            ClipSource::Last
        );
        // Or it can: both, the engine takes the longer.
        let mut s = recording_game(t0);
        s.on(Input::RecorderFailed("target closed".into()), t0);
        s.on(ev(GameEvent::WindowChanged(game(1, 300))), t1);
        s.on(Input::RecorderStarted, t1);
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(59)),
            ClipSource::Either
        );
    }

    #[test]
    fn a_normal_exit_is_not_reported_as_a_failure() {
        // The window closes, then the process ends at the next poll.
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        let mut actions = s.on(Input::RecorderFailed("target closed".into()), t0);
        actions.extend(s.on(Input::Tick, t0 + Duration::from_secs(1)));
        actions.extend(s.on(
            ev(GameEvent::Stopped(game(1, 100))),
            t0 + Duration::from_secs(2),
        ));
        actions.extend(s.on(Input::Tick, t0 + Duration::from_secs(2)));
        actions.extend(s.on(Input::Tick, t0 + Duration::from_secs(10)));
        let stops: Vec<_> = actions
            .iter()
            .filter(|a| matches!(a, Action::Emit(EngineEvent::BufferStopped { .. })))
            .collect();
        assert_eq!(
            stops,
            vec![&Action::Emit(EngineEvent::BufferStopped {
                reason: StopReason::GameExited
            })]
        );
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(59)),
            ClipSource::Last
        );
    }

    #[test]
    fn a_closed_window_keeps_the_buffer_until_the_game_has_a_new_one() {
        // A crash closes the window before the process ends: the buffer
        // must survive for the crash clip.
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        let actions = s.on(Input::RecorderFailed("target closed".into()), t0);
        assert!(actions.contains(&Action::KeepLastBuffer));
        assert!(starts(&actions).is_empty());
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(10)),
            ClipSource::Last
        );
        // Ticks while the game is still alive: no restart. Reported as a
        // failure once the process has not ended within 2 s.
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(1))).is_empty());
        let actions = s.on(Input::Tick, t0 + Duration::from_secs(2));
        assert!(starts(&actions).is_empty());
        assert!(emitted(
            &actions,
            &EngineEvent::BufferStopped {
                reason: StopReason::Failed("target closed".into())
            }
        ));
        // The game shows a new window: restart there.
        let actions = s.on(
            ev(GameEvent::WindowChanged(game(1, 300))),
            t0 + Duration::from_secs(3),
        );
        assert_eq!(starts(&actions), vec![RecordTarget::Game(game(1, 300))]);
        // The process then ends: the kept buffer is the crash clip's.
        let mut s = recording_game(t0);
        s.on(Input::RecorderFailed("target closed".into()), t0);
        let actions = s.on(
            ev(GameEvent::Stopped(game(1, 100))),
            t0 + Duration::from_secs(3),
        );
        assert!(starts(&actions).is_empty());
        assert!(!actions.contains(&Action::DropLastBuffer));
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(59)),
            ClipSource::Last
        );
        assert!(
            s.on(Input::Tick, t0 + Duration::from_secs(61))
                .contains(&Action::DropLastBuffer)
        );
    }

    #[test]
    fn other_failures_restart_at_most_three_times_a_minute() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        for i in 0..3 {
            let t = t0 + Duration::from_secs(i * 10);
            let actions = s.on(Input::RecorderFailed("encoder error".into()), t);
            assert_eq!(
                starts(&actions),
                vec![RecordTarget::Game(game(1, 100))],
                "failure {}",
                i + 1
            );
            assert_eq!(errors(&actions), 0);
            // The failed recorder's buffer stays saveable.
            assert!(actions.contains(&Action::KeepLastBuffer));
            assert!(!actions.iter().any(|a| matches!(a, Action::StopRecorder(_))));
            assert!(!actions.contains(&Action::DropLastBuffer));
            s.on(Input::RecorderStarted, t);
        }
        // The 4th within 60 s: an error, and no more attempts.
        let t4 = t0 + Duration::from_secs(40);
        let actions = s.on(Input::RecorderFailed("encoder error".into()), t4);
        assert!(starts(&actions).is_empty());
        assert_eq!(errors(&actions), 1);
        assert!(actions.contains(&Action::KeepLastBuffer));
        for i in 1..100 {
            let t = t4 + Duration::from_secs(i);
            assert!(starts(&s.on(Input::Tick, t)).is_empty());
        }
        assert!(starts(&s.on(ev(GameEvent::WindowChanged(game(1, 9))), t4)).is_empty());
        // Until the next toggle.
        assert_eq!(
            starts(&s.on(Input::Toggle, t4 + Duration::from_secs(200))),
            vec![RecordTarget::Game(game(1, 9))]
        );
    }

    #[test]
    fn failures_spread_over_more_than_a_minute_keep_restarting() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        for i in 0..6 {
            let t = t0 + Duration::from_secs(i * 25);
            let actions = s.on(Input::RecorderFailed("encoder error".into()), t);
            assert_eq!(starts(&actions).len(), 1, "failure {}", i + 1);
            s.on(Input::RecorderStarted, t);
        }
    }

    #[test]
    fn giving_up_ends_with_the_next_game() {
        let t0 = Instant::now();
        let mut s = recording_game(t0);
        for _ in 0..4 {
            s.on(Input::RecorderFailed("encoder error".into()), t0);
            s.on(Input::RecorderStarted, t0);
        }
        s.on(ev(GameEvent::Stopped(game(1, 100))), t0);
        assert_eq!(starts(&s.on(started(2, true), t0)).len(), 1);
    }

    #[test]
    fn a_start_that_fails_is_tried_again_every_2_s_with_one_warning() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(started(1, true), t0);
        let actions = s.on(
            Input::RecorderStartFailed {
                message: "window minimized".into(),
                retry: true,
            },
            t0,
        );
        assert_eq!(warnings(&actions), 1);
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(1))).is_empty());
        let actions = s.on(Input::Tick, t0 + Duration::from_secs(2));
        assert_eq!(starts(&actions), vec![RecordTarget::Game(game(1, 100))]);
        let actions = s.on(
            Input::RecorderStartFailed {
                message: "window minimized".into(),
                retry: true,
            },
            t0 + Duration::from_secs(2),
        );
        assert_eq!(warnings(&actions), 0, "only one warning");
        assert_eq!(
            starts(&s.on(Input::Tick, t0 + Duration::from_secs(4))).len(),
            1
        );
        s.on(Input::RecorderStarted, t0 + Duration::from_secs(4));
        assert_eq!(
            s.clip_source(t0 + Duration::from_secs(4)),
            ClipSource::Active
        );
        // The game ends while retrying: no more attempts.
        let mut s = SessionState::new();
        s.on(started(1, true), t0);
        s.on(
            Input::RecorderStartFailed {
                message: "window minimized".into(),
                retry: true,
            },
            t0,
        );
        s.on(ev(GameEvent::Stopped(game(1, 100))), t0);
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(3))).is_empty());
    }

    #[test]
    fn a_start_that_cannot_succeed_is_reported_once_and_not_retried() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(started(1, true), t0);
        let actions = s.on(
            Input::RecorderStartFailed {
                message: "encoder error".into(),
                retry: false,
            },
            t0,
        );
        assert_eq!(errors(&actions), 1);
        assert_eq!(warnings(&actions), 0);
        for i in 1..=10 {
            assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(i))).is_empty());
        }
        // A new window of the game tries again.
        let t1 = t0 + Duration::from_secs(11);
        assert_eq!(
            starts(&s.on(ev(GameEvent::WindowChanged(game(1, 200))), t1)),
            vec![RecordTarget::Game(game(1, 200))]
        );
        // So does a toggle.
        s.on(
            Input::RecorderStartFailed {
                message: "encoder error".into(),
                retry: false,
            },
            t1,
        );
        assert_eq!(
            starts(&s.on(Input::Toggle, t1 + Duration::from_secs(1))),
            vec![RecordTarget::Game(game(1, 200))]
        );
    }

    #[test]
    fn a_desktop_start_that_fails_is_an_error() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(Input::Toggle, t0);
        let actions = s.on(
            Input::RecorderStartFailed {
                message: "no monitor".into(),
                retry: false,
            },
            t0,
        );
        assert_eq!(errors(&actions), 1);
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(3))).is_empty());
        // A new toggle tries again.
        assert_eq!(
            s.on(Input::Toggle, t0 + Duration::from_secs(4)),
            vec![Action::StartRecorder(UNDER_CURSOR)]
        );
    }

    #[test]
    fn toggle_while_retrying_stops_trying() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(started(1, true), t0);
        s.on(
            Input::RecorderStartFailed {
                message: "window minimized".into(),
                retry: true,
            },
            t0,
        );
        let actions = s.on(Input::Toggle, t0 + Duration::from_secs(1));
        assert!(starts(&actions).is_empty());
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(5))).is_empty());
    }

    #[test]
    fn a_screenshot_is_of_the_game_only_when_it_is_in_the_foreground() {
        let game = game(7, 100);
        assert_eq!(screenshot_subject(None, Some(7)), ShotSubject::Desktop);
        assert_eq!(screenshot_subject(None, None), ShotSubject::Desktop);
        assert_eq!(screenshot_subject(Some(&game), Some(7)), ShotSubject::Game);
        // Another program in front (alt-tab), or no foreground window.
        assert_eq!(
            screenshot_subject(Some(&game), Some(8)),
            ShotSubject::Desktop
        );
        assert_eq!(screenshot_subject(Some(&game), None), ShotSubject::Desktop);
    }

    #[test]
    fn only_an_enlarged_screenshot_hotkey_hotsamples_and_only_the_game() {
        assert_eq!(hotsample_factor(ShotKind::Normal, ShotSubject::Game), None);
        // The factor of the hotkey pressed.
        for factor in [2, 3, 4] {
            assert_eq!(
                hotsample_factor(ShotKind::Enlarged(factor), ShotSubject::Game),
                Some(factor)
            );
            // The desktop: a normal screenshot of the monitor.
            assert_eq!(
                hotsample_factor(ShotKind::Enlarged(factor), ShotSubject::Desktop),
                None
            );
        }
        assert_eq!(
            hotsample_factor(ShotKind::Normal, ShotSubject::Desktop),
            None
        );
    }

    #[test]
    fn set_buffer_does_nothing_when_it_is_already_so() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        assert_eq!(s.on(Input::SetBuffer(false), t0), vec![]);
        // Starting, then running.
        s.on(started(1, true), t0);
        assert_eq!(s.on(Input::SetBuffer(true), t0), vec![]);
        s.on(Input::RecorderStarted, t0);
        assert_eq!(s.on(Input::SetBuffer(true), t0), vec![]);
        assert_eq!(s.clip_source(t0), ClipSource::Active);
    }

    #[test]
    fn set_buffer_off_stops_like_the_toggle() {
        let t0 = Instant::now();
        let toggled = recording_game(t0).on(Input::Toggle, t0);
        let mut s = recording_game(t0);
        assert_eq!(s.on(Input::SetBuffer(false), t0), toggled);
        // The game goes on: only a new order starts it again.
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(5))).is_empty());
        assert_eq!(
            starts(&s.on(Input::SetBuffer(true), t0 + Duration::from_secs(6))),
            vec![RecordTarget::Game(game(1, 100))]
        );
    }

    #[test]
    fn set_buffer_off_while_retrying_stops_trying() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(started(1, true), t0);
        s.on(
            Input::RecorderStartFailed {
                message: "window minimized".into(),
                retry: true,
            },
            t0,
        );
        s.on(Input::SetBuffer(false), t0);
        assert!(starts(&s.on(Input::Tick, t0 + Duration::from_secs(5))).is_empty());
    }

    #[test]
    fn a_remote_start_that_has_to_wait_for_the_game_says_so_each_time() {
        let t0 = Instant::now();
        let not_ready = Action::Emit(EngineEvent::Warning(GAME_NOT_READY.into()));
        let minimized = || Input::RecorderStartFailed {
            message: "window minimized".into(),
            retry: true,
        };
        let mut s = SessionState::new();
        // On its own: nobody asked, nobody is told.
        s.on(started(1, true), t0);
        assert!(!s.on(minimized(), t0).contains(&not_ready));
        for _ in 0..2 {
            // Asked: tried at once, not at the next retry.
            assert_eq!(
                starts(&s.on(Input::SetBuffer(true), t0)),
                vec![RecordTarget::Game(game(1, 100))]
            );
            assert!(s.on(minimized(), t0).contains(&not_ready));
        }
        // The retries after it are silent, until the game is back.
        let later = t0 + Duration::from_secs(5);
        assert_eq!(starts(&s.on(Input::Tick, later)).len(), 1);
        assert!(!s.on(minimized(), later).contains(&not_ready));
        let back = later + Duration::from_secs(5);
        assert_eq!(starts(&s.on(Input::Tick, back)).len(), 1);
        s.on(Input::RecorderStarted, back);
        assert_eq!(s.clip_source(back), ClipSource::Active);
    }

    #[test]
    fn a_remote_start_without_a_game_records_the_main_monitor() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        let main = RecordTarget::Desktop { main_monitor: true };
        assert_eq!(
            s.on(Input::SetBuffer(true), t0),
            vec![Action::StartRecorder(main.clone())]
        );
        // A restart stays on it.
        s.on(Input::RecorderStarted, t0);
        assert_eq!(
            starts(&s.on(Input::RecorderFailed("encoder error".into()), t0)),
            vec![main]
        );
    }

    #[test]
    fn a_remote_screenshot_is_of_the_game_unless_it_is_minimized() {
        assert_eq!(remote_subject(true), ShotSubject::Game);
        assert_eq!(remote_subject(false), ShotSubject::Desktop);
        let factor = |asked, subject| hotsample_factor(ShotKind::Remote(asked), subject);
        assert_eq!(factor(None, ShotSubject::Game), None);
        assert_eq!(factor(Some(3), ShotSubject::Game), Some(3));
        assert_eq!(factor(Some(3), ShotSubject::Desktop), None);
    }

    #[test]
    fn the_desktop_recording_restarts_after_a_failure() {
        let t0 = Instant::now();
        let mut s = SessionState::new();
        s.on(Input::Toggle, t0);
        s.on(Input::RecorderStarted, t0);
        assert_eq!(
            starts(&s.on(Input::RecorderFailed("encoder error".into()), t0)),
            vec![UNDER_CURSOR]
        );
    }
}
