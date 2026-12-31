//! What the app shares between its threads and its commands.
//!
//! Lock order: `saving`, then `config`, then `library`; and `saving`, then
//! the locks of the [`EngineHost`] in their own order (the engine lock,
//! then `publishing`, then its state or its copy of the settings: see
//! [`crate::host`]).
//!
//! - `saving` is held for a whole save, reset or restart of the settings
//!   (`config.toml` written, engine given the settings), so that two of
//!   them never interleave; it **may** be held across calls to the
//!   [`EngineHost`]. Nothing else takes it.
//! - `config` is **never held across a call to the [`EngineHost`]**
//!   (`apply_config`, `start`, `suspend_hotkeys`, `request`, `republish`,
//!   `fail`…): those wait for the engine, up to a recorder start, or take
//!   `publishing`, which is never taken with `config` held. Read or replace
//!   the settings, release the lock, then call the host.
//! - The locks of the [`EngineHost`] are never held together with
//!   `library`.
//! - The event thread of the host takes neither `config` nor the engine
//!   lock: a toast never waits for settings being applied. What it shows of
//!   the settings (the hotkeys of the menu) comes from the host's own copy,
//!   [`EngineHost::hotkeys`].
//! - `library` is never held while files are probed
//!   ([`AppState::rescan`]) nor while they go to the recycle bin.
//! - The lock of [`PlayRecorder`] is taken before `library`, with no other.
//! - `editor` is held alone, for a few statements: never with another lock
//!   of this list, never while a file is read or written (see
//!   [`crate::editor`]). So is the slot of [`ExportJobs`].
//! - The state of the [`ShareQueue`] is held for a few statements, never
//!   with `library` nor across a call to [`ExportJobs`] (the end of a copy
//!   cancelled while it waits is told on the cancelling thread, and takes
//!   that state). Its threads take `library` and `config` on their own,
//!   for a few statements.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clipper_addons::AddonStore;
use clipper_core::CoreError;
use clipper_core::config::{Config, ConfigPaths};
use clipper_core::library::default_library_dir;
use clipper_library::{Library, LibraryError, MediaItem, RescanReport, Thumbnailer};
use serde::Serialize;

use crate::editor::EditorSlot;
use crate::exports::ExportJobs;
use crate::host::EngineHost;
use crate::plays::{PlayRecorder, Teller};
use crate::remote::Remote;
use crate::shares::ShareQueue;
use crate::youtube::Connection;

/// Name of the event that carries a [`LibraryChange`].
pub const LIBRARY_CHANGED: &str = "library-changed";

/// The state managed by Tauri.
pub struct AppState {
    pub paths: ConfigPaths,
    /// The settings in use, or why `config.toml` could not be read.
    pub config: Mutex<Result<Config, String>>,
    pub host: EngineHost,
    /// The media index, or why it could not be opened (a message in
    /// the language in use, ready to be shown): the engine and the notification area
    /// work without it. Use [`AppState::with_library`].
    pub library: Mutex<Result<Library, String>>,
    /// [`Thumbnailer::get`] blocks: not for the UI thread.
    pub thumbs: Thumbnailer,
    /// The last media sent to the recycle bin, for « Undo ».
    pub deleted: Mutex<Deleted>,
    /// The library is being moved to another folder ([`MoveGuard`]): no
    /// rescan meanwhile, it would drop the rows of the files in transit.
    pub moving: Arc<AtomicBool>,
    /// Serializes the saves, resets and restarts of the settings (see the
    /// module docs). Never the `config` lock for that: it must not be held
    /// across a call to the engine.
    pub saving: Mutex<()>,
    /// What the editor window works on: see [`crate::editor`].
    pub editor: Mutex<EditorSlot>,
    /// Where the editing sessions keep their temporary files, one folder
    /// each (`%LOCALAPPDATA%\Captuwured\editor`).
    pub editor_dir: PathBuf,
    /// Where the evenings to share are made
    /// (`%LOCALAPPDATA%\Captuwured\recap`).
    pub recap_dir: PathBuf,
    /// The evening being made into a video or a GIF: see [`crate::recap`].
    /// Its lock is held alone, as the slot of the editor.
    pub recap: crate::recap::RecapSlot,
    /// The exports of the editor and the share copies that run or wait:
    /// see [`crate::exports`].
    pub exports: ExportJobs,
    /// The shares: see [`crate::shares`].
    pub shares: ShareQueue,
    /// The media `library_show` last asked the library window to select,
    /// for a window it had to create (its page takes it once mounted,
    /// `library_pending_select`); forgotten when the window closes.
    pub library_select: Mutex<Option<i64>>,
    /// The session `session_show` last asked the window to show, as
    /// `library_select`.
    pub session_select: Mutex<Option<String>>,
    /// Goes up with each search of the cleaning assistant, and when it is
    /// closed: the searches before end.
    pub cleaning: AtomicU64,
    /// The play in progress, and the sessions announced: see
    /// [`crate::plays`].
    pub plays: PlayRecorder,
    pub teller: Teller,
    /// The link of the other devices: see [`crate::remote`]. Its locks are
    /// taken last, for a few statements.
    pub remote: Remote,
    /// The YouTube account: see [`crate::youtube`], its locks too.
    pub youtube: Connection,
    /// The page the window is to show, for a page not listening yet (see
    /// [crate::windows::navigate]); forgotten when the window closes.
    pub pending_page: Mutex<Option<crate::windows::Page>>,
    /// The add-ons installed (`<settings>\addons`): see [`crate::addons`].
    pub addons: AddonStore,
    /// The catalogue of the store last read and its previews
    /// (`%LOCALAPPDATA%\Captuwured\addons-cache`).
    pub addons_cache: PathBuf,
}

