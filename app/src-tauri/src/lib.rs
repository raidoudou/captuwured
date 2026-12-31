//! Captuwured app: one Tauri process that lives in the notification
//! area, owns the capture engine ([`host`]), tells clips and screenshots
//! with toasts, and opens the library, settings and editor windows on demand
//! ([`windows`]). With no window open, only the engine works.

pub mod addons;
pub mod commands;
pub mod covers;
pub mod edit_protocol;
pub mod editor;
pub mod exe_icons;
pub mod exports;
// No French literal left in the code (the catalogs hold it).
#[cfg(test)]
mod french_guard;
pub mod host;
pub mod i18n;
pub mod icons;
pub mod logging;
pub mod plays;
pub mod protocol;
pub mod recap;
pub mod remote;
pub mod shares;
pub mod shortcuts;
pub mod state;
pub mod status;
pub mod toasts;
pub mod tray;
pub mod windows;
pub(crate) mod words;
pub mod youtube;

use std::sync::Mutex;

use ::windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use ::windows::core::HSTRING;
use clipper_core::config::{ConfigPaths, load_config};
use clipper_library::{Library, Thumbnailer, default_thumbs_dir};
use tauri::{AppHandle, Emitter, Manager, RunEvent};

use commands::titled;
use host::{EngineHost, notify};
use state::{AppState, LIBRARY_CHANGED, LibraryChange, library_root, library_unavailable};
use status::Toast;
use windows::Page;

/// Argument of the launch at Windows startup: no window is opened.
pub const AUTOSTART_ARG: &str = "--autostart";

/// How long an export cancelled when the app exits is waited for.
const EXPORT_STOP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// How long the shares are waited for when the app exits (an upload that
/// is cut goes on at the next launch).
const SHARES_STOP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// Whether `args` are those of a launch at Windows startup.
fn is_autostart<S: AsRef<str>>(args: impl IntoIterator<Item = S>) -> bool {
    args.into_iter().any(|arg| arg.as_ref() == AUTOSTART_ARG)
}

/// Runs `work` on a thread named `name`. A thread that cannot be spawned
/// goes to the log.
pub(crate) fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(work) {
        tracing::error!("thread {name} not started: {e}");
    }
}

/// The app cannot run at all: the executable has no console, so the
/// reason is shown in a message box (it waits for the user), then the
/// process ends.
fn fatal(message: &str) -> ! {
    tracing::error!("cannot start: {message}");
    let title = i18n::tr("fatal.title", &[]);
    // SAFETY: both strings are valid, NUL-terminated HSTRINGs that outlive
    // the call; no owner window.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from(title),
            MB_OK | MB_ICONERROR,
        );
    }
    std::process::exit(1);
}

/// The Quitter entry of the menu: the engine finishes what it is writing,
/// then the app exits. Off the UI thread, which stays responsive meanwhile.
pub(crate) fn quit(app: &AppHandle) {
    let app = app.clone();
    spawn("clipper-app-quit", move || {
        if let Some(state) = app.try_state::<AppState>() {
            state.host.shutdown();
        }
        app.exit(0);
    });
}

/// The « Redémarrer le moteur » entry of the menu, offered while the
/// engine is stopped on an error: `config.toml` is read again (it may have
/// been fixed by hand), the engine started with it and the library follows
/// its folder, as « Recharger » of the settings window does. Off the UI
/// thread.
pub(crate) fn restart_engine(app: &AppHandle) {
    let app = app.clone();
    spawn("clipper-app-restart", move || {
        commands::settings::reload_and_restart(&app)
    });
}

