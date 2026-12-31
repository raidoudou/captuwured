//! Captuwured media library: SQLite index of the clips and screenshots
//! of `<root>\<game>\`, kept in line with the disk by a rescan, plus renaming
//! and moving the library to another folder, the thumbnails ([`Thumbnailer`]) and
//! the deletion to the recycle bin ([`move_to_recycle_bin`]). The index also
//! keeps the edit settings of each media ([`Library::edit`],
//! [`Library::set_edit`]), tied to its `id`: kept when the file is renamed
//! or moved, removed with its row (and given back with the rest when the same
//! file is indexed again: out of the recycle bin…). So are its shares ([`Share`],
//! [`Library::add_share`]): at most one open or done per media and
//! destination. The upload status and link of a media are written only by
//! [`Library::set_upload_state`], and whether it is a favourite by
//! [`Library::set_favourite`].
//!
//! Rescan rules ([`Library::rescan`]):
//! - missing root (unplugged disk…): `root_missing`, **no** row removed;
//! - a row is never removed, nor given to another file, while its file
//!   exists at its recorded path, even outside the current root (root changed
//!   without moving the files, interrupted move): such rows stay listed;
//! - a row outside the current root whose drive or network share cannot be
//!   reached stays too (`kept_offline`): nothing says its file is gone;
//! - a game folder that cannot be listed completely (`incomplete`): its rows
//!   stay untouched, and no missing row is removed during that rescan. A
//!   folder Windows refuses to list and that holds no row is ignored instead
//!   (`System Volume Information` in a library that is the root of a drive);
//! - `<root>\<folder>\<name> <date>.<ext>.part`, `<ext>` a format the app
//!   writes (`mp4`, `png`, `mkv`, `webm`, `gif`, `m4a`, `jpg`, `webp`; the date maybe
//!   followed by ` (n)`, ` (édité)`, ` (vertical)`, ` (Discord)`), named as the app names
//!   its files and exported copies, older than 10 minutes: deleted (an orphan of a crash);
//!   more recent: kept (a save in progress). Any other `.part` is another
//!   program's file (a download in progress…): never deleted;
//! - known path, same `(bytes, mtime_ms)`: nothing; changed: metadata read again;
//! - row whose file is gone: attached to the one unindexed file with the same
//!   `(bytes, mtime_ms)` if there is exactly one (moved or renamed: `id`,
//!   upload status and link kept, game = new folder), removed otherwise;
//! - new file: added.
//!
//! The index also keeps the plays of the games ([`Library::start_play`]),
//! tied to no media; with them, [`sessions`] makes the evenings of play, and
//! [`periods`] the recap of a week, a month or a year. [`cleaning`] tells what
//! may be removed.

mod assign;
pub mod cleaning;
mod db;
mod forgotten;
mod model;
pub mod periods;
mod probe;
mod recycle;
mod relocate;
mod scan;
pub mod sessions;
mod thumbs;

use std::path::PathBuf;

pub use assign::{AssignKept, AssignReport, reassigned_name};
pub use db::{Library, ProbeCache, RescanPlan};
pub use model::{
    GameCount, LibraryQuery, MediaItem, MediaKind, RescanReport, Share, ShareStage, UploadStatus,
};
pub use recycle::{RecycleReport, bring_back, move_to_recycle_bin};
pub use relocate::{Move, MoveProgress, MoveReport, move_files, rename_no_replace};
pub use scan::{given_name, is_copy_name, volume_offline};
#[doc(hidden)]
pub use thumbs::ThumbStats;
pub use thumbs::{THUMB_WIDTH, Thumbnailer, encode_jpeg, frame_time_us, scale_for_jpeg};

/// Errors of the library.
#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("library index: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("no media with id {0}")]
    NotFound(i64),
    #[error("name already taken: {}", .0.display())]
    NameTaken(PathBuf),
    #[error("invalid name")]
    InvalidName,
    #[error("recycle bin: {0}")]
    Recycle(String),
    #[error("thumbnail: {0}")]
    Thumbnail(String),
    /// A share of this media to this destination is open or done already:
    /// the existing one (boxed: it would make every result of the crate
    /// large).
    #[error("already shared there (share {})", .0.id)]
    ShareExists(Box<Share>),
}

/// `%LOCALAPPDATA%\Captuwured\thumbs` (a cache: rebuilt when missing).
pub fn default_thumbs_dir() -> Result<PathBuf, LibraryError> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or_else(|| {
        LibraryError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "LOCALAPPDATA is not set",
        ))
    })?;
    Ok(PathBuf::from(local)
        .join(clipper_core::app_dirs::APP_DIR_NAME)
        .join("thumbs"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn thumbnails_are_in_local_app_data() {
        let dir = super::default_thumbs_dir().unwrap();
        assert!(dir.ends_with(r"Captuwured\thumbs"), "{}", dir.display());
        let local = std::env::var_os("LOCALAPPDATA").unwrap();
        assert!(dir.starts_with(local));
    }
}