/// The deletions « Undo » can take back, the last ones, until the app quits
/// (the recycle bin keeps the files longer).
#[derive(Debug, Default)]
pub struct Deleted {
    last: u64,
    batches: VecDeque<(u64, Batch)>,
}

/// The files of one deletion, and the library folder at that time.
#[derive(Debug, Clone)]
pub struct Batch {
    pub root: PathBuf,
    pub files: Vec<InBin>,
}

/// A file in the recycle bin: where it was, and where the bin keeps it.
pub type InBin = (PathBuf, PathBuf);

impl Deleted {
    const KEPT: usize = 10;

    /// Notes files that went together: the number to take them back with;
    /// `None` when there are none.
    pub fn note(&mut self, root: PathBuf, files: Vec<InBin>) -> Option<u64> {
        if files.is_empty() {
            return None;
        }
        self.last += 1;
        self.batches.push_back((self.last, Batch { root, files }));
        while self.batches.len() > Self::KEPT {
            self.batches.pop_front();
        }
        Some(self.last)
    }

    /// The files of the deletion `number`, no longer noted.
    pub fn take(&mut self, number: u64) -> Option<Batch> {
        let at = self.batches.iter().position(|(n, _)| *n == number)?;
        self.batches.remove(at).map(|(_, batch)| batch)
    }

    /// Those of `number` that could not come back: to try again.
    pub fn put_back(&mut self, number: u64, batch: Batch) {
        if !batch.files.is_empty() {
            self.batches.push_back((number, batch));
        }
    }
}

/// Held while the library moves to another folder; dropped, the move is
/// over. See [`AppState::begin_move`].
#[derive(Debug)]
pub struct MoveGuard(Arc<AtomicBool>);

impl Drop for MoveGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Payload of the `library-changed` event.
#[derive(Debug, Serialize, Clone, Default, PartialEq)]
pub struct LibraryChange {
    pub added: Vec<MediaItem>,
    pub updated: Vec<MediaItem>,
    pub removed: Vec<i64>,
    /// The index changed as a whole: the windows read it again.
    pub reset: bool,
    /// After a rescan: whether it found the library folder missing
    /// (unplugged disk…). `None`: the change does not come from a rescan.
    pub root_missing: Option<bool>,
}

impl LibraryChange {
    /// One file was just saved.
    pub fn added(item: MediaItem) -> LibraryChange {
        LibraryChange {
            added: vec![item],
            ..LibraryChange::default()
        }
    }

    /// The index is to be read again, after the rescan that gave `report`
    /// (`None`: it failed).
    pub fn reset(report: Option<&RescanReport>) -> LibraryChange {
        LibraryChange {
            reset: true,
            root_missing: report.map(|report| report.root_missing),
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
    crate::commands::titled(&crate::i18n::tr("error.library.open", &[]), error)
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
        self.rescan_checked(false)
            .map(|done| done.map(|report| report.unwrap_or_default()))
    }

    /// [`rescan`](Self::rescan); with `unless_moving`, `Ok(Ok(None))` when
    /// the library is moving, checked again under the library lock right
    /// before the index is changed.
    fn rescan_checked(
        &self,
        unless_moving: bool,
    ) -> Result<Result<Option<RescanReport>, LibraryError>, String> {
        let plan = match self.with_library(|library| library.prepare_rescan())? {
            Ok(plan) => plan,
            Err(e) => return Ok(Err(e)),
        };
        let cache = plan.probe();
        self.with_library(|library| {
            // A move plans its files under this lock: once it is marked,
            // the rows of the files in transit must stay.
            if unless_moving && self.is_moving() {
                return Ok(None);
            }
            library.rescan_with(cache).map(Some)
        })
    }

    /// [`rescan`](Self::rescan), then the thumbnails of the media gone are
    /// deleted and the failed ones will be tried again. Blocks: not for the
    /// UI thread. `Err`: the message to show.
    pub fn rescan_and_tidy(&self) -> Result<RescanReport, String> {
        Ok(self.tidy(self.rescan_checked(false)?)?.unwrap_or_default())
    }

    /// [`rescan_and_tidy`](Self::rescan_and_tidy), skipped (`None`) while
    /// the library moves to another folder.
    pub fn rescan_unless_moving(&self) -> Result<Option<RescanReport>, String> {
        if self.is_moving() {
            return Ok(None);
        }
        self.tidy(self.rescan_checked(true)?)
    }

    fn tidy(
        &self,
        done: Result<Option<RescanReport>, LibraryError>,
    ) -> Result<Option<RescanReport>, String> {
        let report = done.map_err(|e| {
            crate::commands::titled(&crate::i18n::tr("error.library.rescan", &[]), e)
        })?;
        if let Some(report) = &report {
            for id in &report.removed {
                self.thumbs.forget(*id);
            }
            self.thumbs.clear_failures();
        }
        Ok(report)
    }

    /// Marks the library as moving; `None` if it already is.
    pub fn begin_move(&self) -> Option<MoveGuard> {
        self.moving
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| MoveGuard(Arc::clone(&self.moving)))
    }

