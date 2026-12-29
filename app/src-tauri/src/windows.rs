//! The window of the app, `main`, created on demand and destroyed when
//! closed: WebView2 is released, the app then only lives in the
//! notification area. Its page shows one [`Page`] at a time (library,
//! games, editor, settings); what used to open a window of its own shows
//! `main` and sends it [`APP_NAVIGATE`].

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, Window, WindowEvent};

use crate::commands::{Events, send};
use crate::host::notify;
use crate::protocol::ThumbPool;
use crate::state::{AppState, lock};
use crate::status::Toast;

/// A page of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    Library,
    /// The tiles of the games.
    Games,
    /// The evenings of play.
    Sessions,
    /// As it is (its clip kept), else empty; `editor_open` shows it on a
    /// clip.
    Editor,
    Settings,
    /// Add-ons: those installed, the store (a tab of the page).
    Addons,
}

/// What the window is created with.
#[derive(Debug, PartialEq)]
pub(crate) struct WindowSpec {
    /// Tauri label, the one of `capabilities/default.json`.
    pub label: &'static str,
    /// Page of the front (`app/<page>`).
    pub page: &'static str,
    pub size: (f64, f64),
    pub min_size: (f64, f64),
    /// The title bar of Windows; without it, the page draws its own (logo,
    /// buttons, drag), and the window keeps its edges, shadow and snapping.
    pub decorations: bool,
}

/// The window of the app (its minimum is the one the editor needs). Its
/// size shrinks to fit a smaller screen ([`fitted_size`]).
pub(crate) const MAIN: WindowSpec = WindowSpec {
    label: "main",
    page: "index.html",
    size: (1440.0, 900.0),
    min_size: (960.0, 600.0),
    decorations: false,
};

/// Share of the work area (the screen less the taskbar) the window may
/// take at most when it opens.
const MAX_SHARE_OF_SCREEN: f64 = 0.92;

/// The size the window opens at: `spec.size`, shrunk to fit `work_area`
/// (logical pixels, `None`: unknown), never below `spec.min_size`.
pub(crate) fn fitted_size(spec: &WindowSpec, work_area: Option<(f64, f64)>) -> (f64, f64) {
    let Some((width, height)) = work_area else {
        return spec.size;
    };
    let fit = |wanted: f64, room: f64, min: f64| (wanted.min(room * MAX_SHARE_OF_SCREEN)).max(min);
    (
        fit(spec.size.0, width, spec.min_size.0),
        fit(spec.size.1, height, spec.min_size.1),
    )
}

/// The work area of the primary screen in logical pixels (where a new
/// window opens).
fn primary_work_area(app: &AppHandle) -> Option<(f64, f64)> {
    let monitor = app.primary_monitor().ok()??;
    let scale = monitor.scale_factor();
    let area = monitor.work_area().size;
    Some((f64::from(area.width) / scale, f64::from(area.height) / scale))
}

/// Name of the event that asks the window to show a page ([`Navigate`]).
pub const APP_NAVIGATE: &str = "app-navigate";

/// Payload of [`APP_NAVIGATE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Navigate {
    pub page: Page,
}

/// `page` is the one to show: kept for a page that is not listening yet
/// (a window just created takes it once, `app_pending_page`), and sent.
pub(crate) fn navigate(state: &AppState, events: &dyn Events, page: Page) {
    *lock(&state.pending_page) = Some(page);
    send(events, APP_NAVIGATE, &Navigate { page });
}

/// For the page when it mounts: the page asked before it listened, once.
pub(crate) fn app_pending_page_impl(state: &AppState) -> Option<Page> {
    lock(&state.pending_page).take()
}
/// The hotkeys the picker of the settings page suspends. A `true` from the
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

/// One window is created at a time: two calls in a row find the window of
/// the first one instead of failing on a label already taken.
static OPENING: Mutex<()> = Mutex::new(());

/// Shows the window: the existing one is shown, restored and focused; else
/// it is created (its page starts on the library, or on what `open` asked).
///
/// Not from a callback of the UI thread (menu, tray icon, window event):
/// creating a WebView2 window there deadlocks. Those use [`show_later`] and
/// [`open_later`].
pub fn show(app: &AppHandle) -> tauri::Result<()> {
    let _opening = lock(&OPENING);
    if let Some(window) = app.get_webview_window(MAIN.label) {
        window.show()?;
        window.unminimize()?;
        return window.set_focus();
    }
    // Before its page can ask anything.
    PICKER.window_opened();
    let (width, height) = fitted_size(&MAIN, primary_work_area(app));
    // Closing it destroys it: the default of Tauri, nothing keeps it hidden.
    let window = WebviewWindowBuilder::new(app, MAIN.label, WebviewUrl::App(MAIN.page.into()))
        .title(crate::i18n::app_name())
        .inner_size(width, height)
        .min_inner_size(MAIN.min_size.0, MAIN.min_size.1)
        .center()
        .decorations(MAIN.decorations)
        .shadow(true)
        .build()?;
    crate::icons::set_window_icon(&window);
    Ok(())
}

/// The window takes the name of the app again (« Anti-UwU » changed).
pub fn retitle(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN.label)
        && let Err(e) = window.set_title(crate::i18n::app_name())
    {
        tracing::warn!("window title not set: {e}");
    }
}

/// Shows the window on `page`.
pub fn open(app: &AppHandle, page: Page) -> tauri::Result<()> {
    if let Some(state) = app.try_state::<AppState>() {
        // Before the window exists: a page created now takes it.
        *lock(&state.pending_page) = Some(page);
    }
    show(app)?;
    if let Some(state) = app.try_state::<AppState>() {
        navigate(&state, app, page);
    }
    Ok(())
}

