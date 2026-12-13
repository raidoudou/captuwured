//! Raidtech Clipper app: one Tauri process that lives in the notification
//! area, owns the capture engine ([`host`]), tells clips and screenshots
//! with toasts, and opens the library and settings windows on demand
//! ([`windows`]). With no window open, only the engine works.

pub mod commands;
pub mod host;
pub mod logging;
pub mod protocol;
pub mod state;
pub mod status;
pub mod tray;
pub mod windows;

use std::sync::Mutex;

use ::windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use ::windows::core::HSTRING;
use clipper_core::config::{ConfigPaths, load_config};
use clipper_library::{Library, Thumbnailer, default_thumbs_dir};
use tauri::{AppHandle, Emitter, Manager, RunEvent};

use host::{EngineHost, notify};
use state::{AppState, LIBRARY_CHANGED, LibraryChange, library_root, library_unavailable, lock};
use status::Toast;
use windows::WindowKind;

/// Argument of the launch at Windows startup: no window is opened.
pub const AUTOSTART_ARG: &str = "--autostart";

/// Title of the message box of an app that cannot start.
const FATAL_TITLE: &str = "Raidtech Clipper ne peut pas démarrer";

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
    // SAFETY: both strings are valid, NUL-terminated HSTRINGs that outlive
    // the call; no owner window.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            &HSTRING::from(FATAL_TITLE),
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
/// been fixed by hand) and the engine started with it. Off the UI thread.
pub(crate) fn restart_engine(app: &AppHandle) {
    let app = app.clone();
    spawn("clipper-app-restart", move || {
        let state = app.state::<AppState>();
        // Not in the middle of a save or a reset of the settings.
        let _saving = lock(&state.saving);
        let config = load_config(&state.paths).map_err(|e| e.to_string());
        // Released before the host is called (lock order of `state`).
        *lock(&state.config) = config.clone();
        match config {
            Ok(config) => {
                // The settings window shows what was read.
                if let Err(e) = app.emit(commands::CONFIG_CHANGED, &config) {
                    tracing::warn!("{} not sent: {e}", commands::CONFIG_CHANGED);
                }
                state.host.start(&app, config, state.paths.clone());
            }
            Err(message) => state.host.fail(&app, message),
        }
    });
}

/// What the app does once, when Tauri is ready. `Err`: it cannot run at
/// all, with what to tell the user. What only takes a part of the app away
/// (the index, a window, the engine) is told in a toast instead and the
/// rest goes on.
fn setup(app: &AppHandle) -> Result<(), String> {
    logging::init();
    tracing::info!("Raidtech Clipper {} starting", env!("CARGO_PKG_VERSION"));
    clipper_core::init().map_err(|e| format!("FFmpeg : {e}"))?;
    let autostart = is_autostart(std::env::args());

    let paths = ConfigPaths::default_dir().map_err(|e| format!("Dossier des réglages : {e}"))?;
    let config = load_config(&paths).map_err(|e| e.to_string());
    let root = library_root(config.as_ref().ok())
        .map_err(|e| format!("Dossier de la bibliothèque : {e}"))?;
    // Locked by another program, unreadable folder…: no index, but clips
    // are still recorded and saved.
    let library =
        Library::open(&paths.dir.join("library.db"), root).map_err(|e| library_unavailable(&e));
    let library_error = library.as_ref().err().cloned();
    let thumbs_dir = default_thumbs_dir().map_err(|e| format!("Dossier des miniatures : {e}"))?;
    app.manage(AppState {
        paths: paths.clone(),
        config: Mutex::new(config.clone()),
        host: EngineHost::default(),
        library: Mutex::new(library),
        thumbs: Thumbnailer::new(thumbs_dir),
        moving: Default::default(),
        saving: Default::default(),
    });
    app.manage(protocol::ThumbPool::default());
    let state = app.state::<AppState>();

    tray::create(app, &state.host.status(), &state.host.hotkeys())
        .map_err(|e| format!("Zone de notification : {e}"))?;
    if let Some(message) = &library_error {
        tracing::error!("{message}");
        notify(app, Toast::error(message.clone()));
    }
    match config {
        Ok(config) => state.host.start(app, config, paths),
        Err(message) => {
            // The app stays, the library works; the settings window tells
            // what to fix.
            state.host.fail(app, message);
            windows::open_or_report(app, WindowKind::Settings);
        }
    }

    if library_error.is_none() {
        // Files added, moved or deleted while the app was not running.
        let rescan_app = app.clone();
        spawn("clipper-app-rescan", move || {
            match rescan_app.state::<AppState>().rescan_and_tidy() {
                Ok(report) => {
                    tracing::info!(
                        "library rescan: {} added, {} updated, {} removed",
                        report.added.len(),
                        report.updated.len(),
                        report.removed.len()
                    );
                    if let Err(e) = rescan_app.emit(LIBRARY_CHANGED, LibraryChange::reset()) {
                        tracing::warn!("{LIBRARY_CHANGED} not sent: {e}");
                    }
                }
                Err(message) => tracing::warn!("library rescan: {message}"),
            }
        });
    }

    if !autostart {
        windows::open_or_report(app, WindowKind::Library);
    }
    Ok(())
}

/// Runs the app until it exits.
pub fn run() {
    let built = tauri::Builder::default()
        // First: a second instance ends here, before anything else starts.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !is_autostart(&args) {
                windows::open_later(app, WindowKind::Library);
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
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, protocol::handle)
        .invoke_handler(tauri::generate_handler![
            commands::library::library_list,
            commands::library::library_games,
            commands::library::library_rename,
            commands::library::library_delete,
            commands::library::library_reveal,
            commands::library::library_open,
            commands::library::library_rescan,
            commands::settings::settings_get,
            commands::settings::settings_save,
            commands::settings::settings_reset,
            commands::settings::settings_reload,
            commands::settings::buffer_estimate,
            commands::settings::open_config_file,
            commands::settings::profiles_list,
            commands::settings::profile_add,
            commands::settings::profile_save,
            commands::settings::profile_delete,
            commands::settings::hotkeys_check,
            commands::engine::hotkeys_suspend,
            commands::engine::engine_request,
            commands::engine::engine_status,
            commands::engine::open_window,
        ])
        .on_window_event(windows::on_window_event)
        .setup(|app| {
            if let Err(message) = setup(app.handle()) {
                fatal(&message);
            }
            Ok(())
        })
        .build(tauri::generate_context!());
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
                state.host.shutdown();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
