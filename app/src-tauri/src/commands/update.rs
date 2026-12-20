//! The updates of the app itself (tauri-plugin-updater).
//!
//! The releases of `raidoudou/captuwured` on GitHub carry a `latest.json`
//! (the version, its notes, the URL of its installer and the signature of
//! that installer). At start, when `[addons] check_updates` (« Check for
//! updates » of Settings › General, for the add-ons and the app alike),
//! the app reads it once; a newer version is kept here and announced to
//! the windows ([`APP_UPDATE`]), which offer to install it. Nothing is
//! downloaded before the user asks.
//!
//! Installing downloads the installer (its signature checked against the
//! public key of `tauri.conf.json`: a file signed by anybody else is
//! refused), lets the engine finish what it is writing, then runs the
//! installer, which closes the app, updates it and starts it again.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use super::send;
use crate::i18n::tr;
use crate::state::{AppState, lock};

/// Name of the event that carries the update found ([`AppUpdate`]).
pub const APP_UPDATE: &str = "app-update";

/// Name of the event sent while the update downloads ([`UpdateProgress`]).
pub const APP_UPDATE_PROGRESS: &str = "app-update-progress";

/// Wait after the start before the check: the start has more urgent work.
const START_DELAY: Duration = Duration::from_secs(8);

/// A newer version of the app, announced by the latest release.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppUpdate {
    pub version: String,
    /// The version running.
    pub current: String,
    /// The notes of the release (Markdown), when it has some.
    pub notes: Option<String>,
}

/// The download of the update: `downloaded` bytes of `total`, when known.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
}

/// The update found, waiting for the user (managed by Tauri).
#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<Update>>);

impl From<&Update> for AppUpdate {
    fn from(update: &Update) -> Self {
        AppUpdate {
            version: update.version.clone(),
            current: update.current_version.clone(),
            notes: update.body.clone().filter(|notes| !notes.trim().is_empty()),
        }
    }
}

fn check_error(e: impl std::fmt::Display) -> String {
    tr("update.check_error", &[("error", &e.to_string())])
}

/// Reads the latest release; a newer version is kept and announced.
async fn check(app: &AppHandle) -> Result<Option<AppUpdate>, String> {
    let found = app.updater().map_err(check_error)?.check().await.map_err(check_error)?;
    let view = found.as_ref().map(AppUpdate::from);
    if let Ok(mut pending) = app.state::<PendingUpdate>().0.lock() {
        *pending = found;
    }
    if let Some(view) = &view {
        tracing::info!("Captuwured {} is available", view.version);
        send(app, APP_UPDATE, view);
    }
    Ok(view)
}

/// At start, on Tauri's runtime: the check, with `[addons] check_updates`
/// only, and never in a build of development (its version is not that of
/// a release).
pub(crate) fn start(app: &AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    let enabled = lock(&app.state::<AppState>().config)
        .as_ref()
        .map(|config| config.addons.check_updates)
        .unwrap_or(false);
    if !enabled {
        return;
    }
    let app = app.clone();
    crate::spawn("app-update-check", move || {
        std::thread::sleep(START_DELAY);
        if let Err(e) = tauri::async_runtime::block_on(check(&app)) {
            tracing::info!("app update not checked: {e}");
        }
    });
}

/// The update found at start or by the last check, if any.
#[tauri::command]
pub fn app_update_get(pending: tauri::State<'_, PendingUpdate>) -> Option<AppUpdate> {
    pending.0.lock().ok()?.as_ref().map(AppUpdate::from)
}

/// Settings › General, « Check now ».
#[tauri::command]
pub async fn app_update_check(app: AppHandle) -> Result<Option<AppUpdate>, String> {
    check(&app).await
}

/// Downloads the update found, then installs it: the app closes, and the
/// installer starts the new version.
#[tauri::command]
pub async fn app_update_install(app: AppHandle) -> Result<(), String> {
    let update = app
        .state::<PendingUpdate>()
        .0
        .lock()
        .ok()
        .and_then(|pending| pending.clone())
        .ok_or_else(|| tr("update.none", &[]))?;
    let install_error = |e: tauri_plugin_updater::Error| tr("update.install_error", &[("error", &e.to_string())]);
    let mut downloaded = 0u64;
    let events = app.clone();
    let bytes = update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                send(&events, APP_UPDATE_PROGRESS, &UpdateProgress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(install_error)?;
    tracing::info!("Captuwured {} downloaded, installing", update.version);
    // The engine finishes the clip it is writing; the installer then
    // replaces the files of a stopped app.
    let host_app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if let Some(state) = host_app.try_state::<AppState>() {
            state.host.shutdown();
        }
    })
    .await;
    // On Windows, the installer is started and this process ends here.
    let result = update.install(bytes).map_err(install_error);
    // Not installed: the engine goes on with the settings as they are.
    if result.is_err() {
        crate::restart_engine(&app);
    }
    result
}
