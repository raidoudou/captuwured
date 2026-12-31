//! The SQLite index of the library and its queries.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, TransactionBehavior, params};

use crate::LibraryError;
use crate::forgotten::{self, MIGRATE_V6};
use crate::model::{
    GameCount, LibraryQuery, MediaItem, MediaKind, RescanReport, Share, ShareStage, UploadStatus,
};
use crate::probe::{Probe, probe};
use crate::relocate::{Move, rename_no_replace};
use crate::scan::{self, DiskFile, game_of, path_key};
use crate::sessions::Play;

/// Schema version (`PRAGMA user_version`).
const SCHEMA_VERSION: i32 = 6;

/// Schema 1, as the first version created it (frozen: a new index runs it,
/// then the migrations).
const SCHEMA_V1: &str = "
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

/// Schema 1 → 2: the edit settings of a media (JSON opaque to the library),
/// deleted with its row.
const MIGRATE_V2: &str = "
CREATE TABLE edits (
    media_id   INTEGER PRIMARY KEY REFERENCES media(id) ON DELETE CASCADE,
    data       TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
PRAGMA user_version = 2;
";

/// Schema 2 → 3: the shares (Plan 6), deleted with their media.
/// `chunk_key` is the key of the chunked upload `chunks_confirmed` counts for.
/// `AUTOINCREMENT`: the id of a share deleted with its media is never given
/// to another one (a thread of the app may still work for it).
const MIGRATE_V3: &str = "
CREATE TABLE shares (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    media_id         INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
    destination      TEXT NOT NULL,
    settings         TEXT NOT NULL,
    manual           INTEGER NOT NULL,
    stage            TEXT NOT NULL,
    progress         REAL NOT NULL DEFAULT 0,
    error            TEXT,
    attempts         INTEGER NOT NULL DEFAULT 0,
    next_try_ms      INTEGER,
    chunks_confirmed INTEGER NOT NULL DEFAULT 0,
    chunk_key        TEXT,
    copy_path        TEXT,
    remote_id        TEXT,
    url              TEXT,
    note             TEXT,
    created_ms       INTEGER NOT NULL,
    updated_ms       INTEGER NOT NULL
);
CREATE INDEX shares_media ON shares (media_id, destination);
PRAGMA user_version = 3;
";

/// Schema 4: the plays of the games, tied to no media.
const MIGRATE_V4: &str = "
CREATE TABLE plays (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    game       TEXT NOT NULL,
    exe        TEXT NOT NULL,
    started_at TEXT NOT NULL,
    ended_at   TEXT NOT NULL,
    seconds    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX plays_started_at ON plays (started_at);
PRAGMA user_version = 4;
";

/// Schema 5: the favourites.
const MIGRATE_V5: &str = "
ALTER TABLE media ADD COLUMN favourite INTEGER NOT NULL DEFAULT 0;
PRAGMA user_version = 5;
";

pub(crate) const SHARE_COLUMNS: &str = "id, media_id, destination, settings, manual, stage, progress, error, \
                             attempts, next_try_ms, chunks_confirmed, chunk_key, copy_path, \
                             remote_id, url, note, created_ms, updated_ms";

/// SQL list of the open stages, for `stage IN (…)`.
const OPEN_STAGES: &str = "'pending', 'copying', 'uploading', 'linking', 'publishing'";

const COLUMNS: &str = "id, path, game, kind, taken_at, duration_ms, bytes, width, height, hdr, \
                       upload_status, share_url, mtime_ms, favourite";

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

    /// Changes the library folder; the next rescan indexes its files. Rows
    /// outside it stay while their file exists (files left in the old
    /// folder are still listed).
    pub fn set_root(&mut self, root: PathBuf) {
        self.root = root;
    }

    /// Brings the index in line with the disk (see the crate docs for the
    /// rules): [`Library::prepare_rescan`], [`RescanPlan::probe`] and
    /// [`Library::rescan_with`] in a row. A caller that shares the library
    /// behind a lock runs the probe step without the lock instead.
    pub fn rescan(&mut self) -> Result<RescanReport, LibraryError> {
        let cache = self.prepare_rescan()?.probe();
        self.rescan_with(cache)
    }

    /// First step of a rescan (cheap): what the index holds now.
    pub fn prepare_rescan(&self) -> Result<RescanPlan, LibraryError> {
        let mut known = HashMap::new();
        let mut signatures = HashSet::new();
        let mut stmt = self
            .conn
            .prepare("SELECT path, bytes, mtime_ms FROM media")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)? as u64,
                r.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (path, bytes, mtime_ms) = row?;
            known.insert(path_key(Path::new(&path)), (bytes, mtime_ms));
            signatures.insert((bytes, mtime_ms));
        }
        Ok(RescanPlan {
            root: self.root.clone(),
            known,
            signatures,
        })
    }

    /// Last step of a rescan: lists the disk again (metadata only) and
    /// updates the index, with the probes of `cache` when they still match
    /// the file (other files are probed here). Never removes a row whose file
    /// exists, nor a row of a game folder that could not be listed.
    pub fn rescan_with(&mut self, cache: ProbeCache) -> Result<RescanReport, LibraryError> {
        let mut report = RescanReport::default();
        if !self.root.is_dir() {
            report.root_missing = true;
            return Ok(report);
        }
        let mut walk = scan::walk(&self.root, true)?;
        report.parts_deleted = walk.parts_deleted;
        let probe_of = |file: &DiskFile| -> Probe {
            cache
                .probes
                .get(&(path_key(&file.path), file.bytes, file.mtime_ms))
                .copied()
                .unwrap_or_else(|| probe(&file.path, file.kind))
        };

        let rows = self.list(&LibraryQuery::default())?;
        // A folder Windows never lets the app list (`System Volume
        // Information` when the library is the root of a drive…) and that
        // holds nothing of the index hides no indexed file: it is ignored,
        // or no row would ever be removed again.
        let indexed_games: HashSet<String> = rows
            .iter()
            .filter_map(|row| game_of(&self.root, &row.path))
            .map(|game| game.to_lowercase())
            .collect();
        walk.incomplete
            .retain(|key, dir| !dir.denied || indexed_games.contains(key));
        report.incomplete = walk.incomplete.values().map(|d| d.name.clone()).collect();
        report.incomplete.sort();
        // Whether the drive or the share of a path cannot be reached now,
        // asked once per volume (a share that is away answers slowly).
        let mut volumes: HashMap<PathBuf, bool> = HashMap::new();
        let mut offline = |path: &Path| {
            scan::volume_root(path).is_some_and(|volume| {
                *volumes
                    .entry(volume)
                    .or_insert_with_key(|volume| !volume.is_dir())
            })
        };
        let mut on_disk: HashMap<String, DiskFile> = walk
            .files
            .iter()
            .map(|f| (path_key(&f.path), f.clone()))
            .collect();
        let tx = self.conn.transaction()?;
        let mut missing = Vec::new();
        for row in rows {
            let game = game_of(&self.root, &row.path);
            match on_disk.remove(&path_key(&row.path)) {
                Some(file) if file.bytes != row.bytes || file.mtime_ms != row.mtime_ms => {
                    let p = probe_of(&file);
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
                }
                Some(file) => {
                    if file.game != row.game || file.path != row.path {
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
                // Not listed, but its folder could not be read entirely.
                None if game.as_deref().is_some_and(|g| walk.is_incomplete(g)) => {}
                // Outside the root (old folder, interrupted move…): kept
                // while its disk is unplugged or its share away (nothing
                // says the file is gone)…
                None if game.is_none() && offline(&row.path) => report.kept_offline += 1,
                // … and while the file is there.
                None if game.is_none() && row.path.is_file() => {}
                // A file back at its path since the listing is not gone:
                // its row is neither removed nor given to another file.
                None if row.path.is_file() => {}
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
                // An incomplete listing may have missed where it went.
                None if !walk.incomplete.is_empty() => {}
                None => {
                    forgotten::drop_row(&tx, row.id)?;
                    report.removed.push(row.id);
                }
            }
        }

        let mut new_files: Vec<DiskFile> = on_disk.into_values().collect();
        new_files.sort_by(|a, b| a.path.cmp(&b.path));
        for file in new_files {
            let p = probe_of(&file);
            let item = insert_row(&tx, &file, &scan::taken_at(&file.path, file.created), p)?;
            // Gone a moment ago under another name, and back with its id.
            report.removed.retain(|id| *id != item.id);
            report.added.push(item);
        }
        tx.commit()?;
        Ok(report)
    }

    /// Indexes one file just saved. `None` if it is not a `.mp4` or `.png`
    /// of `<root>\<folder>\`; a path already indexed has its row updated.
    pub fn add_file(&mut self, path: &Path) -> Result<Option<MediaItem>, LibraryError> {
        let root = self.root.clone();
        self.index_file(&root, path)
    }

    /// Like [`add_file`](Self::add_file), for a media back from the recycle
    /// bin: its `<folder>\<file>` may be in an older library folder, whose
    /// media are still listed.
    pub fn restore_file(&mut self, path: &Path) -> Result<Option<MediaItem>, LibraryError> {
        match path.parent().and_then(Path::parent) {
            Some(root) => self.index_file(root, path),
            None => Ok(None),
        }
    }

    fn index_file(&mut self, root: &Path, path: &Path) -> Result<Option<MediaItem>, LibraryError> {
        let (Some(game), Some(kind)) = (game_of(root, path), MediaKind::from_path(path)) else {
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
            created: scan::created(&meta),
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
            None => {
                let tx = self.conn.transaction()?;
                let item = insert_row(&tx, &file, &scan::taken_at(path, file.created), p)?;
                tx.commit()?;
                item
            }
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
        if query.favourites {
            sql.push_str(" AND favourite");
        }
        sql.push_str(" ORDER BY taken_at DESC, id DESC");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(&args), read_row)?;
        // In the name of the file or of its game. Done here rather than with
        // LIKE: SQLite only folds the case of ASCII.
        let search = query
            .search
            .as_deref()
            .map(str::to_lowercase)
            .filter(|s| !s.is_empty());
        let mut items = Vec::new();
        for item in rows {
            let item = item?;
            if search.as_deref().is_none_or(|s| {
                item.name.to_lowercase().contains(s) || item.game.to_lowercase().contains(s)
            }) {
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

    /// Puts the media `ids` in the favourites, or takes them out (`on`
    /// false): those found, as indexed now, in the order of `ids`.
    pub fn set_favourite(&mut self, ids: &[i64], on: bool) -> Result<Vec<MediaItem>, LibraryError> {
        let tx = self.conn.transaction()?;
        let mut found = Vec::new();
        for &id in ids {
            if tx.execute(
                "UPDATE media SET favourite = ?1 WHERE id = ?2",
                params![on, id],
            )? > 0
            {
                found.push(id);
            }
        }
        tx.commit()?;
        found.into_iter().map(|id| self.get(id)).collect()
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

    /// The edit settings saved for the media `id` (JSON, opaque here), if
    /// any. An unknown `id` has none.
    pub fn edit(&self, id: i64) -> Result<Option<String>, LibraryError> {
        Ok(self
            .conn
            .query_row("SELECT data FROM edits WHERE media_id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// Saves (`Some`) or clears (`None`) the edit settings of the media `id`;
    /// they stay with it when its file is renamed or moved and go when its
    /// row is removed. Unknown `id`: [`LibraryError::NotFound`].
    pub fn set_edit(&mut self, id: i64, data: Option<&str>) -> Result<(), LibraryError> {
        let tx = self.conn.transaction()?;
        let known = tx
            .query_row("SELECT 1 FROM media WHERE id = ?1", [id], |_| Ok(()))
            .optional()?
            .is_some();
        if !known {
            return Err(LibraryError::NotFound(id));
        }
        match data {
            Some(data) => tx.execute(
                "INSERT INTO edits (media_id, data, updated_at) VALUES (?1, ?2, ?3) \
                 ON CONFLICT (media_id) DO UPDATE SET data = excluded.data, \
                 updated_at = excluded.updated_at",
                params![id, data, now_ms()],
            )?,
            None => tx.execute("DELETE FROM edits WHERE media_id = ?1", [id])?,
        };
        tx.commit()?;
        Ok(())
    }

    /// Records that `game` (`exe`) started at `at` (local time, as
    /// `taken_at`). Returns the id of the play.
    pub fn start_play(&mut self, game: &str, exe: &str, at: &str) -> Result<i64, LibraryError> {
        self.conn.execute(
            "INSERT INTO plays (game, exe, started_at, ended_at) VALUES (?1, ?2, ?3, ?3)",
            params![game, exe, at],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The play `id` lasts until `ended_at`, `seconds` played. `false`: there
    /// is no such play (erased since).
    pub fn extend_play(
        &mut self,
        id: i64,
        ended_at: &str,
        seconds: u64,
    ) -> Result<bool, LibraryError> {
        let changed = self.conn.execute(
            "UPDATE plays SET ended_at = ?2, seconds = ?3 WHERE id = ?1",
            params![id, ended_at, seconds as i64],
        )?;
        Ok(changed == 1)
    }

    /// Every play recorded, oldest first.
    pub fn plays(&self) -> Result<Vec<Play>, LibraryError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, game, exe, started_at, ended_at, seconds FROM plays \
             ORDER BY started_at, id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Play {
                id: row.get(0)?,
                game: row.get(1)?,
                exe: row.get(2)?,
                started_at: row.get(3)?,
                ended_at: row.get(4)?,
                seconds: row.get::<_, i64>(5)?.max(0) as u64,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Erases every play (the media stay). Returns how many there were.
    pub fn erase_plays(&mut self) -> Result<u64, LibraryError> {
        Ok(self.conn.execute("DELETE FROM plays", [])? as u64)
    }

    /// Removes rows from the index (the files are not touched), and their
    /// edit settings. What they had is noted, and given back to a file that
    /// comes back (out of the recycle bin…).
    pub fn forget(&mut self, ids: &[i64]) -> Result<(), LibraryError> {
        let tx = self.conn.transaction()?;
        for id in ids {
            forgotten::drop_row(&tx, *id)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Sets the upload status and the link of the media `id` (`None`: no
    /// link). The only write of these columns: renames, moves and rescans
    /// keep them. Unknown `id`: [`LibraryError::NotFound`].
    pub fn set_upload_state(
        &mut self,
        media_id: i64,
        status: UploadStatus,
        url: Option<&str>,
    ) -> Result<(), LibraryError> {
        let changed = self.conn.execute(
            "UPDATE media SET upload_status = ?1, share_url = ?2 WHERE id = ?3",
            params![status.as_str(), url, media_id],
        )?;
        if changed == 0 {
            return Err(LibraryError::NotFound(media_id));
        }
        Ok(())
    }

    /// Records a new share of the media `media_id` to `destination`, stage
    /// `pending`. Refused with [`LibraryError::ShareExists`] (the existing
    /// share) when one is open or done for that media and destination;
    /// unknown media: [`LibraryError::NotFound`].
    pub fn add_share(
        &mut self,
        media_id: i64,
        destination: &str,
        settings: &str,
        manual: bool,
    ) -> Result<Share, LibraryError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let known = tx
            .query_row("SELECT 1 FROM media WHERE id = ?1", [media_id], |_| Ok(()))
            .optional()?
            .is_some();
        if !known {
            return Err(LibraryError::NotFound(media_id));
        }
        if let Some(existing) = live_share(&tx, media_id, destination, None)? {
            return Err(LibraryError::ShareExists(Box::new(existing)));
        }
        let now = now_ms();
        tx.execute(
            "INSERT INTO shares (media_id, destination, settings, manual, stage, created_ms, \
             updated_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![
                media_id,
                destination,
                settings,
                manual,
                ShareStage::Pending.as_str(),
                now
            ],
        )?;
        let share = share_by_id(&tx, tx.last_insert_rowid())?;
        tx.commit()?;
        Ok(share)
    }

    /// The share `id`; unknown (or deleted with its media):
    /// [`LibraryError::NotFound`].
    pub fn share(&self, id: i64) -> Result<Share, LibraryError> {
        share_by_id(&self.conn, id)
    }

    /// The open shares (see [`ShareStage::is_open`]), oldest first.
    pub fn open_shares(&self) -> Result<Vec<Share>, LibraryError> {
        query_shares(
            &self.conn,
            &format!(
                "SELECT {SHARE_COLUMNS} FROM shares WHERE stage IN ({OPEN_STAGES}) \
                 ORDER BY created_ms, id"
            ),
            [],
        )
    }

    /// At most `limit` shares, most recently updated first.
    pub fn recent_shares(&self, limit: u32) -> Result<Vec<Share>, LibraryError> {
        query_shares(
            &self.conn,
            &format!(
                "SELECT {SHARE_COLUMNS} FROM shares ORDER BY updated_ms DESC, id DESC LIMIT ?1"
            ),
            [i64::from(limit)],
        )
    }

    /// Every share of the media `media_id`, oldest first.
    pub fn shares_of(&self, media_id: i64) -> Result<Vec<Share>, LibraryError> {
        query_shares(
            &self.conn,
            &format!(
                "SELECT {SHARE_COLUMNS} FROM shares WHERE media_id = ?1 ORDER BY created_ms, id"
            ),
            [media_id],
        )
    }

    /// Writes every field of `s` but its id, media and creation time, and
    /// sets `updated_ms` to now. A share gone (deleted with its media):
    /// [`LibraryError::NotFound`], nothing written.
    pub fn update_share(&mut self, s: &Share) -> Result<(), LibraryError> {
        let changed = self.conn.execute(
            "UPDATE shares SET destination = ?1, settings = ?2, manual = ?3, stage = ?4, \
             progress = ?5, error = ?6, attempts = ?7, next_try_ms = ?8, chunks_confirmed = ?9, \
             chunk_key = ?10, copy_path = ?11, remote_id = ?12, url = ?13, note = ?14, \
             updated_ms = ?15 WHERE id = ?16",
            params![
                s.destination,
                s.settings,
                s.manual,
                s.stage.as_str(),
                f64::from(s.progress),
                s.error,
                s.attempts,
                s.next_try_ms,
                s.chunks_confirmed,
                s.chunk_key,
                s.copy_path.as_deref().map(path_str).transpose()?,
                s.remote_id,
                s.url,
                s.note,
                now_ms(),
                s.id,
            ],
        )?;
        if changed == 0 {
            return Err(LibraryError::NotFound(s.id));
        }
        Ok(())
    }

    /// Starts a failed or cancelled share again: stage `pending`, attempts,
    /// error, next try and chunk progress (`chunks_confirmed`, `chunk_key`)
    /// cleared, the copy kept. Another share of that media and destination
    /// open or done: [`LibraryError::ShareExists`] (that one), nothing
    /// changed. A share open or done already is returned unchanged.
    pub fn reopen_share(&mut self, id: i64) -> Result<Share, LibraryError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let share = share_by_id(&tx, id)?;
        if !matches!(share.stage, ShareStage::Failed | ShareStage::Cancelled) {
            return Ok(share);
        }
        if let Some(existing) = live_share(&tx, share.media_id, &share.destination, Some(id))? {
            return Err(LibraryError::ShareExists(Box::new(existing)));
        }
        tx.execute(
            "UPDATE shares SET stage = ?1, progress = 0, error = NULL, attempts = 0, \
             next_try_ms = NULL, chunks_confirmed = 0, chunk_key = NULL, updated_ms = ?2 \
             WHERE id = ?3",
            params![ShareStage::Pending.as_str(), now_ms(), id],
        )?;
        let share = share_by_id(&tx, id)?;
        tx.commit()?;
        Ok(share)
    }

    /// Deletes the shares `ids` that are closed (see [`ShareStage::is_open`]):
    /// the stage is checked by the `DELETE` itself, so a share reopened
    /// meanwhile is never deleted. Unknown ids are skipped. Returns how many
    /// rows went.
    pub fn delete_shares(&mut self, ids: &[i64]) -> Result<u32, LibraryError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut deleted = 0u32;
        {
            let mut stmt = tx.prepare(&format!(
                "DELETE FROM shares WHERE id = ?1 AND stage NOT IN ({OPEN_STAGES})"
            ))?;
            for id in ids {
                deleted += u32::try_from(stmt.execute([id])?).unwrap_or(u32::MAX);
            }
        }
        tx.commit()?;
        Ok(deleted)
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

/// What the index held when a rescan started ([`Library::prepare_rescan`]).
#[derive(Debug, Clone)]
pub struct RescanPlan {
    root: PathBuf,
    /// Indexed path (key) → `(bytes, mtime_ms)`.
    known: HashMap<String, (u64, i64)>,
    /// `(bytes, mtime_ms)` of every row: a file with one of them is likely
    /// an indexed file moved or renamed, which needs no probe.
    signatures: HashSet<(u64, i64)>,
}

impl RescanPlan {
    /// Second step of a rescan, the slow one, which does not touch the
    /// index (run it without holding the library lock): lists the disk and
    /// reads the metadata of the new and changed files. Changes nothing on
    /// disk; a listing error gives an empty cache (the last step decides).
    pub fn probe(self) -> ProbeCache {
        let mut cache = ProbeCache::default();
        if !self.root.is_dir() {
            return cache;
        }
        let Ok(walk) = scan::walk(&self.root, false) else {
            return cache;
        };
        for file in walk.files {
            let key = path_key(&file.path);
            let sig = (file.bytes, file.mtime_ms);
            if self.known.get(&key) == Some(&sig) || self.signatures.contains(&sig) {
                continue;
            }
            let p = probe(&file.path, file.kind);
            cache.probes.insert((key, file.bytes, file.mtime_ms), p);
        }
        cache
    }
}

/// Metadata read by [`RescanPlan::probe`], keyed by file and version
/// (path, size, modification time): a file changed since is probed again.
#[derive(Debug, Clone, Default)]
pub struct ProbeCache {
    probes: HashMap<(String, u64, i64), Probe>,
}

fn open_conn(db: &Path) -> rusqlite::Result<Connection> {
    let mut conn = Connection::open(db)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    // FULL: a committed move or rename survives a power loss.
    conn.pragma_update(None, "synchronous", "FULL")?;
    // Per connection, off by default: without it, the edits of a removed
    // media would stay (and go to the next media given its id).
    conn.pragma_update(None, "foreign_keys", true)?;
    if user_version(&conn)? != SCHEMA_VERSION {
        // Before anything changes: an older version of the app cannot open
        // a migrated index.
        backup_before_migration(&conn, db);
        // Immediate: another process opening the same index waits, then
        // sees the version this one wrote.
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version = user_version(&tx)?;
        if !(0..=SCHEMA_VERSION).contains(&version) {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_MISMATCH),
                Some(format!(
                    "library index from a newer version (schema {version})"
                )),
            ));
        }
        if version < 1 {
            tx.execute_batch(SCHEMA_V1)?;
        }
        if version < 2 {
            tx.execute_batch(MIGRATE_V2)?;
        }
        if version < 3 {
            tx.execute_batch(MIGRATE_V3)?;
        }
        if version < 4 {
            tx.execute_batch(MIGRATE_V4)?;
        }
        if version < 5 {
            tx.execute_batch(MIGRATE_V5)?;
        }
        if version < 6 {
            tx.execute_batch(MIGRATE_V6)?;
        }
        tx.commit()?;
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

fn user_version(conn: &Connection) -> rusqlite::Result<i32> {
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
}

/// Keeps a copy of an index about to be migrated, beside it, as
/// `library.db.schema-<N>.bak` (`N`: the schema it had). One copy per schema:
/// a later one of the same schema replaces it. Best effort: a copy that
/// fails is logged and the migration goes on.
fn backup_before_migration(conn: &Connection, db: &Path) {
    let Ok(version) = user_version(conn) else {
        return;
    };
    // 0: a new index, nothing to keep. Above the current one: refused by the
    // caller, and left as it is.
    if !(1..SCHEMA_VERSION).contains(&version) {
        return;
    }
    let dest = backup_name(db, version);
    let mut tmp = dest.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    match copy_index(conn, &tmp, &dest, version) {
        Ok(()) => tracing::info!(
            "library index of schema {version} kept as {} before its migration",
            dest.display()
        ),
        Err(e) => {
            tracing::warn!("cannot keep a copy of the library index before its migration: {e}");
        }
    }
    // What a failed copy, or the check of a good one, may leave behind.
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut side = tmp.as_os_str().to_owned();
        side.push(suffix);
        let _ = std::fs::remove_file(PathBuf::from(side));
    }
}

/// Copies the index of `conn` to `dest`, through `tmp`: `dest` is either
/// absent, the previous copy, or a whole new one.
fn copy_index(conn: &Connection, tmp: &Path, dest: &Path, version: i32) -> Result<(), String> {
    let _ = std::fs::remove_file(tmp);
    let target = tmp.to_str().ok_or("its path is not Unicode")?;
    // A consistent copy, with what is still in the write-ahead log.
    conn.execute("VACUUM INTO ?1", [target])
        .map_err(|e| e.to_string())?;
    // Another process may have migrated the index since the version was
    // read: that copy would not be the old index.
    let copied = Connection::open(tmp)
        .and_then(|copy| user_version(&copy))
        .map_err(|e| e.to_string())?;
    if copied != version {
        return Err(format!(
            "the index went from schema {version} to {copied} meanwhile"
        ));
    }
    std::fs::rename(tmp, dest).map_err(|e| e.to_string())
}

fn backup_name(db: &Path, version: i32) -> PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(format!(".schema-{version}.bak"));
    PathBuf::from(name)
}

/// Now in milliseconds since the Unix epoch.
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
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
        favourite: r.get(13)?,
    }))
}

pub(crate) fn read_share(r: &Row<'_>) -> rusqlite::Result<Share> {
    let stage: String = r.get(5)?;
    Ok(Share {
        id: r.get(0)?,
        media_id: r.get(1)?,
        destination: r.get(2)?,
        settings: r.get(3)?,
        manual: r.get(4)?,
        stage: ShareStage::parse(&stage),
        progress: r.get::<_, f64>(6)? as f32,
        error: r.get(7)?,
        attempts: r.get(8)?,
        next_try_ms: r.get(9)?,
        chunks_confirmed: r.get(10)?,
        chunk_key: r.get(11)?,
        copy_path: r.get::<_, Option<String>>(12)?.map(PathBuf::from),
        remote_id: r.get(13)?,
        url: r.get(14)?,
        note: r.get(15)?,
        created_ms: r.get(16)?,
        updated_ms: r.get(17)?,
    })
}

fn share_by_id(conn: &Connection, id: i64) -> Result<Share, LibraryError> {
    conn.query_row(
        &format!("SELECT {SHARE_COLUMNS} FROM shares WHERE id = ?1"),
        [id],
        read_share,
    )
    .optional()?
    .ok_or(LibraryError::NotFound(id))
}

pub(crate) fn query_shares<P: rusqlite::Params>(
    conn: &Connection,
    sql: &str,
    args: P,
) -> Result<Vec<Share>, LibraryError> {
    let mut stmt = conn.prepare(sql)?;
    let shares = stmt
        .query_map(args, read_share)?
        .collect::<Result<_, _>>()?;
    Ok(shares)
}

/// The share of `media_id` to `destination` that is open or done, other than
/// `except`, if any (at most one, kept so by [`Library::add_share`] and
/// [`Library::reopen_share`]).
fn live_share(
    conn: &Connection,
    media_id: i64,
    destination: &str,
    except: Option<i64>,
) -> Result<Option<Share>, LibraryError> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {SHARE_COLUMNS} FROM shares WHERE media_id = ?1 AND destination = ?2 \
                 AND (stage = 'done' OR stage IN ({OPEN_STAGES})) AND id IS NOT ?3 \
                 ORDER BY id LIMIT 1"
            ),
            params![media_id, destination, except],
            read_share,
        )
        .optional()?)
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

/// Indexes `file`, taken at `taken_at`. A file that left the index and comes
/// back finds again what it had ([`crate::forgotten`]). In a transaction.
fn insert_row(
    conn: &Connection,
    file: &DiskFile,
    taken_at: &str,
    p: Probe,
) -> Result<MediaItem, LibraryError> {
    let kept = forgotten::recall(conn, file)?;
    let id = match &kept {
        Some(kept) if forgotten::id_free(conn, kept.media_id)? => Some(kept.media_id),
        _ => None,
    };
    let stem = file.path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let taken_at = match &kept {
        Some(kept) if scan::taken_at_from_name(stem).is_none() => kept.taken_at.as_str(),
        _ => taken_at,
    };
    let (favourite, upload_status, share_url) = kept
        .as_ref()
        .map_or((false, UploadStatus::None, None), |kept| {
            (kept.favourite, kept.upload_status, kept.share_url.clone())
        });
    conn.execute(
        "INSERT INTO media (path, game, kind, taken_at, duration_ms, bytes, width, height, hdr, \
         mtime_ms, id, favourite, upload_status, share_url) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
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
            id,
            favourite,
            upload_status.as_str(),
            share_url,
        ],
    )?;
    let id = conn.last_insert_rowid();
    if let Some(kept) = &kept {
        forgotten::give_back(conn, id, kept)?;
    }
    Ok(with_name(MediaItem {
        id,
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
        upload_status,
        share_url,
        mtime_ms: file.mtime_ms,
        favourite,
    }))
}

/// Writes every field of `item` but the upload status and link, and whether
/// it is a favourite.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::FAIL_LISTING;

    fn write_png(path: &Path, width: u32) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        let mut encoder = png::Encoder::new(file, width, 4);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&vec![0; width as usize * 4])
            .unwrap();
    }

    /// The listing of `games` fails with `kind` on this thread (none: no
    /// listing fails any more).
    fn fail_listing_with(games: &[&str], kind: std::io::ErrorKind) {
        FAIL_LISTING
            .with(|f| *f.borrow_mut() = games.iter().map(|g| (g.to_lowercase(), kind)).collect());
    }

    fn fail_listing(games: &[&str]) {
        fail_listing_with(games, std::io::ErrorKind::Other);
    }

    fn set_path(lib: &Library, id: i64, path: &Path) {
        lib.conn
            .execute(
                "UPDATE media SET path = ?1 WHERE id = ?2",
                params![path.to_str().unwrap(), id],
            )
            .unwrap();
    }

    /// `path` with the modification time of `like`.
    fn copy_mtime(path: &Path, like: &Path) {
        let mtime = std::fs::metadata(like).unwrap().modified().unwrap();
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
    }

    /// The root of a drive letter that does not exist on this machine.
    fn missing_drive() -> PathBuf {
        ('D'..='Z')
            .rev()
            .map(|letter| PathBuf::from(format!(r"{letter}:\")))
            .find(|root| !root.exists())
            .expect("a free drive letter")
    }

    #[test]
    fn a_row_of_an_old_folder_on_an_offline_drive_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        write_png(&root.join("G1").join("a.png"), 4);
        write_png(&root.join("G1").join("b.png"), 8);
        let mut lib = Library::open(&dir.path().join("library.db"), root.clone()).unwrap();
        let added = lib.rescan().unwrap().added;
        let (a, b) = (added[0].id, added[1].id);
        // `a` was left in an old library folder, on a drive that is now
        // unplugged; `b` in an old folder of a drive that is there.
        let unplugged = missing_drive()
            .join("Anciens clips")
            .join("G1")
            .join("a.png");
        set_path(&lib, a, &unplugged);
        set_path(&lib, b, &dir.path().join("Ancien").join("G1").join("b.png"));
        std::fs::remove_file(root.join("G1").join("a.png")).unwrap();
        std::fs::remove_file(root.join("G1").join("b.png")).unwrap();

        let report = lib.rescan().unwrap();
        assert_eq!(report.removed, [b], "{report:?}");
        assert_eq!(report.kept_offline, 1, "{report:?}");
        assert_eq!(lib.get(a).unwrap().path, unplugged);
        // Kept, and counted, at every rescan while the drive is away.
        let report = lib.rescan().unwrap();
        assert!(report.is_empty(), "{report:?}");
        assert_eq!(report.kept_offline, 1);
    }

    #[test]
    fn the_volume_of_a_path_is_its_drive_or_its_share() {
        assert_eq!(
            scan::volume_root(Path::new(r"D:\Clips\Jeu\a.mp4")),
            Some(PathBuf::from(r"D:\"))
        );
        assert_eq!(
            scan::volume_root(Path::new(r"\\nas\videos\Clips\Jeu\a.mp4")),
            Some(PathBuf::from(r"\\nas\videos\"))
        );
        assert_eq!(scan::volume_root(Path::new(r"Clips\Jeu\a.mp4")), None);
        assert_eq!(scan::volume_root(Path::new(r"\Clips\a.mp4")), None);
    }

    #[test]
    fn a_denied_folder_without_rows_does_not_block_deletions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        write_png(&root.join("G1").join("a.png"), 4);
        let mut lib = Library::open(&dir.path().join("library.db"), root.clone()).unwrap();
        let id = lib.rescan().unwrap().added[0].id;
        // A folder Windows never lets the app read, in a library that is
        // the root of a drive: it holds nothing of the index.
        std::fs::create_dir_all(root.join("System Volume Information")).unwrap();
        std::fs::remove_file(root.join("G1").join("a.png")).unwrap();
        fail_listing_with(
            &["System Volume Information"],
            std::io::ErrorKind::PermissionDenied,
        );
        let report = lib.rescan();
        fail_listing(&[]);
        let report = report.unwrap();
        assert_eq!(report.removed, [id], "{report:?}");
        assert!(report.incomplete.is_empty(), "{report:?}");
    }

    #[test]
    fn a_denied_folder_with_rows_and_a_failed_listing_are_incomplete() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        write_png(&root.join("G1").join("a.png"), 4);
        write_png(&root.join("G2").join("b.png"), 8);
        std::fs::create_dir_all(root.join("G3")).unwrap();
        let mut lib = Library::open(&dir.path().join("library.db"), root.clone()).unwrap();
        assert_eq!(lib.rescan().unwrap().added.len(), 2);
        std::fs::remove_file(root.join("G2").join("b.png")).unwrap();

        // Denied, but it holds a row: its files may still be there.
        fail_listing_with(&["G1"], std::io::ErrorKind::PermissionDenied);
        let report = lib.rescan();
        fail_listing(&[]);
        let report = report.unwrap();
        assert!(report.removed.is_empty(), "{report:?}");
        assert_eq!(report.incomplete, ["G1"]);

        // Any other failure, with or without rows: a file may have moved
        // there.
        fail_listing(&["G3", "G1"]);
        let report = lib.rescan();
        fail_listing(&[]);
        let report = report.unwrap();
        assert!(report.removed.is_empty(), "{report:?}");
        assert_eq!(report.incomplete, ["G1", "G3"]);

        let report = lib.rescan().unwrap();
        assert_eq!(report.removed.len(), 1, "{report:?}");
        assert!(report.incomplete.is_empty());
    }

    #[test]
    fn a_row_whose_file_is_still_there_is_never_reattached() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        write_png(&root.join("G1").join("a.png"), 4);
        let mut lib = Library::open(&dir.path().join("library.db"), root.clone()).unwrap();
        let id = lib.rescan().unwrap().added[0].id;
        // The file of the row exists but the listing does not show it (here:
        // not a media name; in the field: back between the listing and now).
        let kept = root.join("G1").join("a.bak");
        std::fs::rename(root.join("G1").join("a.png"), &kept).unwrap();
        set_path(&lib, id, &kept);
        // An identical file, not indexed: it must not take the row over.
        let copy = root.join("G2").join("copie.png");
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(&kept, &copy).unwrap();
        copy_mtime(&copy, &kept);

        let report = lib.rescan().unwrap();
        assert!(
            report.updated.is_empty() && report.removed.is_empty(),
            "{report:?}"
        );
        assert_eq!(report.added.len(), 1, "{report:?}");
        assert_eq!(lib.get(id).unwrap().path, kept);
    }

    #[test]
    fn rows_of_a_folder_that_cannot_be_listed_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        write_png(&root.join("G1").join("a.png"), 4);
        write_png(&root.join("G2").join("b.png"), 8);
        let mut lib = Library::open(&dir.path().join("library.db"), root.clone()).unwrap();
        assert_eq!(lib.rescan().unwrap().added.len(), 2);

        // G1 cannot be read: its row stays, and while the listing is
        // incomplete, neither does a file gone from G2 lose its row.
        std::fs::remove_file(root.join("G2").join("b.png")).unwrap();
        fail_listing(&["G1"]);
        let report = lib.rescan();
        fail_listing(&[]);
        let report = report.unwrap();
        assert!(report.removed.is_empty(), "{report:?}");
        assert!(report.added.is_empty(), "{report:?}");
        assert_eq!(lib.list(&LibraryQuery::default()).unwrap().len(), 2);

        // Readable again: only the file really gone loses its row.
        let report = lib.rescan().unwrap();
        assert_eq!(report.removed.len(), 1, "{report:?}");
        let items = lib.list(&LibraryQuery::default()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "a.png");
    }

    #[test]
    fn a_row_of_an_unlisted_folder_is_never_reattached() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        write_png(&root.join("G1").join("a.png"), 4);
        let mut lib = Library::open(&dir.path().join("library.db"), root.clone()).unwrap();
        let id = lib.rescan().unwrap().added[0].id;
        // An identical copy (same size and time) elsewhere must not take
        // over the row of the unlisted file.
        let copy = root.join("G2").join("copie.png");
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::copy(root.join("G1").join("a.png"), &copy).unwrap();
        let mtime = std::fs::metadata(root.join("G1").join("a.png"))
            .unwrap()
            .modified()
            .unwrap();
        std::fs::File::options()
            .write(true)
            .open(&copy)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        fail_listing(&["G1"]);
        let report = lib.rescan();
        fail_listing(&[]);
        let report = report.unwrap();
        assert!(
            report.updated.is_empty() && report.removed.is_empty(),
            "{report:?}"
        );
        assert_eq!(report.added.len(), 1);
        assert_eq!(lib.get(id).unwrap().path, root.join("G1").join("a.png"));
    }

    fn edit_rows(lib: &Library) -> i64 {
        lib.conn
            .query_row("SELECT COUNT(*) FROM edits", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn an_index_of_schema_1_is_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        let path = dir
            .path()
            .join("Lib")
            .join("G1")
            .join("Jeu 2026-12-12 21-14-03.png");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(SCHEMA_V1).unwrap();
            conn.execute(
                "INSERT INTO media (path, game, kind, taken_at, bytes, mtime_ms) \
                 VALUES (?1, 'G1', 'screenshot', '2026-12-12 21:14:03', 10, 5)",
                [path.to_str().unwrap()],
            )
            .unwrap();
            let v: i32 = conn
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(v, 1);
        }
        let lib = Library::open(&db, dir.path().join("Lib")).unwrap();
        let items = lib.list(&LibraryQuery::default()).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path, path);
        let v: i32 = lib
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, SCHEMA_VERSION);
        assert_eq!(v, 6);
        assert_eq!(lib.edit(items[0].id).unwrap(), None);
        assert!(lib.shares_of(items[0].id).unwrap().is_empty());
        let fk: i32 = lib
            .conn
            .pragma_query_value(None, "foreign_keys", |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        drop(lib);
        // Opened again: already at 6, nothing to do.
        let lib = Library::open(&db, dir.path().join("Lib")).unwrap();
        assert_eq!(lib.list(&LibraryQuery::default()).unwrap().len(), 1);
    }

    #[test]
    fn an_index_of_schema_2_is_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        let path = dir.path().join("Lib").join("G1").join("a.mp4");
        {
            // A v2 index as Plan 5 left it: a media with its edit settings
            // and an upload state.
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(SCHEMA_V1).unwrap();
            conn.execute_batch(MIGRATE_V2).unwrap();
            conn.execute(
                "INSERT INTO media (path, game, kind, taken_at, duration_ms, bytes, mtime_ms, \
                 upload_status, share_url) VALUES (?1, 'G1', 'clip', '2026-12-12 21:14:03', \
                 2000, 10, 5, 'done', 'https://x/w/1')",
                [path.to_str().unwrap()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO edits (media_id, data, updated_at) VALUES (1, '{\"a\":1}', 7)",
                [],
            )
            .unwrap();
            assert_eq!(user_version(&conn).unwrap(), 2);
            let shares: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE name = 'shares'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(shares, 0);
        }
        let mut lib = Library::open(&db, dir.path().join("Lib")).unwrap();
        assert_eq!(user_version(&lib.conn).unwrap(), 6);
        let item = lib.get(1).unwrap();
        assert_eq!(item.path, path);
        assert_eq!(item.upload_status, UploadStatus::Done);
        assert_eq!(item.share_url.as_deref(), Some("https://x/w/1"));
        assert_eq!(lib.edit(1).unwrap().as_deref(), Some("{\"a\":1}"));
        // Every column of the new table, in order.
        let columns: Vec<String> = lib
            .conn
            .prepare("SELECT name FROM pragma_table_info('shares') ORDER BY cid")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            columns,
            [
                "id",
                "media_id",
                "destination",
                "settings",
                "manual",
                "stage",
                "progress",
                "error",
                "attempts",
                "next_try_ms",
                "chunks_confirmed",
                "chunk_key",
                "copy_path",
                "remote_id",
                "url",
                "note",
                "created_ms",
                "updated_ms",
            ]
        );
        let index: i64 = lib
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = 'shares_media'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(index, 1);
        // Usable, and tied to the media.
        let share = lib.add_share(1, "fireshare", "{}", true).unwrap();
        assert_eq!(lib.share(share.id).unwrap(), share);
        lib.forget(&[1]).unwrap();
        assert!(lib.open_shares().unwrap().is_empty());
        drop(lib);
        // Opened again: already at 5.
        let lib = Library::open(&db, dir.path().join("Lib")).unwrap();
        assert_eq!(user_version(&lib.conn).unwrap(), 6);
    }

    #[test]
    fn schema_3_gains_the_plays() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        let path = dir.path().join("Lib").join("G1").join("a.mp4");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(SCHEMA_V1).unwrap();
            conn.execute_batch(MIGRATE_V2).unwrap();
            conn.execute_batch(MIGRATE_V3).unwrap();
            conn.execute(
                "INSERT INTO media (path, game, kind, taken_at, bytes, mtime_ms) \
                 VALUES (?1, 'G1', 'clip', '2026-12-12 21:14:03', 10, 5)",
                [path.to_str().unwrap()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO edits (media_id, data, updated_at) VALUES (1, '{\"a\":1}', 7)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO shares (media_id, destination, settings, manual, stage, \
                 created_ms, updated_ms) VALUES (1, 'discord', '{}', 1, 'done', 1, 1)",
                [],
            )
            .unwrap();
        }
        let mut lib = Library::open(&db, dir.path().join("Lib")).unwrap();
        assert_eq!(user_version(&lib.conn).unwrap(), 6);
        assert_eq!(lib.get(1).unwrap().path, path);
        assert_eq!(lib.edit(1).unwrap().as_deref(), Some("{\"a\":1}"));
        assert_eq!(lib.shares_of(1).unwrap().len(), 1);
        assert!(lib.plays().unwrap().is_empty());
        lib.start_play("G1", "g1.exe", "2026-12-20 21:00:00")
            .unwrap();
        assert_eq!(lib.plays().unwrap().len(), 1);
    }

    #[test]
    fn schema_4_gains_the_favourites() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        let path = dir.path().join("Lib").join("G1").join("a.mp4");
        {
            let conn = Connection::open(&db).unwrap();
            for step in [SCHEMA_V1, MIGRATE_V2, MIGRATE_V3, MIGRATE_V4] {
                conn.execute_batch(step).unwrap();
            }
            conn.execute(
                "INSERT INTO media (path, game, kind, taken_at, bytes, mtime_ms) \
                 VALUES (?1, 'G1', 'clip', '2026-12-12 21:14:03', 10, 5)",
                [path.to_str().unwrap()],
            )
            .unwrap();
        }
        let mut lib = Library::open(&db, dir.path().join("Lib")).unwrap();
        assert_eq!(user_version(&lib.conn).unwrap(), 6);
        assert!(!lib.get(1).unwrap().favourite);
        assert!(lib.set_favourite(&[1], true).unwrap()[0].favourite);
        drop(lib);
        let lib = Library::open(&db, dir.path().join("Lib")).unwrap();
        assert!(lib.get(1).unwrap().favourite);
    }

    #[test]
    fn plays_are_kept_and_erased() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::open(&dir.path().join("library.db"), dir.path().into()).unwrap();
        let late = lib.start_play("B", "b.exe", "2026-12-20 22:00:00").unwrap();
        let id = lib.start_play("A", "a.exe", "2026-12-20 21:00:00").unwrap();
        assert!(lib.extend_play(id, "2026-12-20 21:02:00", 120).unwrap());
        let plays = lib.plays().unwrap();
        assert_eq!(plays.iter().map(|p| p.id).collect::<Vec<_>>(), [id, late]);
        assert_eq!(
            plays[0],
            Play {
                id,
                game: "A".into(),
                exe: "a.exe".into(),
                started_at: "2026-12-20 21:00:00".into(),
                ended_at: "2026-12-20 21:02:00".into(),
                seconds: 120,
            }
        );
        // Not extended yet: it ends where it starts.
        assert_eq!(
            (plays[1].ended_at.as_str(), plays[1].seconds),
            ("2026-12-20 22:00:00", 0)
        );
        assert_eq!(lib.erase_plays().unwrap(), 2);
        assert!(!lib.extend_play(id, "2026-12-20 21:03:00", 180).unwrap());
        // Its id is not given again.
        assert!(lib.start_play("A", "a.exe", "2026-12-20 21:04:00").unwrap() > id);
    }

    #[test]
    fn deleting_media_keeps_the_plays() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        write_png(&root.join("G1").join("a.png"), 4);
        let mut lib = Library::open(&dir.path().join("library.db"), root).unwrap();
        let id = lib.rescan().unwrap().added[0].id;
        lib.start_play("G1", "g1.exe", "2026-12-20 21:00:00")
            .unwrap();
        lib.forget(&[id]).unwrap();
        assert_eq!(lib.plays().unwrap().len(), 1);
    }

    #[test]
    fn an_index_about_to_be_migrated_is_kept_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        let path = dir.path().join("Lib").join("G1").join("a.mp4");
        {
            let conn = Connection::open(&db).unwrap();
            // In the write-ahead log, as the app leaves it.
            conn.pragma_update(None, "journal_mode", "WAL").unwrap();
            conn.execute_batch(SCHEMA_V1).unwrap();
            conn.execute_batch(MIGRATE_V2).unwrap();
            conn.execute(
                "INSERT INTO media (path, game, kind, taken_at, duration_ms, bytes, mtime_ms) \
                 VALUES (?1, 'G1', 'clip', '2026-12-12 21:14:03', 2000, 10, 5)",
                [path.to_str().unwrap()],
            )
            .unwrap();
        }
        let backup = dir.path().join("library.db.schema-2.bak");
        // A copy left by an earlier migration from the same schema.
        std::fs::write(&backup, b"old").unwrap();
        let lib = Library::open(&db, dir.path().join("Lib")).unwrap();
        assert_eq!(user_version(&lib.conn).unwrap(), SCHEMA_VERSION);

        let kept = Connection::open(&backup).unwrap();
        assert_eq!(user_version(&kept).unwrap(), 2);
        let media: i64 = kept
            .query_row("SELECT COUNT(*) FROM media", [], |r| r.get(0))
            .unwrap();
        assert_eq!(media, 1);
        drop(kept);
        // Nothing else left beside the index.
        let stray: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp"))
            .collect();
        assert!(stray.is_empty(), "{stray:?}");
    }

    #[test]
    fn a_new_or_current_index_is_not_copied() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        // New, then opened again at the current schema.
        drop(Library::open(&db, dir.path().join("Lib")).unwrap());
        drop(Library::open(&db, dir.path().join("Lib")).unwrap());
        let copies: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".bak") || n.contains(".tmp"))
            .collect();
        assert!(copies.is_empty(), "{copies:?}");
    }

    #[test]
    fn an_index_of_a_newer_schema_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(SCHEMA_V1).unwrap();
            conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
                .unwrap();
        }
        let err = Library::open(&db, dir.path().join("Lib")).unwrap_err();
        assert!(err.to_string().contains("newer version"), "{err}");
        // Not taken for a damaged file: left in place.
        assert!(db.is_file());
    }

    #[test]
    fn edits_round_trip_and_follow_the_media() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        write_png(&root.join("G1").join("a.png"), 4);
        let mut lib = Library::open(&dir.path().join("library.db"), root.clone()).unwrap();
        let id = lib.rescan().unwrap().added[0].id;
        assert_eq!(lib.edit(id).unwrap(), None);

        lib.set_edit(id, Some("{\"a\":1}")).unwrap();
        assert_eq!(lib.edit(id).unwrap().as_deref(), Some("{\"a\":1}"));
        lib.set_edit(id, Some("{\"a\":2}")).unwrap();
        assert_eq!(lib.edit(id).unwrap().as_deref(), Some("{\"a\":2}"));
        assert_eq!(edit_rows(&lib), 1);

        // Renamed by the app: kept.
        lib.rename(id, "b").unwrap();
        assert_eq!(lib.edit(id).unwrap().as_deref(), Some("{\"a\":2}"));

        // Moved in the Explorer (same size and time, new name): found
        // again by the rescan with the same id, edit kept.
        std::fs::create_dir_all(root.join("G2")).unwrap();
        std::fs::rename(root.join("G1").join("b.png"), root.join("G2").join("c.png")).unwrap();
        let report = lib.rescan().unwrap();
        assert!(
            report.removed.is_empty() && report.added.is_empty(),
            "{report:?}"
        );
        assert_eq!(report.updated.len(), 1, "{report:?}");
        assert_eq!(report.updated[0].id, id);
        assert_eq!(lib.edit(id).unwrap().as_deref(), Some("{\"a\":2}"));

        // Forgotten: its edit goes with it.
        lib.forget(&[id]).unwrap();
        assert_eq!(edit_rows(&lib), 0);
        assert!(matches!(lib.edit(id), Ok(None)));

        // Indexed again (new row), then deleted on disk: the rescan
        // removes the row and its edit.
        let id = lib.rescan().unwrap().added[0].id;
        lib.set_edit(id, Some("{}")).unwrap();
        assert_eq!(edit_rows(&lib), 1);
        std::fs::remove_file(root.join("G2").join("c.png")).unwrap();
        assert_eq!(lib.rescan().unwrap().removed, [id]);
        assert_eq!(edit_rows(&lib), 0);

        // Cleared with None.
        write_png(&root.join("G1").join("d.png"), 6);
        let id = lib.rescan().unwrap().added[0].id;
        lib.set_edit(id, Some("{}")).unwrap();
        lib.set_edit(id, None).unwrap();
        assert_eq!(lib.edit(id).unwrap(), None);
        assert_eq!(edit_rows(&lib), 0);

        assert!(matches!(
            lib.set_edit(9999, Some("{}")),
            Err(LibraryError::NotFound(9999))
        ));
        assert!(matches!(
            lib.set_edit(9999, None),
            Err(LibraryError::NotFound(9999))
        ));
    }

    /// A library of one screenshot, with one share of it per stage.
    fn shares_of_every_stage() -> (tempfile::TempDir, Library, Vec<Share>) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Lib");
        write_png(&root.join("G1").join("a.png"), 4);
        let mut lib = Library::open(&dir.path().join("library.db"), root).unwrap();
        let media = lib.rescan().unwrap().added[0].id;
        let stages = [
            ShareStage::Pending,
            ShareStage::Copying,
            ShareStage::Uploading,
            ShareStage::Linking,
            ShareStage::Publishing,
            ShareStage::Done,
            ShareStage::Failed,
            ShareStage::Cancelled,
        ];
        let shares = stages
            .iter()
            .enumerate()
            .map(|(i, stage)| {
                let mut share = lib
                    .add_share(media, &format!("sxcu:u{i}"), "{}", true)
                    .unwrap();
                share.stage = *stage;
                lib.update_share(&share).unwrap();
                lib.share(share.id).unwrap()
            })
            .collect();
        (dir, lib, shares)
    }

    #[test]
    fn an_open_share_is_never_deleted() {
        let (_dir, mut lib, shares) = shares_of_every_stage();
        let open: Vec<i64> = shares
            .iter()
            .filter(|s| s.stage.is_open())
            .map(|s| s.id)
            .collect();
        assert_eq!(open.len(), 5);
        assert_eq!(lib.delete_shares(&open).unwrap(), 0);
        for id in &open {
            assert!(lib.share(*id).is_ok(), "share {id} deleted");
        }
    }

    #[test]
    fn finished_shares_are_deleted() {
        let (_dir, mut lib, shares) = shares_of_every_stage();
        let all: Vec<i64> = shares.iter().map(|s| s.id).collect();
        // Every id asked, and one unknown: only the closed ones go.
        let mut asked = all.clone();
        asked.push(9999);
        assert_eq!(lib.delete_shares(&asked).unwrap(), 3);
        for share in &shares {
            let found = lib.share(share.id);
            if share.stage.is_open() {
                assert!(found.is_ok(), "{:?} deleted", share.stage);
            } else {
                assert!(
                    matches!(found, Err(LibraryError::NotFound(_))),
                    "{:?} kept",
                    share.stage
                );
            }
        }
        assert_eq!(lib.open_shares().unwrap().len(), 5);
        assert_eq!(lib.delete_shares(&[]).unwrap(), 0);
    }
}
