//! Commands of the page Sessions: the evenings of play, computed from the
//! plays and the media of the index ([`clipper_library::sessions`]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use clipper_core::config::profile::{
    GameProfile, find_profile, find_profile_by_game, load_game_profiles,
};
use clipper_core::game::GameLists;
use clipper_core::library::sanitize_name;
use clipper_core::screenshot::{BgraImage, decode_png, png_size};
use clipper_library::periods::{Bucket, GameShare, PeriodKind, recap};
use clipper_library::sessions::{Play, Session, Stretch, find, sessions};
use clipper_library::{LibraryError, LibraryQuery, MediaItem, MediaKind};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use super::{Events, blocking, send, titled};
use crate::exe_icons::ExeIcon;
use crate::i18n::tr;
use crate::state::{AppState, LIBRARY_CHANGED, LibraryChange, lock};

/// Pictures of a session on its card, and at most on the picture to share.
const COVERS: usize = 4;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionGame {
    pub game: String,
    /// The icon of its executable, once extracted.
    pub icon: Option<ExeIcon>,
}

/// A session of the list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionSummary {
    pub id: String,
    pub start: String,
    pub end: String,
    /// Time played; `None` when it was not recorded.
    pub seconds: Option<u64>,
    /// In the order they were played.
    pub games: Vec<SessionGame>,
    pub clips: u32,
    pub screenshots: u32,
    /// Up to 4 of its captures, spread over it.
    pub covers: Vec<MediaItem>,
}

/// A session with all it holds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SessionDetail {
    #[serde(flatten)]
    pub summary: SessionSummary,
    pub stretches: Vec<Stretch>,
    /// Oldest first, without the copies.
    pub media: Vec<MediaItem>,
    /// The edited, vertical and Discord copies of its media.
    pub copies: Vec<i64>,
}

fn read_failed(e: LibraryError) -> String {
    titled(&tr("error.library.read", &[]), e)
}

/// The name of the library folder of each play: that of its profile now, so
/// that a renamed game keeps its plays; as recorded without a profile.
fn name_plays(plays: &mut [Play], profiles: &[GameProfile]) {
    let names = GameLists::new(profiles, &[]);
    for play in plays {
        let name = match find_profile(profiles, &play.exe) {
            Some(profile) => names.display_name(&profile.exe),
            None => play.game.clone(),
        };
        play.game = sanitize_name(&name);
    }
}

/// The plays, named as their games now, and the media of the index.
fn known(state: &AppState) -> Result<(Vec<Play>, Vec<MediaItem>), String> {
    let (mut plays, media) = state
        .with_library(|library| Ok((library.plays()?, library.list(&LibraryQuery::default())?)))?
        .map_err(read_failed)?;
    let (profiles, _) = load_game_profiles(&state.paths);
    name_plays(&mut plays, &profiles);
    Ok((plays, media))
}

/// Every session, most recent first.
pub(crate) fn all_sessions(state: &AppState) -> Result<Vec<Session>, String> {
    let (plays, media) = known(state)?;
    Ok(sessions(&plays, &media))
}

/// The icons of the games, each looked for once.
struct Icons {
    profiles: Vec<GameProfile>,
    dir: PathBuf,
    seen: RefCell<HashMap<String, Option<ExeIcon>>>,
}

impl Icons {
    fn new(state: &AppState) -> Icons {
        Icons {
            profiles: load_game_profiles(&state.paths).0,
            dir: crate::exe_icons::icons_dir(state),
            seen: RefCell::default(),
        }
    }

    fn of(&self, game: &str) -> Option<ExeIcon> {
        self.seen
            .borrow_mut()
            .entry(game.to_lowercase())
            .or_insert_with(|| {
                let profile = find_profile_by_game(&self.profiles, game)?;
                crate::exe_icons::icon_of(&self.dir, &profile.exe)
            })
            .clone()
    }
}

/// Up to `count` of `media`, in their order: the favourites, then others
/// evenly apart (`proposed` of the page does the same).
fn spread(media: &[MediaItem], count: usize) -> Vec<MediaItem> {
    let (starred, others): (Vec<usize>, Vec<usize>) =
        (0..media.len()).partition(|&i| media[i].favourite);
    let mut picked = apart(&starred, count);
    picked.extend(apart(&others, count - picked.len()));
    picked.sort_unstable();
    picked.into_iter().map(|i| media[i].clone()).collect()
}