/// What the app does once, when Tauri is ready. `Err`: it cannot run at
/// all, with what to tell the user. What only takes a part of the app away
/// (the index, a window, the engine) is told in a toast instead and the
/// rest goes on.
fn setup(app: &AppHandle) -> Result<(), String> {
    // Before anything opens a file in the app's folders (the log is in one
    // of them): those of the app's former name take the new one.
    let migrated = clipper_core::app_dirs::migrate_legacy_dirs();
    logging::init();
    tracing::info!("Captuwured {} starting", env!("CARGO_PKG_VERSION"));
    log_migration(&migrated);
    // Nothing is created in the new settings folder while the old one
    // could not be taken over. Told in the language of Windows: the
    // settings are not read.
    if migration_blocked(&migrated) {
        i18n::apply(clipper_core::config::LANGUAGE_SYSTEM, false);
        return Err(i18n::tr("fatal.legacy_settings", &[]));
    }
    let autostart = is_autostart(std::env::args());

    let paths = ConfigPaths::default_dir().map_err(|e| {
        i18n::apply(clipper_core::config::LANGUAGE_SYSTEM, false);
        titled(&i18n::tr("fatal.settings_folder", &[]), e)
    })?;
    // A theme not chosen yet (first launch) is chosen now, once.
    let config = load_config(&paths)
        .map(|config| commands::settings::first_theme(&paths, config))
        .map_err(|e| e.to_string());
    // Before anything is shown: the language packs (by hand, then of the
    // add-ons), then the language of the settings (that of Windows when
    // they cannot be read).
    let addon_store = clipper_addons::AddonStore::new(addons::addons_dir(&paths));
    i18n::init(
        &paths.dir.join(i18n::PACKS_DIR),
        &addons::addon_language_packs(&addon_store),
    );
    let language = config
        .as_ref()
        .map_or(clipper_core::config::LANGUAGE_SYSTEM, |c| c.ui.language.as_str());
    i18n::apply(language, config.as_ref().is_ok_and(|c| c.ui.anti_uwu));
    tracing::info!(
        "language {} (setting \"{language}\", Windows {:?})",
        i18n::language(),
        i18n::windows_ui_language()
    );
    // After the language: its failure is told in it.
    clipper_core::init().map_err(|e| titled("FFmpeg", e))?;
    let root = library_root(config.as_ref().ok())
        .map_err(|e| titled(&i18n::tr("fatal.library_folder", &[]), e))?;
    // Set by hand in config.toml (the settings window refuses it): the
    // uninstaller's « delete app data » leaves the clips, but the user should
    // move them.
    if commands::settings::is_reserved(&root, &commands::settings::app_dirs(&paths.dir)) {
        tracing::warn!(
            "the library folder {} is inside a folder of the app; choose another one",
            root.display()
        );
    }
    // Locked by another program, unreadable folder…: no index, but clips
    // are still recorded and saved.
    let library =
        Library::open(&paths.dir.join("library.db"), root).map_err(|e| library_unavailable(&e));
    let library_error = library.as_ref().err().cloned();
    let thumbs_dir =
        default_thumbs_dir().map_err(|e| titled(&i18n::tr("fatal.thumbnails_folder", &[]), e))?;
    let editor_dir = editor::default_editor_dir()
        .map_err(|e| titled(&i18n::tr("fatal.editor_folder", &[]), e))?;
    // What an editor that was not closed (crash, power cut) left behind.
    editor::clean_leftovers(&editor_dir);
    // The evenings made to be shared: kept until now for a paste to come.
    let recap_dir = editor_dir.with_file_name("recap");
    editor::clean_leftovers(&recap_dir);
    let shares_dir = shares::default_shares_dir()
        .map_err(|e| titled(&i18n::tr("fatal.shares_folder", &[]), e))?;
    // Only what can be read again: a temporary folder will do.
    let addons_cache_dir = addons::default_cache_dir().unwrap_or_else(|e| {
        tracing::warn!("add-on cache: {e}");
        std::env::temp_dir().join("captuwured-addons-cache")
    });
    app.manage(AppState {
        paths: paths.clone(),
        config: Mutex::new(config.clone()),
        host: EngineHost::default(),
        library: Mutex::new(library),
        thumbs: Thumbnailer::new(thumbs_dir),
        moving: Default::default(),
        saving: Default::default(),
        editor: Default::default(),
        editor_dir,
        recap_dir,
        recap: Default::default(),
        exports: Default::default(),
        shares: shares::ShareQueue::new(shares_dir),
        deleted: Default::default(),
        library_select: Default::default(),
        session_select: Default::default(),
        cleaning: Default::default(),
        plays: Default::default(),
        teller: Default::default(),
        remote: Default::default(),
        pending_page: Default::default(),
        youtube: youtube::Connection::built_in(),
        addons: addon_store,
        addons_cache: addons_cache_dir,
    });
    app.manage(protocol::ThumbPool::default());
    app.manage(edit_protocol::EditPool::default());
    app.manage(toasts::Toasts::default());
    let state = app.state::<AppState>();

    tray::create(app, &state.host.status(), &state.host.hotkeys())
        .map_err(|e| titled(&i18n::tr("fatal.tray", &[]), e))?;
    // The icons in the theme of the app (the tray already is): the windows
    // to come take it as they open, the shortcuts now.
    icons::follow(app);
    if let Some(message) = &library_error {
        tracing::error!("{message}");
        notify(app, Toast::error(message.clone()));
    }
    // A theme add-on that is gone: the theme of a first launch, said once.
    // A style add-on gone or made for another contract: Windows 11, said
    // once.
    let (theme_left, style_dropped) =
        commands::addons::settle_looks(&state, app, icons::apps_are_dark());
    if let Some(name) = theme_left {
        icons::follow(app);
        notify(app, commands::addons::theme_fallback_toast(&name));
    }
    if let Some(id) = style_dropped {
        let name = state
            .addons
            .get(&id)
            .map_or_else(|| id.clone(), |addon| commands::addons::name_of(&addon.manifest));
        notify(app, Toast::info(i18n::tr("addons.style_fallback", &[("name", &name)])));
    }
    let config = state::lock(&state.config).clone();
    commands::addons::start(app);
    commands::update::start(app);
    plays::start(app);
    // Before the engine: its first state is told.
    remote::start(app);
    let config_ok = config.is_ok();
    match config {
        Ok(config) => state.host.start(app, config, paths),
        // The app stays, the library works; the settings page tells what
        // to fix (startup_page).
        Err(message) => state.host.fail(app, message),
    }

    if library_error.is_none() {
        // Files added, moved or deleted while the app was not running.
        let rescan_app = app.clone();
        spawn("clipper-app-rescan", move || {
            // Not while the library moves to another folder (a « Redémarrer
            // le moteur » right after the start): the rows of the files in
            // transit would be dropped. The move ends with its own rescan.
            match rescan_app.state::<AppState>().rescan_unless_moving() {
                Ok(Some(report)) => {
                    tracing::info!(
                        "library rescan: {} added, {} updated, {} removed",
                        report.added.len(),
                        report.updated.len(),
                        report.removed.len()
                    );
                    let change = LibraryChange::reset(Some(&report));
                    if let Err(e) = rescan_app.emit(LIBRARY_CHANGED, change) {
                        tracing::warn!("{LIBRARY_CHANGED} not sent: {e}");
                    }
                }
                Ok(None) => tracing::info!("library rescan: left to the move in progress"),
                Err(message) => tracing::warn!("library rescan: {message}"),
            }
        });
    }

    // The shares left open by the last run go on; without an index there
    // is none.
    state.shares.start(std::sync::Arc::new(app.clone()));

    if let Some(page) = startup_page(autostart, config_ok) {
        windows::open_or_report(app, Some(page));
    }
    Ok(())
}

