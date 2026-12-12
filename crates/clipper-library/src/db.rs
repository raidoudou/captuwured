//! The SQLite index of the library and its queries.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, params};

use crate::LibraryError;
use crate::model::{GameCount, LibraryQuery, MediaItem, MediaKind, RescanReport, UploadStatus};
use crate::probe::{Probe, probe};
use crate::relocate::{Move, rename_no_replace};
use crate::scan::{self, DiskFile, game_of, path_key};

/// Schema version (`PRAGMA user_version`).
const SCHEMA_VERSION: i32 = 1;

const SCHEMA: &str = "
CREATE TABLE media (
    id            INTEGER PRIMARY KEY,
    path          TEXT NOT NULL UNIQUE COLLATE NOCASE,
    game          TEXT NOT NULL,
    kind          TEXT NOT NULL,
    taken_at      TEXT NOT NULL,
    duration_ms   INTEGER,
    bytes         INTEGER NOT NULL,
    width         INTEGER,
    height        INTEGER,
    hdr           INTEGER NOT NULL DEFAULT 0,
    upload_status TEXT NOT NULL DEFAULT 'none',
    share_url     TEXT,
    mtime_ms      INTEGER NOT NULL
);
CREATE INDEX media_taken_at ON media (taken_at);
CREATE INDEX media_game ON media (game);
PRAGMA user_version = 1;
";

const COLUMNS: &str = "id, path, game, kind, taken_at, duration_ms, bytes, width, height, hdr, \
                       upload_status, share_url, mtime_ms";

/// The media index: one row per clip or screenshot of `<root>\<folder>\`.
pub struct Library {
    conn: Connection,
    root: PathBuf,
}

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Library").field("root", &self.root).finish()
    }
}

impl Library {
    /// Opens the index at `db` (created if absent) for the library folder
    /// `root`. An unreadable database is renamed
    /// `library.db.corrupt-<YYYYMMDD-HHMMSS>` and a new one is created.
    pub fn open(db: &Path, root: PathBuf) -> Result<Library, LibraryError> {
        if let Some(dir) = db.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = match open_conn(db) {
            Ok(conn) => conn,
            Err(e) if is_corruption(&e) => {
                let aside = corrupt_name(db);
                tracing::warn!(
                    "library index {} unreadable ({e}): renamed {}, starting a new one",
                    db.display(),
                    aside.display()
                );
                std::fs::rename(db, &aside)?;
                for suffix in ["-wal", "-shm"] {
                    let mut side = db.as_os_str().to_owned();
                    side.push(suffix);
                    let _ = std::fs::remove_file(PathBuf::from(side));
                }
                open_conn(db)?
            }
            Err(e) => return Err(e.into()),
        };
        Ok(Library { conn, root })
    }

    /// The library folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Changes the library folder; the next [`Library::rescan`] drops the
    /// rows outside it and indexes its files.
    pub fn set_root(&mut self, root: PathBuf) {
        self.root = root;
    }