/// Up to `count` of `list`, from the first to the last, evenly apart.
fn apart(list: &[usize], count: usize) -> Vec<usize> {
    if list.len() <= count {
        return list.to_vec();
    }
    (0..count)
        .map(|i| list[i * (list.len() - 1) / (count - 1).max(1)])
        .collect()
}

fn summary(session: &Session, icons: &Icons) -> SessionSummary {
    let mut games: Vec<SessionGame> = Vec::new();
    for stretch in &session.stretches {
        if !games
            .iter()
            .any(|g| g.game.eq_ignore_ascii_case(&stretch.game))
        {
            games.push(SessionGame {
                game: stretch.game.clone(),
                icon: icons.of(&stretch.game),
            });
        }
    }
    let of = |kind| session.media.iter().filter(|m| m.kind == kind).count() as u32;
    SessionSummary {
        id: session.id.clone(),
        start: session.start.clone(),
        end: session.end.clone(),
        seconds: session.seconds,
        games,
        clips: of(MediaKind::Clip),
        screenshots: of(MediaKind::Screenshot),
        covers: spread(&session.media, COVERS),
    }
}

/// Captures of a period its page gets, at most.
const PERIOD_MEDIA: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PeriodGame {
    #[serde(flatten)]
    pub share: GameShare,
    pub icon: Option<ExeIcon>,
}

/// The recap of a week, a month or a year ([`clipper_library::periods`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PeriodRecap {
    pub kind: PeriodKind,
    pub from: String,
    pub to: String,
    pub previous: Option<String>,
    pub next: Option<String>,
    pub seconds: Option<u64>,
    pub played_since: Option<String>,
    pub days: u32,
    pub games: Vec<PeriodGame>,
    pub clips: u32,
    pub screenshots: u32,
    pub favourites: u32,
    pub hour: Option<u8>,
    pub chart: Vec<Bucket>,
    /// The session most played (else with the most captures).
    pub biggest: Option<SessionSummary>,
    /// Up to 60 of its captures, oldest first: the favourites, then others
    /// spread over it.
    pub media: Vec<MediaItem>,
}

pub(crate) fn period_recap_impl(
    state: &AppState,
    kind: PeriodKind,
    day: Option<&str>,
) -> Result<Option<PeriodRecap>, String> {
    let (plays, media) = known(state)?;
    let Some(found) = recap(&plays, &media, kind, day) else {
        return Ok(None);
    };
    let icons = Icons::new(state);
    let list = sessions(&plays, &media);
    let biggest = list
        .iter()
        .filter(|s| found.from.as_str() <= &s.start[..10] && &s.start[..10] <= found.to.as_str())
        .max_by_key(|s| (s.seconds, s.media.len()));
    Ok(Some(PeriodRecap {
        kind,
        biggest: biggest.map(|session| summary(session, &icons)),
        games: found
            .games
            .into_iter()
            .map(|share| PeriodGame {
                icon: icons.of(&share.game),
                share,
            })
            .collect(),
        media: spread(&found.media, PERIOD_MEDIA),
        from: found.from,
        to: found.to,
        previous: found.previous,
        next: found.next,
        seconds: found.seconds,
        played_since: found.played_since,
        days: found.days,
        clips: found.clips,
        screenshots: found.screenshots,
        favourites: found.favourites,
        hour: found.hour,
        chart: found.chart,
    }))
}

/// `session` as the list shows it.
pub(crate) fn summary_of(state: &AppState, session: &Session) -> SessionSummary {
    summary(session, &Icons::new(state))
}

/// Name of the event that asks the window to show a session
/// ([`SessionSelect`]).
pub const SESSION_SELECT: &str = "session-select";

/// Payload of [`SESSION_SELECT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionSelect {
    pub id: String,
}

/// The window is told to show the session `id`; a window whose page is not
/// listening yet finds it with [`session_pending_impl`].
pub(crate) fn session_show_impl(state: &AppState, events: &dyn Events, id: String) {
    *lock(&state.session_select) = Some(id.clone());
    send(events, SESSION_SELECT, &SessionSelect { id });
}

