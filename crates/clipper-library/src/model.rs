//! What the library index holds and what its queries return.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A clip (`.mp4`) or a screenshot (`.png`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Clip,
    Screenshot,
}

impl MediaKind {
    /// Kind of a file, from its extension (case ignored): `mp4` or `png`.
    pub fn from_path(path: &std::path::Path) -> Option<MediaKind> {
        let ext = path.extension()?.to_str()?;
        if ext.eq_ignore_ascii_case("mp4") {
            Some(MediaKind::Clip)
        } else if ext.eq_ignore_ascii_case("png") {
            Some(MediaKind::Screenshot)
        } else {
            None
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            MediaKind::Clip => "clip",
            MediaKind::Screenshot => "screenshot",
        }
    }

    pub(crate) fn parse(s: &str) -> Option<MediaKind> {
        match s {
            "clip" => Some(MediaKind::Clip),
            "screenshot" => Some(MediaKind::Screenshot),
            _ => None,
        }
    }
}

/// Where a media item is in the upload pipeline (Plan 6; always `None` before).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UploadStatus {
    #[default]
    None,
    Queued,
    Uploading,
    Done,
    Failed,
}

impl UploadStatus {
    pub(crate) fn parse(s: &str) -> UploadStatus {
        match s {
            "queued" => UploadStatus::Queued,
            "uploading" => UploadStatus::Uploading,
            "done" => UploadStatus::Done,
            "failed" => UploadStatus::Failed,
            _ => UploadStatus::None,
        }
    }
}

/// One indexed file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: i64,
    pub path: PathBuf,
    /// File name, extension included.
    pub name: String,
    /// Name of the game folder the file is in.
    pub game: String,
    pub kind: MediaKind,
    /// Local time, `"YYYY-MM-DD HH:MM:SS"`.
    pub taken_at: String,
    pub duration_ms: Option<u64>,
    pub bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub hdr: bool,
    pub upload_status: UploadStatus,
    pub share_url: Option<String>,
    /// Modification time, milliseconds since the Unix epoch.
    pub mtime_ms: i64,
}

/// Filter of [`crate::Library::list`]; every `None` field matches everything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryQuery {
    pub game: Option<String>,
    pub kind: Option<MediaKind>,
    /// First day included, `"YYYY-MM-DD"`.
    pub from: Option<String>,
    /// Last day included, `"YYYY-MM-DD"`.
    pub to: Option<String>,
    /// Part of the file name, case ignored.
    pub search: Option<String>,
}

/// Number of indexed files of a game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameCount {
    pub game: String,
    pub count: u64,
}

/// What a rescan changed in the index.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RescanReport {
    pub added: Vec<MediaItem>,
    /// Changed files, and files found again after a move or a rename (same `id`).
    pub updated: Vec<MediaItem>,
    pub removed: Vec<i64>,
    /// Orphan `.part` files of the app older than 10 minutes, deleted.
    pub parts_deleted: u32,
    /// The library folder does not exist (unplugged disk…): nothing was removed.
    pub root_missing: bool,
    /// Rows of files outside the library folder (an old folder) kept because
    /// their drive or network share cannot be reached now.
    pub kept_offline: u32,
    /// Game folders that could not be listed completely (their names, in
    /// order): their rows were left alone, and no row was removed.
    pub incomplete: Vec<String>,
}

impl RescanReport {
    /// Whether the rescan changed nothing in the index.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.updated.is_empty() && self.removed.is_empty()
    }
}
