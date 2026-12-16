//! Commands about the engine and the windows: what the engine does now, a
//! clip or a screenshot asked from a window, the hotkeys released while the
//! hotkey picker listens, the page the window is to show.

use clipper_core::engine::EngineAction;
use clipper_core::game::{ProgramWindow, visible_programs};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::blocking;
use crate::exe_icons::ExeIcon;
use crate::i18n::tr;
use crate::state::AppState;
use crate::status::EngineStatus;
use crate::windows::{self, Page};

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
/// window is gone is dropped ([`windows::PICKER`]); leaving the settings page,
/// the picker itself sends `false`.
#[tauri::command]
pub async fn hotkeys_suspend(app: AppHandle, suspended: bool) -> Result<(), String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        windows::PICKER.request(suspended, |suspended| state.host.suspend_hotkeys(suspended))
    })
    .await
}

/// Shows the window on `page`. Never on the UI thread: creating a WebView2
/// window there may deadlock.
#[tauri::command]
pub async fn open_window(app: AppHandle, page: Page) -> Result<(), String> {
    blocking(app, move |app| {
        windows::open(app, page).map_err(|e| super::titled(&tr("error.window_not_opened", &[]), e))
    })
    .await
}

/// A program with a window, for « Jeux en cours » of the exclusions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunningProgram {
    pub exe: String,
    /// Title of its window.
    pub title: String,
    /// The game the engine follows.
    pub current: bool,
    pub icon: Option<ExeIcon>,
}

/// `programs` with the game `current` first (marked), then the others in
/// their order. `icon(program)` gives each its icon.
pub(crate) fn running_programs_impl(
    programs: Vec<ProgramWindow>,
    current: Option<&str>,
    icon: impl Fn(&ProgramWindow) -> Option<ExeIcon>,
) -> Vec<RunningProgram> {
    let is_current =
        |p: &ProgramWindow| current.is_some_and(|exe| exe.eq_ignore_ascii_case(&p.exe));
    let (first, rest): (Vec<_>, Vec<_>) = programs.into_iter().partition(is_current);
    first
        .into_iter()
        .chain(rest)
        .map(|program| RunningProgram {
            current: is_current(&program),
            icon: icon(&program),
            exe: program.exe,
            title: program.title,
        })
        .collect()
}

/// The programs that have a window, the detected game first. Their icons
/// are extracted on the way (the first time only).
#[tauri::command]
pub async fn running_programs(app: AppHandle) -> Result<Vec<RunningProgram>, String> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let current = state.host.status().game_exe;
        let dir = crate::exe_icons::icons_dir(&state);
        Ok(running_programs_impl(
            visible_programs(),
            current.as_deref(),
            |program| {
                crate::exe_icons::icon_of(&dir, &program.exe).or_else(|| {
                    program
                        .path
                        .as_deref()
                        .and_then(|path| crate::exe_icons::cache_icon(&dir, path).ok())
                })
            },
        ))
    })
    .await
}

/// The page the window was asked to show before it listened, once.
#[tauri::command]
pub async fn app_pending_page(app: AppHandle) -> Result<Option<Page>, String> {
    Ok(windows::app_pending_page_impl(&app.state::<AppState>()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_names_the_actions_in_snake_case() {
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
    }

    fn program(exe: &str) -> ProgramWindow {
        ProgramWindow {
            pid: 1,
            exe: exe.into(),
            path: None,
            title: format!("{exe} window"),
        }
    }

    #[test]
    fn the_current_game_comes_first() {
        let programs = vec![program("a.exe"), program("B.exe"), program("c.exe")];
        let list = running_programs_impl(programs, Some("b.exe"), |_| None);
        let order: Vec<(&str, bool)> = list.iter().map(|p| (p.exe.as_str(), p.current)).collect();
        assert_eq!(order, [("B.exe", true), ("a.exe", false), ("c.exe", false)]);
        assert_eq!(list[0].title, "B.exe window");
        // No game: the order as given.
        let list = running_programs_impl(vec![program("a.exe"), program("b.exe")], None, |_| None);
        assert!(list.iter().all(|p| !p.current));
        assert_eq!(list[0].exe, "a.exe");
    }
}