/// For the page when it mounts: the session asked before it listened, once.
pub(crate) fn session_pending_impl(state: &AppState) -> Option<String> {
    lock(&state.session_select).take()
}

pub(crate) fn sessions_list_impl(state: &AppState) -> Result<Vec<SessionSummary>, String> {
    let icons = Icons::new(state);
    Ok(all_sessions(state)?
        .iter()
        .map(|session| summary(session, &icons))
        .collect())
}

pub(crate) fn session_get_impl(
    state: &AppState,
    id: &str,
    end: Option<&str>,
) -> Result<Option<SessionDetail>, String> {
    let list = all_sessions(state)?;
    Ok(find(&list, id, end).map(|session| SessionDetail {
        summary: summary_of(state, session),
        stretches: session.stretches.clone(),
        media: session.media.clone(),
        copies: session.copies.iter().map(|m| m.id).collect(),
    }))
}

/// Erases the time played recorded so far; the windows read the sessions
/// again.
pub(crate) fn plays_erase_impl(state: &AppState, events: &dyn Events) -> Result<(), String> {
    let erased = state
        .with_library(|library| library.erase_plays())?
        .map_err(|e| titled(&tr("error.sessions.erase", &[]), e))?;
    tracing::info!("{erased} plays erased");
    send(events, LIBRARY_CHANGED, &LibraryChange::reset(None));
    Ok(())
}

#[tauri::command]
pub async fn sessions_list(app: AppHandle) -> Result<Vec<SessionSummary>, String> {
    blocking(app, |app| sessions_list_impl(&app.state::<AppState>())).await
}

/// The recap of the week, the month or the year of `day` (none: the last
/// one); of the nearest one when it is empty.
#[tauri::command]
pub async fn period_recap(
    app: AppHandle,
    kind: PeriodKind,
    day: Option<String>,
) -> Result<Option<PeriodRecap>, String> {
    blocking(app, move |app| {
        period_recap_impl(&app.state::<AppState>(), kind, day.as_deref())
    })
    .await
}

