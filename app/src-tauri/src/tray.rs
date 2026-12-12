//! The notification-area icon: its tooltip tells the state of the engine,
//! its menu opens the windows and asks the engine for a clip, a screenshot
//! or the buffer. A left click opens the library.

use clipper_core::config::HotkeyConfig;
use clipper_core::engine::EngineAction;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::host::notify;
use crate::state::AppState;
use crate::status::{EngineStatus, Toast, tray_tooltip};
use crate::windows::{self, WindowKind};

const TRAY_ID: &str = "main";

const ID_LIBRARY: &str = "library";
const ID_CLIP: &str = "clip";
const ID_SCREENSHOT: &str = "screenshot";
const ID_TOGGLE: &str = "toggle";
const ID_RESTART: &str = "restart";
const ID_SETTINGS: &str = "settings";
const ID_QUIT: &str = "quit";

/// The menu entries whose text follows the state and the hotkeys. Managed
/// by Tauri for [`refresh`].
struct TrayItems {
    menu: Menu<tauri::Wry>,
    clip: MenuItem<tauri::Wry>,
    screenshot: MenuItem<tauri::Wry>,
    toggle: MenuItem<tauri::Wry>,
    /// In the menu only while the engine is stopped on an error.
    restart: MenuItem<tauri::Wry>,
}

/// Place of the restart entry: after the buffer entry (library, separator,
/// clip, screenshot, buffer).
const RESTART_POSITION: usize = 5;

/// Whether the menu offers to start the engine again: it is stopped on an
/// error (hotkey taken, invalid settings, engine that died twice).
fn offers_restart(status: &EngineStatus) -> bool {
    !status.running && status.error.is_some()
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

/// Texts of the entries that change.
#[derive(Debug, PartialEq, Eq)]
struct Labels {
    clip: String,
    screenshot: String,
    toggle: String,
}

fn labels(status: &EngineStatus, hotkeys: &HotkeyConfig) -> Labels {
    let toggle = if status.buffer.is_some() {
        "Arrêter le buffer"
    } else {
        "Démarrer le buffer"
    };
    Labels {
        clip: format!("Enregistrer un clip ({})", hotkeys.clip),
        screenshot: format!("Screenshot ({})", hotkeys.screenshot),
        toggle: format!("{toggle} ({})", hotkeys.toggle_buffer),
    }
}

/// Creates the icon and its menu.
pub fn create(app: &AppHandle, status: &EngineStatus, hotkeys: &HotkeyConfig) -> tauri::Result<()> {
    let texts = labels(status, hotkeys);
    let item = |id: &str, text: &str, enabled: bool| {
        MenuItem::with_id(app, id, text, enabled, None::<&str>)
    };
    let library = item(ID_LIBRARY, "Ouvrir la bibliothèque", true)?;
    let clip = item(ID_CLIP, &texts.clip, status.running)?;
    let screenshot = item(ID_SCREENSHOT, &texts.screenshot, status.running)?;
    let toggle = item(ID_TOGGLE, &texts.toggle, status.running)?;
    let restart = item(ID_RESTART, "Redémarrer le moteur", true)?;
    let settings = item(ID_SETTINGS, "Réglages…", true)?;
    let quit = item(ID_QUIT, "Quitter", true)?;
    let menu = Menu::with_items(
        app,
        &[
            &library,
            &PredefinedMenuItem::separator(app)?,
            &clip,
            &screenshot,
            &toggle,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &quit,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tray_tooltip(status))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu_event)
        .on_tray_icon_event(on_tray_icon_event);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    let items = TrayItems {
        menu,
        clip,
        screenshot,
        toggle,
        restart,
    };
    show_restart(&items, offers_restart(status))?;
    app.manage(items);
    Ok(())
}

/// Brings the tooltip and the menu in line with `status` and `hotkeys`.
/// From any thread, never waits: the icon is updated by the UI thread when
/// it gets to it.
pub fn refresh(app: &AppHandle, status: &EngineStatus, hotkeys: &HotkeyConfig) {
    let tooltip = tray_tooltip(status);
    let texts = labels(status, hotkeys);
    let running = status.running;
    let restart = offers_restart(status);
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
        ID_LIBRARY => return windows::open_later(app, WindowKind::Library),
        ID_SETTINGS => return windows::open_later(app, WindowKind::Settings),
        ID_QUIT => return crate::quit(app),
        ID_RESTART => return crate::restart_engine(app),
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
        windows::open_later(tray.app_handle(), WindowKind::Library);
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
        };
        assert_eq!(
            labels(&EngineStatus::default(), &hotkeys),
            Labels {
                clip: "Enregistrer un clip (Ctrl+Shift+C)".into(),
                screenshot: "Screenshot (Alt+F1)".into(),
                toggle: "Démarrer le buffer (Alt+F9)".into(),
            }
        );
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
            "Arrêter le buffer (Alt+F9)"
        );
    }
}
