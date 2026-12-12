//! The windows of the app, created on demand and destroyed when closed:
//! WebView2 is released, the app then only lives in the notification area.
//! The editor (Plan 5) will be one more [`WindowKind`].

use std::sync::Mutex;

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
        }
    }
}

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
/// the page did).
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if !matches!(event, WindowEvent::Destroyed) {
        return;
    }
    if window.label() == WindowKind::Library.spec().label {
        if let Some(pool) = window.try_state::<ThumbPool>() {
            pool.cancel_pending();
        }
        return;
    }
    if window.label() != WindowKind::Settings.spec().label {
        return;
    }
    let app = window.app_handle().clone();
    // It waits for the engine: not on the UI thread.
    crate::spawn("clipper-app-hotkeys", move || {
        if let Some(state) = app.try_state::<AppState>()
            && let Err(e) = state.host.suspend_hotkeys(false)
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
    fn the_windows_are_those_of_the_capabilities() {
        let capabilities: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(
            capabilities["windows"],
            serde_json::json!([
                WindowKind::Library.spec().label,
                WindowKind::Settings.spec().label
            ])
        );
    }
}