    /// Brings the index in line with the disk (see the crate docs for the
    /// rules). A missing root changes nothing but `root_missing`.
    pub fn rescan(&mut self) -> Result<RescanReport, LibraryError> {
        let mut report = RescanReport::default();
        if !self.root.is_dir() {
            report.root_missing = true;
            return Ok(report);
        }
        let (disk, parts_deleted) = scan::walk(&self.root)?;
        report.parts_deleted = parts_deleted;

        let rows = self.list(&LibraryQuery::default())?;
        let mut on_disk: HashMap<String, DiskFile> =
            disk.into_iter().map(|f| (path_key(&f.path), f)).collect();
        let tx = self.conn.transaction()?;
        let mut missing = Vec::new();
        for row in rows {
            if game_of(&self.root, &row.path).is_none() {
                tx.execute("DELETE FROM media WHERE id = ?1", [row.id])?;
                report.removed.push(row.id);
                continue;
            }
            match on_disk.remove(&path_key(&row.path)) {
                Some(file) => {
                    if file.bytes != row.bytes || file.mtime_ms != row.mtime_ms {
                        let p = probe(&file.path, file.kind);
                        let item = MediaItem {
                            path: file.path,
                            game: file.game,
                            bytes: file.bytes,
                            mtime_ms: file.mtime_ms,
                            duration_ms: p.duration_ms,
                            width: p.width,
                            height: p.height,
                            hdr: p.hdr,
                            ..row
                        };
                        update_row(&tx, &item)?;
                        report.updated.push(with_name(item));
                    } else if file.game != row.game || file.path != row.path {
                        // Same file, folder renamed by case only.
                        let item = MediaItem {
                            path: file.path,
                            game: file.game,
                            ..row
                        };
                        update_row(&tx, &item)?;
                        report.updated.push(with_name(item));
                    }
                }
                None => missing.push(row),
            }
        }

        // Files gone from their path: found again if exactly one unindexed
        // file has the same size and modification time (moved or renamed).
        let mut by_key: HashMap<(u64, i64), Vec<String>> = HashMap::new();
        for (key, f) in &on_disk {
            by_key
                .entry((f.bytes, f.mtime_ms))
                .or_default()
                .push(key.clone());
        }
        let mut missing_per_key: HashMap<(u64, i64), u32> = HashMap::new();
        for row in &missing {
            *missing_per_key
                .entry((row.bytes, row.mtime_ms))
                .or_default() += 1;
        }
        for row in missing {
            let key = (row.bytes, row.mtime_ms);
            let found = match (by_key.get(&key), missing_per_key[&key]) {
                (Some(candidates), 1) if candidates.len() == 1 => on_disk.remove(&candidates[0]),
                _ => None,
            };
            match found {
                Some(file) => {
                    let stem = file.path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                    let item = MediaItem {
                        taken_at: scan::taken_at_from_name(stem).unwrap_or(row.taken_at.clone()),
                        path: file.path,
                        game: file.game,
                        kind: file.kind,
                        ..row
                    };
                    update_row(&tx, &item)?;
                    report.updated.push(with_name(item));
                }
                None => {
                    tx.execute("DELETE FROM media WHERE id = ?1", [row.id])?;
                    report.removed.push(row.id);
                }
            }
        }

        let mut new_files: Vec<DiskFile> = on_disk.into_values().collect();
        new_files.sort_by(|a, b| a.path.cmp(&b.path));
        for file in new_files {
            let meta = std::fs::metadata(&file.path)?;
            let p = probe(&file.path, file.kind);
            let item = insert_row(&tx, &file, &scan::taken_at(&file.path, &meta), p)?;
            report.added.push(item);
        }
        tx.commit()?;
        Ok(report)
    }