/// The session `id`, or the one around it when its start has changed;
/// `end`: its end when the page read it (see `find`).
#[tauri::command]
pub async fn session_get(
    app: AppHandle,
    id: String,
    end: Option<String>,
) -> Result<Option<SessionDetail>, String> {
    blocking(app, move |app| {
        session_get_impl(&app.state::<AppState>(), &id, end.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn plays_erase(app: AppHandle) -> Result<(), String> {
    blocking(app, |app| plays_erase_impl(&app.state::<AppState>(), app)).await
}

/// Shows the window on the session `id` (the button of its notification).
#[tauri::command]
pub async fn session_show(app: AppHandle, id: String) -> Result<(), String> {
    blocking(app, move |app| {
        crate::windows::open(app, crate::windows::Page::Sessions)
            .map_err(|e| titled(&tr("error.window_not_opened", &[]), e))?;
        session_show_impl(&app.state::<AppState>(), app, id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn session_pending(app: AppHandle) -> Result<Option<String>, String> {
    Ok(session_pending_impl(&app.state::<AppState>()))
}

/// Size of the picture of a session (`PICTURE` of `picture.ts`).
const PICTURE_SIZE: (u32, u32) = (1600, 900);

/// The picture the page drew, once checked: a PNG of [`PICTURE_SIZE`].
fn checked_picture(png: &[u8]) -> Result<BgraImage, String> {
    let invalid = || tr("error.sessions.picture_invalid", &[]);
    if png_size(png) != Some(PICTURE_SIZE) {
        tracing::warn!("picture of a session refused: {:?}", png_size(png));
        return Err(invalid());
    }
    decode_png(png).map_err(|e| {
        tracing::warn!("picture of a session refused: {e}");
        invalid()
    })
}

/// The name proposed for the picture of the session of `day`
/// (`YYYY-MM-DD`), or of a period: a year (`YYYY`), a month (`YYYY-MM`), a
/// week (its two days, `_` between them); `None` for anything else.
pub(super) fn picture_name(day: &str) -> Option<String> {
    let shaped = |shape: &str| {
        day.len() == shape.len()
            && day.bytes().zip(shape.bytes()).all(|(b, s)| match s {
                b'0' => b.is_ascii_digit(),
                _ => b == s,
            })
    };
    if shaped("0000-00-00") {
        return Some(tr("sessions.picture.file", &[("day", &day)]));
    }
    ["0000", "0000-00", "0000-00-00_0000-00-00"]
        .into_iter()
        .any(shaped)
        .then(|| tr("sessions.period.file", &[("period", &day)]))
}

/// The raw body of `request` (a `Uint8Array` on the page side).
pub(super) fn body_of(request: &tauri::ipc::Request<'_>) -> Result<Vec<u8>, String> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => Ok(bytes.clone()),
        // A body sent as JSON: an array of bytes.
        tauri::ipc::InvokeBody::Json(value) => serde_json::from_value(value.clone()).map_err(|e| {
            tracing::warn!("picture of a session refused: {e}");
            tr("error.sessions.picture_invalid", &[])
        }),
    }
}

/// Puts the picture drawn by the page (the body: a PNG) on the clipboard.
#[tauri::command]
pub async fn session_picture_copy(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<(), String> {
    let png = body_of(&request)?;
    blocking(app, move |_| {
        let image = checked_picture(&png)?;
        clipper_core::clipboard::copy_image(&image, &png).map_err(|e| {
            tracing::warn!("picture of a session not copied: {e}");
            tr("error.sessions.picture_not_copied", &[])
        })
    })
    .await
}

/// Saves the picture drawn by the page (the body: a PNG) where the user
/// says, in Pictures by default; `session-day` (a header): the day of the
/// session, for its name. Answers the file written, `None` when cancelled.
#[tauri::command]
pub async fn session_picture_save(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<Option<String>, String> {
    let png = body_of(&request)?;
    let name = request
        .headers()
        .get("session-day")
        .and_then(|day| day.to_str().ok())
        .and_then(picture_name)
        .ok_or_else(|| tr("error.sessions.picture_invalid", &[]))?;
    blocking(app, move |app| {
        checked_picture(&png)?;
        save_as(app, &name, app.path().picture_dir().ok(), |path| {
            std::fs::write(path, &png)
        })
    })
    .await
}

/// Has `write` write the file `path`, in place only once whole: what fails
/// leaves nothing, and a file already there as it was.
fn write_whole(
    path: &Path,
    write: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let part = path.with_file_name(format!("{}.part", crate::editor::new_token()));
    write(&part)
        .and_then(|()| std::fs::rename(&part, path))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&part);
        })
}

/// Asks where to save the file proposed as `name`, in `dir` at first, and
/// has `write` write it there. Answers its path, `None` when cancelled.
pub(super) fn save_as(
    app: &AppHandle,
    name: &str,
    dir: Option<PathBuf>,
    write: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<Option<String>, String> {
    let extension = Path::new(name).extension().unwrap_or_default();
    let extension = extension.to_string_lossy();
    let mut dialog = app
        .dialog()
        .file()
        .set_title(tr("sessions.share.save_title", &[]))
        .add_filter(extension.to_uppercase(), &[&*extension])
        .set_file_name(name);
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    if let Some(window) = app.get_webview_window(crate::windows::MAIN.label) {
        dialog = dialog.set_parent(&window);
    }
    let Some(file) = dialog.blocking_save_file() else {
        return Ok(None);
    };
    let not_saved = |why: String| titled(&tr("error.sessions.picture_not_saved", &[]), why);
    let path = file.into_path().map_err(|e| not_saved(e.to_string()))?;
    write_whole(&path, write).map_err(|e| {
        tracing::warn!("{} not written: {e}", path.display());
        not_saved(crate::words::io(e.kind()))
    })?;
    Ok(Some(path.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::testing::{Recorder, state_with_library, write_png};

    #[test]
    fn a_save_that_fails_leaves_what_was_there() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("Session.mp4");
        let names = || {
            let files = std::fs::read_dir(temp.path()).unwrap();
            files.map(|f| f.unwrap().file_name()).collect::<Vec<_>>()
        };
        let cut = |path: &Path| {
            std::fs::write(path, b"ha")?;
            Err(std::io::ErrorKind::StorageFull.into())
        };
        let error = write_whole(&path, cut).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::StorageFull);
        assert!(names().is_empty(), "{:?}", names());

        write_whole(&path, |path| std::fs::write(path, b"first")).unwrap();
        write_whole(&path, cut).unwrap_err();
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        write_whole(&path, |path| std::fs::write(path, b"second")).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert_eq!(names(), ["Session.mp4"]);
    }

    /// A library with one screenshot of `game` at each of `times`
    /// (`2026-12-20 21-00-00`).
    fn state(temp: &Path, game: &str, times: &[&str]) -> AppState {
        let root = temp.join("lib");
        for time in times {
            write_png(&root.join(game).join(format!("{game} {time}.png")));
        }
        state_with_library(temp, &root)
    }

    fn add_play(state: &AppState, game: &str, exe: &str, start: &str, end: &str) {
        state
            .with_library(|library| {
                let id = library.start_play(game, exe, start).unwrap();
                assert!(library.extend_play(id, end, 3600).unwrap());
            })
            .unwrap();
    }

    fn add_profile(state: &AppState, exe: &str, name: &str) {
        let dir = state.paths.dir.join("profiles");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{exe}.toml")),
            format!("exe = \"{exe}\"\nname = \"{name}\"\n"),
        )
        .unwrap();
    }

    const TIMES: [&str; 2] = ["2026-12-20 21-10-00", "2026-12-20 21-20-00"];

    #[test]
    fn a_renamed_game_renames_its_plays() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path(), "Helldivers 2", &TIMES);
        add_play(
            &state,
            "mygame",
            "mygame-win64.exe",
            "2026-12-20 21:00:00",
            "2026-12-20 22:00:00",
        );
        let games = |state: &AppState| -> Vec<String> {
            let list = sessions_list_impl(state).unwrap();
            list[0].games.iter().map(|g| g.game.clone()).collect()
        };
        assert_eq!(games(&state), ["mygame"]);
        add_profile(&state, "mygame-win64.exe", "Helldivers 2");
        assert_eq!(games(&state), ["Helldivers 2"]);
    }

    #[test]
    fn a_session_with_its_counts_and_its_copies() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(
            temp.path(),
            "A",
            &[TIMES[0], TIMES[1], "2026-12-20 21-20-00 (edited)"],
        );
        let list = sessions_list_impl(&state).unwrap();
        assert_eq!((list[0].clips, list[0].screenshots), (0, 2));
        assert_eq!(list[0].seconds, None);
        let detail = session_get_impl(&state, &list[0].id, None)
            .unwrap()
            .unwrap();
        assert_eq!(detail.summary, list[0]);
        assert_eq!(detail.media.len(), 2);
        assert_eq!(detail.copies.len(), 1);
        assert_eq!(detail.stretches.len(), 1);
    }

    #[test]
    fn the_covers_are_spread_over_the_session() {
        let temp = tempfile::tempdir().unwrap();
        let times: Vec<String> = (0..10)
            .map(|i| format!("2026-12-20 21-{i:02}-00"))
            .collect();
        let times: Vec<&str> = times.iter().map(String::as_str).collect();
        let state = state(temp.path(), "A", &times);
        let session = &all_sessions(&state).unwrap()[0];
        let picked = |n: usize| -> Vec<usize> {
            let media = &session.media[..n];
            spread(media, COVERS)
                .iter()
                .map(|m| media.iter().position(|x| x.id == m.id).unwrap())
                .collect()
        };
        assert_eq!(picked(10), [0, 3, 6, 9]);
        assert_eq!(picked(5), [0, 1, 2, 4]);
        assert_eq!(picked(3), [0, 1, 2]);
    }

    #[test]
    fn the_favourites_are_among_the_covers() {
        let temp = tempfile::tempdir().unwrap();
        let times: Vec<String> = (0..10)
            .map(|i| format!("2026-12-20 21-{i:02}-00"))
            .collect();
        let times: Vec<&str> = times.iter().map(String::as_str).collect();
        let state = state(temp.path(), "A", &times);
        let mut media = all_sessions(&state).unwrap()[0].media.clone();
        let picked = |media: &[MediaItem]| -> Vec<usize> {
            spread(media, COVERS)
                .iter()
                .map(|m| media.iter().position(|x| x.id == m.id).unwrap())
                .collect()
        };
        media[4].favourite = true;
        // The others stay spread over the evening, all in its order.
        assert_eq!(picked(&media), [0, 4, 5, 9]);
        for item in &mut media[..6] {
            item.favourite = true;
        }
        assert_eq!(picked(&media), [0, 1, 3, 5]);
    }

    #[test]
    fn a_period_with_its_biggest_session() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path(), "A", &TIMES);
        add_play(
            &state,
            "A",
            "a.exe",
            "2026-12-20 21:00:00",
            "2026-12-20 22:00:00",
        );
        let of = |day| period_recap_impl(&state, PeriodKind::Month, day).unwrap();
        let recap = of(None).unwrap();
        assert_eq!(recap.from, "2026-12-01");
        assert_eq!(recap.seconds, Some(3600));
        assert_eq!(recap.screenshots as usize, recap.media.len());
        let list = sessions_list_impl(&state).unwrap();
        assert_eq!(recap.biggest.as_ref(), Some(&list[0]));
        assert_eq!(of(Some("2020-01-01")), Some(recap));
    }

    #[test]
    fn an_unknown_session_is_none() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path(), "A", &TIMES);
        assert_eq!(
            session_get_impl(&state, "2020-01-01 00:00:00", None).unwrap(),
            None
        );
        assert_eq!(session_get_impl(&state, "", None).unwrap(), None);
    }

    #[test]
    fn erasing_the_plays_keeps_the_sessions_of_the_media() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(temp.path(), "A", &TIMES);
        add_play(
            &state,
            "A",
            "a.exe",
            "2026-12-20 21:00:00",
            "2026-12-20 22:00:00",
        );
        assert_eq!(sessions_list_impl(&state).unwrap()[0].seconds, Some(3600));
        let events = Recorder::default();
        plays_erase_impl(&state, &events).unwrap();
        let list = sessions_list_impl(&state).unwrap();
        assert_eq!((list.len(), list[0].seconds), (1, None));
        assert_eq!(events.payloads(LIBRARY_CHANGED)[0]["reset"], true);
    }

    #[test]
    fn a_session_shown_waits_for_the_page_once() {
        let temp = tempfile::tempdir().unwrap();
        let state = AppState::for_tests(temp.path(), Err("no index".into()));
        let events = Recorder::default();
        let id = "2026-12-20 21:00:00";
        session_show_impl(&state, &events, id.into());
        assert_eq!(events.payloads(SESSION_SELECT)[0]["id"], id);
        assert_eq!(session_pending_impl(&state).as_deref(), Some(id));
        assert_eq!(session_pending_impl(&state), None);
        // The window closed before its page asked.
        session_show_impl(&state, &events, id.into());
        crate::commands::library::library_window_closed(&state);
        assert_eq!(session_pending_impl(&state), None);
    }

    #[test]
    fn without_a_library_the_reason_is_told() {
        let temp = tempfile::tempdir().unwrap();
        let state = AppState::for_tests(temp.path(), Err("no index".into()));
        assert_eq!(sessions_list_impl(&state), Err("no index".into()));
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        clipper_core::screenshot::encode_png(&clipper_core::screenshot::BgraImage {
            width,
            height,
            data: vec![200; (width * height * 4) as usize],
        })
        .unwrap()
    }

    #[test]
    fn a_picture_of_another_size_is_refused() {
        assert!(checked_picture(&png(1600, 900)).is_ok());
        assert!(checked_picture(&png(1600, 901)).is_err());
        assert!(checked_picture(&png(64, 36)).is_err());
        assert!(checked_picture(b"not a picture").is_err());
        assert!(checked_picture(b"").is_err());
    }

    #[test]
    fn the_file_of_a_picture_is_named_after_its_day_only() {
        assert_eq!(
            picture_name("2026-12-20").unwrap(),
            "Session 2026-12-20.png"
        );
        for period in ["2026", "2026-12", "2026-12-14_2026-12-20"] {
            assert_eq!(
                picture_name(period).unwrap(),
                format!("Recap {period}.png")
            );
        }
        for bad in ["", "2026-12-2", "..\\..\\evil", "2026-12-20x", "2026/12/20"] {
            assert_eq!(picture_name(bad), None, "{bad}");
        }
    }
}
