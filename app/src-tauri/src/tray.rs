//! The notification-area icon: its tooltip tells the state of the engine,
//! its menu opens the windows and asks the engine for a clip, a screenshot
//! or the buffer. A left click shows the window as it was.

use clipper_core::config::{HotkeyConfig, Style};
use clipper_core::engine::EngineAction;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::host::notify;
use crate::i18n::tr;
use crate::state::AppState;
use crate::status::{EngineStatus, Toast, tray_tooltip};
use crate::windows::{self, Page};

pub(crate) const TRAY_ID: &str = "main";

const ID_LIBRARY: &str = "library";
const ID_CLIP: &str = "clip";
const ID_SCREENSHOT: &str = "screenshot";
const ID_TOGGLE: &str = "toggle";
const ID_RESTART: &str = "restart";
const ID_STYLE_RESET: &str = "style-reset";
const ID_SETTINGS: &str = "settings";
const ID_QUIT: &str = "quit";

/// The menu entries, whose text follows the state, the hotkeys and the
/// language. Managed by Tauri for [`refresh`].
struct TrayItems {
    menu: Menu<tauri::Wry>,
    library: MenuItem<tauri::Wry>,
    clip: MenuItem<tauri::Wry>,
    screenshot: MenuItem<tauri::Wry>,
    toggle: MenuItem<tauri::Wry>,
    /// In the menu only while the engine is stopped on an error.
    restart: MenuItem<tauri::Wry>,
    /// Back to the Windows 11 style: enabled only while a style add-on is
    /// in use (the way out of a style that hides the settings).
    style_reset: MenuItem<tauri::Wry>,
    settings: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

/// Place of the restart entry: after the buffer entry (library, separator,
/// clip, screenshot, buffer).
const RESTART_POSITION: usize = 5;

/// Whether the menu offers to start the engine again: it is stopped on an
/// error (hotkey taken, invalid settings, engine that died twice).
fn offers_restart(status: &EngineStatus) -> bool {
    !status.running && status.error.is_some()
}

/// Whether the menu offers to go back to the Windows 11 style.
fn offers_style_reset(style: &Style) -> bool {
    *style != Style::Windows11
}

/// The style of the settings, when it can be read without waiting (the
/// config lock may be held by a save that waits for the UI thread).
fn current_style(app: &AppHandle) -> Option<Style> {
    let state = app.try_state::<AppState>()?;
    let config = state.config.try_lock().ok()?;
    config.as_ref().ok().map(|config| config.ui.style.clone())
}

/// Puts the restart entry in the menu, or takes it out. On the UI thread.
fn show_restart(items: &TrayItems, wanted: bool) -> tauri::Result<()> {
    let shown = items.menu.get(ID_RESTART).is_some();
    if wanted && !shown {
        items.menu.insert(&items.restart, RESTART_POSITION)?;
    } else if !wanted && shown {
        items.menu.remove(&items.restart)?;
    }
    Ok(())
}

/// Texts of the entries, in the language in use.
#[derive(Debug, PartialEq, Eq)]
struct Labels {
    library: String,
    clip: String,
    screenshot: String,
    toggle: String,
    restart: String,
    style_reset: String,
    settings: String,
    quit: String,
}

fn labels(status: &EngineStatus, hotkeys: &HotkeyConfig) -> Labels {
    let toggle = if status.buffer.is_some() {
        tr("tray.buffer_stop", &[("hotkey", &hotkeys.toggle_buffer)])
    } else {
        tr("tray.buffer_start", &[("hotkey", &hotkeys.toggle_buffer)])
    };
    Labels {
        library: tr("tray.open_library", &[]),
        clip: tr("tray.save_clip", &[("hotkey", &hotkeys.clip)]),
        screenshot: tr("tray.screenshot", &[("hotkey", &hotkeys.screenshot)]),
        toggle,
        restart: tr("tray.restart_engine", &[]),
        style_reset: tr("tray.style_reset", &[]),
        settings: tr("tray.settings", &[]),
        quit: tr("tray.quit", &[]),
    }
}

/// Creates the icon and its menu.
pub fn create(app: &AppHandle, status: &EngineStatus, hotkeys: &HotkeyConfig) -> tauri::Result<()> {
    let texts = labels(status, hotkeys);
    let item = |id: &str, text: &str, enabled: bool| {
        MenuItem::with_id(app, id, text, enabled, None::<&str>)
    };
    let library = item(ID_LIBRARY, &texts.library, true)?;
    let clip = item(ID_CLIP, &texts.clip, status.running)?;
    let screenshot = item(ID_SCREENSHOT, &texts.screenshot, status.running)?;
    let toggle = item(ID_TOGGLE, &texts.toggle, status.running)?;
    let restart = item(ID_RESTART, &texts.restart, true)?;
    let style_on = current_style(app).is_some_and(|style| offers_style_reset(&style));
    let style_reset = item(ID_STYLE_RESET, &texts.style_reset, style_on)?;
    let settings = item(ID_SETTINGS, &texts.settings, true)?;
    let quit = item(ID_QUIT, &texts.quit, true)?;
    let menu = Menu::with_items(
        app,
        &[
            &library,
            &PredefinedMenuItem::separator(app)?,
            &clip,
            &screenshot,
            &toggle,
            &PredefinedMenuItem::separator(app)?,
            &style_reset,
            &settings,
            &quit,
        ],
    )?;
    let tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tray_tooltip(status))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu_event)
        .on_tray_icon_event(on_tray_icon_event)
        .icon(crate::icons::tray(app));
    tray.build(app)?;
    let items = TrayItems {
        menu,
        library,
        clip,
        screenshot,
        toggle,
        restart,
        style_reset,
        settings,
        quit,
    };
    show_restart(&items, offers_restart(status))?;
    app.manage(items);
    Ok(())
}

