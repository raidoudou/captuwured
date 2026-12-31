//! Commands of the library window: list, rename, delete (recycle bin),
//! show in the Explorer, open, rescan, export a screenshot in another
//! picture format.

use std::path::{Path, PathBuf};

use clipper_library::{
    GameCount, LibraryError, LibraryQuery, MediaItem, MediaKind, RecycleReport, RescanReport,
    bring_back, move_to_recycle_bin,
};

use clipper_core::CoreError;
use clipper_core::config::profile::{GameProfile, find_profile_by_game, load_game_profiles};
use clipper_core::game::GameLists;
use clipper_core::library::sanitize_name;
use clipper_edit::{EditError, ImageFormat, export_image};

use crate::covers::{self, Cover};
use crate::exe_icons::ExeIcon;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use super::{Events, blocking, send, titled};
use crate::i18n::tr;
use crate::state::{AppState, Batch, LIBRARY_CHANGED, LibraryChange, lock};

/// Sends files to the recycle bin ([`move_to_recycle_bin`], or a fake in
/// the tests).
pub(crate) type Recycle<'a> = &'a dyn Fn(&[PathBuf]) -> Result<RecycleReport, LibraryError>;

/// What `library_delete` did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeleteResult {
    /// In the recycle bin, and out of the index.
    pub deleted: Vec<i64>,
    /// Still in place, and still in the index.
    pub kept: Vec<KeptMedia>,
    /// What `library_undelete` takes them back with; `None` when nothing
    /// went, or the recycle bin did not say where it keeps them.
    pub undo: Option<u64>,
}

/// A media that could not go to the recycle bin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeptMedia {
    pub id: i64,
    /// Why (from Windows, in English, or from the app, in the language in
    /// use).
    pub reason: String,
}

/// Reason given for an id that is not in the index (after the name of the
/// media).
fn not_in_library() -> String {
    tr("error.library.kept_gone", &[])
}

/// A media that is no longer indexed.
pub(crate) fn media_gone() -> String {
    tr("error.media_gone", &[])
}

pub(crate) fn read_failed(e: LibraryError) -> String {
    titled(&tr("error.library.read", &[]), e)
}

pub(crate) fn library_list_impl(
    state: &AppState,
    query: &LibraryQuery,
) -> Result<Vec<MediaItem>, String> {
    state
        .with_library(|library| library.list(query))?
        .map_err(read_failed)
}

pub(crate) fn library_games_impl(state: &AppState) -> Result<Vec<GameCount>, String> {
    state
        .with_library(|library| library.games())?
        .map_err(read_failed)
}

/// A tile of the page Jeux.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameTile {
    pub game: String,
    pub count: u64,
    pub bytes: u64,
    /// The latest clip of the game, else its latest screenshot: its
    /// thumbnail is the image of the tile without a cover.
    pub latest: Option<MediaItem>,
    pub cover: Option<Cover>,
    /// The executable of the game's profile; `None` without one.
    pub exe: Option<String>,
    /// The icon of that executable, once extracted.
    pub icon: Option<ExeIcon>,
}

/// The tiles of `items`, one per game (case ignored, as the folders of
/// Windows), and one for each profile of `profiles` without media (named
/// [`GameLists::display_name`]), by name. A tile finds its profile by
/// [`find_profile_by_game`]; its icon is `icon(exe)`.
pub(crate) fn game_tiles(
    items: Vec<MediaItem>,
    profiles: &[GameProfile],
    cover: impl Fn(&str) -> Option<Cover>,
    icon: impl Fn(&str) -> Option<ExeIcon>,
) -> Vec<GameTile> {
    let empty = |game: String| GameTile {
        game,
        count: 0,
        bytes: 0,
        latest: None,
        cover: None,
        exe: None,
        icon: None,
    };
    let mut tiles: std::collections::BTreeMap<String, GameTile> = std::collections::BTreeMap::new();
    for item in items {
        let tile = tiles
            .entry(item.game.to_lowercase())
            .or_insert_with(|| empty(item.game.clone()));
        tile.count += 1;
        tile.bytes += item.bytes;
        // A clip wins over any screenshot; then the most recent.
        let rank = |m: &MediaItem| (m.kind == MediaKind::Clip, m.taken_at.clone(), m.id);
        if tile
            .latest
            .as_ref()
            .is_none_or(|best| rank(&item) > rank(best))
        {
            tile.latest = Some(item);
        }
    }
    for tile in tiles.values_mut() {
        tile.exe = find_profile_by_game(profiles, &tile.game).map(|p| p.exe.clone());
    }
    let names = GameLists::new(profiles, &[]);
    for profile in profiles {
        let has_tile = tiles.values().any(|tile| {
            tile.exe
                .as_deref()
                .is_some_and(|exe| exe.eq_ignore_ascii_case(&profile.exe))
        });
        if has_tile {
            continue;
        }
        let game = sanitize_name(&names.display_name(&profile.exe));
        let tile = tiles
            .entry(game.to_lowercase())
            .or_insert_with(|| empty(game));
        tile.exe.get_or_insert_with(|| profile.exe.clone());
    }
    tiles
        .into_values()
        .map(|mut tile| {
            tile.cover = cover(&tile.game);
            tile.icon = tile.exe.as_deref().and_then(&icon);
            tile
        })
        .collect()
}

pub(crate) fn library_game_tiles_impl(state: &AppState) -> Result<Vec<GameTile>, String> {
    let items = state
        .with_library(|library| library.list(&LibraryQuery::default()))?
        .map_err(read_failed)?;
    let excluded: Vec<String> = match &*lock(&state.config) {
        Ok(config) => config.detection.exclude.clone(),
        Err(_) => Vec::new(),
    };
    let is_excluded = |exe: &str| {
        excluded
            .iter()
            .any(|x| x.trim().eq_ignore_ascii_case(exe.trim()))
    };
    let (profiles, _) = load_game_profiles(&state.paths);
    let covers_dir = crate::protocol::covers_dir(state);
    let icons_dir = crate::exe_icons::icons_dir(state);
    let mut tiles = game_tiles(
        items,
        &profiles,
        |game| covers::cover_of(&covers_dir, game),
        |exe| crate::exe_icons::icon_of(&icons_dir, exe),
    );
    // An excluded executable is no game: its profile alone makes no tile.
    // A game excluded that has media keeps its tile, and its profile.
    tiles.retain(|tile| tile.count > 0 || !tile.exe.as_deref().is_some_and(is_excluded));
    Ok(tiles)
}

/// The image `path` becomes the cover of `game` (a copy).
pub(crate) fn library_set_cover_impl(
    state: &AppState,
    game: &str,
    path: &Path,
) -> Result<Cover, String> {
    covers::set_cover(&crate::protocol::covers_dir(state), game, path)
}

pub(crate) fn library_clear_cover_impl(state: &AppState, game: &str) -> Result<(), String> {
    covers::clear_cover(&crate::protocol::covers_dir(state), game)
}

