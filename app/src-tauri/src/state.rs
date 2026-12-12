//! What the app shares between its threads and its commands.
//!
//! Lock order: `config`, then `library`.
//!
//! - `config` is **never held across a call to the [`EngineHost`]**
//!   (`apply_config`, `start`, `suspend_hotkeys`, `request`…): those wait
//!   for the engine, up to a recorder start. Read or replace the settings,
//!   release the lock, then call the host.
//! - The locks of the [`EngineHost`] are never held together with
//!   `library`.
//! - The event thread of the host takes neither `config` nor the engine
//!   lock: a toast never waits for settings being applied. What it shows of
//!   the settings (the hotkeys of the menu) comes from the host's own copy,
//!   [`EngineHost::hotkeys`].
//! - `library` is never held while files are probed
//!   ([`AppState::rescan`]) nor while they go to the recycle bin.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use clipper_core::CoreError;
use clipper_core::config::{Config, ConfigPaths};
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
    /// The media index, or why it could not be opened (a message in
    /// French, ready to be shown): the engine and the notification area
    /// work without it. Use [`AppState::with_library`].
    pub library: Mutex<Result<Library, String>>,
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

/// What the user is told when the index cannot be opened.
pub fn library_unavailable(error: &LibraryError) -> String {
    format!("La bibliothèque n'a pas pu être ouverte : {error}")
}

impl AppState {
    /// Runs `work` on the media index, under its lock (keep it short: no
    /// file probing, no recycle bin). `Err`: the index could not be opened
    /// at startup, with the message to show.
    pub fn with_library<T>(&self, work: impl FnOnce(&mut Library) -> T) -> Result<T, String> {
        match &mut *lock(&self.library) {
            Ok(library) => Ok(work(library)),
            Err(message) => Err(message.clone()),
        }
    }

    /// Brings the index in line with the disk. Blocks (every new file is
    /// probed): not for the UI thread. The library lock is released while
    /// the files are probed, so a toast or a list never waits for a rescan.
    /// The outer `Err` is [`with_library`](Self::with_library)'s.
    pub fn rescan(&self) -> Result<Result<RescanReport, LibraryError>, String> {
        let plan = match self.with_library(|library| library.prepare_rescan())? {
            Ok(plan) => plan,
            Err(e) => return Ok(Err(e)),
        };
        let cache = plan.probe();
        self.with_library(|library| library.rescan_with(cache))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(library: Result<Library, String>, thumbs: PathBuf) -> AppState {
        AppState {
            paths: ConfigPaths {
                dir: PathBuf::from("unused"),
            },
            config: Mutex::new(Ok(Config::default())),
            host: EngineHost::default(),
            library: Mutex::new(library),
            thumbs: Thumbnailer::new(thumbs),
        }
    }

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

    #[test]
    fn a_library_that_did_not_open_says_so_in_french() {
        let temp = tempfile::tempdir().unwrap();
        let message = library_unavailable(&LibraryError::NotFound(3));
        assert_eq!(
            message,
            "La bibliothèque n'a pas pu être ouverte : no media with id 3"
        );
        let state = state(Err(message.clone()), temp.path().join("thumbs"));
        assert_eq!(
            state.with_library(|library| library.root().to_path_buf()),
            Err(message.clone())
        );
        assert_eq!(state.rescan().unwrap_err(), message);
    }

    #[test]
    fn an_open_library_is_rescanned() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("root");
        std::fs::create_dir_all(root.join("Jeu")).unwrap();
        let library = Library::open(&temp.path().join("library.db"), root.clone()).unwrap();
        let state = state(Ok(library), temp.path().join("thumbs"));
        assert_eq!(
            state.with_library(|library| library.root().to_path_buf()),
            Ok(root)
        );
        let report = state.rescan().unwrap().unwrap();
        assert!(report.is_empty());
        assert!(!report.root_missing);
    }
}