    /// Indexes one file just saved. `None` if it is not a `.mp4` or `.png`
    /// of `<root>\<folder>\`; a path already indexed has its row updated.
    pub fn add_file(&mut self, path: &Path) -> Result<Option<MediaItem>, LibraryError> {
        let (Some(game), Some(kind)) = (game_of(&self.root, path), MediaKind::from_path(path))
        else {
            return Ok(None);
        };
        if path.to_str().is_none() {
            return Ok(None);
        }
        let meta = std::fs::metadata(path)?;
        let file = DiskFile {
            path: path.to_path_buf(),
            game,
            kind,
            bytes: meta.len(),
            mtime_ms: scan::mtime_ms(&meta),
        };
        let p = probe(path, kind);
        let existing: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM media WHERE path = ?1",
                [path_str(path)?],
                |r| r.get(0),
            )
            .optional()?;
        let item = match existing {
            Some(id) => {
                let row = self.get(id)?;
                let item = MediaItem {
                    path: file.path,
                    game: file.game,
                    kind,
                    bytes: file.bytes,
                    mtime_ms: file.mtime_ms,
                    duration_ms: p.duration_ms,
                    width: p.width,
                    height: p.height,
                    hdr: p.hdr,
                    ..row
                };
                update_row(&self.conn, &item)?;
                with_name(item)
            }
            None => insert_row(&self.conn, &file, &scan::taken_at(path, &meta), p)?,
        };
        Ok(Some(item))
    }

    /// Indexed files matching `query`, most recent first (`taken_at`, then `id`).
    pub fn list(&self, query: &LibraryQuery) -> Result<Vec<MediaItem>, LibraryError> {
        let mut sql = format!("SELECT {COLUMNS} FROM media WHERE 1 = 1");
        let mut args: Vec<String> = Vec::new();
        let mut arg = |sql: &mut String, clause: &str, value: &str| {
            args.push(value.to_owned());
            sql.push_str(&clause.replace('?', &format!("?{}", args.len())));
        };
        if let Some(game) = &query.game {
            arg(&mut sql, " AND game = ? COLLATE NOCASE", game);
        }
        if let Some(kind) = query.kind {
            arg(&mut sql, " AND kind = ?", kind.as_str());
        }
        if let Some(from) = &query.from {
            arg(&mut sql, " AND substr(taken_at, 1, 10) >= ?", from);
        }
        if let Some(to) = &query.to {
            arg(&mut sql, " AND substr(taken_at, 1, 10) <= ?", to);
        }
        sql.push_str(" ORDER BY taken_at DESC, id DESC");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(&args), read_row)?;
        // Done here rather than with LIKE: SQLite only folds the case of ASCII.
        let search = query
            .search
            .as_deref()
            .map(str::to_lowercase)
            .filter(|s| !s.is_empty());
        let mut items = Vec::new();
        for item in rows {
            let item = item?;
            if search
                .as_deref()
                .is_none_or(|s| item.name.to_lowercase().contains(s))
            {
                items.push(item);
            }
        }
        Ok(items)
    }

    /// Number of files per game, by game name.
    pub fn games(&self) -> Result<Vec<GameCount>, LibraryError> {
        let mut stmt = self.conn.prepare(
            "SELECT game, COUNT(*) FROM media GROUP BY game COLLATE NOCASE \
             ORDER BY game COLLATE NOCASE",
        )?;
        let games = stmt
            .query_map([], |r| {
                Ok(GameCount {
                    game: r.get(0)?,
                    count: r.get::<_, i64>(1)? as u64,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(games)
    }

    pub fn get(&self, id: i64) -> Result<MediaItem, LibraryError> {
        self.conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM media WHERE id = ?1"),
                [id],
                read_row,
            )
            .optional()?
            .ok_or(LibraryError::NotFound(id))
    }

    /// Renames the file to `new_name` (cleaned) with its own extension, in
    /// its folder. Nothing left once cleaned: [`LibraryError::InvalidName`];
    /// another file has that name: [`LibraryError::NameTaken`].
    pub fn rename(&mut self, id: i64, new_name: &str) -> Result<MediaItem, LibraryError> {
        let item = self.get(id)?;
        let stem = clipper_core::library::clean_name(new_name).ok_or(LibraryError::InvalidName)?;
        let name = match item.path.extension() {
            Some(ext) => format!("{stem}.{}", ext.to_string_lossy()),
            None => stem,
        };
        let target = item.path.with_file_name(&name);
        if target == item.path {
            return Ok(item);
        }
        // A change of case only is the same file.
        let case_only = scan::same_path(&target, &item.path);
        if !case_only && target.exists() {
            return Err(LibraryError::NameTaken(target));
        }
        rename_no_replace(&item.path, &target).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                LibraryError::NameTaken(target.clone())
            } else {
                LibraryError::Io(e)
            }
        })?;
        let item = with_name(MediaItem {
            path: target,
            ..item
        });
        update_row(&self.conn, &item)?;
        Ok(item)
    }

    /// Removes rows from the index (the files are not touched).
    pub fn forget(&mut self, ids: &[i64]) -> Result<(), LibraryError> {
        let tx = self.conn.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM media WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// `(id, path)` of every row.
    pub(crate) fn all_paths(&self) -> Result<Vec<(i64, PathBuf)>, LibraryError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, path FROM media ORDER BY id")?;
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, PathBuf::from(r.get::<_, String>(1)?)))
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// New path (and game = its folder) of moved rows.
    pub(crate) fn set_paths(&mut self, moves: &[Move]) -> Result<(), LibraryError> {
        let tx = self.conn.transaction()?;
        for mv in moves {
            let game = mv
                .to
                .parent()
                .and_then(Path::file_name)
                .map(|g| g.to_string_lossy().into_owned())
                .unwrap_or_default();
            tx.execute(
                "UPDATE media SET path = ?1, game = ?2 WHERE id = ?3",
                params![path_str(&mv.to)?, game, mv.id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn open_conn(db: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(db)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    let version: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    match version {
        0 => conn.execute_batch(SCHEMA)?,
        SCHEMA_VERSION => {}
        v => {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_MISMATCH),
                Some(format!("library index from a newer version (schema {v})")),
            ));
        }
    }
    // Detects a damaged file that still has a valid header.
    let check: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if check != "ok" {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
            Some(check),
        ));
    }
    Ok(conn)
}