/// Renames the file of `id` to `name` (cleaned, its extension kept). The
/// modification time does not change: the thumbnail stays.
pub(crate) fn library_rename_impl(
    state: &AppState,
    id: i64,
    name: &str,
) -> Result<MediaItem, String> {
    state
        .with_library(|library| library.rename(id, name))?
        .map_err(|e| match e {
            LibraryError::NameTaken(path) => tr(
                "error.library.name_taken",
                &[(
                    "name",
                    &path.file_name().unwrap_or_default().to_string_lossy(),
                )],
            ),
            LibraryError::InvalidName => tr("error.invalid_name", &[]),
            LibraryError::NotFound(_) => media_gone(),
            other => titled(&tr("error.library.rename", &[]), other),
        })
}

/// Puts the media `ids` in the favourites, or takes them out: those found,
/// as indexed now, also sent to the windows as updated.
pub(crate) fn library_set_favourite_impl(
    state: &AppState,
    events: &dyn Events,
    ids: &[i64],
    on: bool,
) -> Result<Vec<MediaItem>, String> {
    let updated = state
        .with_library(|library| library.set_favourite(ids, on))?
        .map_err(|e| titled(&tr("error.library.favourite", &[]), e))?;
    if !updated.is_empty() {
        let change = LibraryChange {
            added: Vec::new(),
            updated: updated.clone(),
            removed: Vec::new(),
            reset: false,
            root_missing: None,
        };
        send(events, LIBRARY_CHANGED, &change);
    }
    Ok(updated)
}

/// Sends the files of `ids` to the recycle bin (never deleted for good):
/// those that went leave the index and their thumbnails are deleted; the
/// others stay, listed with the reason. The library lock is not held while
/// the shell works.
pub(crate) fn library_delete_impl(
    state: &AppState,
    ids: &[i64],
    recycle: Recycle<'_>,
) -> Result<DeleteResult, String> {
    let mut result = DeleteResult::default();
    let found: Vec<(i64, PathBuf)> = state.with_library(|library| {
        let mut found = Vec::new();
        for &id in ids {
            match library.get(id) {
                Ok(item) => found.push((id, item.path)),
                Err(_) => result.kept.push(KeptMedia {
                    id,
                    reason: not_in_library(),
                }),
            }
        }
        found
    })?;
    if found.is_empty() {
        return Ok(result);
    }
    let paths: Vec<PathBuf> = found.iter().map(|(_, path)| path.clone()).collect();
    let report = recycle(&paths).map_err(|e| titled(&tr("error.library.delete", &[]), e))?;
    let id_of = |path: &PathBuf| found.iter().find(|(_, p)| p == path).map(|(id, _)| *id);
    // Only what is in the recycle bin leaves the index.
    result.deleted = report.recycled.iter().filter_map(id_of).collect();
    for (path, reason) in &report.kept {
        if let Some(id) = id_of(path) {
            result.kept.push(KeptMedia {
                id,
                reason: reason.clone(),
            });
        }
    }
    let forgotten = state.with_library(|library| library.forget(&result.deleted))?;
    if let Err(e) = forgotten {
        // The files are gone: the next rescan drops their rows.
        tracing::warn!("deleted media still indexed: {e}");
    }
    for id in &result.deleted {
        state.thumbs.forget(*id);
    }
    let root = state.with_library(|library| library.root().to_path_buf())?;
    result.undo = lock(&state.deleted).note(root, report.places);
    Ok(result)
}

/// « Undo » of a deletion (`undo` of [`DeleteResult`]): its files come out
/// of the recycle bin, back where they were, with what the index knew of
/// them (edit, shares, favourite). Those back are sent to the windows as
/// added, and answered. When some stay in the bin (another file took their
/// name…), the error names them; the others are back all the same.
pub(crate) fn library_undelete_impl(
    state: &AppState,
    events: &dyn Events,
    undo: u64,
) -> Result<Vec<MediaItem>, String> {
    let title = tr("error.library.undelete", &[]);
    if state.is_moving() {
        return Err(titled(&title, tr("error.library.undelete_moving", &[])));
    }
    let Some(batch) = lock(&state.deleted).take(undo) else {
        return Err(titled(&title, tr("error.library.undelete_over", &[])));
    };
    let root = match state.with_library(|library| library.root().to_path_buf()) {
        Ok(root) => root,
        Err(e) => {
            lock(&state.deleted).put_back(undo, batch);
            return Err(e);
        }
    };
    let mut back = Vec::new();
    let mut left = Vec::new();
    let mut reasons = Vec::new();
    for (path, place) in batch.files {
        // The library moved to another folder since: with the others, there.
        // A media that was in an older folder already goes back to it.
        let mut target = match path.strip_prefix(&batch.root) {
            Ok(inside) if batch.root != root => root.join(inside),
            _ => path.clone(),
        };
        let mut done = bring_back(&place, &target);
        if target != path
            && done.as_ref().is_err_and(|e| {
                !matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::AlreadyExists
                )
            })
        {
            // The new folder is on another drive: where it was, then.
            target.clone_from(&path);
            done = bring_back(&place, &target);
        }
        match done {
            Ok(()) => back.push(target),
            Err(e) => {
                let name = target.file_name().unwrap_or_default().to_string_lossy();
                let reason = match e.kind() {
                    std::io::ErrorKind::NotFound => tr("error.library.not_in_bin", &[]),
                    std::io::ErrorKind::AlreadyExists => tr("error.library.name_in_use", &[]),
                    _ => e.to_string(),
                };
                reasons.push(titled(&name, reason));
                if e.kind() != std::io::ErrorKind::NotFound {
                    left.push((path, place));
                }
            }
        }
    }
    lock(&state.deleted).put_back(
        undo,
        Batch {
            root: batch.root,
            files: left,
        },
    );
    let mut items = Vec::new();
    for path in &back {
        match state.with_library(|library| library.restore_file(path))? {
            Ok(Some(item)) => items.push(item),
            Ok(None) => {}
            // The file is back: the next rescan indexes it.
            Err(e) => tracing::warn!("{} restored but not indexed: {e}", path.display()),
        }
    }
    if !items.is_empty() {
        let change = LibraryChange {
            added: items.clone(),
            ..LibraryChange::default()
        };
        send(events, LIBRARY_CHANGED, &change);
    }
    if reasons.is_empty() {
        Ok(items)
    } else {
        Err(titled(&title, reasons.join(" · ")))
    }
}

/// Puts the files on the clipboard ([`clipper_core::clipboard::copy_files`],
/// or a fake in the tests).
pub(crate) type CopyFiles<'a> = &'a dyn Fn(&[PathBuf]) -> Result<(), String>;

/// Ctrl+C: the files of `ids` on the clipboard, to paste in a folder or a
/// conversation. Answers how many; those no longer there are left out, and
/// none at all is an error.
pub(crate) fn library_copy_files_impl(
    state: &AppState,
    ids: &[i64],
    copy: CopyFiles<'_>,
) -> Result<usize, String> {
    let files: Vec<PathBuf> = state.with_library(|library| {
        ids.iter()
            .filter_map(|&id| library.get(id).ok())
            .map(|item| item.path)
            .collect()
    })?;
    // Outside the library lock: a drive asleep answers slowly.
    let files: Vec<PathBuf> = files.into_iter().filter(|path| path.is_file()).collect();
    if files.is_empty() {
        return Err(media_gone());
    }
    copy(&files).map_err(|e| titled(&tr("error.library.copy", &[]), e))?;
    Ok(files.len())
}

