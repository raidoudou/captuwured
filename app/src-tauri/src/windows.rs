//! The windows of the app, created on demand and destroyed when closed:
//! WebView2 is released, the app then only lives in the notification area.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent};

use crate::host::notify;
use crate::protocol::ThumbPool;
use crate::state::{AppState, lock};
use crate::status::Toast;

/// A window of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    Library,
    Settings,
    /// One at most: « Éditer » on another clip shows it again
    /// (`editor_open`).
    Editor,
}

/// What a window is created with.
#[derive(Debug, PartialEq)]
pub(crate) struct WindowSpec {
    /// Tauri label, the one of `capabilities/default.json`.
    pub label: &'static str,
    /// Page of the front (`app/<page>`).
    pub page: &'static str,
    pub title: &'static str,
    pub size: (f64, f64),
    pub min_size: (f64, f64),
}

impl WindowKind {
    pub(crate) fn spec(self) -> WindowSpec {
        match self {
            WindowKind::Library => WindowSpec {
                label: "library",
                page: "library.html",
                title: "Raidtech Clipper — Bibliothèque",
                size: (1280.0, 800.0),
                min_size: (800.0, 500.0),
            },
            WindowKind::Settings => WindowSpec {
                label: "settings",
                page: "settings.html",
                title: "Raidtech Clipper — Réglages",
                size: (960.0, 720.0),
                min_size: (720.0, 520.0),
            },
            WindowKind::Editor => WindowSpec {
                label: "editor",
                page: "editor.html",
                title: "Raidtech Clipper — Éditeur",
                size: (1280.0, 820.0),
                min_size: (960.0, 600.0),
            },
        }
    }
}

/// The hotkeys the picker of the settings window suspends. A `true` from the
/// page may still be on its way when the window is destroyed: it must never
/// land after the `false` of [`on_window_event`], or the hotkeys would stay
/// suspended with no window. So the window is marked gone at once (on the
/// UI thread, without waiting), and both sides call the engine in turn: a
/// `true` that comes after the mark is dropped, one already passing it is
/// followed by the `false`.
pub(crate) struct PickerSuspension {
    window_open: AtomicBool,
    order: Mutex<()>,
}

impl PickerSuspension {
    pub(crate) const fn new() -> Self {
        PickerSuspension {
            window_open: AtomicBool::new(false),
            order: Mutex::new(()),
        }
    }

    pub(crate) fn window_opened(&self) {
        self.window_open.store(true, Ordering::SeqCst);
    }

    /// From the `Destroyed` event, before [`Self::lift`]: from now on a
    /// `true` is dropped.
    pub(crate) fn window_destroyed(&self) {
        self.window_open.store(false, Ordering::SeqCst);
    }

    /// What the page asks (`hotkeys_suspend`); `suspend` calls the engine.
    pub(crate) fn request(
        &self,
        suspended: bool,
        suspend: impl FnOnce(bool) -> Result<(), String>,
    ) -> Result<(), String> {
        let _order = lock(&self.order);
        if suspended && !self.window_open.load(Ordering::SeqCst) {
            tracing::info!("hotkeys not suspended: the settings window is gone");
            return Ok(());
        }
        suspend(suspended)
    }

    /// The hotkeys registered again once the window is gone, after any
    /// request already on its way. Waits for the engine: not on the UI
    /// thread.
    pub(crate) fn lift(
        &self,
        suspend: impl FnOnce(bool) -> Result<(), String>,
    ) -> Result<(), String> {
        let _order = lock(&self.order);
        suspend(false)
    }
}

/// The one of the app.
pub(crate) static PICKER: PickerSuspension = PickerSuspension::new();

/// One window is created at a time: two clicks in a row find the window of
/// the first one instead of failing on a label already taken.
static OPENING: Mutex<()> = Mutex::new(());