/// What the move of the folders of the app's former name did, in the log.
fn log_migration(migrated: &clipper_core::app_dirs::LegacyMigration) {
    use clipper_core::app_dirs::DirMigration;
    for done in migrated.results() {
        match done {
            DirMigration::Moved { .. } => tracing::info!("app folder: {done}"),
            DirMigration::BothExist { .. }
            | DirMigration::Installed { .. }
            | DirMigration::Failed { .. } => tracing::warn!("app folder: {done}"),
        }
    }
}

/// Whether the app must not start after the move of the old folders: the
/// settings folder of the former name is still there and was not taken
/// over (its folder in use, by that app still running most likely; a new,
/// empty one would hide it for good). The user is told `fatal.legacy_settings`.
/// A cache folder that stays behind only goes to the log.
fn migration_blocked(migrated: &clipper_core::app_dirs::LegacyMigration) -> bool {
    migrated.settings_left_behind()
}

/// The page the window opens on at start: the settings when `config.toml`
/// cannot be read (they tell what to fix), even at an automatic start;
/// else the library, or no window at an automatic start.
fn startup_page(autostart: bool, config_ok: bool) -> Option<Page> {
    match (config_ok, autostart) {
        (false, _) => Some(Page::Settings),
        (true, false) => Some(Page::Library),
        (true, true) => None,
    }
}

/// What runs stops when the app exits, in this order (the link of the other
/// devices before all: no order comes any more):
/// 1. the shares are told first: a copy cut from now on stays where it was
///    and is not asked again;
/// 2. the exports are cancelled, so that they stop while the engine stops
///    (an export cancelled deletes its `.part`);
/// 3. the shares stop (the upload that runs is cut) and are waited for;
/// 4. the engine finishes its files;
///    then the play in progress is written;
/// 5. the exports are waited for, and take nothing any more.
///
/// A share whose copy or upload is cut stays open: it goes on at the next
/// launch. `false`: something was still running after its timeout (the
/// process ends anyway).
pub(crate) fn stop_work(state: &AppState) -> bool {
    state.remote.stop();
    state.shares.closing();
    state.exports.cancel_all();
    let shares = state.shares.stop(SHARES_STOP_TIMEOUT);
    state.host.shutdown();
    state.plays.stopped(
        state,
        state.host.sessions_config().play_time,
        &plays::Moment::now(),
    );
    let exports = state.exports.stop(EXPORT_STOP_TIMEOUT);
    shares && exports
}