/// What `library_assign_game` did.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AssignResult {
    /// The media now in the game, as indexed.
    pub moved: Vec<MediaItem>,
    /// The media left where they were.
    pub kept: Vec<KeptMedia>,
}

/// « Attribuer à un jeu » ([`clipper_library::Library::assign_game`]): the
/// media moved are sent to the windows as updated.
pub(crate) fn library_assign_game_impl(
    state: &AppState,
    events: &dyn Events,
    ids: &[i64],
    game: &str,
) -> Result<AssignResult, String> {
    let report = state
        .with_library(|library| library.assign_game(ids, game))?
        .map_err(|e| match e {
            LibraryError::InvalidName => tr("error.library.invalid_game", &[]),
            other => titled(&tr("error.library.move", &[]), other),
        })?;
    let kept = report
        .kept
        .into_iter()
        .map(|(id, reason)| KeptMedia {
            id,
            reason: crate::words::assign_kept(&reason),
        })
        .collect();
    if !report.moved.is_empty() {
        let change = LibraryChange {
            added: Vec::new(),
            updated: report.moved.clone(),
            removed: Vec::new(),
            reset: false,
            root_missing: None,
        };
        send(events, LIBRARY_CHANGED, &change);
    }
    Ok(AssignResult {
        moved: report.moved,
        kept,
    })
}

/// The media of the game `exe` follow the name of its profile: those the
/// profile claims ([`find_profile_by_game`]: its folder, or the one it had
/// before it was named) but that are not in the folder of its name go
/// there, as « Attribuer à un jeu » moves them (a default file name takes
/// the new name, one the user changed is kept). `None` when there is none.
pub(crate) fn rename_game_media_impl(
    state: &AppState,
    events: &dyn Events,
    exe: &str,
) -> Result<Option<AssignResult>, String> {
    let (profiles, _) = load_game_profiles(&state.paths);
    let folder = sanitize_name(&GameLists::new(&profiles, &[]).display_name(exe));
    let items = state
        .with_library(|library| library.list(&LibraryQuery::default()))?
        .map_err(read_failed)?;
    let ids: Vec<i64> = items
        .iter()
        .filter(|item| !sanitize_name(&item.game).eq_ignore_ascii_case(&folder))
        .filter(|item| {
            find_profile_by_game(&profiles, &item.game)
                .is_some_and(|profile| profile.exe.eq_ignore_ascii_case(exe))
        })
        .map(|item| item.id)
        .collect();
    if ids.is_empty() {
        return Ok(None);
    }
    library_assign_game_impl(state, events, &ids, &folder).map(Some)
}

#[tauri::command]
pub async fn library_assign_game(
    app: AppHandle,
    ids: Vec<i64>,
    game: String,
) -> Result<AssignResult, String> {
    blocking(app, move |app| {
        library_assign_game_impl(&app.state::<AppState>(), app, &ids, &game)
    })
    .await
}

/// What `library_rescan` answers: the [`RescanReport`], and whether the
/// rescan was skipped because the library is moving to another folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LibraryRescan {
    #[serde(flatten)]
    pub report: RescanReport,
    /// Nothing was done (the report is empty): the library is moving; it is
    /// rescanned at the end of the move (`library-changed`, `reset`).
    pub skipped: bool,
}

/// Brings the index in line with the disk (files saved while an event was
/// lost, changed by hand…) and tells the windows what changed. Blocks.
/// While the library moves to another folder, does nothing (`skipped`):
/// the rows of the files in transit would be dropped.
pub(crate) fn library_rescan_impl(
    state: &AppState,
    events: &dyn Events,
) -> Result<LibraryRescan, String> {
    let Some(report) = state.rescan_unless_moving()? else {
        return Ok(LibraryRescan {
            skipped: true,
            ..LibraryRescan::default()
        });
    };
    if !report.is_empty() {
        let change = LibraryChange {
            added: report.added.clone(),
            updated: report.updated.clone(),
            removed: report.removed.clone(),
            reset: false,
            root_missing: Some(report.root_missing),
        };
        send(events, LIBRARY_CHANGED, &change);
    }
    Ok(LibraryRescan {
        report,
        skipped: false,
    })
}

/// « Exporter en… » : the screenshot `id` written as a `format` copy beside
/// it ([`export_image`]). Returns the path written. The copy is not a media
/// (only `.png` and `.mp4` are): the library does not change.
pub(crate) fn library_export_image_impl(
    state: &AppState,
    id: i64,
    format: ImageFormat,
) -> Result<String, String> {
    let item = state
        .with_library(|library| library.get(id))?
        .map_err(|e| match e {
            LibraryError::NotFound(_) => media_gone(),
            other => read_failed(other),
        })?;
    if item.kind != MediaKind::Screenshot {
        return Err(tr("error.library.only_screenshots", &[]));
    }
    match export_image(&item.path, format) {
        Ok(path) => Ok(path.to_string_lossy().into_owned()),
        Err(e) => {
            tracing::warn!(
                "export of {} as {format:?} failed: {e}",
                item.path.display()
            );
            Err(export_image_error(e))
        }
    }
}

/// What the user is told when the export of a screenshot failed: by the
/// kind of the error, never by its (English) text.
fn export_image_error(error: EditError) -> String {
    match error {
        EditError::Core(CoreError::PngTooLarge { .. }) => tr("error.image.too_large_to_open", &[]),
        EditError::Core(CoreError::OutOfMemory { .. }) => tr("error.image.no_memory_to_open", &[]),
        EditError::Core(CoreError::Screenshot(_)) => tr("error.image.not_png", &[]),
        EditError::TooLarge { .. } => tr("error.image.too_large_for_format", &[]),
        other => titled(&tr("error.image.export", &[]), other),
    }
}

/// The file `path`, canonical, if it is in the library folder; refused
/// otherwise (and when it does not exist): the Explorer is only opened on
/// the files of the library.
pub(crate) fn library_reveal_path_impl(state: &AppState, path: &str) -> Result<PathBuf, String> {
    let refused = || tr("error.library.outside", &[]);
    let root = state.with_library(|library| library.root().to_path_buf())?;
    let root = std::fs::canonicalize(root).map_err(|_| refused())?;
    let file = std::fs::canonicalize(path).map_err(|_| refused())?;
    if file != root && file.starts_with(&root) {
        Ok(file)
    } else {
        Err(refused())
    }
}

/// `path` without the `\\?\` prefix `std::fs::canonicalize` adds: the
/// Explorer does not read it.
fn without_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// The command line of the Explorer: the file selected in its folder, or
/// the folder itself. Quoted by hand: the Explorer does not read the quotes
/// Rust puts around a whole `/select,…` argument.
pub(crate) fn reveal_argument(path: &Path, select: bool) -> String {
    if select {
        format!("/select,\"{}\"", path.display())
    } else {
        format!("\"{}\"", path.display())
    }
}

/// Opens the Explorer on `argument` ([`reveal_argument`]); it is not
/// waited for.
fn explorer(argument: String) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer.exe")
        .raw_arg(argument)
        .spawn()
        .map(drop)
        .map_err(|e| titled(&tr("error.explorer", &[]), e))
}

#[tauri::command]
pub async fn library_list(app: AppHandle, query: LibraryQuery) -> Result<Vec<MediaItem>, String> {
    blocking(app, move |app| {
        library_list_impl(&app.state::<AppState>(), &query)
    })
    .await
}

