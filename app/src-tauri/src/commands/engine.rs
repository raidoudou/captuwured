//! Commands about the engine and the windows: what the engine does now, a
//! clip or a screenshot asked from a window, the hotkeys released while the
//! hotkey picker listens, a window opened from another one.

use clipper_core::engine::EngineAction;
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use super::blocking;
use crate::state::AppState;
use crate::status::EngineStatus;
use crate::windows::{self, WindowKind};

/// What a window may ask the engine, as its hotkeys would.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineRequest {
    Clip,
    Screenshot,
    ToggleBuffer,
}

impl From<EngineRequest> for EngineAction {
    fn from(request: EngineRequest) -> Self {
        match request {
            EngineRequest::Clip => EngineAction::SaveClip,
            EngineRequest::Screenshot => EngineAction::Screenshot,
            EngineRequest::ToggleBuffer => EngineAction::ToggleBuffer,
        }
    }
}

/// A window the front may open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowName {
    Library,
    Settings,
    /// Shown as it is (its clip kept), else opened empty; `editor_open`
    /// opens it on a clip.
    Editor,
}

impl From<WindowName> for WindowKind {
    fn from(name: WindowName) -> Self {
        match name {
            WindowName::Library => WindowKind::Library,
            WindowName::Settings => WindowKind::Settings,
            WindowName::Editor => WindowKind::Editor,
        }
    }
}

/// The engine waits behind settings being applied: off the UI thread.
#[tauri::command]
pub async fn engine_request(app: AppHandle, action: EngineRequest) -> Result<(), String> {
    blocking(app, move |app| {
        app.state::<AppState>().host.request(action.into())
    })
    .await
}

#[tauri::command]
pub async fn engine_status(app: AppHandle) -> Result<EngineStatus, String> {
    Ok(app.state::<AppState>().host.status())
}

/// `true` while the hotkey picker listens: the keys reach the window. A
/// stopped engine: nothing to do, not an error. A `true` arriving once the
/// settings window is gone is dropped ([`windows::PICKER`]).
#[tauri::command]
pub async fn hotkeys_suspend(app: AppHandle, suspended: bool) -> Result<(), String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        windows::PICKER.request(suspended, |suspended| state.host.suspend_hotkeys(suspended))
    })
    .await
}

/// Opens (or shows) a window. Never on the UI thread: creating a WebView2
/// window there may deadlock.
#[tauri::command]
pub async fn open_window(app: AppHandle, kind: WindowName) -> Result<(), String> {
    blocking(app, move |app| {
        windows::open(app, kind.into())
            .map_err(|e| super::titled("La fenêtre n'a pas pu être ouverte", e))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_names_the_actions_and_the_windows_in_snake_case() {
        let actions: Vec<EngineRequest> =
            serde_json::from_str(r#"["clip", "screenshot", "toggle_buffer"]"#).unwrap();
        let actions: Vec<EngineAction> = actions.into_iter().map(Into::into).collect();
        assert_eq!(
            actions,
            [
                EngineAction::SaveClip,
                EngineAction::Screenshot,
                EngineAction::ToggleBuffer
            ]
        );
        assert!(serde_json::from_str::<EngineRequest>(r#""SaveClip""#).is_err());
        let windows: Vec<WindowName> =
            serde_json::from_str(r#"["library", "settings", "editor"]"#).unwrap();
        let windows: Vec<WindowKind> = windows.into_iter().map(Into::into).collect();
        assert_eq!(
            windows,
            [
                WindowKind::Library,
                WindowKind::Settings,
                WindowKind::Editor
            ]
        );
    }
}
