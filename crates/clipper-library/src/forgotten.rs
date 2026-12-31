//! What is kept of a media that left the index, given back when its file
//! comes back.
//!
//! A media goes with everything tied to its row: whether it is a favourite,
//! its edit settings, its shares. Taken out of the recycle bin (« Undo » of
//! the library, or « Restore » of the Explorer), its file is the same one:
//! same size, same modification time. The index then gives it all back,
//! under the same id when no other media took it.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::LibraryError;
use crate::db::{SHARE_COLUMNS, now_ms, query_shares};
use crate::model::{Share, UploadStatus};
use crate::scan::DiskFile;

/// Schema 6: what the media that left the index had. `shares`: JSON.
pub(crate) const MIGRATE_V6: &str = "
CREATE TABLE forgotten (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    media_id      INTEGER NOT NULL,
    path          TEXT NOT NULL COLLATE NOCASE,
    bytes         INTEGER NOT NULL,
    mtime_ms      INTEGER NOT NULL,
    taken_at      TEXT NOT NULL,
    favourite     INTEGER NOT NULL,
    upload_status TEXT NOT NULL,
    share_url     TEXT,
    edit          TEXT,
    shares        TEXT NOT NULL,
    forgotten_ms  INTEGER NOT NULL
);
CREATE INDEX forgotten_signature ON forgotten (bytes, mtime_ms);
PRAGMA user_version = 6;
";

/// How many media are remembered, the last ones to leave.
const KEPT: i64 = 2000;

/// What a media had when it left the index.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Forgotten {
    id: i64,
    pub media_id: i64,
    pub taken_at: String,
    pub favourite: bool,
    pub upload_status: UploadStatus,
    pub share_url: Option<String>,
    edit: Option<String>,
    shares: Vec<Share>,
}

/// Takes the media `id` out of the index, after noting what it had. An
/// unknown id does nothing.
pub(crate) fn drop_row(conn: &Connection, id: i64) -> Result<(), LibraryError> {
    // A share under way ends with its media: not one to give back.
    let mut shares = query_shares(
        conn,
        &format!("SELECT {SHARE_COLUMNS} FROM shares WHERE media_id = ?1 ORDER BY id"),
        [id],
    )?;
    shares.retain(|share| !share.stage.is_open());
    let shares = serde_json::to_string(&shares).unwrap_or_else(|_| "[]".into());
    let noted = conn.execute(
        "INSERT INTO forgotten (media_id, path, bytes, mtime_ms, taken_at, favourite, \
         upload_status, share_url, edit, shares, forgotten_ms) \
         SELECT id, path, bytes, mtime_ms, taken_at, favourite, upload_status, share_url, \
         (SELECT data FROM edits WHERE media_id = media.id), ?2, ?3 FROM media WHERE id = ?1",
        params![id, shares, now_ms()],
    )?;
    if noted > 0 {
        conn.execute(
            "DELETE FROM forgotten WHERE id <= ?1",
            [conn.last_insert_rowid() - KEPT],
        )?;
    }
    conn.execute("DELETE FROM media WHERE id = ?1", [id])?;
    Ok(())
}

/// What the file `file`, about to be indexed, had when it left the index:
/// the one noted at the same path, else the only one of its size and
/// modification time (restored elsewhere, renamed since). Two of them (a
/// clip and its copy) say nothing of which is which: `None`.
pub(crate) fn recall(
    conn: &Connection,
    file: &DiskFile,
) -> Result<Option<Forgotten>, LibraryError> {
    let mut stmt = conn.prepare(
        "SELECT id, media_id, path, taken_at, favourite, upload_status, share_url, edit, shares \
         FROM forgotten WHERE bytes = ?1 AND mtime_ms = ?2 ORDER BY id DESC",
    )?;
    let mut found = stmt
        .query_map(params![file.bytes as i64, file.mtime_ms], |r| {
            let status: String = r.get(5)?;
            let shares: String = r.get(8)?;
            Ok((
                r.get::<_, String>(2)?,
                Forgotten {
                    id: r.get(0)?,
                    media_id: r.get(1)?,
                    taken_at: r.get(3)?,
                    favourite: r.get(4)?,
                    upload_status: UploadStatus::parse(&status),
                    share_url: r.get(6)?,
                    edit: r.get(7)?,
                    shares: serde_json::from_str(&shares).unwrap_or_default(),
                },
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let here = found
        .iter()
        .position(|(path, _)| same_path(Path::new(path), &file.path));
    let index = match here {
        Some(index) => index,
        None if found.len() == 1 => 0,
        None => return Ok(None),
    };
    let mut kept = found.swap_remove(index).1;
    if matches!(
        kept.upload_status,
        UploadStatus::Queued | UploadStatus::Uploading
    ) {
        // Its share ended with it.
        kept.upload_status = UploadStatus::None;
    }
    Ok(Some(kept))
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Whether no media has the id `id` now.
pub(crate) fn id_free(conn: &Connection, id: i64) -> Result<bool, LibraryError> {
    Ok(conn
        .query_row("SELECT 1 FROM media WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_none())
}

/// Gives the edit settings and the shares of `kept` to the media `id`, just
/// indexed again; it is no longer noted as gone.
pub(crate) fn give_back(conn: &Connection, id: i64, kept: &Forgotten) -> Result<(), LibraryError> {
    if let Some(edit) = &kept.edit {
        conn.execute(
            "INSERT INTO edits (media_id, data, updated_at) VALUES (?1, ?2, ?3)",
            params![id, edit, now_ms()],
        )?;
    }
    for share in &kept.shares {
        // Its id is never given to another share (`AUTOINCREMENT`): free.
        // Its copy may have gone with the cache meanwhile.
        let copy = share
            .copy_path
            .as_ref()
            .filter(|copy| copy.is_file())
            .and_then(|copy| copy.to_str());
        conn.execute(
            &format!(
                "INSERT OR IGNORE INTO shares ({SHARE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, \
                 ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)"
            ),
            params![
                share.id,
                id,
                share.destination,
                share.settings,
                share.manual,
                share.stage.as_str(),
                f64::from(share.progress),
                share.error,
                share.attempts,
                share.next_try_ms,
                share.chunks_confirmed,
                share.chunk_key,
                copy,
                share.remote_id,
                share.url,
                share.note,
                share.created_ms,
                share.updated_ms,
            ],
        )?;
    }
    conn.execute("DELETE FROM forgotten WHERE id = ?1", [kept.id])?;
    Ok(())
}
