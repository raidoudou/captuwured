//! Raidtech Clipper app: one Tauri process that lives in the notification
//! area, owns the capture engine ([`host`]), tells clips and screenshots
//! with toasts, and opens the library and settings windows on demand
//! ([`windows`]). With no window open, only the engine works.

pub mod host;
pub mod logging;
pub mod state;
pub mod status;
pub mod tray;
pub mod windows;

use std::error::Error;
use std::sync::Mutex;

use clipper_core::config::{ConfigPaths, load_config};
use clipper_library::{Library, Thumbnailer, default_thumbs_dir};
use tauri::{AppHandle, Emitter, Manager, RunEvent};

use host::EngineHost;
use state::{AppState, LIBRARY_CHANGED, LibraryChange, library_root};
use windows::WindowKind;

/// Argument of the launch at Windows startup: no window is opened.
pub const AUTOSTART_ARG: &str = "--autostart";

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

/// What the app does once, when Tauri is ready. An error ends the app.
fn setup(app: &AppHandle) -> Result<(), Box<dyn Error>> {
    logging::init();
    tracing::info!("Raidtech Clipper {} starting", env!("CARGO_PKG_VERSION"));
    clipper_core::init()?;
    let autostart = is_autostart(std::env::args());

    let paths = ConfigPaths::default_dir()?;
    let config = load_config(&paths).map_err(|e| e.to_string());
    let root = library_root(config.as_ref().ok())?;
    let library = Library::open(&paths.dir.join("library.db"), root)?;
    let thumbs = Thumbnailer::new(default_thumbs_dir()?);
    app.manage(AppState {
        paths: paths.clone(),
        config: Mutex::new(config.clone()),
        host: EngineHost::default(),
        library: Mutex::new(library),
        thumbs,
    });
    let state = app.state::<AppState>();

    tray::create(app, &state.host.status(), &state.hotkeys())?;
    match config {
        Ok(config) => state.host.start(app, config, paths),
        Err(message) => {
            // The app stays, the library works; the settings window tells
            // what to fix.
            state.host.fail(app, message);
            windows::open(app, WindowKind::Settings)?;
        }
    }

    // Files added, moved or deleted while the app was not running.
    let rescan_app = app.clone();
    spawn("clipper-app-rescan", move || {
        match rescan_app.state::<AppState>().rescan() {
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
            Err(e) => tracing::warn!("library rescan: {e}"),
        }
    });

    if !autostart {
        windows::open(app, WindowKind::Library)?;
    }
    Ok(())
}

/// Runs the app until it exits.
pub fn run() {
    let app = tauri::Builder::default()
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
        .on_window_event(windows::on_window_event)
        .setup(|app| setup(app.handle()))
        .build(tauri::generate_context!())
        .expect("error while building the Tauri application");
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
