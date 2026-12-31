//! Commands of the settings window: read and save the settings (and the
//! library folder that follows them), reset a broken `config.toml`, the
//! game profiles, the hotkeys, the buffer estimate.

use std::path::{Path, PathBuf};

use clipper_core::config::edit::{save_config, save_game_profile};
use clipper_core::config::profile::{
    GameProfile, ProfileOverrides, add_game_profile, find_profile, load_game_profiles, resolve,
};
use clipper_core::config::{Config, ConfigPaths, HotkeyConfig, load_config, settle_theme};
use clipper_library::{MoveReport, move_to_recycle_bin};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

use super::library::Recycle;
use super::{
    CONFIG_CHANGED, Events, LIBRARY_MOVE_DONE, LIBRARY_MOVE_PROGRESS, blocking, send, titled,
};
use crate::host::notify;
use crate::i18n::{self, LANGUAGE_CHANGED, LanguageView, tr};
use crate::state::{AppState, LIBRARY_CHANGED, LibraryChange, MoveGuard, library_root, lock};
use crate::status::Toast;

/// What the settings window shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingsView {
    /// The settings in use; `None` when `config.toml` cannot be read (the
    /// form is not built then: see `error`).
    pub config: Option<Config>,
    /// Why `config.toml` cannot be read, with its line and column.
    pub error: Option<String>,
    pub config_file: String,
    /// The library folder in use (the default one when the settings leave
    /// it out).
    pub library_dir: String,
    /// « Démarrer avec Windows »: the Registry key, not `config.toml`.
    pub autostart: bool,
    /// `config.toml` no longer holds the settings in use: it was changed
    /// outside the app (or cannot be read any more). Nothing can be saved
    /// until it is read again (« Recharger », `settings_reload`).
    pub stale: bool,
}

/// The game profiles, and the files that could not be read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProfilesView {
    pub profiles: Vec<GameProfile>,
    pub warnings: Vec<String>,
}

/// What saving the settings needs besides the state: the engine and the
/// launch at Windows startup (the app, or a fake in the tests).
pub(crate) trait SettingsHost {
    /// Gives `config` to the running engine and waits for its answer;
    /// `None` when no engine runs.
    fn apply_running(&self, config: &Config) -> Option<Result<(), String>>;
    /// Starts the engine with `config`; returns at once.
    fn start(&self, config: &Config);
    fn autostart(&self) -> bool;
    fn set_autostart(&self, enabled: bool) -> Result<(), String>;
}

/// The library follows the folder of the settings: done by
/// [`relocate_impl`], on a thread of its own, once the settings are saved.
#[derive(Debug)]
pub(crate) struct Relocation {
    pub root: PathBuf,
    /// Move the files there too (otherwise they stay, and stay listed).
    pub move_files: bool,
    /// No rescan nor other change of folder until it is done.
    _guard: MoveGuard,
}

/// Refusal of a change of folder while the library moves.
pub(crate) fn move_in_progress() -> String {
    tr("error.settings.move_in_progress", &[])
}

impl Relocation {
    pub(crate) fn begin(state: &AppState, root: PathBuf, move_files: bool) -> Result<Self, String> {
        let guard = state.begin_move().ok_or_else(move_in_progress)?;
        Ok(Relocation {
            root,
            move_files,
            _guard: guard,
        })
    }
}

/// Title of a save refused before anything was written.
fn not_saved() -> String {
    tr("error.settings.not_saved", &[])
}

/// Title of settings the engine refused (hotkey taken by another
/// program…): nothing was written.
fn not_applied() -> String {
    tr("error.settings.not_applied", &[])
}

/// Refusal of a save while `config.toml` no longer holds the settings in
/// use: writing the form would silently undo what was changed by hand.
pub(crate) fn config_stale() -> String {
    tr("error.settings.stale", &[])
}

/// Title, in the settings window, of a `config.toml` read again whose
/// library folder cannot be followed.
fn reloaded_library_stays() -> String {
    tr("error.settings.reloaded_library_stays", &[])
}

/// Title of a library folder that cannot be told when `config.toml` is
/// read again (no folder of videos on this account…).
fn reloaded_no_folder() -> String {
    tr("error.settings.no_library_folder", &[])
}

/// The same after « Redémarrer le moteur » of the notification area.
fn restarted_library_stays() -> String {
    tr("error.settings.restarted_library_stays", &[])
}

/// Title of a failed change of « Démarrer avec Windows ».
fn autostart_failed() -> String {
    tr("error.settings.autostart", &[])
}

/// Whether `config.toml` no longer holds `in_use`, the settings of the
/// state: changed outside the app since they were read or written, or not
/// readable any more. Another text for the same settings (a comment added)
/// is not a change. Settings that could not be read are not stale: the
/// window shows their error instead.
fn is_stale(paths: &ConfigPaths, in_use: &Result<Config, String>) -> bool {
    match in_use {
        Ok(in_use) => load_config(paths).ok().as_ref() != Some(in_use),
        Err(_) => false,
    }
}

/// What the settings window shows. The caller holds `saving`, or the view
/// may say `stale` in the middle of a save.
pub(crate) fn settings_view(state: &AppState, autostart: bool) -> SettingsView {
    let config = lock(&state.config).clone();
    let stale = is_stale(&state.paths, &config);
    let library_dir = library_root(config.as_ref().ok())
        .map(|dir| dir.display().to_string())
        .unwrap_or_default();
    let (config, error) = match config {
        Ok(config) => (Some(config), None),
        Err(error) => (None, Some(error)),
    };
    SettingsView {
        config,
        error,
        config_file: state.paths.config_file().display().to_string(),
        library_dir,
        autostart,
        stale,
    }
}

/// The checks of `config.toml` reading, before anything is applied or
/// written: ranges of `[profile]` (the error names the key), hotkeys. And
/// one more than the reading: a hotkey other than F1–F24 needs Ctrl, Alt or
/// Win, unless it is already in use (`old`: older settings keep theirs).
fn check(config: &Config, old: &Config) -> Result<(), String> {
    config
        .profile
        .validate()
        .map_err(|e| titled(&not_saved(), format!("[profile] {e}")))?;
    config.hotkeys().map_err(|e| titled(&not_saved(), e))?;
    let kept = old.hotkeys_alone();
    if let Some(alone) = config
        .hotkeys_alone()
        .into_iter()
        .find(|text| !kept.contains(text))
    {
        return Err(titled(&not_saved(), hotkey_alone_refusal(&alone)));
    }
    Ok(())
}

/// Why a new hotkey without Ctrl, Alt or Win is refused (the picker says
/// the same, `app/src/lib/hotkey.ts`).
fn hotkey_alone_refusal(combo: &str) -> String {
    tr("error.settings.hotkey_alone", &[("combo", &combo)])
}

/// Whether two folders are the same, whatever the case of their letters
/// and a final separator.
fn same_dir(a: &Path, b: &Path) -> bool {
    let key = |p: &Path| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_lowercase()
    };
    key(a) == key(b)
}

/// Refusal of a save while `config.toml` cannot be read: writing the form
/// over it would replace every setting the user had there.
pub(crate) fn config_unreadable() -> String {
    tr("error.settings.unreadable", &[])
}

/// Refusal of a library folder inside the app's own folders.
pub(crate) fn reserved_root() -> String {
    tr("error.settings.reserved_folder", &[])
}

/// The app's own folders: `%APPDATA%\Captuwured` (settings, profiles,
/// `uploaders`, index) and `%LOCALAPPDATA%\Captuwured` (program,
/// thumbnails, logs, `shares`: the share copies, deleted by the app).
/// The uninstaller clears them when asked to delete the app's data, so the
/// library never goes there. `config_dir` is the first one.
pub(crate) fn app_dirs(config_dir: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![config_dir.to_path_buf()];
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join(clipper_core::app_dirs::APP_DIR_NAME));
    }
    dirs
}

/// `path` made absolute (`..` resolved, even through folders that do not
/// exist), canonicalised as far as it exists (the missing end appended as
/// is), without the `\\?\` prefix, in lower case: two spellings of one
/// folder compare equal.
fn comparable(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let path = absolute.as_path();
    let mut existing = path;
    let mut missing = Vec::new();
    let mut full = loop {
        if let Ok(canonical) = std::fs::canonicalize(existing) {
            break canonical;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_owned());
                existing = parent;
            }
            _ => {
                missing.clear();
                break path.to_path_buf();
            }
        }
    };
    for name in missing.iter().rev() {
        full.push(name);
    }
    let text = full.to_string_lossy().to_lowercase();
    let text = match text.strip_prefix(r"\\?\unc\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned(),
    };
    PathBuf::from(text)
}

/// Whether `root` is one of `dirs` or inside one of them.
pub(crate) fn is_reserved(root: &Path, dirs: &[PathBuf]) -> bool {
    let root = comparable(root);
    dirs.iter().any(|dir| root.starts_with(comparable(dir)))
}

/// The folder the library is in, or is moving to.
///
/// While it moves: the folder of the settings in use, which the index
/// takes at the end of the move. Otherwise the folder of the index itself,
/// which is not that of the settings when it could not follow them (a
/// folder that could not be created, a move that was going on): comparing
/// with the settings would then never let it follow. Without an index, the
/// folder of the settings.
fn current_root(state: &AppState) -> Result<PathBuf, clipper_core::CoreError> {
    if !state.is_moving()
        && let Ok(root) = state.with_library(|library| library.root().to_path_buf())
    {
        return Ok(root);
    }
    library_root(lock(&state.config).as_ref().ok())
}

/// The library folder of `new` when the library is not there
/// ([`current_root`]), marked as moving (refused while it already moves).
/// Not created yet: see [`create_root`]. A folder inside the app's own
/// folders is refused ([`reserved_root`]), even when it is the one in use.
/// A folder that cannot be told is an error under `title`.
///
/// The caller holds `saving`: moves only begin under it.
fn relocation_for(
    state: &AppState,
    new: &Config,
    move_files: bool,
    title: &str,
) -> Result<Option<Relocation>, String> {
    let root = library_root(Some(new)).map_err(|e| titled(title, e))?;
    if is_reserved(&root, &app_dirs(&state.paths.dir)) {
        return Err(reserved_root());
    }
    let old = current_root(state).map_err(|e| titled(title, e))?;
    if same_dir(&old, &root) {
        return Ok(None);
    }
    Relocation::begin(state, root, move_files).map(Some)
}