/// The context of the app. Its default window icon would be the largest
/// image of `icon.ico`: the tile of the .exe and of the installer, which
/// is theirs only. Windows (and the tray) show the bare mark instead.
fn context() -> tauri::Context {
    let mut context = tauri::generate_context!();
    context.set_default_window_icon(Some(icons::default_window()));
    context
}

/// Runs the app until it exits.
pub fn run() {
    let built = tauri::Builder::default()
        // First: a second instance ends here, before anything else starts.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !is_autostart(&args) {
                windows::show_later(app);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(AUTOSTART_ARG)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(commands::update::PendingUpdate::default())
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, protocol::handle)
        .register_asynchronous_uri_scheme_protocol(edit_protocol::SCHEME, edit_protocol::handle)
        .invoke_handler(tauri::generate_handler![
            commands::update::app_update_get,
            commands::update::app_update_check,
            commands::update::app_update_install,
            commands::library::library_list,
            commands::library::library_games,
            commands::library::library_rename,
            commands::library::library_set_favourite,
            commands::library::library_delete,
            commands::library::library_undelete,
            commands::library::library_copy_files,
            commands::library::library_assign_game,
            commands::library::library_game_tiles,
            commands::sessions::sessions_list,
            commands::sessions::session_get,
            commands::sessions::period_recap,
            commands::cleaning::cleaning_find,
            commands::cleaning::cleaning_stop,
            commands::cleaning::cleaning_remove,
            commands::sessions::plays_erase,
            commands::sessions::session_show,
            commands::sessions::session_pending,
            commands::sessions::session_picture_copy,
            commands::sessions::session_picture_save,
            commands::recap::session_recap_set,
            commands::recap::recap_extract,
            commands::recap::recap_sound,
            commands::recap::recap_voices,
            commands::recap::recap_start,
            commands::recap::recap_frame,
            commands::recap::recap_finish,
            commands::recap::recap_cancel,
            commands::recap::recap_copy,
            commands::recap::recap_save,
            commands::library::library_set_cover,
            commands::library::library_clear_cover,
            commands::library::library_reveal,
            commands::library::library_reveal_path,
            commands::library::library_export_image,
            commands::library::library_open,
            commands::library::library_rescan,
            commands::settings::settings_get,
            commands::settings::settings_save,
            commands::settings::settings_reset,
            commands::settings::settings_reload,
            commands::settings::buffer_estimate,
            commands::settings::open_config_file,
            commands::settings::diagnostic_copy,
            commands::settings::profiles_list,
            commands::settings::profile_add,
            commands::settings::profile_save,
            commands::settings::profile_delete,
            commands::settings::hotkeys_check,
            commands::settings::language_get,
            commands::addons::addons_installed,
            commands::addons::addons_store,
            commands::addons::addon_install,
            commands::addons::addons_update_all,
            commands::addons::addon_remove,
            commands::addons::addon_inspect_file,
            commands::addons::addon_install_file,
            commands::addons::addon_theme_tokens,
            commands::addons::addons_themes,
            commands::addons::addons_styles,
            commands::addons::addon_style_css,
            commands::addons::style_broken,
            commands::engine::hotkeys_suspend,
            commands::engine::engine_request,
            commands::engine::engine_status,
            commands::engine::running_programs,
            commands::audio::audio_devices,
            commands::audio::audio_output_allow,
            commands::engine::open_window,
            commands::engine::app_pending_page,
            commands::editor::editor_open,
            commands::editor::editor_pending,
            commands::editor::editor_leave,
            commands::editor::editor_load,
            commands::editor::editor_save,
            commands::editor::editor_reset,
            commands::editor::editor_plan,
            commands::editor::editor_import_preset,
            commands::editor::editor_save_preset,
            commands::editor::editor_delete_preset,
            commands::editor::editor_proxy,
            commands::editor::editor_export,
            commands::editor::editor_export_cancel,
            commands::editor::editor_pause_buffer,
            commands::editor::editor_overlay_put,
            commands::editor::looks_list,
            commands::editor::look_save,
            commands::editor::look_import,
            commands::editor::look_delete,
            commands::editor::look_file_delete,
            commands::editor::overlay_image_add,
            commands::editor::overlay_image_read,
            commands::editor::image_editor_load,
            commands::editor::image_editor_save,
            commands::editor::image_editor_reset,
            commands::editor::image_editor_preview,
            commands::editor::image_editor_export,
            commands::library::library_show,
            commands::library::library_pending_select,
            commands::share::share_start,
            commands::share::editor_share,
            commands::share::share_cancel,
            commands::share::share_retry,
            commands::share::shares_list,
            commands::share::shares_clear,
            commands::share::share_copy_link,
            commands::share::share_start_many,
            commands::share::share_batch_copy_next,
            commands::share::share_batch_album,
            commands::share::share_destinations,
            commands::share::share_settings,
            commands::share::share_set_secret,
            commands::share::share_test_fireshare,
            commands::share::share_preview_sxcu,
            commands::share::share_import_sxcu,
            commands::share::share_remove_uploader,
            commands::share::share_accept_public,
            commands::youtube::youtube_status,
            commands::youtube::youtube_connect,
            commands::youtube::youtube_cancel,
            commands::youtube::youtube_disconnect,
            commands::youtube::youtube_draft,
            commands::youtube::youtube_send,
            commands::youtube::youtube_link,
            commands::toast::toast_list,
            commands::toast::toast_dismiss,
            commands::toast::toast_layout,
        ])
        .on_window_event(windows::on_window_event)
        .setup(|app| {
            if let Err(message) = setup(app.handle()) {
                fatal(&message);
            }
            Ok(())
        })
        .build(context());
    let app = match built {
        Ok(app) => app,
        Err(e) => fatal(&e.to_string()),
    };
    app.run(|app, event| match event {
        // The last window was closed (no exit code): the app stays in the
        // notification area.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        // Whatever the way out, the engine finishes its files.
        RunEvent::Exit => {
            if let Some(state) = app.try_state::<AppState>() {
                stop_work(&state);
                // The session of the editor (its proxy cancelled, its
                // temporary folder deleted): not left to the next launch.
                editor::window_closed(&state);
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use clipper_core::app_dirs::{DirMigration, LegacyMigration};
    use std::path::PathBuf;

    fn failed() -> DirMigration {
        DirMigration::Failed {
            from: PathBuf::from(r"C:\x\Raidtech Clipper"),
            to: PathBuf::from(r"C:\x\Captuwured"),
            error: "in use".into(),
        }
    }

    #[test]
    fn settings_not_taken_over_stop_the_start() {
        let migrated = LegacyMigration {
            roaming: Some(failed()),
            local: None,
        };
        assert!(migration_blocked(&migrated));
        assert_eq!(
            i18n::tr("fatal.legacy_settings", &[]),
            "Close Raidtech Clipper, then start Captuwured again: its settings could not be carried over."
        );
        i18n::set_language("fr");
        assert_eq!(
            i18n::tr("fatal.legacy_settings", &[]),
            "Fermez Raidtech Clipper, puis relancez Captuwured : ses réglages n'ont pas pu être repris."
        );
    }

    #[test]
    fn caches_left_behind_do_not_stop_the_start() {
        let local_only = LegacyMigration {
            roaming: None,
            local: Some(failed()),
        };
        assert!(!migration_blocked(&local_only));
        let installed = LegacyMigration {
            roaming: Some(DirMigration::Moved {
                from: PathBuf::from("a"),
                to: PathBuf::from("b"),
            }),
            local: Some(DirMigration::Installed {
                legacy: PathBuf::from("c"),
            }),
        };
        assert!(!migration_blocked(&installed));
        assert!(!migration_blocked(&LegacyMigration::default()));
    }

    #[test]
    fn a_broken_config_opens_on_the_settings() {
        assert_eq!(startup_page(false, false), Some(Page::Settings));
        assert_eq!(startup_page(true, false), Some(Page::Settings));
        assert_eq!(startup_page(false, true), Some(Page::Library));
        assert_eq!(startup_page(true, true), None);
    }

    #[test]
    fn the_autostart_argument_is_recognized_among_others() {
        assert!(is_autostart(["app.exe", "--autostart"]));
        assert!(is_autostart(vec![
            "app.exe".to_string(),
            "--autostart".to_string()
        ]));
        assert!(!is_autostart(["app.exe"]));
        assert!(!is_autostart(["app.exe", "--autostarted"]));
    }
}
