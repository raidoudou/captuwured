//! The commands of the notification window ([`crate::toasts`]).

use tauri::{AppHandle, WebviewWindow};

use crate::toasts::{ShownToast, toast_dismiss_impl, toast_layout_impl, toast_list_impl};

/// The cards to show, for the page as it loads (then `toasts-changed`).
#[tauri::command]
pub async fn toast_list(app: AppHandle) -> Result<Vec<ShownToast>, String> {
    Ok(toast_list_impl(&app))
}

/// The card `id` goes: its time is up, or it was closed.
#[tauri::command]
pub async fn toast_dismiss(app: AppHandle, id: u64) -> Result<(), String> {
    toast_dismiss_impl(&app, id);
    Ok(())
}

/// The cards take `height` logical pixels (0: none, the window hides).
#[tauri::command]
pub async fn toast_layout(
    app: AppHandle,
    window: WebviewWindow,
    height: f64,
) -> Result<(), String> {
    toast_layout_impl(&app, &window, height);
    Ok(())
}