/// Brings the tooltip and the menu in line with `status`, `hotkeys` and
/// the language in use (every entry is written again).
/// From any thread, never waits: the icon is updated by the UI thread when
/// it gets to it.
pub fn refresh(app: &AppHandle, status: &EngineStatus, hotkeys: &HotkeyConfig) {
    let tooltip = tray_tooltip(status);
    let texts = labels(status, hotkeys);
    let running = status.running;
    let restart = offers_restart(status);
    let style_on = current_style(app).map(|style| offers_style_reset(&style));
    let handle = app.clone();
    let queued = app.run_on_main_thread(move || {
        let Some(items) = handle.try_state::<TrayItems>() else {
            return;
        };
        let updated = (|| {
            if let Some(tray) = handle.tray_by_id(TRAY_ID) {
                tray.set_tooltip(Some(&tooltip))?;
            }
            for (item, text) in [
                (&items.clip, &texts.clip),
                (&items.screenshot, &texts.screenshot),
                (&items.toggle, &texts.toggle),
            ] {
                item.set_text(text)?;
                // Without an engine these would do nothing.
                item.set_enabled(running)?;
            }
            // The language may have changed.
            for (item, text) in [
                (&items.library, &texts.library),
                (&items.restart, &texts.restart),
                (&items.style_reset, &texts.style_reset),
                (&items.settings, &texts.settings),
                (&items.quit, &texts.quit),
            ] {
                item.set_text(text)?;
            }
            if let Some(on) = style_on {
                items.style_reset.set_enabled(on)?;
            }
            show_restart(&items, restart)?;
            tauri::Result::Ok(())
        })();
        if let Err(e) = updated {
            tracing::warn!("notification-area icon not updated: {e}");
        }
    });
    if let Err(e) = queued {
        tracing::warn!("notification-area icon not updated: {e}");
    }
}

