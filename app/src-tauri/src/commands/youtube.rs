//! Commands of YouTube: the connection of the account ([`crate::youtube`]).
//! Without a key built in, all but `youtube_status` are refused.

use std::sync::Arc;

use tauri::AppHandle;

use super::blocking;
use crate::youtube::{self, YoutubeStatus};

/// Where the connection is; `refresh`: Google is asked for a fresh access
/// first (the dialog, before anything is typed).
#[tauri::command]
pub async fn youtube_status(app: AppHandle, refresh: bool) -> Result<YoutubeStatus, String> {
    blocking(app, move |app| Ok(youtube::status(app, refresh))).await
}

/// Opens the browser on the sign-in of Google; the end comes with
/// `youtube-changed`.
#[tauri::command]
pub async fn youtube_connect(app: AppHandle) -> Result<YoutubeStatus, String> {
    blocking(app, |app| youtube::connect(&Arc::new(app.clone()))).await
}

/// Gives up the sign-in in progress.
#[tauri::command]
pub async fn youtube_cancel(app: AppHandle) -> Result<YoutubeStatus, String> {
    blocking(app, |app| youtube::cancel(app)).await
}

/// Gives the access back to Google and forgets it.
#[tauri::command]
pub async fn youtube_disconnect(app: AppHandle) -> Result<YoutubeStatus, String> {
    blocking(app, |app| youtube::disconnect(app)).await
}