/// Shows the `kind` window: the existing one is shown, restored and
/// focused; else it is created.
///
/// Not from a callback of the UI thread (menu, tray icon, window event):
/// creating a WebView2 window there deadlocks. Those use [`open_later`].
pub fn open(app: &AppHandle, kind: WindowKind) -> tauri::Result<()> {
    let spec = kind.spec();
    let _opening = lock(&OPENING);
    if let Some(window) = app.get_webview_window(spec.label) {
        window.show()?;
        window.unminimize()?;
        return window.set_focus();
    }
    // Before its page can ask anything.
    if kind == WindowKind::Settings {
        PICKER.window_opened();
    }
    // Closing it destroys it: the default of Tauri, nothing keeps it hidden.
    WebviewWindowBuilder::new(app, spec.label, WebviewUrl::App(spec.page.into()))
        .title(spec.title)
        .inner_size(spec.size.0, spec.size.1)
        .min_inner_size(spec.min_size.0, spec.min_size.1)
        .build()?;
    Ok(())
}

/// [`open`], whose failure (WebView2 missing or broken…) is not the end of
/// the app: it goes to the log and to a toast, the engine and the
/// notification area go on.
pub fn open_or_report(app: &AppHandle, kind: WindowKind) {
    if let Err(e) = open(app, kind) {
        tracing::error!("window {} not opened: {e}", kind.spec().label);
        notify(
            app,
            Toast::error(format!("La fenêtre n'a pas pu être ouverte : {e}")),
        );
    }
}

/// [`open_or_report`] from a thread of its own, for the callbacks of the
/// UI thread.
pub fn open_later(app: &AppHandle, kind: WindowKind) {
    let app = app.clone();
    crate::spawn("clipper-app-window", move || open_or_report(&app, kind));
}