/// Creates the new library folder: the index never follows a folder that
/// does not exist.
fn create_root(relocation: Option<&Relocation>) -> Result<(), String> {
    let Some(relocation) = relocation else {
        return Ok(());
    };
    std::fs::create_dir_all(&relocation.root).map_err(|e| {
        tr(
            "error.settings.folder_not_created",
            &[("folder", &relocation.root.display()), ("detail", &e)],
        )
    })
}

/// Saves the settings of the form. In this order, so that `config.toml`
/// never holds settings the engine refused (it would not start next time):
///
/// 1. refused while `config.toml` cannot be read ([`config_unreadable`]),
///    and when it no longer holds the settings in use, changed by hand
///    since ([`config_stale`]): the form was filled from the settings in
///    use, and writing it would silently undo the change;
/// 2. checked as `config.toml` is read: an error names the key;
/// 3. a change of library folder is refused while the library moves;
/// 4. engine running: it takes `config` (the new folder is where it saves
///    from now on), or refuses it and nothing changes;
/// 5. the new library folder is created;
/// 6. « Démarrer avec Windows »;
/// 7. `config.toml` written (comments kept). Any failure from 5 on gives
///    the engine its old settings back (and « Démarrer avec Windows » its
///    old value). Engine stopped: started once the file is written;
/// 8. the state, then `config-changed`.
///
/// Holds `saving` throughout. The [`Relocation`] returned, if any, is for
/// [`relocate_impl`].
pub(crate) fn settings_save_impl(
    state: &AppState,
    host: &dyn SettingsHost,
    events: &dyn Events,
    config: Config,
    autostart: bool,
    move_files: bool,
) -> Result<(SettingsView, Option<Relocation>), String> {
    let _saving = lock(&state.saving);
    // The `config` lock is released at the end of this statement: it is
    // never held across a call to the engine.
    let old = match lock(&state.config).clone() {
        Ok(old) => old,
        Err(_) => return Err(config_unreadable()),
    };
    if load_config(&state.paths).ok().as_ref() != Some(&old) {
        return Err(config_stale());
    }
    check(&config, &old)?;
    let relocation = relocation_for(state, &config, move_files, &not_saved())?;
    let running = match host.apply_running(&config) {
        Some(Err(refusal)) => return Err(titled(&not_applied(), refusal)),
        Some(Ok(())) => true,
        None => false,
    };
    let undo_apply = || {
        if running && let Some(Err(e)) = host.apply_running(&old) {
            tracing::warn!("old settings not given back to the engine: {e}");
        }
    };
    if let Err(e) = create_root(relocation.as_ref()) {
        undo_apply();
        return Err(e);
    }
    let autostart_was = host.autostart();
    if autostart != autostart_was
        && let Err(e) = host.set_autostart(autostart)
    {
        undo_apply();
        return Err(titled(&autostart_failed(), e));
    }
    if let Err(e) = save_config(&state.paths, &config) {
        undo_apply();
        if autostart != autostart_was
            && let Err(e) = host.set_autostart(autostart_was)
        {
            tracing::warn!("start with Windows not set back to {autostart_was}: {e}");
        }
        return Err(titled(&not_saved(), e));
    }
    if !running {
        host.start(&config);
    }
    *lock(&state.config) = Ok(config.clone());
    follow_language(events, &config);
    send(events, CONFIG_CHANGED, &config);
    Ok((settings_view(state, autostart), relocation))
}

/// The language of the app, and the name it gives itself (« Anti-UwU »),
/// follow `config` at once: when one changes, the
/// windows get the new catalog ([`LANGUAGE_CHANGED`]); the commands then
/// rebuild the tray menu (`republish`), and the toasts shown from now on
/// are in that language.
fn follow_language(events: &dyn Events, config: &Config) {
    if i18n::apply(&config.ui.language, config.ui.anti_uwu) {
        send(events, LANGUAGE_CHANGED, &i18n::view());
    }
}

/// The language in use and its catalog (`language_get`).
pub(crate) fn language_get_impl() -> LanguageView {
    i18n::view()
}

/// `config.toml.bak-<YYYYMMDD-HHMMSS>` next to `file` (local time), with
/// ` (2)`, ` (3)`… if taken: an earlier backup is never replaced.
fn backup_name(file: &Path) -> PathBuf {
    let t = clipper_core::library::local_now();
    let stamp = format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let base = file.with_file_name(format!("{name}.bak-{stamp}"));
    let mut candidate = base.clone();
    let mut n = 2;
    while candidate.exists() {
        candidate = file.with_file_name(format!("{name}.bak-{stamp} ({n})"));
        n += 1;
    }
    candidate
}

/// `config` with a theme chosen: a `theme = "auto"` (first launch, older
/// settings, settings reset) becomes the Captuwured theme of the mode of
/// the Windows apps, written to `config.toml` ([`settle_theme`]). Should
/// writing fail, `config` is kept as it is: the pages show `auto` as that
/// same theme, and the next launch tries again.
pub(crate) fn first_theme(paths: &ConfigPaths, config: Config) -> Config {
    let dark = crate::icons::apps_are_dark();
    match settle_theme(paths, config.clone(), dark) {
        Ok(settled) => {
            if settled.ui.theme != config.ui.theme {
                tracing::info!("theme chosen at the first launch: {:?}", settled.ui.theme);
            }
            settled
        }
        Err(e) => {
            tracing::warn!("the theme of the first launch is not saved: {e}");
            config
        }
    }
}

/// Puts a `config.toml` aside as `config.toml.bak-<YYYYMMDD-HHMMSS>` and
/// writes the model in its place: the way out of a file that cannot be
/// read. The engine gets the default settings (started if it does not
/// run); the library goes back to the default folder (its files are not
/// moved). Holds `saving` throughout.
pub(crate) fn settings_reset_impl(
    state: &AppState,
    host: &dyn SettingsHost,
    events: &dyn Events,
) -> Result<(SettingsView, Option<Relocation>), String> {
    let not_reset = tr("error.settings.not_reset", &[]);
    let _saving = lock(&state.saving);
    let relocation = relocation_for(state, &Config::default(), false, &not_reset)?;
    create_root(relocation.as_ref())?;
    let file = state.paths.config_file();
    if file.exists() {
        std::fs::rename(&file, backup_name(&file)).map_err(|e| titled(&not_reset, e))?;
    }
    // A missing file is written from the model, then its theme chosen as at
    // a first launch.
    let config = load_config(&state.paths).map_err(|e| titled(&not_reset, e))?;
    let config = first_theme(&state.paths, config);
    // Unlike a save, the state takes the defaults before the engine is
    // asked: the file already holds them (the old one is only a backup
    // now), and the state follows the file. Should the engine refuse them
    // (a default hotkey taken by another program), it keeps its old
    // settings until the user fixes the hotkey and saves; the command says
    // so.
    *lock(&state.config) = Ok(config.clone());
    let applied = match host.apply_running(&config) {
        Some(applied) => applied,
        None => {
            host.start(&config);
            Ok(())
        }
    };
    follow_language(events, &config);
    send(events, CONFIG_CHANGED, &config);
    applied.map_err(|e| titled(&tr("error.settings.reset_not_taken", &[]), e))?;
    Ok((settings_view(state, host.autostart()), relocation))
}

/// Reads `config.toml` again, once the user fixed it by hand (« Recharger »
/// of the settings window). Still unreadable: the view says why, and nothing
/// else changes. Readable: as after a reset, the state takes it, then the
/// engine (started if it does not run) and the windows (`config-changed`);
/// the library follows its folder (its files are not moved). A folder it
/// cannot follow (one of the app's, one that cannot be created, a move in
/// progress) is told in `library_problem` and stops nothing else: the
/// engine is given the file all the same, but keeps saving where the
/// library is. The file is not written. Holds `saving` throughout.
///
/// Also the « Redémarrer le moteur » of the notification area
/// ([`reload_and_restart`]).
pub(crate) fn settings_reload_impl(
    state: &AppState,
    host: &dyn SettingsHost,
    events: &dyn Events,
) -> Reloaded {
    let _saving = lock(&state.saving);
    let config = match load_config(&state.paths) {
        Ok(config) => config,
        Err(e) => {
            *lock(&state.config) = Err(e.to_string());
            return Reloaded {
                view: settings_view(state, host.autostart()),
                relocation: None,
                refused: None,
                library_problem: None,
            };
        }
    };
    // Before the state takes the file: without an index, the folder the
    // library is in is that of the settings in use. A relocation whose
    // folder cannot be created is given up (the library no longer moves).
    let old_root = current_root(state).ok();
    let followed = relocation_for(state, &config, false, &reloaded_no_folder())
        .and_then(|relocation| create_root(relocation.as_ref()).map(|()| relocation));
    let (relocation, library_problem) = match followed {
        Ok(relocation) => (relocation, None),
        Err(problem) => (None, Some(problem)),
    };
    *lock(&state.config) = Ok(config.clone());
    // The library stays where it is: so do the engine's clips. A folder
    // that cannot be created (or one of the app's) would make every clip
    // fail until the user fixes it.
    let engine_config = match (&library_problem, old_root) {
        (Some(_), Some(root)) => Config {
            library_dir: Some(root),
            ..config.clone()
        },
        _ => config.clone(),
    };
    let applied = match host.apply_running(&engine_config) {
        Some(applied) => applied,
        None => {
            host.start(&engine_config);
            Ok(())
        }
    };
    follow_language(events, &config);
    send(events, CONFIG_CHANGED, &config);
    Reloaded {
        view: settings_view(state, host.autostart()),
        // The state follows the file whatever the engine said: so does the
        // library.
        relocation,
        refused: applied
            .err()
            .map(|e| titled(&tr("error.settings.reloaded_not_taken", &[]), e)),
        library_problem,
    }
}