    /// Whether the library is being moved to another folder.
    pub fn is_moving(&self) -> bool {
        self.moving.load(Ordering::SeqCst)
    }

    /// A state for the tests: settings in `dir`, default settings.
    #[cfg(test)]
    pub(crate) fn for_tests(dir: &std::path::Path, library: Result<Library, String>) -> AppState {
        AppState {
            paths: ConfigPaths {
                dir: dir.join("config"),
            },
            config: Mutex::new(Ok(Config::default())),
            host: EngineHost::default(),
            library: Mutex::new(library),
            thumbs: Thumbnailer::new(dir.join("thumbs")),
            deleted: Mutex::default(),
            moving: Arc::default(),
            saving: Mutex::default(),
            editor: Mutex::default(),
            editor_dir: dir.join("editor"),
            recap_dir: dir.join("recap"),
            recap: Mutex::default(),
            exports: ExportJobs::default(),
            shares: ShareQueue::new(dir.join("shares")),
            library_select: Mutex::default(),
            session_select: Mutex::default(),
            cleaning: AtomicU64::default(),
            plays: PlayRecorder::default(),
            teller: Teller::default(),
            remote: Remote::default(),
            pending_page: Mutex::default(),
            youtube: Connection::absent(),
            addons: AddonStore::new(dir.join("config").join(crate::addons::ADDONS_DIR)),
            addons_cache: dir.join("addons-cache"),
        }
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
            editor_dir: thumbs.with_file_name("editor"),
            recap_dir: thumbs.with_file_name("recap"),
            recap: Mutex::default(),
            shares: ShareQueue::new(thumbs.with_file_name("shares")),
            thumbs: Thumbnailer::new(thumbs),
            deleted: Mutex::default(),
            moving: Arc::default(),
            saving: Mutex::default(),
            editor: Mutex::default(),
            exports: ExportJobs::default(),
            library_select: Mutex::default(),
            session_select: Mutex::default(),
            cleaning: AtomicU64::default(),
            plays: PlayRecorder::default(),
            teller: Teller::default(),
            remote: Remote::default(),
            pending_page: Mutex::default(),
            youtube: Connection::absent(),
            addons: AddonStore::new(PathBuf::from("unused-addons")),
            addons_cache: PathBuf::from("unused-addons-cache"),
        }
    }

    #[test]
    fn one_move_of_the_library_at_a_time() {
        let temp = tempfile::tempdir().unwrap();
        let state = state(Err("none".into()), temp.path().join("thumbs"));
        let guard = state.begin_move().unwrap();
        assert!(state.is_moving());
        assert!(state.begin_move().is_none());
        drop(guard);
        assert!(!state.is_moving());
        assert!(state.begin_move().is_some());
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
        let json = |change: LibraryChange| serde_json::to_value(change).unwrap();
        // The rescan failed: nothing is known of the folder.
        assert_eq!(
            json(LibraryChange::reset(None)),
            serde_json::json!({
                "added": [], "updated": [], "removed": [], "reset": true, "root_missing": null
            })
        );
        let mut report = RescanReport::default();
        assert_eq!(
            json(LibraryChange::reset(Some(&report)))["root_missing"],
            false
        );
        report.root_missing = true;
        assert_eq!(
            json(LibraryChange::reset(Some(&report)))["root_missing"],
            true
        );
    }

    #[test]
    fn a_library_that_did_not_open_says_so() {
        let temp = tempfile::tempdir().unwrap();
        let message = library_unavailable(&LibraryError::NotFound(3));
        assert_eq!(
            message,
            "The library couldn't be opened: no media with id 3"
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
