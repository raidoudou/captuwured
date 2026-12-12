//! Raidtech Clipper media library: SQLite index of the clips and screenshots
//! of `<root>\<game>\`, kept in line with the disk by a rescan, plus renaming
//! and moving the library to another folder, the thumbnails ([`Thumbnailer`]) and
//! the deletion to the recycle bin ([`move_to_recycle_bin`]).
//!
//! Rescan rules ([`Library::rescan`]):
//! - missing root (unplugged disk…): `root_missing`, **no** row removed;
//! - a row is never removed while its file exists at its recorded path,
//!   even outside the current root (root changed without moving the files,
//!   interrupted move): such rows stay listed;
//! - a game folder that cannot be listed completely: its rows stay untouched,
//!   and no missing row is removed during that rescan;
//! - `<root>\<folder>\*.part` older than 10 minutes: deleted (an orphan of a
//!   crash); more recent: kept (a save in progress);
//! - known path, same `(bytes, mtime_ms)`: nothing; changed: metadata read again;
//! - row whose file is gone: attached to the one unindexed file with the same
//!   `(bytes, mtime_ms)` if there is exactly one (moved or renamed: `id`,
//!   upload status and link kept, game = new folder), removed otherwise;
//! - new file: added.

mod db;
mod model;
mod probe;
mod recycle;
mod relocate;
mod scan;
mod thumbs;

use std::path::PathBuf;

pub use db::{Library, ProbeCache, RescanPlan};
pub use model::{GameCount, LibraryQuery, MediaItem, MediaKind, RescanReport, UploadStatus};
pub use recycle::{RecycleReport, move_to_recycle_bin};
pub use relocate::{Move, MoveProgress, MoveReport, move_files};
#[doc(hidden)]
pub use thumbs::ThumbStats;
pub use thumbs::{THUMB_WIDTH, Thumbnailer, frame_time_us};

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
}

/// `%LOCALAPPDATA%\Raidtech Clipper\thumbs` (a cache: rebuilt when missing).
pub fn default_thumbs_dir() -> Result<PathBuf, LibraryError> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or_else(|| {
        LibraryError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "LOCALAPPDATA is not set",
        ))
    })?;
    Ok(PathBuf::from(local).join("Raidtech Clipper").join("thumbs"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn thumbnails_are_in_local_app_data() {
        let dir = super::default_thumbs_dir().unwrap();
        assert!(
            dir.ends_with(r"Raidtech Clipper\thumbs"),
            "{}",
            dir.display()
        );
        let local = std::env::var_os("LOCALAPPDATA").unwrap();
        assert!(dir.starts_with(local));
    }
}