/// What [`settings_reload_impl`] did.
#[derive(Debug)]
pub(crate) struct Reloaded {
    /// `error` set: `config.toml` still cannot be read.
    pub view: SettingsView,
    /// The library goes to the folder of the file read.
    pub relocation: Option<Relocation>,
    /// The engine kept its settings (a hotkey taken…): why, to show.
    pub refused: Option<String>,
    /// The library could not follow the folder of the file read (a folder
    /// of the app, a folder that cannot be created, a move in progress):
    /// why. The engine took the file all the same, saving where the library
    /// is.
    pub library_problem: Option<String>,
}

/// The « Redémarrer le moteur » entry of the notification area: as
/// « Recharger » of the settings window. A file that still cannot be read
/// stops the engine with its error. Off the UI thread.
pub(crate) fn reload_and_restart(app: &AppHandle) {
    let state = app.state::<AppState>();
    let host = AppHost { app, state: &state };
    let reloaded = settings_reload_impl(&state, &host, app);
    if let Some(error) = reloaded.view.error {
        state.host.fail(app, error);
    }
    state.host.republish(app);
    crate::icons::follow(app);
    if let Some(relocation) = reloaded.relocation {
        spawn_relocation(app, relocation);
    }
    if let Some(refused) = reloaded.refused {
        tracing::error!("engine restart: {refused}");
        notify(app, Toast::error(refused));
    }
    if let Some(problem) = reloaded.library_problem {
        let problem = titled(&restarted_library_stays(), problem);
        tracing::error!("engine restart: {problem}");
        notify(app, Toast::error(problem));
    }
}

/// What `settings_reload` answers, once the engine was given the file: the
/// view, or what went wrong (the engine's refusal, the library that does
/// not follow).
pub(crate) fn reload_answer(
    view: SettingsView,
    refused: Option<String>,
    library_problem: Option<String>,
) -> Result<SettingsView, String> {
    let problems: Vec<String> = refused
        .into_iter()
        .chain(library_problem.map(|problem| titled(&reloaded_library_stays(), problem)))
        .collect();
    if problems.is_empty() {
        Ok(view)
    } else {
        Err(problems.join(" — "))
    }
}

/// The library follows the folder of the settings (on the `clipper-app-move`
/// thread; the engine already saves into the new folder). With
/// `move_files`: the files are moved one by one, each recorded in the index
/// as soon as it is moved (`library-move-progress`), then
/// `library-move-done`. Always: the index takes the new folder, is rescanned
/// and the windows read it again (`library-changed`, `reset`). Files left
/// in the old folder stay listed.
pub(crate) fn relocate_impl(
    state: &AppState,
    relocation: Relocation,
    events: &dyn Events,
) -> Result<(), String> {
    let mut problem = None;
    if relocation.move_files {
        let planned = state
            .with_library(|library| library.plan_move(&relocation.root))
            .and_then(|planned| planned.map_err(|e| e.to_string()));
        let report = match planned {
            Ok(moves) => clipper_library::move_files(moves, &mut |progress| {
                if let Some(moved) = &progress.moved
                    && let Ok(Err(e)) = state.with_library(|library| library.apply_move(moved))
                {
                    tracing::warn!("move of {} not recorded yet: {e}", moved.from.display());
                }
                send(events, LIBRARY_MOVE_PROGRESS, &progress);
            }),
            Err(e) => {
                problem = Some(titled(&tr("error.settings.files_not_moved", &[]), e));
                MoveReport::default()
            }
        };
        // Catches up on any file not recorded on the way.
        if let Ok(Err(e)) = state.with_library(|library| library.apply_moves(&report)) {
            tracing::error!("moved files not recorded: {e}");
        }
        send(events, LIBRARY_MOVE_DONE, &report);
    }
    let root = relocation.root.clone();
    let rescanned = state
        .with_library(|library| library.set_root(root))
        .and_then(|()| state.rescan_and_tidy());
    // The rescans of the windows may run again.
    drop(relocation);
    send(
        events,
        LIBRARY_CHANGED,
        &LibraryChange::reset(rescanned.as_ref().ok()),
    );
    match (problem, rescanned) {
        (Some(problem), _) => Err(problem),
        (None, Err(e)) => Err(e),
        (None, Ok(_)) => Ok(()),
    }
}

/// Memory the buffer would take with these profiles (the game's over the
/// default one) for a capture of `screen` pixels.
pub(crate) fn buffer_estimate_impl(
    profile: &ProfileOverrides,
    game: Option<&ProfileOverrides>,
    screen: (u32, u32),
) -> u64 {
    resolve(profile, game)
        .video_settings(screen)
        .estimated_buffer_bytes()
}

/// The checks of the hotkeys of `config.toml`: syntax, and a combination
/// used twice. The message (English) names the key.
pub(crate) fn hotkeys_check_impl(hotkeys: &HotkeyConfig) -> Result<(), String> {
    let config = Config {
        hotkeys: hotkeys.clone(),
        ..Config::default()
    };
    config.hotkeys().map(drop).map_err(|e| e.to_string())
}

pub(crate) fn profiles_list_impl(paths: &ConfigPaths) -> ProfilesView {
    let (profiles, warnings) = load_game_profiles(paths);
    ProfilesView { profiles, warnings }
}

/// Creates the profile of `exe` (a full path from a file picker is reduced
/// to its file name) and returns it as read back.
pub(crate) fn profile_add_impl(
    paths: &ConfigPaths,
    exe: &str,
    name: Option<&str>,
) -> Result<GameProfile, String> {
    let not_created = tr("error.profile.not_created", &[]);
    let name = name.map(str::trim).filter(|name| !name.is_empty());
    let file = add_game_profile(paths, exe, name).map_err(|e| titled(&not_created, e))?;
    let (profiles, _) = load_game_profiles(paths);
    profiles
        .into_iter()
        .find(|profile| profile.file == file)
        .ok_or_else(|| {
            titled(
                &not_created,
                format!("{} cannot be read back", file.display()),
            )
        })
}

/// The profile file of `exe`, found from the files themselves (the front
/// never says where to write).
fn profile_of(paths: &ConfigPaths, exe: &str) -> Result<GameProfile, String> {
    let (profiles, _) = load_game_profiles(paths);
    find_profile(&profiles, exe)
        .cloned()
        .ok_or_else(|| tr("error.profile.none", &[("exe", &exe)]))
}

/// Writes `profile` (name, overrides) to the file of its `exe`; the `file`
/// it carries is ignored. Returns it as read back.
pub(crate) fn profile_save_impl(
    paths: &ConfigPaths,
    profile: GameProfile,
) -> Result<GameProfile, String> {
    let existing = profile_of(paths, &profile.exe)?;
    let profile = GameProfile {
        exe: existing.exe,
        file: existing.file,
        ..profile
    };
    save_game_profile(&profile).map_err(|e| titled(&tr("error.profile.not_saved", &[]), e))?;
    profile_of(paths, &profile.exe)
}

/// Sends the profile file of `exe` to the recycle bin. The engine reads the
/// profiles again on its own.
pub(crate) fn profile_delete_impl(
    paths: &ConfigPaths,
    exe: &str,
    recycle: Recycle<'_>,
) -> Result<(), String> {
    let not_deleted = tr("error.profile.not_deleted", &[]);
    let profile = profile_of(paths, exe)?;
    let report =
        recycle(std::slice::from_ref(&profile.file)).map_err(|e| titled(&not_deleted, e))?;
    match report.kept.into_iter().next() {
        Some((_, reason)) => Err(titled(&not_deleted, reason)),
        None => Ok(()),
    }
}

/// The engine and « Démarrer avec Windows » of the real app.
struct AppHost<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
}

impl SettingsHost for AppHost<'_> {
    fn apply_running(&self, config: &Config) -> Option<Result<(), String>> {
        self.state.host.apply_if_running(self.app, config.clone())
    }

    fn start(&self, config: &Config) {
        self.state
            .host
            .start(self.app, config.clone(), self.state.paths.clone());
    }

    fn autostart(&self) -> bool {
        self.app.autolaunch().is_enabled().unwrap_or_else(|e| {
            tracing::warn!("autostart unknown: {e}");
            false
        })
    }

    fn set_autostart(&self, enabled: bool) -> Result<(), String> {
        let launch = self.app.autolaunch();
        let changed = if enabled {
            launch.enable()
        } else {
            launch.disable()
        };
        changed.map_err(|e| e.to_string())
    }
}

/// Moves the library on the `clipper-app-move` thread; a failure is told
/// in a toast (the command has returned by then).
fn spawn_relocation(app: &AppHandle, relocation: Relocation) {
    let app = app.clone();
    crate::spawn("clipper-app-move", move || {
        let state = app.state::<AppState>();
        if let Err(message) = relocate_impl(&state, relocation, &app) {
            tracing::error!("library folder change: {message}");
            notify(&app, Toast::error(message));
        }
    });
}

#[tauri::command]
pub async fn settings_get(app: AppHandle) -> Result<SettingsView, String> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let autostart = AppHost { app, state: &state }.autostart();
        // Not in the middle of a save, whose file is written before the
        // state takes the settings: the view would say `stale`.
        let _saving = lock(&state.saving);
        Ok(settings_view(&state, autostart))
    })
    .await
}

/// Returns once the settings are applied and written, without waiting for
/// the library to move (`library-move-progress`, `library-move-done`).
#[tauri::command]
pub async fn settings_save(
    app: AppHandle,
    config: Config,
    autostart: bool,
    move_files: bool,
) -> Result<SettingsView, String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let host = AppHost { app, state: &state };
        let (view, relocation) =
            settings_save_impl(&state, &host, app, config, autostart, move_files)?;
        // The menu shows the hotkeys in use; the icons, the theme.
        state.host.republish(app);
        crate::icons::follow(app);
        if let Some(relocation) = relocation {
            spawn_relocation(app, relocation);
        }
        Ok(view)
    })
    .await
}