/// Whether the file is not a usable database (as opposed to locked, denied…).
fn is_corruption(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
    )
}

/// `<db>.corrupt-<YYYYMMDD-HHMMSS>` (local time).
fn corrupt_name(db: &Path) -> PathBuf {
    let t = clipper_core::library::local_now();
    let mut name = db.as_os_str().to_owned();
    name.push(format!(
        ".corrupt-{:04}{:02}{:02}-{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    ));
    PathBuf::from(name)
}

fn path_str(path: &Path) -> Result<&str, LibraryError> {
    path.to_str().ok_or_else(|| {
        LibraryError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidFilename,
            format!("not a Unicode path: {}", path.display()),
        ))
    })
}

fn read_row(r: &Row<'_>) -> rusqlite::Result<MediaItem> {
    let kind: String = r.get(3)?;
    let status: String = r.get(10)?;
    Ok(with_name(MediaItem {
        id: r.get(0)?,
        path: PathBuf::from(r.get::<_, String>(1)?),
        name: String::new(),
        game: r.get(2)?,
        kind: MediaKind::parse(&kind).unwrap_or(MediaKind::Clip),
        taken_at: r.get(4)?,
        duration_ms: r.get::<_, Option<i64>>(5)?.map(|v| v as u64),
        bytes: r.get::<_, i64>(6)? as u64,
        width: r.get(7)?,
        height: r.get(8)?,
        hdr: r.get(9)?,
        upload_status: UploadStatus::parse(&status),
        share_url: r.get(11)?,
        mtime_ms: r.get(12)?,
    }))
}

/// `item` with `name` set from its path.
fn with_name(mut item: MediaItem) -> MediaItem {
    item.name = item
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    item
}

fn insert_row(
    conn: &Connection,
    file: &DiskFile,
    taken_at: &str,
    p: Probe,
) -> Result<MediaItem, LibraryError> {
    conn.execute(
        "INSERT INTO media (path, game, kind, taken_at, duration_ms, bytes, width, height, hdr, \
         mtime_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            path_str(&file.path)?,
            file.game,
            file.kind.as_str(),
            taken_at,
            p.duration_ms.map(|d| d as i64),
            file.bytes as i64,
            p.width,
            p.height,
            p.hdr,
            file.mtime_ms,
        ],
    )?;
    Ok(with_name(MediaItem {
        id: conn.last_insert_rowid(),
        path: file.path.clone(),
        name: String::new(),
        game: file.game.clone(),
        kind: file.kind,
        taken_at: taken_at.to_owned(),
        duration_ms: p.duration_ms,
        bytes: file.bytes,
        width: p.width,
        height: p.height,
        hdr: p.hdr,
        upload_status: UploadStatus::None,
        share_url: None,
        mtime_ms: file.mtime_ms,
    }))
}

/// Writes every field of `item` but the upload status and link.
fn update_row(conn: &Connection, item: &MediaItem) -> Result<(), LibraryError> {
    conn.execute(
        "UPDATE media SET path = ?1, game = ?2, kind = ?3, taken_at = ?4, duration_ms = ?5, \
         bytes = ?6, width = ?7, height = ?8, hdr = ?9, mtime_ms = ?10 WHERE id = ?11",
        params![
            path_str(&item.path)?,
            item.game,
            item.kind.as_str(),
            item.taken_at,
            item.duration_ms.map(|d| d as i64),
            item.bytes as i64,
            item.width,
            item.height,
            item.hdr,
            item.mtime_ms,
            item.id,
        ],
    )?;
    Ok(())
}