/// Runs on the UI thread: whatever waits goes to a thread.
fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    let action = match event.id().as_ref() {
        ID_LIBRARY => return windows::open_later(app, Page::Library),
        ID_SETTINGS => return windows::open_later(app, Page::Settings),
        ID_QUIT => return crate::quit(app),
        ID_RESTART => return crate::restart_engine(app),
        ID_STYLE_RESET => return crate::commands::addons::style_reset(app),
        ID_CLIP => EngineAction::SaveClip,
        ID_SCREENSHOT => EngineAction::Screenshot,
        ID_TOGGLE => EngineAction::ToggleBuffer,
        _ => return,
    };
    let app = app.clone();
    // The engine lock may be held by settings being applied.
    crate::spawn("clipper-app-request", move || {
        let state = app.state::<AppState>();
        if let Err(message) = state.host.request(action) {
            notify(&app, Toast::error(message));
        }
    });
}

fn on_tray_icon_event(tray: &TrayIcon, event: TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        windows::show_later(tray.app_handle());
    }
}

#[cfg(test)]
mod tests {
    use crate::status::BufferStatus;

    use super::*;

    #[test]
    fn the_menu_shows_the_hotkeys_of_the_settings() {
        let hotkeys = HotkeyConfig {
            clip: "Ctrl+Shift+C".into(),
            screenshot: "Alt+F1".into(),
            toggle_buffer: "Alt+F9".into(),
            ..HotkeyConfig::default()
        };
        assert_eq!(
            labels(&EngineStatus::default(), &hotkeys),
            Labels {
                library: "Open library".into(),
                clip: "Save clip (Ctrl+Shift+C)".into(),
                screenshot: "Screenshot (Alt+F1)".into(),
                toggle: "Start buffer (Alt+F9)".into(),
                restart: "Restart engine".into(),
                style_reset: "Back to the Windows 11 style".into(),
                settings: "Settings…".into(),
                quit: "Quit".into(),
            }
        );
    }

    #[test]
    fn the_menu_follows_the_language() {
        crate::i18n::set_language("fr");
        let texts = labels(&EngineStatus::default(), &HotkeyConfig::default());
        assert_eq!(texts.library, "Ouvrir la bibliothèque");
        assert_eq!(texts.clip, "Enregistrer un clip (Alt+F10)");
        assert_eq!(texts.toggle, "Démarrer le buffer (Alt+F9)");
        assert_eq!(texts.quit, "Quitter");
        crate::i18n::set_language("en");
        let texts = labels(&EngineStatus::default(), &HotkeyConfig::default());
        assert_eq!(texts.quit, "Quit");
    }

    #[test]
    fn a_restart_is_offered_only_when_the_engine_stopped_on_an_error() {
        let stopped = EngineStatus {
            error: Some("hotkey Alt+F10 is already registered".into()),
            ..EngineStatus::default()
        };
        assert!(offers_restart(&stopped));
        // Starting, or exiting.
        assert!(!offers_restart(&EngineStatus::default()));
        let running = EngineStatus {
            running: true,
            ..EngineStatus::default()
        };
        assert!(!offers_restart(&running));
    }

    #[test]
    fn the_menu_offers_style_reset_only_with_an_addon_style() {
        assert!(!offers_style_reset(&Style::Windows11));
        assert!(offers_style_reset(&Style::Addon {
            id: "style-retro95".into()
        }));
        crate::i18n::set_language("fr");
        let texts = labels(&EngineStatus::default(), &HotkeyConfig::default());
        assert_eq!(texts.style_reset, "Revenir au style Windows 11");
        crate::i18n::set_language("en");
    }

    #[test]
    fn the_buffer_entry_stops_a_running_buffer() {
        let status = EngineStatus {
            running: true,
            buffer: Some(BufferStatus {
                target: "Bureau (monitor 1)".into(),
                width: 1920,
                height: 1080,
                fps: 60,
                codec: "hevc".into(),
                bitrate_bps: 20_000_000,
                seconds: 120,
            }),
            ..EngineStatus::default()
        };
        assert_eq!(
            labels(&status, &HotkeyConfig::default()).toggle,
            "Stop buffer (Alt+F9)"
        );
    }
}