#[tauri::command]
pub async fn library_games(app: AppHandle) -> Result<Vec<GameCount>, String> {
    blocking(app, |app| library_games_impl(&app.state::<AppState>())).await
}

#[tauri::command]
pub async fn library_game_tiles(app: AppHandle) -> Result<Vec<GameTile>, String> {
    blocking(app, |app| library_game_tiles_impl(&app.state::<AppState>())).await
}

#[tauri::command]
pub async fn library_set_cover(
    app: AppHandle,
    game: String,
    path: PathBuf,
) -> Result<Cover, String> {
    blocking(app, move |app| {
        library_set_cover_impl(&app.state::<AppState>(), &game, &path)
    })
    .await
}

#[tauri::command]
pub async fn library_clear_cover(app: AppHandle, game: String) -> Result<(), String> {
    blocking(app, move |app| {
        library_clear_cover_impl(&app.state::<AppState>(), &game)
    })
    .await
}

#[tauri::command]
pub async fn library_rename(app: AppHandle, id: i64, name: String) -> Result<MediaItem, String> {
    blocking(app, move |app| {
        library_rename_impl(&app.state::<AppState>(), id, &name)
    })
    .await
}

#[tauri::command]
pub async fn library_set_favourite(
    app: AppHandle,
    ids: Vec<i64>,
    on: bool,
) -> Result<Vec<MediaItem>, String> {
    blocking(app, move |app| {
        library_set_favourite_impl(&app.state::<AppState>(), app, &ids, on)
    })
    .await
}

#[tauri::command]
pub async fn library_delete(app: AppHandle, ids: Vec<i64>) -> Result<DeleteResult, String> {
    blocking(app, move |app| {
        library_delete_impl(&app.state::<AppState>(), &ids, &move_to_recycle_bin)
    })
    .await
}

#[tauri::command]
pub async fn library_undelete(app: AppHandle, undo: u64) -> Result<Vec<MediaItem>, String> {
    blocking(app, move |app| {
        library_undelete_impl(&app.state::<AppState>(), app, undo)
    })
    .await
}

#[tauri::command]
pub async fn library_copy_files(app: AppHandle, ids: Vec<i64>) -> Result<usize, String> {
    blocking(app, move |app| {
        library_copy_files_impl(&app.state::<AppState>(), &ids, &|files| {
            clipper_core::clipboard::copy_files(files).map_err(|e| e.to_string())
        })
    })
    .await
}

/// The file of `id` selected in the Explorer; without `id`, the library
/// folder.
#[tauri::command]
pub async fn library_reveal(app: AppHandle, id: Option<i64>) -> Result<(), String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let argument = match id {
            Some(id) => {
                let item = state
                    .with_library(|library| library.get(id))?
                    .map_err(read_failed)?;
                reveal_argument(&item.path, true)
            }
            None => {
                let root = state.with_library(|library| library.root().to_path_buf())?;
                reveal_argument(&root, false)
            }
        };
        explorer(argument)
    })
    .await
}

/// « Exporter en… » ([`library_export_image_impl`]): the path written.
#[tauri::command]
pub async fn library_export_image(
    app: AppHandle,
    id: i64,
    format: ImageFormat,
) -> Result<String, String> {
    blocking(app, move |app| {
        library_export_image_impl(&app.state::<AppState>(), id, format)
    })
    .await
}

/// The file `path` selected in the Explorer, if it is in the library
/// ([`library_reveal_path_impl`]).
#[tauri::command]
pub async fn library_reveal_path(app: AppHandle, path: String) -> Result<(), String> {
    blocking(app, move |app| {
        let file = library_reveal_path_impl(&app.state::<AppState>(), &path)?;
        explorer(reveal_argument(&without_verbatim(&file), true))
    })
    .await
}

/// The file of `id` in its default application (video player, viewer).
#[tauri::command]
pub async fn library_open(app: AppHandle, id: i64) -> Result<(), String> {
    blocking(app, move |app| {
        let item = app
            .state::<AppState>()
            .with_library(|library| library.get(id))?
            .map_err(read_failed)?;
        app.opener()
            .open_path(item.path.to_string_lossy(), None::<&str>)
            .map_err(|e| titled(&tr("error.file_not_opened", &[]), e))
    })
    .await
}

/// Name of the event that asks the library window to select a media
/// ([`LibrarySelect`]).
pub const LIBRARY_SELECT: &str = "library-select";

/// Payload of [`LIBRARY_SELECT`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LibrarySelect {
    pub id: i64,
}

/// « Afficher dans la bibliothèque » (a copy just exported): the media `id`
/// must be indexed; the window is told to select it, and a window whose
/// page is not listening yet (just created) finds it with
/// [`library_pending_select_impl`]. The caller opens the window first.
pub(crate) fn library_show_impl(
    state: &AppState,
    events: &dyn Events,
    id: i64,
) -> Result<(), String> {
    state
        .with_library(|library| library.get(id))?
        .map_err(|e| match e {
            LibraryError::NotFound(_) => media_gone(),
            other => read_failed(other),
        })?;
    *lock(&state.library_select) = Some(id);
    send(events, LIBRARY_SELECT, &LibrarySelect { id });
    Ok(())
}

/// For the library page when it mounts: the media `library_show` asked it
/// to select, once.
pub(crate) fn library_pending_select_impl(state: &AppState) -> Option<i64> {
    lock(&state.library_select).take()
}

/// The window is gone: what the library was to select, and the session to
/// show, are forgotten (a window opened later shows the library as it is).
pub(crate) fn library_window_closed(state: &AppState) {
    lock(&state.session_select).take();
    lock(&state.library_select).take();
}

#[tauri::command]
pub async fn library_pending_select(app: AppHandle) -> Result<Option<i64>, String> {
    Ok(library_pending_select_impl(&app.state::<AppState>()))
}

/// Shows the window on the library page and selects the media `id` in it.
/// Not for the UI thread.
pub(crate) fn show_in_library(app: &AppHandle, id: i64) -> Result<(), String> {
    crate::windows::open(app, crate::windows::Page::Library)
        .map_err(|e| titled(&tr("error.window_not_opened", &[]), e))?;
    library_show_impl(&app.state::<AppState>(), app, id)
}

/// [`show_in_library`].
#[tauri::command]
pub async fn library_show(app: AppHandle, id: i64) -> Result<(), String> {
    blocking(app, move |app| show_in_library(app, id)).await
}