#[tauri::command]
pub async fn settings_reset(app: AppHandle) -> Result<SettingsView, String> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let host = AppHost { app, state: &state };
        let (view, relocation) = settings_reset_impl(&state, &host, app)?;
        state.host.republish(app);
        crate::icons::follow(app);
        if let Some(relocation) = relocation {
            spawn_relocation(app, relocation);
        }
        Ok(view)
    })
    .await
}

#[tauri::command]
pub async fn settings_reload(app: AppHandle) -> Result<SettingsView, String> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let host = AppHost { app, state: &state };
        let reloaded = settings_reload_impl(&state, &host, app);
        state.host.republish(app);
        crate::icons::follow(app);
        if let Some(relocation) = reloaded.relocation {
            spawn_relocation(app, relocation);
        }
        reload_answer(reloaded.view, reloaded.refused, reloaded.library_problem)
    })
    .await
}

/// For a capture of the main screen.
#[tauri::command]
pub async fn buffer_estimate(
    app: AppHandle,
    profile: ProfileOverrides,
    game: Option<ProfileOverrides>,
) -> Result<u64, String> {
    let screen = match app.primary_monitor() {
        Ok(Some(monitor)) => (monitor.size().width, monitor.size().height),
        _ => (1920, 1080),
    };
    Ok(buffer_estimate_impl(&profile, game.as_ref(), screen))
}

/// `config.toml` in its default application, else in the Notepad.
#[tauri::command]
pub async fn open_config_file(app: AppHandle) -> Result<(), String> {
    blocking(app, |app| {
        let file = app.state::<AppState>().paths.config_file();
        let file = file.to_string_lossy();
        app.opener()
            .open_path(file.clone(), None::<&str>)
            .or_else(|_| app.opener().open_path(file, Some("notepad.exe")))
            .map_err(|e| titled(&tr("error.settings.config_not_opened", &[]), e))
    })
    .await
}

/// Lines of the log about the encoders in a diagnostic.
const DIAGNOSTIC_LOG_LINES: usize = 20;

/// The diagnostic to paste in a problem report: the version of the app,
/// this Windows, the graphics cards, the encoders tried and what the log
/// says of them. In English whatever the language of the app, and without
/// the folder of the user.
pub(crate) fn diagnostic_text(system: &str, log: &[String]) -> String {
    let mut text = format!("Captuwured {}\n{system}", env!("CARGO_PKG_VERSION"));
    if log.is_empty() {
        text.push_str("Encoder lines of the log: none\n");
    } else {
        text.push_str("Encoder lines of the log:\n");
    }
    for line in log {
        text.push_str(line);
        text.push('\n');
    }
    text
}

/// Puts the diagnostic in the clipboard.
#[tauri::command]
pub async fn diagnostic_copy(app: AppHandle) -> Result<(), String> {
    blocking(app, |_| {
        let text = diagnostic_text(
            &clipper_core::diagnostic::system(),
            &crate::logging::encoder_lines(DIAGNOSTIC_LOG_LINES),
        );
        clipper_core::clipboard::copy_text(&text)
            .map_err(|e| titled(&tr("error.settings.diagnostic_not_copied", &[]), e))
    })
    .await
}

#[tauri::command]
pub async fn profiles_list(app: AppHandle) -> Result<ProfilesView, String> {
    blocking(app, |app| {
        Ok(profiles_list_impl(&app.state::<AppState>().paths))
    })
    .await
}

#[tauri::command]
pub async fn profile_add(
    app: AppHandle,
    exe: String,
    name: Option<String>,
) -> Result<GameProfile, String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let profile = profile_add_impl(&state.paths, &exe, name.as_deref())?;
        // A path from the file picker: its icon, for the tiles (a failure
        // only leaves the initials).
        let path = std::path::Path::new(&exe);
        if path.is_file()
            && let Err(e) = crate::exe_icons::cache_icon(&crate::exe_icons::icons_dir(&state), path)
        {
            tracing::debug!("no icon for {exe}: {e}");
        }
        Ok(profile)
    })
    .await
}

#[tauri::command]
pub async fn profile_save(app: AppHandle, profile: GameProfile) -> Result<GameProfile, String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let saved = profile_save_impl(&state.paths, profile)?;
        // A new name: the game's media go to the folder of that name. The
        // profile is saved whatever happens to them.
        match crate::commands::library::rename_game_media_impl(&state, app, &saved.exe) {
            Ok(Some(result)) if !result.kept.is_empty() => tracing::warn!(
                "{} media of {} kept in place on rename: {:?}",
                result.kept.len(),
                saved.exe,
                result.kept
            ),
            Ok(_) => {}
            Err(e) => tracing::warn!("media of {} not moved on rename: {e}", saved.exe),
        }
        Ok(saved)
    })
    .await
}

#[tauri::command]
pub async fn profile_delete(app: AppHandle, exe: String) -> Result<(), String> {
    blocking(app, move |app| {
        profile_delete_impl(&app.state::<AppState>().paths, &exe, &move_to_recycle_bin)
    })
    .await
}

/// The language in use, its catalog and the languages to choose from: the
/// front asks once at start, then follows `language-changed`.
#[tauri::command]
pub async fn language_get() -> Result<LanguageView, String> {
    Ok(language_get_impl())
}

