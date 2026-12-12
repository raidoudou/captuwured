//! What the app shares between its threads and its commands.
//!
//! Lock order: `config`, then `library`. The locks of the [`EngineHost`] are
//! never held together with `library`, and the event thread never takes the
//! engine lock (see [`crate::host`]).

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use clipper_core::CoreError;
use clipper_core::config::{Config, ConfigPaths, HotkeyConfig};
use clipper_core::library::default_library_dir;
use clipper_library::{Library, LibraryError, MediaItem, RescanReport, Thumbnailer};
use serde::Serialize;

use crate::host::EngineHost;

/// Name of the event that carries a [`LibraryChange`].
pub const LIBRARY_CHANGED: &str = "library-changed";

/// The state managed by Tauri.
pub struct AppState {
    pub paths: ConfigPaths,
    /// The settings in use, or why `config.toml` could not be read.
    pub config: Mutex<Result<Config, String>>,
    pub host: EngineHost,
    /// Never held while probing files nor while moving them to the recycle
    /// bin: see [`AppState::rescan`].
    pub library: Mutex<Library>,
    /// [`Thumbnailer::get`] blocks: not for the UI thread.
    pub thumbs: Thumbnailer,
}

/// Payload of the `library-changed` event.
#[derive(Debug, Serialize, Clone, Default, PartialEq)]
pub struct LibraryChange {
    pub added: Vec<MediaItem>,
    pub updated: Vec<MediaItem>,
    pub removed: Vec<i64>,
    /// The index changed as a whole: the windows read it again.
    pub reset: bool,
}

impl LibraryChange {
    /// One file was just saved.
    pub fn added(item: MediaItem) -> LibraryChange {
        LibraryChange {
            added: vec![item],
            ..LibraryChange::default()
        }
    }

    /// The index is to be read again.
    pub fn reset() -> LibraryChange {
        LibraryChange {
            reset: true,
            ..LibraryChange::default()
        }
    }
}

/// Locks `mutex`, poisoned or not: what the app keeps behind its locks is
/// whole between two statements.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The library folder of `config`; of the default settings when there are
/// none (invalid `config.toml`).
pub fn library_root(config: Option<&Config>) -> Result<PathBuf, CoreError> {
    match config.and_then(|c| c.library_dir.clone()) {
        Some(dir) => Ok(dir),
        None => default_library_dir(),
    }
}

impl AppState {
    /// The hotkeys of the settings in use (the default ones while
    /// `config.toml` is invalid), as shown in the menu.
    pub fn hotkeys(&self) -> HotkeyConfig {
        match &*lock(&self.config) {
            Ok(config) => config.hotkeys.clone(),
            Err(_) => HotkeyConfig::default(),
        }
    }

    /// Brings the index in line with the disk. Blocks (every new file is
    /// probed): not for the UI thread. The library lock is released while
    /// the files are probed, so a toast or a list never waits for a rescan.
    pub fn rescan(&self) -> Result<RescanReport, LibraryError> {
        let plan = lock(&self.library).prepare_rescan()?;
        let cache = plan.probe();
        lock(&self.library).rescan_with(cache)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_folder_of_the_settings_is_used() {
        let config = Config {
            library_dir: Some(PathBuf::from(r"D:\Clips")),
            ..Config::default()
        };
        assert_eq!(
            library_root(Some(&config)).unwrap(),
            PathBuf::from(r"D:\Clips")
        );
    }

    #[test]
    fn without_settings_the_library_is_in_the_default_folder() {
        let default = default_library_dir().unwrap();
        assert_eq!(library_root(None).unwrap(), default);
        assert_eq!(library_root(Some(&Config::default())).unwrap(), default);
    }

    #[test]
    fn a_library_change_is_sent_with_these_json_names() {
        assert_eq!(
            serde_json::to_value(LibraryChange::reset()).unwrap(),
            serde_json::json!({ "added": [], "updated": [], "removed": [], "reset": true })
        );
    }
}