/// Window events of the app. The library window destroyed: its thumbnails
/// still queued are not made. The settings window destroyed: the hotkeys
/// its picker may have released are registered again (safety net, whatever
/// the page did). The editor window destroyed: its session closes (its proxy
/// being made stops, its temporary files are deleted); an export goes on.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if !matches!(event, WindowEvent::Destroyed) {
        return;
    }
    if window.label() == WindowKind::Library.spec().label {
        if let Some(pool) = window.try_state::<ThumbPool>() {
            pool.cancel_pending();
        }
        if let Some(state) = window.try_state::<AppState>() {
            crate::commands::library::library_window_closed(&state);
        }
        return;
    }
    if window.label() == WindowKind::Editor.spec().label {
        let app = window.app_handle().clone();
        // Read now: an editor opened again before the thread runs keeps
        // what it asked for.
        let Some(generation) = app
            .try_state::<AppState>()
            .map(|state| crate::editor::generation(&state))
        else {
            return;
        };
        // It waits for the proxy to stop and deletes files: not on the UI
        // thread.
        crate::spawn("clipper-app-editor-close", move || {
            if let Some(state) = app.try_state::<AppState>() {
                crate::editor::window_closed_since(&state, generation);
            }
        });
        return;
    }
    if window.label() != WindowKind::Settings.spec().label {
        return;
    }
    // At once: a `true` still on its way is dropped from now on.
    PICKER.window_destroyed();
    let app = window.app_handle().clone();
    // It waits for the engine: not on the UI thread.
    crate::spawn("clipper-app-hotkeys", move || {
        if let Some(state) = app.try_state::<AppState>()
            && let Err(e) = PICKER.lift(|suspended| state.host.suspend_hotkeys(suspended))
        {
            // The engine also says so in an event: a toast.
            tracing::warn!("hotkeys not registered again: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_window() {
        assert_eq!(
            WindowKind::Library.spec(),
            WindowSpec {
                label: "library",
                page: "library.html",
                title: "Raidtech Clipper — Bibliothèque",
                size: (1280.0, 800.0),
                min_size: (800.0, 500.0),
            }
        );
    }

    #[test]
    fn the_settings_window() {
        assert_eq!(
            WindowKind::Settings.spec(),
            WindowSpec {
                label: "settings",
                page: "settings.html",
                title: "Raidtech Clipper — Réglages",
                size: (960.0, 720.0),
                min_size: (720.0, 520.0),
            }
        );
    }

    #[test]
    fn the_editor_window() {
        assert_eq!(
            WindowKind::Editor.spec(),
            WindowSpec {
                label: "editor",
                page: "editor.html",
                title: "Raidtech Clipper — Éditeur",
                size: (1280.0, 820.0),
                min_size: (960.0, 600.0),
            }
        );
    }

    #[test]
    fn the_csp_lets_the_editor_play_media() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = conf["app"]["security"]["csp"].as_str().unwrap();
        let directive = |name: &str| -> Vec<&str> {
            csp.split(';')
                .map(str::trim)
                .find_map(|directive| directive.strip_prefix(name))
                .unwrap_or_else(|| panic!("no {name} in the CSP"))
                .split_whitespace()
                .collect()
        };
        assert_eq!(directive("media-src "), ["'self'", "http://edit.localhost"]);
        let images = directive("img-src ");
        assert!(images.contains(&"http://edit.localhost"), "{images:?}");
        assert!(images.contains(&"http://thumb.localhost"), "{images:?}");
    }

    type Log = std::sync::Arc<Mutex<Vec<bool>>>;

    /// What the engine was asked, in order.
    fn recorder() -> (Log, impl Fn(bool) -> Result<(), String> + Clone) {
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        let sink = log.clone();
        (log, move |suspended| {
            lock(&sink).push(suspended);
            Ok(())
        })
    }

    #[test]
    fn the_picker_suspends_while_the_window_is_open() {
        let picker = PickerSuspension::new();
        let (log, suspend) = recorder();
        picker.window_opened();
        picker.request(true, suspend.clone()).unwrap();
        picker.request(false, suspend).unwrap();
        assert_eq!(*lock(&log), [true, false]);
    }

    #[test]
    fn a_suspension_arriving_after_the_window_is_gone_is_dropped() {
        let picker = PickerSuspension::new();
        let (log, suspend) = recorder();
        picker.window_opened();
        picker.window_destroyed();
        picker.lift(suspend.clone()).unwrap();
        // The `true` sent just before the window closed lands now.
        picker.request(true, suspend.clone()).unwrap();
        // A `false` still goes through.
        picker.request(false, suspend).unwrap();
        assert_eq!(*lock(&log), [false, false]);
    }

    #[test]
    fn a_suspension_already_on_its_way_is_followed_by_the_lift() {
        use std::sync::mpsc;
        use std::time::Duration;

        static PICKER_UNDER_TEST: PickerSuspension = PickerSuspension::new();
        let (log, suspend) = recorder();
        PICKER_UNDER_TEST.window_opened();
        let (entered, wait_entered) = mpsc::channel();
        let slow = {
            let suspend = suspend.clone();
            move |suspended| {
                entered.send(()).unwrap();
                // The engine takes its time; the window closes meanwhile.
                std::thread::sleep(Duration::from_millis(100));
                suspend(suspended)
            }
        };
        let page = std::thread::spawn(move || PICKER_UNDER_TEST.request(true, slow));
        wait_entered.recv().unwrap();
        PICKER_UNDER_TEST.window_destroyed();
        PICKER_UNDER_TEST.lift(suspend).unwrap();
        page.join().unwrap().unwrap();
        assert_eq!(*lock(&log), [true, false], "the lift comes last");
    }

    #[test]
    fn the_windows_are_those_of_the_capabilities() {
        let capabilities: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(
            capabilities["windows"],
            serde_json::json!([
                WindowKind::Library.spec().label,
                WindowKind::Settings.spec().label,
                WindowKind::Editor.spec().label
            ])
        );
    }

    /// The editor closes itself (« Fermer »); the other windows may not.
    #[test]
    fn only_the_editor_may_close_itself() {
        let shared: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert!(
            !shared["permissions"]
                .as_array()
                .unwrap()
                .contains(&serde_json::json!("core:window:allow-close"))
        );
        let editor: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/editor.json")).unwrap();
        assert_eq!(
            editor["windows"],
            serde_json::json!([WindowKind::Editor.spec().label])
        );
        assert_eq!(
            editor["permissions"],
            serde_json::json!(["core:window:allow-close"])
        );
    }
}