#[tauri::command]
pub async fn hotkeys_check(hotkeys: HotkeyConfig) -> Result<(), String> {
    hotkeys_check_impl(&hotkeys)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::fs;

    use clipper_core::config::Theme;
    use clipper_core::config::profile::Bitrate;
    use clipper_core::settings::Codec;
    use clipper_library::{LibraryError, MediaItem, RecycleReport};

    use super::*;

    #[test]
    fn the_diagnostic_starts_with_the_version_and_ends_with_the_log() {
        let system = "Windows 10.0.26100\nEncoders tried, in order: mf, mf-memory\n";
        let log = ["a INFO encoder hevc_mf (Nv12) for 1920x1080".to_owned()];
        assert_eq!(
            diagnostic_text(system, &log),
            format!(
                "Captuwured {}\n{system}Encoder lines of the log:\n{}\n",
                env!("CARGO_PKG_VERSION"),
                log[0]
            )
        );
        assert!(diagnostic_text(system, &[]).ends_with("Encoder lines of the log: none\n"));
    }
    use crate::commands::library::library_rescan_impl;
    use crate::commands::testing::{Recorder, indexed, state_with_library, write_png};

    /// A user's `config.toml`, with a comment that must survive.
    const MINE: &str = "# my settings\nfeedback_sound = true # keep the beep\n";

    #[derive(Default)]
    struct FakeHost {
        running: bool,
        refuse: bool,
        autostart: Cell<bool>,
        log: RefCell<Vec<String>>,
        /// The library folder of every config given to the engine.
        engine_dirs: RefCell<Vec<Option<PathBuf>>>,
    }

    impl FakeHost {
        fn running() -> Self {
            FakeHost {
                running: true,
                ..FakeHost::default()
            }
        }

        fn log(&self) -> Vec<String> {
            self.log.borrow().clone()
        }

        fn engine_dirs(&self) -> Vec<Option<PathBuf>> {
            self.engine_dirs.borrow().clone()
        }
    }

    impl SettingsHost for FakeHost {
        fn apply_running(&self, config: &Config) -> Option<Result<(), String>> {
            self.engine_dirs
                .borrow_mut()
                .push(config.library_dir.clone());
            self.log
                .borrow_mut()
                .push(format!("apply {}", config.hotkeys.clip));
            if !self.running {
                return None;
            }
            Some(if self.refuse {
                Err("hotkey Ctrl+K is already registered by another program".into())
            } else {
                Ok(())
            })
        }

        fn start(&self, config: &Config) {
            self.engine_dirs
                .borrow_mut()
                .push(config.library_dir.clone());
            self.log
                .borrow_mut()
                .push(format!("start {}", config.hotkeys.clip));
        }

        fn autostart(&self) -> bool {
            self.autostart.get()
        }

        fn set_autostart(&self, enabled: bool) -> Result<(), String> {
            self.log.borrow_mut().push(format!("autostart {enabled}"));
            self.autostart.set(enabled);
            Ok(())
        }
    }

    /// A state whose `config.toml` holds `text`, read into the state when it
    /// is valid.
    fn state_with_config(temp: &Path, text: &str) -> AppState {
        let state = AppState::for_tests(temp, Err("no library".into()));
        fs::create_dir_all(&state.paths.dir).unwrap();
        fs::write(state.paths.config_file(), text).unwrap();
        *lock(&state.config) = load_config(&state.paths).map_err(|e| e.to_string());
        state
    }

    fn config_text(state: &AppState) -> String {
        fs::read_to_string(state.paths.config_file()).unwrap()
    }

    fn with_clip(clip: &str) -> Config {
        let mut config = Config::default();
        config.hotkeys.clip = clip.into();
        config
    }

    #[test]
    fn an_out_of_range_value_is_refused_and_the_file_left_alone() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost::running();
        let events = Recorder::default();
        let mut config = Config::default();
        config.profile.fps = Some(0);
        let error = settings_save_impl(&state, &host, &events, config, false, false).unwrap_err();
        assert!(error.contains("fps"), "{error}");
        assert_eq!(config_text(&state), MINE);
        assert!(host.log().is_empty(), "nothing applied: {:?}", host.log());
        assert!(events.names().is_empty());
    }

    #[test]
    fn a_new_hotkey_without_ctrl_alt_or_win_is_refused_but_an_old_one_kept() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost::running();
        let events = Recorder::default();
        for alone in ["PageUp", "Shift+S"] {
            let error = settings_save_impl(&state, &host, &events, with_clip(alone), false, false)
                .unwrap_err();
            assert!(error.contains(&format!("“{alone}”")), "{error}");
            assert!(error.contains("Ctrl, Alt or Win"), "{error}");
        }
        assert_eq!(config_text(&state), MINE);
        assert!(host.log().is_empty(), "nothing applied: {:?}", host.log());

        // Written by hand before: read, and other settings can still be saved.
        let by_hand = format!("{MINE}[hotkeys]\nscreenshot = \"S\"\n");
        let state = state_with_config(temp.path(), &by_hand);
        let mut config = lock(&state.config).clone().unwrap();
        assert_eq!(config.hotkeys.screenshot, "S");
        config.feedback_sound = !config.feedback_sound;
        settings_save_impl(&state, &host, &events, config, false, false).unwrap();
    }

    #[test]
    fn settings_the_engine_refuses_are_not_written() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost {
            refuse: true,
            ..FakeHost::running()
        };
        let events = Recorder::default();
        let error = settings_save_impl(&state, &host, &events, with_clip("Ctrl+K"), true, false)
            .unwrap_err();
        assert!(
            error.starts_with("The settings weren't applied: "),
            "{error}"
        );
        assert!(error.contains("already registered"), "{error}");
        assert_eq!(config_text(&state), MINE);
        assert_eq!(*lock(&state.config), Ok(Config::default()));
        assert_eq!(host.log(), ["apply Ctrl+K"], "autostart untouched");
        assert!(!host.autostart());
        assert!(events.names().is_empty());
    }

    #[test]
    fn saved_settings_are_applied_written_and_announced() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost::running();
        let events = Recorder::default();
        let mut config = with_clip("Ctrl+K");
        config.feedback_sound = false;
        let (view, relocation) =
            settings_save_impl(&state, &host, &events, config.clone(), true, false).unwrap();
        assert!(relocation.is_none());
        assert_eq!(view.config, Some(config.clone()));
        assert_eq!(view.error, None);
        assert!(view.autostart);
        assert_eq!(host.log(), ["apply Ctrl+K", "autostart true"]);
        let text = config_text(&state);
        assert!(text.starts_with("# my settings\n"), "{text}");
        assert!(
            text.contains("feedback_sound = false # keep the beep"),
            "{text}"
        );
        assert!(text.contains("clip = \"Ctrl+K\""), "{text}");
        assert_eq!(*lock(&state.config), Ok(config.clone()));
        assert_eq!(
            events.payloads(CONFIG_CHANGED),
            [serde_json::to_value(&config).unwrap()]
        );
    }

    #[test]
    fn a_new_language_applies_at_once_and_is_announced() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost::running();
        let events = Recorder::default();
        let mut config = Config::default();
        config.ui.language = "fr".into();
        settings_save_impl(&state, &host, &events, config.clone(), false, false).unwrap();
        assert_eq!(crate::i18n::language(), "fr");
        assert_eq!(crate::i18n::tr("tray.quit", &[]), "Quitter");
        assert_eq!(events.names(), [LANGUAGE_CHANGED, CONFIG_CHANGED]);
        let view = &events.payloads(LANGUAGE_CHANGED)[0];
        assert_eq!(view["code"], "fr");
        assert_eq!(view["catalog"]["tray.quit"], "Quitter");
        assert_eq!(view["fallback"]["tray.quit"], "Quit");

        // Saved again without a change of language: no event for it.
        let events = Recorder::default();
        config.feedback_sound = false;
        settings_save_impl(&state, &host, &events, config.clone(), false, false).unwrap();
        assert_eq!(events.names(), [CONFIG_CHANGED]);

        // Back to the language of Windows (en-US in the tests).
        let events = Recorder::default();
        config.ui.language = "system".into();
        settings_save_impl(&state, &host, &events, config, false, false).unwrap();
        assert_eq!(events.names(), [LANGUAGE_CHANGED, CONFIG_CHANGED]);
        assert_eq!(crate::i18n::language(), "en");
    }

    #[test]
    fn anti_uwu_applies_at_once_and_is_announced() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost::running();
        let events = Recorder::default();
        let mut config = Config::default();
        config.ui.anti_uwu = true;
        settings_save_impl(&state, &host, &events, config.clone(), false, false).unwrap();
        assert_eq!(events.names(), [LANGUAGE_CHANGED, CONFIG_CHANGED]);
        let view = &events.payloads(LANGUAGE_CHANGED)[0];
        assert_eq!(view["anti_uwu"], true);
        assert_eq!(view["catalog"]["toast.error_title"], "CaptuuuRed: error");
        assert_eq!(crate::i18n::app_name(), "CaptuuuRed");

        config.ui.anti_uwu = false;
        settings_save_impl(&state, &host, &events, config, false, false).unwrap();
        assert_eq!(crate::i18n::app_name(), "Captuwured");
    }

    #[test]
    fn a_language_changed_by_hand_applies_on_reload_and_reset() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost::running();
        fs::write(
            state.paths.config_file(),
            format!("{MINE}[ui]\nlanguage = \"fr\"\n"),
        )
        .unwrap();
        let events = Recorder::default();
        settings_reload_impl(&state, &host, &events);
        assert_eq!(crate::i18n::language(), "fr");
        assert_eq!(events.names(), [LANGUAGE_CHANGED, CONFIG_CHANGED]);

        let events = Recorder::default();
        settings_reset_impl(&state, &host, &events).unwrap();
        assert_eq!(crate::i18n::language(), "en");
        assert_eq!(events.names(), [LANGUAGE_CHANGED, CONFIG_CHANGED]);
    }

    #[test]
    fn the_language_view_is_that_of_the_language_in_use() {
        crate::i18n::set_language("fr");
        let view = language_get_impl();
        assert_eq!(view.code, "fr");
        assert_eq!(
            view.languages
                .iter()
                .map(|l| l.name.as_str())
                .collect::<Vec<_>>(),
            ["English", "Français"]
        );
    }

    #[test]
    fn a_stopped_engine_is_started_once_the_settings_are_written() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost::default();
        let events = Recorder::default();
        settings_save_impl(&state, &host, &events, with_clip("Ctrl+K"), false, false).unwrap();
        assert_eq!(host.log(), ["apply Ctrl+K", "start Ctrl+K"]);
        assert!(config_text(&state).contains("clip = \"Ctrl+K\""));
    }

    #[test]
    fn a_broken_config_file_is_not_overwritten_by_a_save() {
        // A syntax error, and a file that parses but does not validate:
        // writing the form there would replace the user's settings.
        for broken in [
            "feedback_sound = \n",
            "# mine\nfeedback_sound = false\n[profile]\nfps = 0\n",
        ] {
            let temp = tempfile::tempdir().unwrap();
            let state = state_with_config(temp.path(), broken);
            assert!(lock(&state.config).is_err());
            let before = fs::read(state.paths.config_file()).unwrap();
            let host = FakeHost::running();
            let events = Recorder::default();
            let error = settings_save_impl(&state, &host, &events, Config::default(), true, false)
                .unwrap_err();
            assert_eq!(error, config_unreadable());
            assert_eq!(fs::read(state.paths.config_file()).unwrap(), before);
            assert!(host.log().is_empty(), "{:?}", host.log());
            assert!(events.names().is_empty());
        }
    }

    #[test]
    fn a_library_inside_the_app_folders_is_refused() {
        let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let config_dir = state.paths.dir.clone();
        let upper = PathBuf::from(config_dir.to_string_lossy().to_uppercase());
        for root in [
            config_dir.join("Clips"),
            // Another spelling of the folder itself.
            PathBuf::from(format!("{}\\", upper.display())),
            config_dir.join("profiles").join("..").join("Clips"),
            local.join("CAPTUWURED").join("Clips"),
        ] {
            let host = FakeHost::running();
            let events = Recorder::default();
            let config = Config {
                library_dir: Some(root.clone()),
                ..Config::default()
            };
            let error =
                settings_save_impl(&state, &host, &events, config, false, false).unwrap_err();
            assert_eq!(error, reserved_root(), "{}", root.display());
            assert_eq!(config_text(&state), MINE);
            assert!(host.log().is_empty(), "nothing applied: {:?}", host.log());
            if root.ends_with("Clips") {
                assert!(!root.exists(), "not created: {}", root.display());
            }
        }
    }

    #[test]
    fn dot_dots_through_missing_folders_do_not_hide_an_app_folder() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let config_dir = state.paths.dir.to_string_lossy().into_owned();
        // `C:\Nope\x\..\..\<rest of the config folder>\Clips`: `C:\Nope` does not exist.
        let (drive, rest) = config_dir.split_once('\\').unwrap();
        let root = PathBuf::from(format!(r"{drive}\Nope\x\..\..\{rest}\Clips"));
        assert!(!Path::new(&format!(r"{drive}\Nope")).exists());
        let host = FakeHost::running();
        let events = Recorder::default();
        let config = Config {
            library_dir: Some(root.clone()),
            ..Config::default()
        };
        let error = settings_save_impl(&state, &host, &events, config, false, false).unwrap_err();
        assert_eq!(error, reserved_root(), "{}", root.display());
        assert!(host.log().is_empty(), "{:?}", host.log());
        assert_eq!(config_text(&state), MINE);
    }

    #[test]
    fn a_folder_next_to_the_app_folders_is_not_reserved() {
        let temp = tempfile::tempdir().unwrap();
        let dirs = [temp.path().join("config")];
        assert!(!is_reserved(&temp.path().join("config2"), &dirs));
        assert!(!is_reserved(&temp.path().join("Clips"), &dirs));
        assert!(is_reserved(&temp.path().join("CONFIG").join("x"), &dirs));
    }

    /// The share copies are deleted by the app, the uploaders hold the
    /// names of secrets: the library never goes in either folder.
    #[test]
    fn the_folders_of_the_shares_and_of_the_uploaders_are_reserved() {
        let temp = tempfile::tempdir().unwrap();
        let dirs = app_dirs(&temp.path().join("config"));
        assert!(is_reserved(
            &temp.path().join("config").join("uploaders"),
            &dirs
        ));
        let shares = crate::shares::default_shares_dir().unwrap();
        assert!(is_reserved(&shares, &dirs));
        assert!(is_reserved(&shares.join("12"), &dirs));
    }

    #[test]
    fn a_reloaded_config_with_a_library_inside_the_app_folders_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let inside = state.paths.dir.join("Clips");
        fs::write(
            state.paths.config_file(),
            format!("library_dir = '{}'\n", inside.display()),
        )
        .unwrap();
        let host = FakeHost::default();
        let events = Recorder::default();
        let old_root = current_root(&state).unwrap();
        let reloaded = settings_reload_impl(&state, &host, &events);
        // The library does not go there…
        assert_eq!(reloaded.library_problem, Some(reserved_root()));
        assert!(reloaded.relocation.is_none());
        assert!(!inside.exists());
        assert!(!state.is_moving());
        // … but « Redémarrer le moteur » still starts the engine, with the
        // file as it is read, saving where the library still is.
        assert_eq!(host.log(), ["apply Alt+F10", "start Alt+F10"]);
        assert_eq!(host.engine_dirs(), [Some(old_root.clone()), Some(old_root)]);
        assert!(reloaded.refused.is_none());
        let read = Config {
            library_dir: Some(inside),
            ..Config::default()
        };
        assert_eq!(*lock(&state.config), Ok(read.clone()));
        assert_eq!(reloaded.view.config, Some(read));
        assert_eq!(events.names(), [CONFIG_CHANGED]);

        // The settings window is told once the engine has been given the file.
        let answer = reload_answer(reloaded.view, reloaded.refused, reloaded.library_problem);
        assert_eq!(
            answer.unwrap_err(),
            format!(
                "config.toml was read again, but the library doesn't follow its folder: {}",
                reserved_root()
            )
        );
    }

    #[test]
    fn a_reloaded_config_whose_folder_cannot_be_created_still_restarts_the_engine() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let file = temp.path().join("file.txt");
        fs::write(&file, "x").unwrap();
        fs::write(
            state.paths.config_file(),
            format!(
                "library_dir = '{}'\n[hotkeys]\nclip = \"Ctrl+K\"\n",
                file.join("Clips").display()
            ),
        )
        .unwrap();
        let host = FakeHost {
            refuse: true,
            ..FakeHost::running()
        };
        let events = Recorder::default();
        let old_root = current_root(&state).unwrap();
        let reloaded = settings_reload_impl(&state, &host, &events);
        let problem = reloaded.library_problem.clone().unwrap();
        assert!(
            problem.starts_with("Couldn't create the folder "),
            "{problem}"
        );
        assert!(reloaded.relocation.is_none());
        assert!(!state.is_moving(), "the move was given up");
        assert_eq!(host.log(), ["apply Ctrl+K"]);
        // The engine keeps saving where the library is, not in a folder that
        // cannot be created: a clip there would fail.
        assert_eq!(host.engine_dirs(), [Some(old_root)]);
        // Both are told: the engine's refusal, then the library.
        let refused = reloaded.refused.clone().unwrap();
        let answer = reload_answer(reloaded.view, reloaded.refused, reloaded.library_problem);
        assert_eq!(
            answer.unwrap_err(),
            format!(
                "{refused} — config.toml was read again, but the library doesn't follow its folder: {problem}"
            )
        );
    }

    #[test]
    fn a_reload_without_a_problem_answers_the_view() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let view = settings_view(&state, true);
        assert_eq!(reload_answer(view.clone(), None, None), Ok(view.clone()));
        assert_eq!(
            reload_answer(view, Some("refus".into()), None),
            Err("refus".to_string())
        );
    }

    /// A user's `config.toml` changed in an editor while the app runs.
    const EDITED: &str = "# my settings\nfeedback_sound = false\n[hotkeys]\nclip = \"Ctrl+J\"\n";

    #[test]
    fn a_config_changed_by_hand_is_not_overwritten_by_a_save() {
        for by_hand in [EDITED, "feedback_sound = \n"] {
            let temp = tempfile::tempdir().unwrap();
            let state = state_with_config(temp.path(), MINE);
            assert!(!settings_view(&state, false).stale);
            fs::write(state.paths.config_file(), by_hand).unwrap();
            assert!(settings_view(&state, false).stale, "{by_hand}");

            let host = FakeHost::running();
            let events = Recorder::default();
            let error =
                settings_save_impl(&state, &host, &events, with_clip("Ctrl+K"), true, false)
                    .unwrap_err();
            assert_eq!(
                error,
                "config.toml was changed outside the app: click Reload"
            );
            assert_eq!(config_text(&state), by_hand);
            assert!(host.log().is_empty(), "nothing applied: {:?}", host.log());
            assert!(events.names().is_empty());
            assert_eq!(*lock(&state.config), Ok(Config::default()));
        }
    }

    #[test]
    fn once_read_again_a_config_changed_by_hand_can_be_saved() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        fs::write(state.paths.config_file(), EDITED).unwrap();
        let host = FakeHost::running();
        let events = Recorder::default();
        let reloaded = settings_reload_impl(&state, &host, &events);
        assert!(!reloaded.view.stale);
        let mut config = reloaded.view.config.unwrap();
        assert_eq!(config.hotkeys.clip, "Ctrl+J");
        config.feedback_sound = true;
        let (view, _) =
            settings_save_impl(&state, &host, &events, config.clone(), false, false).unwrap();
        assert!(!view.stale);
        let text = config_text(&state);
        assert!(text.starts_with("# my settings\n"), "{text}");
        assert!(text.contains("clip = \"Ctrl+J\""), "{text}");
        assert!(text.contains("feedback_sound = true"), "{text}");
    }

    #[test]
    fn a_comment_added_by_hand_does_not_refuse_a_save() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        // Same settings, another text: nothing of the user's would be undone.
        fs::write(
            state.paths.config_file(),
            format!("{MINE}# a note of mine\n"),
        )
        .unwrap();
        assert!(!settings_view(&state, false).stale);
        let host = FakeHost::running();
        let events = Recorder::default();
        settings_save_impl(&state, &host, &events, with_clip("Ctrl+K"), false, false).unwrap();
        let text = config_text(&state);
        assert!(text.contains("# a note of mine"), "{text}");
        assert!(text.contains("clip = \"Ctrl+K\""), "{text}");
    }

    #[test]
    fn settings_saved_with_every_key_changed_can_be_saved_again() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost::running();
        let events = Recorder::default();
        // What is written must read back as the settings in use, or the next
        // save would be refused as changed by hand.
        let mut config = Config {
            library_dir: Some(temp.path().join("Clips é")),
            feedback_sound: false,
            ..Config::default()
        };
        config.hotkeys.clip = "Ctrl+Shift+F10".into();
        config.screenshots.clipboard = !config.screenshots.clipboard;
        config.detection.exclude = vec!["obs64.exe".into(), "Jeu é.exe".into()];
        config.profile = ProfileOverrides {
            auto_buffer: Some(false),
            buffer_seconds: Some(45),
            fps: Some(120),
            bitrate_mbps: Some(Bitrate::Mbps(80)),
            codec: Some(Codec::H264),
            mic: Some(false),
            ..config.profile
        };
        let (view, _moved) =
            settings_save_impl(&state, &host, &events, config.clone(), false, false).unwrap();
        assert!(!view.stale);
        config.feedback_sound = true;
        let (view, none) =
            settings_save_impl(&state, &host, &events, config.clone(), false, false).unwrap();
        assert!(none.is_none());
        assert_eq!(view.config, Some(config));
    }

    /// `state`, with a `config.toml` that holds `text`, read.
    fn read_config(state: &AppState, text: &str) {
        fs::create_dir_all(&state.paths.dir).unwrap();
        fs::write(state.paths.config_file(), text).unwrap();
        *lock(&state.config) = load_config(&state.paths).map_err(|e| e.to_string());
        assert!(lock(&state.config).is_ok());
    }

    fn in_folder(root: &Path) -> Config {
        Config {
            library_dir: Some(root.to_path_buf()),
            ..Config::default()
        }
    }

    #[test]
    fn the_library_follows_from_where_its_index_is() {
        let temp = tempfile::tempdir().unwrap();
        let (a, b) = (temp.path().join("A"), temp.path().join("B"));
        fs::create_dir_all(&a).unwrap();
        let state = state_with_library(temp.path(), &a);
        // The settings say B, but the index could not follow them then (a
        // folder that could not be created, a move in progress): still on A.
        read_config(&state, &format!("library_dir = '{}'\n", b.display()));
        let host = FakeHost::running();
        let events = Recorder::default();

        // A, where the index is: nothing to follow.
        let (_, relocation) =
            settings_save_impl(&state, &host, &events, in_folder(&a), false, false).unwrap();
        assert!(relocation.is_none());
        // B again: this time the index follows.
        let (_, relocation) =
            settings_save_impl(&state, &host, &events, in_folder(&b), false, false).unwrap();
        assert_eq!(relocation.unwrap().root, b);
    }

    #[test]
    fn other_settings_are_saved_while_the_index_has_not_followed_yet() {
        let temp = tempfile::tempdir().unwrap();
        let (a, b) = (temp.path().join("A"), temp.path().join("B"));
        fs::create_dir_all(&a).unwrap();
        let state = state_with_library(temp.path(), &a);
        read_config(&state, &format!("library_dir = '{}'\n", a.display()));
        let host = FakeHost::running();
        let events = Recorder::default();
        let (_, relocation) =
            settings_save_impl(&state, &host, &events, in_folder(&b), false, true).unwrap();
        let relocation = relocation.unwrap();
        // The move is going on: the index is still on A, the settings on B.
        let mut same_folder = in_folder(&b);
        same_folder.feedback_sound = false;
        let (_, none) =
            settings_save_impl(&state, &host, &events, same_folder, false, false).unwrap();
        assert!(none.is_none());
        let error =
            settings_save_impl(&state, &host, &events, in_folder(&a), false, false).unwrap_err();
        assert_eq!(error, move_in_progress());
        drop(relocation);
    }

    #[test]
    fn the_windows_are_told_when_the_new_folder_is_missing() {
        let temp = tempfile::tempdir().unwrap();
        let old_root = temp.path().join("A");
        write_png(&old_root.join("Jeu").join("a.png"));
        let state = state_with_library(temp.path(), &old_root);
        // Unplugged between the save and the end of the move, say.
        let gone = temp.path().join("Débranché");
        let events = Recorder::default();
        let relocation = Relocation::begin(&state, gone, false).unwrap();
        relocate_impl(&state, relocation, &events).unwrap();
        let sent = events.payloads(LIBRARY_CHANGED);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["reset"], true);
        assert_eq!(sent[0]["root_missing"], true);
        assert_eq!(indexed(&state).len(), 1, "nothing removed");
    }

    #[test]
    fn a_new_library_folder_is_created_and_handed_over() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let host = FakeHost::running();
        let events = Recorder::default();
        let new_root = temp.path().join("Nouveau").join("Clips");
        let config = Config {
            library_dir: Some(new_root.clone()),
            ..Config::default()
        };
        let (view, relocation) =
            settings_save_impl(&state, &host, &events, config.clone(), false, true).unwrap();
        assert!(new_root.is_dir());
        assert_eq!(view.library_dir, new_root.display().to_string());
        let relocation = relocation.unwrap();
        assert_eq!(relocation.root, new_root);
        assert!(relocation.move_files);
        assert!(state.is_moving());

        // Another folder while it moves: refused, nothing written.
        let other = Config {
            library_dir: Some(temp.path().join("Autre")),
            ..Config::default()
        };
        let before = config_text(&state);
        let error = settings_save_impl(&state, &host, &events, other, false, false).unwrap_err();
        assert_eq!(error, move_in_progress());
        assert_eq!(config_text(&state), before);
        // Other settings meanwhile: saved.
        let mut same_folder = config;
        same_folder.feedback_sound = false;
        let (_, none) =
            settings_save_impl(&state, &host, &events, same_folder, false, false).unwrap();
        assert!(none.is_none());

        drop(relocation);
        assert!(!state.is_moving());
    }

    #[test]
    fn a_folder_that_cannot_be_created_saves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        let file = temp.path().join("file.txt");
        fs::write(&file, "x").unwrap();
        let config = Config {
            library_dir: Some(file.join("Clips")),
            ..Config::default()
        };
        let host = FakeHost::running();
        let events = Recorder::default();
        let error = settings_save_impl(&state, &host, &events, config, false, false).unwrap_err();
        assert!(error.starts_with("Couldn't create the folder "), "{error}");
        assert_eq!(config_text(&state), MINE);
        // Created only once the engine took the settings, which it then
        // gets back.
        assert_eq!(host.log(), ["apply Alt+F10", "apply Alt+F10"]);
        assert!(!state.is_moving());
    }

    #[test]
    fn a_broken_config_is_reset_and_kept_aside() {
        let temp = tempfile::tempdir().unwrap();
        let broken = "[profile]\nfsp = 60\n";
        let state = state_with_config(temp.path(), broken);
        let view = settings_view(&state, false);
        assert_eq!(view.config, None);
        assert!(view.error.as_deref().unwrap().contains("fsp"), "{view:?}");
        assert_eq!(
            view.library_dir,
            clipper_core::library::default_library_dir()
                .unwrap()
                .display()
                .to_string()
        );

        let host = FakeHost::default();
        let events = Recorder::default();
        let (view, relocation) = settings_reset_impl(&state, &host, &events).unwrap();
        assert!(relocation.is_none(), "already in the default folder");
        assert_eq!(view.error, None);
        // The defaults, with the theme chosen as at a first launch.
        let mut expected = Config::default();
        expected.ui.theme = Theme::first_launch(crate::icons::apps_are_dark());
        assert_eq!(view.config, Some(expected.clone()));
        let backups = || -> Vec<(String, String)> {
            let mut found: Vec<(String, String)> = fs::read_dir(&state.paths.dir)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| {
                    path.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .starts_with("config.toml.bak-")
                })
                .map(|path| {
                    let name = path.file_name().unwrap().to_string_lossy().into_owned();
                    (name, fs::read_to_string(&path).unwrap())
                })
                .collect();
            found.sort();
            found
        };
        let first = backups();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].1, broken);
        let stamp = first[0].0.trim_start_matches("config.toml.bak-");
        assert!(
            stamp.len() == 15 && stamp.as_bytes()[8] == b'-',
            "YYYYMMDD-HHMMSS: {stamp}"
        );
        // The model, but for the theme chosen.
        let chosen = match expected.ui.theme {
            Theme::CaptuwuredDark => "theme = \"captuwured-dark\"",
            _ => "theme = \"captuwured-light\"",
        };
        assert_eq!(
            config_text(&state),
            clipper_core::config::DEFAULT_CONFIG.replacen("theme = \"auto\"", chosen, 1)
        );
        assert_eq!(host.log(), ["apply Alt+F10", "start Alt+F10"]);
        assert_eq!(events.names(), [CONFIG_CHANGED]);

        // A second reset (within the same second, say) keeps the first backup.
        settings_reset_impl(&state, &host, &events).unwrap();
        let second = backups();
        assert_eq!(second.len(), 2);
        assert!(second.contains(&first[0]), "{second:?}");
    }

    #[test]
    fn a_config_fixed_by_hand_is_read_again_and_started() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), "[profile]\nfsp = 60\n");
        let host = FakeHost::default();
        let events = Recorder::default();

        // Still broken: the view says why, nothing else happens.
        let Reloaded {
            view,
            relocation,
            refused,
            library_problem,
        } = settings_reload_impl(&state, &host, &events);
        assert!(library_problem.is_none());
        assert!(relocation.is_none());
        assert!(refused.is_none());
        assert_eq!(view.config, None);
        assert!(view.error.as_deref().unwrap().contains("fsp"), "{view:?}");
        assert!(host.log().is_empty(), "{:?}", host.log());
        assert!(events.names().is_empty());

        // Fixed in the editor: the state, the engine and the windows take it;
        // the file is left as the user wrote it.
        let fixed = "# mine\n[profile]\nfps = 30\n[hotkeys]\nclip = \"Ctrl+K\"\n";
        fs::write(state.paths.config_file(), fixed).unwrap();
        let Reloaded {
            view,
            relocation,
            refused,
            library_problem,
        } = settings_reload_impl(&state, &host, &events);
        assert!(library_problem.is_none());
        assert!(relocation.is_none(), "same default folder");
        assert!(refused.is_none());
        assert_eq!(view.error, None);
        let config = view.config.unwrap();
        assert_eq!(config.profile.fps, Some(30));
        assert_eq!(*lock(&state.config), Ok(config.clone()));
        assert_eq!(host.log(), ["apply Ctrl+K", "start Ctrl+K"]);
        assert_eq!(
            events.payloads(CONFIG_CHANGED),
            [serde_json::to_value(&config).unwrap()]
        );
        assert_eq!(config_text(&state), fixed);
    }

    #[test]
    fn a_config_read_again_that_the_engine_refuses_says_so() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), "feedback_sound = \n");
        let host = FakeHost {
            refuse: true,
            ..FakeHost::running()
        };
        let events = Recorder::default();
        let new_root = temp.path().join("Clips relus");
        fs::write(
            state.paths.config_file(),
            format!(
                "library_dir = '{}'\n[hotkeys]\nclip = \"Ctrl+K\"\n",
                new_root.display()
            ),
        )
        .unwrap();
        let reloaded = settings_reload_impl(&state, &host, &events);
        let error = reloaded.refused.unwrap();
        assert!(
            error.starts_with("config.toml was read again, but the engine didn't take it: "),
            "{error}"
        );
        // The state follows the file, as after a reset, and so does the
        // library, refused or not.
        assert!(lock(&state.config).is_ok());
        assert_eq!(events.names(), [CONFIG_CHANGED]);
        let relocation = reloaded.relocation.unwrap();
        assert_eq!(relocation.root, new_root);
        assert!(!relocation.move_files, "the files are never moved");
        assert!(new_root.is_dir());
    }

    #[test]
    fn a_config_read_again_with_another_folder_moves_the_index() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), "feedback_sound = \n");
        let host = FakeHost::default();
        let events = Recorder::default();
        let new_root = temp.path().join("Ailleurs");
        fs::write(
            state.paths.config_file(),
            format!("library_dir = '{}'\n", new_root.display()),
        )
        .unwrap();
        let reloaded = settings_reload_impl(&state, &host, &events);
        assert!(reloaded.refused.is_none());
        assert_eq!(reloaded.view.library_dir, new_root.display().to_string());
        let relocation = reloaded.relocation.unwrap();
        assert_eq!(relocation.root, new_root);
        assert!(!relocation.move_files);
        assert!(state.is_moving(), "no rescan until the index follows");
        assert_eq!(host.log(), ["apply Alt+F10", "start Alt+F10"]);
        drop(relocation);
        assert!(!state.is_moving());
    }

    #[test]
    fn a_failed_write_gives_the_old_settings_and_autostart_back() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_config(temp.path(), MINE);
        // `config.toml` cannot be written: the name of its temporary file
        // is taken by a folder.
        fs::create_dir_all(state.paths.dir.join("config.toml.part")).unwrap();
        let host = FakeHost::running();
        let events = Recorder::default();
        let error = settings_save_impl(&state, &host, &events, with_clip("Ctrl+K"), true, false)
            .unwrap_err();
        assert!(error.starts_with("The settings weren't saved: "), "{error}");
        assert_eq!(
            host.log(),
            [
                "apply Ctrl+K",
                "autostart true",
                "apply Alt+F10",
                "autostart false"
            ]
        );
        assert!(!host.autostart());
        assert_eq!(*lock(&state.config), Ok(Config::default()));
        assert!(events.names().is_empty());
    }

    #[test]
    fn without_a_move_the_old_files_stay_listed_and_the_new_folder_is_indexed() {
        let temp = tempfile::tempdir().unwrap();
        let old_root = temp.path().join("A");
        let new_root = temp.path().join("B");
        write_png(&old_root.join("Jeu").join("a.png"));
        write_png(&new_root.join("Autre").join("b.png"));
        let state = state_with_library(temp.path(), &old_root);
        let a = indexed(&state).remove(0);

        let events = Recorder::default();
        let relocation = Relocation::begin(&state, new_root.clone(), false).unwrap();
        relocate_impl(&state, relocation, &events).unwrap();

        assert!(a.path.is_file(), "the file stayed in A");
        let items = indexed(&state);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0], a, "A's file is still listed, same row");
        assert_eq!(items[1].game, "Autre");
        assert!(items[1].path.starts_with(&new_root));
        assert_eq!(
            state.with_library(|library| library.root().to_path_buf()),
            Ok(new_root)
        );
        assert_eq!(events.names(), [LIBRARY_CHANGED]);
        assert_eq!(events.payloads(LIBRARY_CHANGED)[0]["reset"], true);
        assert_eq!(events.payloads(LIBRARY_CHANGED)[0]["root_missing"], false);
        assert!(!state.is_moving());
    }

    #[test]
    fn with_a_move_the_files_keep_their_rows_and_progress_is_told() {
        let temp = tempfile::tempdir().unwrap();
        let old_root = temp.path().join("A");
        let new_root = temp.path().join("B");
        write_png(&old_root.join("Jeu").join("a.png"));
        write_png(&old_root.join("Jeu").join("b.png"));
        let state = state_with_library(temp.path(), &old_root);
        let before = indexed(&state);
        let ids: Vec<i64> = before.iter().map(|item| item.id).collect();

        let rescans = std::sync::atomic::AtomicU32::new(0);
        let events = Recorder {
            on_send: Some(Box::new(|event: &str| {
                if event != LIBRARY_MOVE_PROGRESS {
                    return;
                }
                // The library window opened meanwhile: its rescan must not
                // drop the rows of the files in transit.
                let report = library_rescan_impl(&state, &Recorder::default()).unwrap();
                assert!(report.skipped);
                assert!(report.report.is_empty());
                let now: Vec<i64> = indexed(&state).iter().map(|item| item.id).collect();
                assert_eq!(now, ids);
                rescans.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            })),
            ..Recorder::default()
        };
        let relocation = Relocation::begin(&state, new_root.clone(), true).unwrap();
        relocate_impl(&state, relocation, &events).unwrap();
        assert_eq!(rescans.load(std::sync::atomic::Ordering::SeqCst), 2);

        assert_eq!(
            events.names(),
            [
                LIBRARY_MOVE_PROGRESS,
                LIBRARY_MOVE_PROGRESS,
                LIBRARY_MOVE_DONE,
                LIBRARY_CHANGED
            ]
        );
        let progress = events.payloads(LIBRARY_MOVE_PROGRESS);
        assert_eq!(progress[0]["done"], 1);
        assert_eq!(progress[1]["done"], 2);
        assert_eq!(progress[1]["total"], 2);
        let done = &events.payloads(LIBRARY_MOVE_DONE)[0];
        assert_eq!(done["moved"].as_array().unwrap().len(), 2);
        assert_eq!(done["failed"], serde_json::json!([]));

        let after = indexed(&state);
        let moved: Vec<(i64, PathBuf)> = after.iter().map(|i| (i.id, i.path.clone())).collect();
        assert_eq!(
            moved,
            [
                (ids[0], new_root.join("Jeu").join("a.png")),
                (ids[1], new_root.join("Jeu").join("b.png"))
            ]
        );
        assert!(after.iter().all(|item: &MediaItem| item.path.is_file()));
        assert!(before.iter().all(|item| !item.path.exists()));
        assert!(!state.is_moving());
    }

    #[test]
    fn the_buffer_estimate_follows_the_bitrate_and_the_length() {
        let profile = ProfileOverrides {
            codec: Some(Codec::Hevc),
            buffer_seconds: Some(120),
            bitrate_mbps: Some(Bitrate::Mbps(50)),
            ..ProfileOverrides::default()
        };
        let bytes = buffer_estimate_impl(&profile, None, (3440, 1440));
        assert!(bytes.abs_diff(750_000_000) <= 7_500_000, "{bytes}");
        // The game's own length wins.
        let game = ProfileOverrides {
            buffer_seconds: Some(60),
            ..ProfileOverrides::default()
        };
        let bytes = buffer_estimate_impl(&profile, Some(&game), (3440, 1440));
        assert!(bytes.abs_diff(375_000_000) <= 3_750_000, "{bytes}");
    }

    #[test]
    fn a_hotkey_used_twice_is_named() {
        let hotkeys = HotkeyConfig {
            clip: "Alt+F10".into(),
            screenshot: "Alt+F10".into(),
            ..HotkeyConfig::default()
        };
        let error = hotkeys_check_impl(&hotkeys).unwrap_err();
        assert!(
            error.contains("toggle_buffer") || error.contains("screenshot"),
            "{error}"
        );
        assert_eq!(hotkeys_check_impl(&HotkeyConfig::default()), Ok(()));
        // The enlarged screenshot hotkeys are checked with the others.
        let hotkeys = HotkeyConfig {
            hotsample_x3: "Alt+F9".into(),
            ..HotkeyConfig::default()
        };
        let error = hotkeys_check_impl(&hotkeys).unwrap_err();
        assert!(
            error.contains("hotsample_x3") && error.contains("toggle_buffer"),
            "{error}"
        );
        let hotkeys = HotkeyConfig {
            hotsample_x4: "Alt+F2".into(),
            ..HotkeyConfig::default()
        };
        let error = hotkeys_check_impl(&hotkeys).unwrap_err();
        assert!(
            error.contains("hotsample_x4") && error.contains("hotsample_x2"),
            "{error}"
        );
        // Left empty: no hotkey, which only these three may be.
        let none = HotkeyConfig {
            hotsample_x2: String::new(),
            hotsample_x3: String::new(),
            hotsample_x4: String::new(),
            ..HotkeyConfig::default()
        };
        assert_eq!(hotkeys_check_impl(&none), Ok(()));
        let no_clip = HotkeyConfig {
            clip: String::new(),
            ..none
        };
        assert!(hotkeys_check_impl(&no_clip).unwrap_err().contains("clip"));
    }

    #[test]
    fn a_profile_added_from_a_full_path_keeps_the_file_name() {
        let temp = tempfile::tempdir().unwrap();
        let paths = ConfigPaths {
            dir: temp.path().join("config"),
        };
        let profile = profile_add_impl(
            &paths,
            r"C:\Games\StarCitizen\LIVE\Bin64\StarCitizen.exe",
            Some("Star Citizen"),
        )
        .unwrap();
        assert_eq!(profile.exe, "StarCitizen.exe");
        assert_eq!(profile.name.as_deref(), Some("Star Citizen"));
        assert!(profile.file.is_file());
        let again = profile_add_impl(&paths, "starcitizen.exe", None).unwrap_err();
        assert!(again.starts_with("The profile wasn't created: "), "{again}");
        let view = profiles_list_impl(&paths);
        assert_eq!(view.profiles, [profile]);
        assert!(view.warnings.is_empty());
    }

    #[test]
    fn a_profile_is_saved_to_its_own_file_whatever_the_front_says() {
        let temp = tempfile::tempdir().unwrap();
        let paths = ConfigPaths {
            dir: temp.path().join("config"),
        };
        let added = profile_add_impl(&paths, "Game.exe", None).unwrap();
        let elsewhere = temp.path().join("elsewhere.toml");
        let edited = GameProfile {
            name: Some("Le Jeu".into()),
            overrides: ProfileOverrides {
                fps: Some(120),
                ..ProfileOverrides::default()
            },
            file: elsewhere.clone(),
            ..added.clone()
        };
        let saved = profile_save_impl(&paths, edited).unwrap();
        assert_eq!(saved.file, added.file);
        assert_eq!(saved.overrides.fps, Some(120));
        assert_eq!(saved.name.as_deref(), Some("Le Jeu"));
        assert!(!elsewhere.exists());

        let unknown = GameProfile {
            exe: "Other.exe".into(),
            ..saved.clone()
        };
        let error = profile_save_impl(&paths, unknown).unwrap_err();
        assert_eq!(error, "No profile for Other.exe");
        let invalid = GameProfile {
            overrides: ProfileOverrides {
                fps: Some(0),
                ..ProfileOverrides::default()
            },
            ..saved
        };
        let error = profile_save_impl(&paths, invalid).unwrap_err();
        assert!(error.contains("fps"), "{error}");
    }

    #[test]
    fn a_deleted_profile_goes_to_the_bin() {
        let temp = tempfile::tempdir().unwrap();
        let paths = ConfigPaths {
            dir: temp.path().join("config"),
        };
        let added = profile_add_impl(&paths, "Game.exe", None).unwrap();
        let given = RefCell::new(Vec::new());
        let recycle = |files: &[PathBuf]| -> Result<RecycleReport, LibraryError> {
            given.borrow_mut().extend_from_slice(files);
            for file in files {
                fs::remove_file(file).unwrap();
            }
            Ok(RecycleReport {
                recycled: files.to_vec(),
                ..RecycleReport::default()
            })
        };
        profile_delete_impl(&paths, "GAME.EXE", &recycle).unwrap();
        assert_eq!(*given.borrow(), [added.file]);
        assert!(profiles_list_impl(&paths).profiles.is_empty());

        let keep = |files: &[PathBuf]| -> Result<RecycleReport, LibraryError> {
            Ok(RecycleReport {
                kept: vec![(files[0].clone(), "access denied".into())],
                ..RecycleReport::default()
            })
        };
        profile_add_impl(&paths, "Game.exe", None).unwrap();
        let error = profile_delete_impl(&paths, "Game.exe", &keep).unwrap_err();
        assert_eq!(error, "The profile wasn't deleted: access denied");
        crate::i18n::set_language("fr");
        assert_eq!(
            titled(&tr("error.profile.not_deleted", &[]), "access denied"),
            "Le profil n'a pas été supprimé : access denied"
        );
        assert_eq!(
            config_stale(),
            "config.toml a été modifié en dehors de l'application : cliquez sur Recharger"
        );
        let error = profile_delete_impl(&paths, "None.exe", &keep).unwrap_err();
        assert_eq!(error, "Aucun profil pour None.exe");
    }
}