/// [`open`] (or [`show`], `None`), whose failure (WebView2 missing or
/// broken…) is not the end of the app: it goes to the log and to a toast,
/// the engine and the notification area go on.
pub fn open_or_report(app: &AppHandle, page: Option<Page>) {
    let opened = match page {
        Some(page) => open(app, page),
        None => show(app),
    };
    if let Err(e) = opened {
        tracing::error!("window not opened: {e}");
        notify(
            app,
            Toast::error(crate::commands::titled(
                &crate::i18n::tr("error.window_not_opened", &[]),
                e,
            )),
        );
    }
}

/// [`open_or_report`] on `page` from a thread of its own, for the callbacks
/// of the UI thread.
pub fn open_later(app: &AppHandle, page: Page) {
    let app = app.clone();
    crate::spawn("clipper-app-window", move || {
        open_or_report(&app, Some(page))
    });
}

/// [`show`] from a thread of its own (left click on the tray icon, a second
/// start of the app): the window as it is, on its page.
pub fn show_later(app: &AppHandle) {
    let app = app.clone();
    crate::spawn("clipper-app-window", move || open_or_report(&app, None));
}

/// Window events of the app. The window destroyed: the thumbnails still
/// queued are not made, what the library was to select is forgotten, the
/// editing session closes (its proxy being made stops, its temporary files
/// are deleted; an export goes on), and the hotkeys the picker of the
/// settings may have released are registered again (safety net, whatever
/// the page did).
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if !matches!(event, WindowEvent::Destroyed) || window.label() != MAIN.label {
        return;
    }
    if let Some(pool) = window.try_state::<ThumbPool>() {
        pool.cancel_pending();
    }
    // At once: a `true` still on its way is dropped from now on.
    PICKER.window_destroyed();
    let app = window.app_handle().clone();
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    crate::commands::library::library_window_closed(&state);
    lock(&state.pending_page).take();
    // Read now: an editor opened again before the thread runs keeps what it
    // asked for.
    let generation = crate::editor::generation(&state);
    // It waits for the proxy and the engine, deletes files: not on the UI
    // thread.
    crate::spawn("clipper-app-window-closed", move || {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        crate::editor::window_closed_since(&state, generation);
        if let Err(e) = PICKER.lift(|suspended| state.host.suspend_hotkeys(suspended)) {
            // The engine also says so in an event: a toast.
            tracing::warn!("hotkeys not registered again: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_window() {
        assert_eq!(
            MAIN,
            WindowSpec {
                label: "main",
                page: "index.html",
                size: (1440.0, 900.0),
                min_size: (960.0, 600.0),
                decorations: false,
            }
        );
    }

    #[test]
    fn the_window_fits_a_smaller_screen_but_not_below_its_minimum() {
        // A 1920×1080 screen at 100 %: room enough.
        assert_eq!(fitted_size(&MAIN, Some((1920.0, 1032.0))), (1440.0, 900.0));
        // 1920×1080 at 125 % (1536×864 logical, less the taskbar).
        let (w, h) = fitted_size(&MAIN, Some((1536.0, 816.0)));
        assert!((w - 1536.0 * MAX_SHARE_OF_SCREEN).abs() < 1e-9, "{w}");
        assert!((h - 816.0 * MAX_SHARE_OF_SCREEN).abs() < 1e-9, "{h}");
        // A tiny screen: the minimum.
        assert_eq!(fitted_size(&MAIN, Some((800.0, 500.0))), MAIN.min_size);
        // Screen unknown: the size asked.
        assert_eq!(fitted_size(&MAIN, None), MAIN.size);
    }

    #[test]
    fn the_front_names_the_pages_in_snake_case() {
        let pages: Vec<Page> =
            serde_json::from_str(r#"["library", "games", "editor", "settings", "addons"]"#)
                .unwrap();
        assert_eq!(
            pages,
            [
                Page::Library,
                Page::Games,
                Page::Editor,
                Page::Settings,
                Page::Addons
            ]
        );
        assert_eq!(
            serde_json::to_value(Navigate { page: Page::Games }).unwrap(),
            serde_json::json!({ "page": "games" })
        );
    }

    #[test]
    fn a_page_asked_is_sent_and_kept_once_for_a_page_not_listening_yet() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::for_tests(dir.path(), Err("no library".into()));
        let events = crate::commands::testing::Recorder::default();
        navigate(&state, &events, Page::Settings);
        assert_eq!(events.names(), [APP_NAVIGATE]);
        assert_eq!(events.payloads(APP_NAVIGATE)[0]["page"], "settings");
        assert_eq!(app_pending_page_impl(&state), Some(Page::Settings));
        assert_eq!(app_pending_page_impl(&state), None);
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
    fn the_window_is_the_one_of_the_capabilities() {
        let capabilities: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(capabilities["windows"], serde_json::json!([MAIN.label]));
    }

    /// The window draws its own title bar: its buttons and the drag of the
    /// bar (a double click maximizes) need these.
    #[test]
    fn the_page_may_move_and_close_its_window() {
        let shared: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        let permissions = shared["permissions"].as_array().unwrap();
        for permission in [
            "core:window:allow-minimize",
            "core:window:allow-toggle-maximize",
            "core:window:allow-internal-toggle-maximize",
            "core:window:allow-is-maximized",
            // The preview of an evening waits, silent, while it is.
            "core:window:allow-is-minimized",
            "core:window:allow-start-dragging",
            "core:window:allow-close",
        ] {
            assert!(
                permissions.contains(&serde_json::json!(permission)),
                "{permission}"
            );
        }
    }
}