/// To call when the library window opens: a `ClipSaved` lost in a full
/// event queue is caught up here.
#[tauri::command]
pub async fn library_rescan(app: AppHandle) -> Result<LibraryRescan, String> {
    blocking(app, |app| {
        library_rescan_impl(&app.state::<AppState>(), app)
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::commands::testing::{Recorder, indexed, state_with_library, write_png};

    const IN_USE: &str = "the file is open in another program";

    #[test]
    fn game_tiles_prefer_the_latest_clip() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Bureau").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        let base = indexed(&state).remove(0);
        let media = |id: i64, game: &str, kind: MediaKind, taken_at: &str, bytes: u64| MediaItem {
            id,
            game: game.into(),
            kind,
            taken_at: taken_at.into(),
            bytes,
            ..base.clone()
        };
        let items = vec![
            media(
                1,
                "Elden Ring",
                MediaKind::Screenshot,
                "2026-12-14 12:00:00",
                10,
            ),
            media(2, "Elden Ring", MediaKind::Clip, "2026-12-13 12:00:00", 100),
            media(3, "Elden Ring", MediaKind::Clip, "2026-12-12 12:00:00", 200),
            media(4, "bureau", MediaKind::Screenshot, "2026-12-01 08:00:00", 5),
            media(5, "Bureau", MediaKind::Screenshot, "2026-12-02 08:00:00", 6),
        ];
        let cover = Cover {
            key: "6162".into(),
            mtime_ms: 7,
        };
        let tiles = game_tiles(
            items,
            &[],
            |game| (game == "Elden Ring").then(|| cover.clone()),
            |_| None,
        );

        assert_eq!(tiles.len(), 2, "one tile per game, case ignored");
        assert_eq!(tiles[0].game, "bureau");
        assert_eq!((tiles[0].count, tiles[0].bytes), (2, 11));
        // No clip: the latest screenshot.
        assert_eq!(tiles[0].latest.as_ref().map(|m| m.id), Some(5));
        assert_eq!(tiles[0].cover, None);
        assert_eq!(tiles[1].game, "Elden Ring");
        assert_eq!((tiles[1].count, tiles[1].bytes), (3, 310));
        // A newer screenshot does not win over the latest clip.
        assert_eq!(tiles[1].latest.as_ref().map(|m| m.id), Some(2));
        assert_eq!(tiles[1].cover, Some(cover));
    }

    fn profile(exe: &str, name: Option<&str>) -> GameProfile {
        GameProfile {
            exe: exe.into(),
            name: name.map(str::to_string),
            overrides: Default::default(),
            file: PathBuf::from("unused.toml"),
        }
    }

    /// A media of `game` (from a real indexed one).
    fn media_of(game: &str) -> MediaItem {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Bureau").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        MediaItem {
            game: game.into(),
            ..indexed(&state).remove(0)
        }
    }

    #[test]
    fn a_profile_without_media_has_a_tile() {
        let tiles = game_tiles(
            Vec::new(),
            &[profile("Hades.exe", None)],
            |_| None,
            |_| None,
        );
        assert_eq!(tiles.len(), 1);
        assert_eq!(tiles[0].game, "Hades");
        assert_eq!((tiles[0].count, tiles[0].bytes), (0, 0));
        assert_eq!(tiles[0].latest, None);
        assert_eq!(tiles[0].exe.as_deref(), Some("Hades.exe"));
    }

    #[test]
    fn a_tile_finds_its_profile_whatever_the_folder() {
        let profiles = [profile("PioneerGame.exe", Some("ARC Raiders"))];
        let tiles = game_tiles(vec![media_of("arc raiders")], &profiles, |_| None, |_| None);
        assert_eq!(tiles.len(), 1, "{tiles:?}");
        assert_eq!(tiles[0].game, "arc raiders");
        assert_eq!(tiles[0].count, 1);
        assert_eq!(tiles[0].exe.as_deref(), Some("PioneerGame.exe"));
        // A media without a profile keeps its tile, without exe.
        let tiles = game_tiles(vec![media_of("Bureau")], &profiles, |_| None, |_| None);
        assert_eq!(tiles.len(), 2);
        assert_eq!(tiles[0].game, "ARC Raiders");
        assert_eq!(tiles[1].exe, None);
    }

    #[test]
    fn the_icon_comes_from_the_profile_exe() {
        let asked = std::cell::RefCell::new(Vec::new());
        let icon = ExeIcon {
            key: "70".into(),
            mtime_ms: 3,
        };
        let tiles = game_tiles(
            vec![media_of("ARC Raiders"), media_of("Bureau")],
            &[profile("PioneerGame.exe", None)],
            |_| None,
            |exe| {
                asked.borrow_mut().push(exe.to_string());
                Some(icon.clone())
            },
        );
        assert_eq!(*asked.borrow(), ["PioneerGame.exe"]);
        assert_eq!(tiles[0].icon, Some(icon));
        assert_eq!(tiles[1].icon, None);
    }

    #[test]
    fn an_excluded_profile_alone_makes_no_tile() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Bureau").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        clipper_core::config::profile::add_game_profile(&state.paths, "ShareX.exe", None).unwrap();
        clipper_core::config::profile::add_game_profile(&state.paths, "Hades.exe", None).unwrap();
        if let Ok(config) = &mut *lock(&state.config) {
            config.detection.exclude = vec!["sharex.exe".into()];
        }
        let games: Vec<String> = library_game_tiles_impl(&state)
            .unwrap()
            .into_iter()
            .map(|tile| tile.game)
            .collect();
        assert_eq!(games, ["Bureau", "Hades"]);
    }

    #[test]
    fn an_excluded_game_with_media_keeps_its_profile() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("ShareX").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        clipper_core::config::profile::add_game_profile(&state.paths, "ShareX.exe", None).unwrap();
        if let Ok(config) = &mut *lock(&state.config) {
            config.detection.exclude = vec!["sharex.exe".into()];
        }
        let tiles = library_game_tiles_impl(&state).unwrap();
        assert_eq!(tiles.len(), 1, "{tiles:?}");
        assert_eq!(tiles[0].game, "ShareX");
        assert_eq!(tiles[0].exe.as_deref(), Some("ShareX.exe"));
    }

    #[test]
    fn a_cover_is_set_and_cleared_through_the_commands() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Bureau").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        let png = temp.path().join("cover.png");
        fs::write(&png, b"png").unwrap();

        let cover = library_set_cover_impl(&state, "bureau", &png).unwrap();
        let tiles = library_game_tiles_impl(&state).unwrap();
        assert_eq!(tiles[0].cover, Some(cover));
        library_clear_cover_impl(&state, "Bureau").unwrap();
        assert_eq!(library_game_tiles_impl(&state).unwrap()[0].cover, None);
    }

    #[test]
    fn assign_game_moves_and_tells_the_library() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Bureau").join("Bureau 2026-12-14 10-00-00.png"));
        let state = state_with_library(temp.path(), &root);
        let a = indexed(&state).remove(0);
        let events = Recorder::default();

        let result =
            library_assign_game_impl(&state, &events, &[a.id, 999], "ARC Raiders").unwrap();
        assert_eq!(result.moved.len(), 1);
        assert_eq!(result.moved[0].game, "ARC Raiders");
        assert_eq!(result.moved[0].name, "ARC Raiders 2026-12-14 10-00-00.png");
        assert_eq!(
            result.kept,
            [KeptMedia {
                id: 999,
                reason: not_in_library()
            }]
        );
        assert_eq!(events.names(), [LIBRARY_CHANGED]);
        let change = &events.payloads(LIBRARY_CHANGED)[0];
        assert_eq!(change["updated"][0]["game"], "ARC Raiders");
        assert_eq!(change["reset"], false);
    }

    #[test]
    fn the_media_of_a_renamed_game_follow_its_name() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        let old = root.join("starwarsbattlefront");
        write_png(&old.join("starwarsbattlefront 2026-12-15 16-44-24.png"));
        write_png(&old.join("my best shot.png"));
        write_png(&root.join("Bureau").join("Bureau 2026-12-15 10-00-00.png"));
        let state = state_with_library(temp.path(), &root);
        indexed(&state);
        let path = clipper_core::config::profile::add_game_profile(
            &state.paths,
            "starwarsbattlefront.exe",
            None,
        )
        .unwrap();
        let events = Recorder::default();
        // Not renamed yet: the media are where they belong.
        assert_eq!(
            rename_game_media_impl(&state, &events, "starwarsbattlefront.exe").unwrap(),
            None
        );

        fs::write(
            &path,
            "exe = \"starwarsbattlefront.exe\"\nname = \"STAR WARS Battlefront\"\n",
        )
        .unwrap();
        let result = rename_game_media_impl(&state, &events, "starwarsbattlefront.exe")
            .unwrap()
            .unwrap();
        let mut names: Vec<_> = result
            .moved
            .iter()
            .map(|m| (m.game.as_str(), m.name.as_str()))
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                (
                    "STAR WARS Battlefront",
                    "STAR WARS Battlefront 2026-12-15 16-44-24.png"
                ),
                ("STAR WARS Battlefront", "my best shot.png"),
            ]
        );
        assert!(result.kept.is_empty());
        // Bureau is not touched; done once.
        assert_eq!(
            rename_game_media_impl(&state, &events, "starwarsbattlefront.exe").unwrap(),
            None
        );
    }

    #[test]
    fn assign_game_refuses_an_invalid_name() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Bureau").join("a.png"));
        let state = state_with_library(temp.path(), &root);
        let a = indexed(&state).remove(0);
        let events = Recorder::default();
        let error = library_assign_game_impl(&state, &events, &[a.id], " ").unwrap_err();
        assert_eq!(error, "This game name isn't valid");
        assert!(events.names().is_empty());
    }

    /// Sends `a.png` to the "recycle bin" (deleted here) and keeps the rest,
    /// as for a file open in a player.
    fn recycle_only_a(paths: &[PathBuf]) -> Result<RecycleReport, LibraryError> {
        let mut report = RecycleReport::default();
        for path in paths {
            if path.ends_with("a.png") {
                fs::remove_file(path).unwrap();
                report.recycled.push(path.clone());
            } else {
                report.kept.push((path.clone(), IN_USE.into()));
            }
        }
        Ok(report)
    }

    #[test]
    fn a_file_kept_open_stays_with_its_reason_and_its_row() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("a.png"));
        write_png(&root.join("Jeu").join("b.png"));
        let state = state_with_library(temp.path(), &root);
        let [a, b] = <[MediaItem; 2]>::try_from(indexed(&state)).unwrap();

        let result = library_delete_impl(&state, &[a.id, b.id], &recycle_only_a).unwrap();
        assert_eq!(
            result,
            DeleteResult {
                deleted: vec![a.id],
                kept: vec![KeptMedia {
                    id: b.id,
                    reason: IN_USE.into()
                }],
                undo: None,
            }
        );
        assert_eq!(indexed(&state), std::slice::from_ref(&b));
        assert!(b.path.is_file());
    }

    #[test]
    fn a_deletion_is_taken_back_with_what_the_media_had() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        let bin = temp.path().join("bin");
        fs::create_dir(&bin).unwrap();
        for name in ["a.png", "b.png"] {
            write_png(&root.join("Jeu").join(name));
        }
        let state = state_with_library(temp.path(), &root);
        let [a, b] = <[MediaItem; 2]>::try_from(indexed(&state)).unwrap();
        state
            .with_library(|library| {
                library.set_edit(a.id, Some("{}")).unwrap();
                library.set_favourite(&[a.id], true).unwrap();
            })
            .unwrap();
        let before = indexed(&state);
        let recycle = |paths: &[PathBuf]| -> Result<RecycleReport, LibraryError> {
            let mut report = RecycleReport::default();
            for path in paths {
                let place = bin.join(path.file_name().unwrap());
                fs::rename(path, &place).unwrap();
                report.recycled.push(path.clone());
                report.places.push((path.clone(), place));
            }
            Ok(report)
        };
        let result = library_delete_impl(&state, &[a.id, b.id], &recycle).unwrap();
        let undo = result.undo.unwrap();
        assert!(indexed(&state).is_empty());

        // A file took the name of one of them: it stays in the bin, the
        // other is back.
        fs::write(&b.path, b"other").unwrap();
        let events = Recorder::default();
        let error = library_undelete_impl(&state, &events, undo).unwrap_err();
        assert!(error.contains("b.png"), "{error}");
        assert!(!error.contains("a.png"), "{error}");
        assert_eq!(fs::read(&b.path).unwrap(), b"other");
        assert_eq!(events.payloads(LIBRARY_CHANGED).len(), 1);
        let edit = state.with_library(|library| library.edit(a.id).unwrap());
        assert_eq!(edit.unwrap().as_deref(), Some("{}"));

        // The name free again: the same button takes the rest back.
        fs::remove_file(&b.path).unwrap();
        let back = library_undelete_impl(&state, &events, undo).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(indexed(&state), before);
        assert!(library_undelete_impl(&state, &events, undo).is_err());
    }

    #[test]
    fn a_media_comes_back_to_its_folder_or_follows_the_library() {
        let temp = tempfile::tempdir().unwrap();
        let [old, new, newer] = ["old", "new", "newer"].map(|name| temp.path().join(name));
        let bin = temp.path().join("bin");
        fs::create_dir(&bin).unwrap();
        write_png(&old.join("Jeu").join("a.png"));
        let state = state_with_library(temp.path(), &old);
        let [a] = <[MediaItem; 1]>::try_from(indexed(&state)).unwrap();
        let recycle = |paths: &[PathBuf]| -> Result<RecycleReport, LibraryError> {
            let mut report = RecycleReport::default();
            for path in paths {
                let place = bin.join(path.file_name().unwrap());
                fs::rename(path, &place).unwrap();
                report.recycled.push(path.clone());
                report.places.push((path.clone(), place));
            }
            Ok(report)
        };
        let set_root = |root: &Path| {
            state
                .with_library(|library| library.set_root(root.to_path_buf()))
                .unwrap();
        };

        // Left in an older folder when the library changed: back there,
        // and listed.
        set_root(&new);
        let undo = library_delete_impl(&state, &[a.id], &recycle).unwrap().undo;
        let back = library_undelete_impl(&state, &Recorder::default(), undo.unwrap()).unwrap();
        assert_eq!(back, std::slice::from_ref(&a));
        assert!(a.path.is_file());
        assert_eq!(indexed(&state), std::slice::from_ref(&a));

        // In the library when deleted, and the library moved since.
        set_root(&old);
        let undo = library_delete_impl(&state, &[a.id], &recycle).unwrap().undo;
        set_root(&newer);
        let back = library_undelete_impl(&state, &Recorder::default(), undo.unwrap()).unwrap();
        assert_eq!(back[0].path, newer.join("Jeu").join("a.png"));
        assert!(back[0].path.is_file());
    }

    #[test]
    fn only_the_files_still_there_are_copied() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        for name in ["a.png", "b.png"] {
            write_png(&root.join("Jeu").join(name));
        }
        let state = state_with_library(temp.path(), &root);
        let [a, b] = <[MediaItem; 2]>::try_from(indexed(&state)).unwrap();
        fs::remove_file(&b.path).unwrap();
        let given = std::cell::RefCell::new(Vec::new());
        let copy = |files: &[PathBuf]| {
            given.borrow_mut().extend_from_slice(files);
            Ok(())
        };
        assert_eq!(
            library_copy_files_impl(&state, &[a.id, b.id, 999], &copy),
            Ok(1)
        );
        assert_eq!(*given.borrow(), std::slice::from_ref(&a.path));
        assert_eq!(
            library_copy_files_impl(&state, &[b.id], &copy),
            Err(media_gone())
        );
        let refused = library_copy_files_impl(&state, &[a.id], &|_| Err("busy".into()));
        assert!(refused.unwrap_err().ends_with("busy"));
    }

    #[test]
    fn an_unknown_media_is_kept_and_never_sent_to_the_bin() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("a.png"));
        let state = state_with_library(temp.path(), &root);
        let a = indexed(&state).remove(0);
        let given = std::cell::RefCell::new(Vec::new());
        let recycle = |paths: &[PathBuf]| {
            given.borrow_mut().extend_from_slice(paths);
            recycle_only_a(paths)
        };
        let result = library_delete_impl(&state, &[a.id, 999], &recycle).unwrap();
        assert_eq!(result.deleted, [a.id]);
        assert_eq!(
            result.kept,
            [KeptMedia {
                id: 999,
                reason: not_in_library()
            }]
        );
        assert_eq!(*given.borrow(), [a.path]);
    }

    #[test]
    fn a_recycle_bin_that_fails_leaves_the_index_alone() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("a.png"));
        let state = state_with_library(temp.path(), &root);
        let a = indexed(&state).remove(0);
        let refuse = |_: &[PathBuf]| -> Result<RecycleReport, LibraryError> {
            Err(LibraryError::Recycle("CoInitializeEx failed".into()))
        };
        let error = library_delete_impl(&state, &[a.id], &refuse).unwrap_err();
        assert!(error.starts_with("Deleting failed: "), "{error}");
        assert!(error.contains("CoInitializeEx"), "{error}");
        assert_eq!(indexed(&state), [a]);
    }

    #[test]
    fn a_rescan_is_skipped_while_the_library_moves() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("a.png"));
        let state = state_with_library(temp.path(), &root);
        let a = indexed(&state).remove(0);
        fs::remove_file(&a.path).unwrap();

        let events = Recorder::default();
        let guard = state.begin_move().unwrap();
        let report = library_rescan_impl(&state, &events).unwrap();
        assert_eq!(
            report,
            LibraryRescan {
                report: RescanReport::default(),
                skipped: true
            }
        );
        assert_eq!(indexed(&state), std::slice::from_ref(&a), "nothing removed");
        assert!(events.names().is_empty());

        drop(guard);
        let report = library_rescan_impl(&state, &events).unwrap();
        assert!(!report.skipped);
        assert_eq!(report.report.removed, [a.id]);
        assert!(indexed(&state).is_empty());
        assert_eq!(
            events.payloads(LIBRARY_CHANGED),
            [serde_json::json!({
                "added": [], "updated": [], "removed": [a.id], "reset": false, "root_missing": false
            })]
        );
    }

    #[test]
    fn a_rescan_adds_the_files_saved_meanwhile() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        fs::create_dir_all(&root).unwrap();
        let state = state_with_library(temp.path(), &root);
        // A `ClipSaved` lost in a full event queue.
        write_png(&root.join("Bureau").join("shot.png"));
        let events = Recorder::default();
        let report = library_rescan_impl(&state, &events).unwrap();
        assert_eq!(report.report.added.len(), 1);
        let sent = events.payloads(LIBRARY_CHANGED);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["added"][0]["name"], "shot.png");
        assert_eq!(sent[0]["reset"], false);
    }

    #[test]
    fn list_games_and_rename() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("a.png"));
        write_png(&root.join("Jeu").join("b.png"));
        write_png(&root.join("Autre").join("c.png"));
        let state = state_with_library(temp.path(), &root);
        let query = LibraryQuery {
            game: Some("jeu".into()),
            ..LibraryQuery::default()
        };
        assert_eq!(library_list_impl(&state, &query).unwrap().len(), 2);
        let games = library_games_impl(&state).unwrap();
        assert_eq!(
            games,
            [
                GameCount {
                    game: "Autre".into(),
                    count: 1
                },
                GameCount {
                    game: "Jeu".into(),
                    count: 2
                }
            ]
        );

        let a = indexed(&state).remove(0);
        let renamed = library_rename_impl(&state, a.id, "Victoire").unwrap();
        assert_eq!(renamed.name, "Victoire.png");
        assert!(renamed.path.is_file());
        let taken = library_rename_impl(&state, a.id, "b").unwrap_err();
        assert_eq!(taken, "This name is already taken: b.png");
        let invalid = library_rename_impl(&state, a.id, "??").unwrap_err();
        assert_eq!(invalid, "This name isn't valid");
        let gone = library_rename_impl(&state, 999, "x").unwrap_err();
        assert_eq!(gone, "This media is no longer in the library");
        crate::i18n::set_language("fr");
        let taken = library_rename_impl(&state, a.id, "b").unwrap_err();
        assert_eq!(taken, "Ce nom est déjà pris : b.png");
        let gone = library_rename_impl(&state, 999, "x").unwrap_err();
        assert_eq!(gone, "Ce média n'est plus dans la bibliothèque");
    }

    #[test]
    fn favourites_are_set_and_told_to_the_windows() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Bureau").join("a.png"));
        write_png(&root.join("Bureau").join("b.png"));
        let state = state_with_library(temp.path(), &root);
        let a = indexed(&state).remove(0);
        let events = Recorder::default();

        let set = library_set_favourite_impl(&state, &events, &[a.id, 999], true).unwrap();
        assert_eq!(set.len(), 1);
        assert!(set[0].favourite);
        assert_eq!(events.names(), [LIBRARY_CHANGED]);
        let change = &events.payloads(LIBRARY_CHANGED)[0];
        assert_eq!(change["updated"][0]["favourite"], true);
        assert_eq!(change["reset"], false);
        let query = LibraryQuery {
            favourites: true,
            ..LibraryQuery::default()
        };
        assert_eq!(library_list_impl(&state, &query).unwrap(), set);
    }

    #[test]
    fn without_an_index_the_commands_say_why() {
        let temp = tempfile::tempdir().unwrap();
        let state =
            AppState::for_tests(temp.path(), Err("The library couldn't be opened: x".into()));
        let error = library_list_impl(&state, &LibraryQuery::default()).unwrap_err();
        assert_eq!(error, "The library couldn't be opened: x");
        let events = Recorder::default();
        assert!(library_rescan_impl(&state, &events).is_err());
    }

    #[test]
    fn a_media_shown_is_selected_in_the_library() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("a.png"));
        let state = state_with_library(temp.path(), &root);
        let a = indexed(&state).remove(0);
        let events = Recorder::default();
        library_show_impl(&state, &events, a.id).unwrap();
        assert_eq!(
            events.payloads(LIBRARY_SELECT),
            [serde_json::json!({ "id": a.id })]
        );
        assert_eq!(LIBRARY_SELECT, "library-select");
        assert_eq!(
            library_show_impl(&state, &events, 999).unwrap_err(),
            "This media is no longer in the library"
        );
        assert_eq!(events.payloads(LIBRARY_SELECT).len(), 1);

        // A window just created takes it once mounted, once.
        assert_eq!(library_pending_select_impl(&state), Some(a.id));
        assert_eq!(library_pending_select_impl(&state), None);
        // Forgotten when the window closes.
        library_show_impl(&state, &events, a.id).unwrap();
        library_window_closed(&state);
        assert_eq!(library_pending_select_impl(&state), None);
    }

    #[test]
    fn a_screenshot_is_exported_as_jpeg() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        let before = indexed(&state);
        let shot = before[0].clone();

        let written = library_export_image_impl(&state, shot.id, ImageFormat::Jpeg).unwrap();
        assert_eq!(PathBuf::from(&written), root.join("Jeu").join("shot.jpg"));
        let bytes = fs::read(&written).unwrap();
        assert_eq!(bytes[..3], [0xff, 0xd8, 0xff], "a JPEG file");
        // The copy is not a media: the list does not change, even rescanned.
        assert_eq!(indexed(&state), before);
        state.rescan_and_tidy().unwrap();
        assert_eq!(indexed(&state), before);

        let webp = library_export_image_impl(&state, shot.id, ImageFormat::Webp).unwrap();
        assert_eq!(PathBuf::from(&webp), root.join("Jeu").join("shot.webp"));
        assert_eq!(
            library_export_image_impl(&state, 999, ImageFormat::Jpeg).unwrap_err(),
            "This media is no longer in the library"
        );
    }

    #[test]
    fn a_clip_is_not_exported_as_an_image() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        let game = root.join("Jeu");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("clip.mp4"), b"not really a video").unwrap();
        let state = state_with_library(temp.path(), &root);
        let clip = indexed(&state).remove(0);
        assert_eq!(clip.kind, MediaKind::Clip);

        assert_eq!(
            library_export_image_impl(&state, clip.id, ImageFormat::Jpeg).unwrap_err(),
            "Only screenshots can be exported as an image."
        );
        let mut names: Vec<_> = fs::read_dir(&game)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["clip.mp4"]);
    }

    #[test]
    fn a_broken_png_says_so() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        let shot = indexed(&state).remove(0);
        fs::write(&shot.path, b"not a PNG").unwrap();
        assert_eq!(
            library_export_image_impl(&state, shot.id, ImageFormat::Webp).unwrap_err(),
            "This file isn't a readable PNG."
        );
        fs::remove_file(&shot.path).unwrap();
        let gone = library_export_image_impl(&state, shot.id, ImageFormat::Webp).unwrap_err();
        assert!(gone.starts_with("Couldn't export this image: "), "{gone}");
    }

    #[test]
    fn a_png_refused_at_decoding_says_why() {
        let core = |error| export_image_error(EditError::Core(error));
        assert_eq!(
            core(CoreError::PngTooLarge {
                width: 70_000,
                height: 70_000
            }),
            "This image is too large to open."
        );
        assert_eq!(
            core(CoreError::OutOfMemory {
                width: 15_000,
                height: 15_000
            }),
            "Not enough memory to open this image."
        );
        assert_eq!(
            core(CoreError::Screenshot("PNG decoding: bad chunk".into())),
            "This file isn't a readable PNG."
        );
        crate::i18n::set_language("fr");
        assert_eq!(
            core(CoreError::Screenshot("PNG decoding: bad chunk".into())),
            "Ce fichier n'est pas un PNG lisible."
        );
    }

    #[test]
    fn a_picture_too_large_says_so() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        let shot = indexed(&state).remove(0);
        let too_large = "This image is too large for this format.";

        // Readable, but wider than a WebP may be (16 383 pixels).
        let wide = clipper_core::screenshot::BgraImage {
            width: 16_384,
            height: 1,
            data: [0, 0, 0, 255].repeat(16_384),
        };
        fs::write(
            &shot.path,
            clipper_core::screenshot::encode_png(&wide).unwrap(),
        )
        .unwrap();
        assert_eq!(
            library_export_image_impl(&state, shot.id, ImageFormat::Webp).unwrap_err(),
            too_large
        );

        // Too large to decode at all: not « pas un PNG lisible ».
        let mut header = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
        header.extend_from_slice(&13u32.to_be_bytes());
        header.extend_from_slice(b"IHDR");
        header.extend_from_slice(&100_000u32.to_be_bytes());
        header.extend_from_slice(&100_000u32.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        fs::write(&shot.path, &header).unwrap();
        for format in [ImageFormat::Jpeg, ImageFormat::Webp] {
            assert_eq!(
                library_export_image_impl(&state, shot.id, format).unwrap_err(),
                too_large,
                "{format:?}"
            );
        }

        // Sides a JPEG may have, but gigabytes of pixels.
        header[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        header[20..24].copy_from_slice(&60_000u32.to_be_bytes());
        fs::write(&shot.path, header).unwrap();
        assert_eq!(
            library_export_image_impl(&state, shot.id, ImageFormat::Jpeg).unwrap_err(),
            too_large
        );
        let mut names: Vec<_> = fs::read_dir(root.join("Jeu"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["shot.png"]);
    }

    #[test]
    fn reveal_refuses_a_path_outside_the_library() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Jeu").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        let outside = temp.path().join("secret.txt");
        fs::write(&outside, b"x").unwrap();
        let inside = root.join("Jeu").join("shot.jpg");
        fs::write(&inside, b"x").unwrap();
        const REFUSED: &str = "This file isn't in the library.";

        assert_eq!(
            library_reveal_path_impl(&state, &outside.to_string_lossy()).unwrap_err(),
            REFUSED
        );
        // Not fooled by `..`.
        let escaping = root.join("Jeu").join("..").join("..").join("secret.txt");
        assert_eq!(
            library_reveal_path_impl(&state, &escaping.to_string_lossy()).unwrap_err(),
            REFUSED
        );
        // A file that does not exist is refused too.
        let missing = root.join("Jeu").join("absent.jpg");
        assert_eq!(
            library_reveal_path_impl(&state, &missing.to_string_lossy()).unwrap_err(),
            REFUSED
        );
        let shown = library_reveal_path_impl(&state, &inside.to_string_lossy()).unwrap();
        assert_eq!(shown, fs::canonicalize(&inside).unwrap());
        // The Explorer gets it without the `\\?\` prefix.
        let plain = without_verbatim(&shown);
        assert!(!plain.to_string_lossy().starts_with(r"\\?\"), "{plain:?}");
        assert!(plain.ends_with(r"lib\Jeu\shot.jpg"), "{plain:?}");
        assert_eq!(
            without_verbatim(Path::new(r"\\?\UNC\nas\clips\a.jpg")),
            Path::new(r"\\nas\clips\a.jpg")
        );
    }

    #[test]
    fn the_explorer_selects_the_file_or_opens_the_folder() {
        let path = Path::new(r"C:\Users\Exemple\Videos\Captuwured\Star Citizen\a b.mp4");
        assert_eq!(
            reveal_argument(path, true),
            r#"/select,"C:\Users\Exemple\Videos\Captuwured\Star Citizen\a b.mp4""#
        );
        assert_eq!(
            reveal_argument(Path::new(r"D:\Clips"), false),
            r#""D:\Clips""#
        );
    }
}
