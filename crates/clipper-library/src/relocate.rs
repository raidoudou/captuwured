//! Moving the library to another folder, file by file, without ever losing one.
//!
//! So the [`Library`] lock is not held during the copies:
//! [`Library::plan_move`] (under the lock), then [`move_files`] (without it),
//! whose `progress` callback records each moved file in the index at once
//! with [`Library::apply_move`] (taking the lock for that file), then
//! [`Library::apply_moves`] as a catch-up. The index thus always points to
//! where each file is: a crash in the middle loses no row (a rescan keeps
//! rows whose file exists, even outside the root), except for the one file
//! moved but not yet recorded at that instant. For the same reason the caller
//! still refuses rescans while a move is in progress.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
use windows::core::PCWSTR;

use crate::LibraryError;
use crate::db::Library;
use crate::scan::game_of;

/// One file to move, and once moved, where it went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Move {
    pub id: i64,
    pub from: PathBuf,
    pub to: PathBuf,
}

/// Sent once per file processed by [`move_files`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MoveProgress {
    pub done: u32,
    pub total: u32,
    pub current: PathBuf,
    /// The file moved, with its final path; `None` if it stayed in place.
    pub moved: Option<Move>,
}

/// Outcome of [`move_files`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MoveReport {
    /// Files moved, with their final path (`to` may carry a ` (n)` suffix).
    pub moved: Vec<Move>,
    /// Files left in place, with the reason.
    pub failed: Vec<(PathBuf, String)>,
    /// Sources copied to the new folder but that could not be deleted: the
    /// file now exists twice.
    pub source_kept: Vec<PathBuf>,
}

/// Why a file could not be moved (it is still at its source).
#[derive(Debug, thiserror::Error)]
pub(crate) enum MoveError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("copy incomplete: {copied} bytes written out of {expected}")]
    SizeMismatch { expected: u64, copied: u64 },
}

/// A file moved by [`move_one`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Moved {
    /// Final path of the file.
    pub to: PathBuf,
    /// The file was copied but its source could not be deleted.
    pub source_kept: bool,
}

impl Library {
    /// One [`Move`] per indexed file of the current root, to
    /// `new_root\<folder>\<name>`. Empty if `new_root` is the current root.
    pub fn plan_move(&self, new_root: &Path) -> Result<Vec<Move>, LibraryError> {
        if crate::scan::same_path(self.root(), new_root) {
            return Ok(Vec::new());
        }
        let mut moves = Vec::new();
        for (id, from) in self.all_paths()? {
            let Some(game) = game_of(self.root(), &from) else {
                continue;
            };
            let Some(name) = from.file_name() else {
                continue;
            };
            moves.push(Move {
                id,
                to: new_root.join(game).join(name),
                from,
            });
        }
        Ok(moves)
    }

    /// Records one moved file (from [`MoveProgress::moved`]): new path and
    /// game, same `id`, upload status and link (the modification time is
    /// unchanged). Idempotent.
    pub fn apply_move(&mut self, moved: &Move) -> Result<(), LibraryError> {
        self.set_paths(std::slice::from_ref(moved))
    }

    /// Records every file `report` moved (see [`Library::apply_move`]):
    /// catches up on any per-file update that failed. Idempotent.
    pub fn apply_moves(&mut self, report: &MoveReport) -> Result<(), LibraryError> {
        self.set_paths(&report.moved)
    }
}

/// Moves every file (see [`move_one`]); a failure leaves that file where it
/// is and goes on with the others. Calls `progress` once per file, right
/// after it is processed (the caller records [`MoveProgress::moved`] in the
/// index at once), then removes the source game folders left empty (never
/// recursively).
pub fn move_files(moves: Vec<Move>, progress: &mut dyn FnMut(MoveProgress)) -> MoveReport {
    let total = moves.len() as u32;
    let mut report = MoveReport::default();
    let mut source_dirs: Vec<PathBuf> = Vec::new();
    for (i, mv) in moves.into_iter().enumerate() {
        let same_volume = same_volume(&mv.from, &mv.to);
        match move_one(&mv.from, &mv.to, same_volume) {
            Ok(moved) => {
                if moved.source_kept {
                    report.source_kept.push(mv.from.clone());
                }
                if let Some(dir) = mv.from.parent()
                    && !source_dirs.iter().any(|d| d == dir)
                {
                    source_dirs.push(dir.to_path_buf());
                }
                let done = Move {
                    id: mv.id,
                    from: mv.from.clone(),
                    to: moved.to,
                };
                report.moved.push(done.clone());
                progress(MoveProgress {
                    done: i as u32 + 1,
                    total,
                    current: mv.from,
                    moved: Some(done),
                });
            }
            Err(e) => {
                tracing::warn!("cannot move {}: {e}", mv.from.display());
                report.failed.push((mv.from.clone(), e.to_string()));
                progress(MoveProgress {
                    done: i as u32 + 1,
                    total,
                    current: mv.from,
                    moved: None,
                });
            }
        }
    }
    for dir in source_dirs {
        // Fails (and is meant to) while the folder holds anything.
        let _ = std::fs::remove_dir(&dir);
    }
    report
}

/// Whether both paths are on the same drive (a rename can move the file).
fn same_volume(a: &Path, b: &Path) -> bool {
    let prefix = |p: &Path| match p.components().next() {
        Some(Component::Prefix(prefix)) => {
            Some(prefix.as_os_str().to_string_lossy().to_lowercase())
        }
        _ => None,
    };
    prefix(a).is_some() && prefix(a) == prefix(b)
}

/// Moves `from` to `to` (or `to` with ` (2)`, ` (3)`… if that name is taken)
/// and returns where it went. The target folder is created.
///
/// Same volume: a rename (falls back to the copy if Windows refuses it across
/// volumes). Otherwise: copy to `<target>.part`, size checked against the
/// source, source modification time carried over, rename to the target, then
/// the source is deleted; a source that cannot be deleted is a success with
/// [`Moved::source_kept`]. Any failure before the final rename leaves the
/// source untouched and no `.part`.
pub(crate) fn move_one(from: &Path, to: &Path, same_volume: bool) -> Result<Moved, MoveError> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if same_volume {
        match rename_to_free_name(from, to) {
            Ok(to) => {
                return Ok(Moved {
                    to,
                    source_kept: false,
                });
            }
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {}
            Err(e) => return Err(e.into()),
        }
    }
    copy_then_delete(from, to)
}

/// Renames `from` to the first free name among `to`, `to (2)`…
pub(crate) fn rename_to_free_name(from: &Path, to: &Path) -> io::Result<PathBuf> {
    for n in 1u32.. {
        let candidate = numbered(to, n);
        if candidate.exists() || part_path(&candidate).exists() {
            continue;
        }
        match rename_no_replace(from, &candidate) {
            Ok(()) => return Ok(candidate),
            // Taken in the meantime.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("ran out of file names")
}

fn copy_then_delete(from: &Path, to: &Path) -> Result<Moved, MoveError> {
    let mut source = File::open(from)?;
    let expected = source.metadata()?.len();
    let modified = source.metadata()?.modified()?;
    // Reserve a free name: its `.part`, created exclusively.
    let (target, part, mut copy) = reserve(to)?;
    let result = (|| -> Result<(), MoveError> {
        io::copy(&mut source, &mut copy)?;
        #[cfg(test)]
        tests::maybe_truncate(&copy)?;
        let copied = copy.metadata()?.len();
        if copied != expected {
            return Err(MoveError::SizeMismatch { expected, copied });
        }
        // On disk before the source goes.
        copy.sync_all()?;
        Ok(())
    })();
    drop(copy);
    drop(source);
    if let Err(e) = result.and_then(|()| rename_no_replace(&part, &target).map_err(Into::into)) {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    // Set on the final file, once nothing writes to it any more. FAT32
    // (2 s) and exFAT (10 ms) round it: the next rescan then sees a changed
    // file and reads it again (same row, new thumbnail key), nothing is lost.
    if let Err(e) = OpenOptions::new()
        .write(true)
        .open(&target)
        .and_then(|f| f.set_modified(modified))
    {
        tracing::warn!(
            "cannot keep the modification time of {}: {e}",
            target.display()
        );
    }
    let source_kept = match std::fs::remove_file(from) {
        Ok(()) => false,
        Err(e) => {
            tracing::warn!(
                "{} copied to {} but cannot be deleted: {e}",
                from.display(),
                target.display()
            );
            true
        }
    };
    Ok(Moved {
        to: target,
        source_kept,
    })
}

/// First free name among `to`, `to (2)`… whose `.part` could be created
/// exclusively: (target, `.part` path, open `.part`).
fn reserve(to: &Path) -> io::Result<(PathBuf, PathBuf, File)> {
    for n in 1u32.. {
        let candidate = numbered(to, n);
        if candidate.exists() {
            continue;
        }
        let part = part_path(&candidate);
        match OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(file) => return Ok((candidate, part, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!("ran out of file names")
}

/// Renames a file, failing with `AlreadyExists` instead of replacing a file
/// already at `to` (`std::fs::rename` replaces it).
pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    let wide = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() };
    let (from_w, to_w) = (wide(from), wide(to));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe {
        MoveFileExW(
            PCWSTR(from_w.as_ptr()),
            PCWSTR(to_w.as_ptr()),
            MOVE_FILE_FLAGS(0),
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))
}

/// `stem.ext` for `n == 1`, `stem (n).ext` otherwise.
fn numbered(path: &Path, n: u32) -> PathBuf {
    if n == 1 {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = match path.extension() {
        Some(ext) => format!("{stem} ({n}).{}", ext.to_string_lossy()),
        None => format!("{stem} ({n})"),
    };
    path.with_file_name(name)
}

fn part_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::{Duration, SystemTime};

    use super::*;

    thread_local! {
        /// Makes the next copy of this thread come out one byte short.
        static TRUNCATE_COPY: Cell<bool> = const { Cell::new(false) };
    }

    pub(super) fn maybe_truncate(copy: &File) -> io::Result<()> {
        if TRUNCATE_COPY.with(|t| t.replace(false)) {
            let len = copy.metadata()?.len();
            copy.set_len(len.saturating_sub(1))?;
        }
        Ok(())
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// A source file with known bytes and a modification time in the past.
    fn source(dir: &Path) -> (PathBuf, Vec<u8>, SystemTime) {
        let path = dir.join("Jeu").join("a.mp4");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let content: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        std::fs::write(&path, &content).unwrap();
        let mtime = SystemTime::now() - Duration::from_secs(3 * 24 * 3600);
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        let mtime = std::fs::metadata(&path).unwrap().modified().unwrap();
        (path, content, mtime)
    }

    #[test]
    fn a_copied_file_is_identical_and_keeps_its_modification_time() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (from, content, mtime) = source(a.path());
        let to = b.path().join("Jeu").join("a.mp4");
        let moved = move_one(&from, &to, false).unwrap();
        assert_eq!(
            moved,
            Moved {
                to: to.clone(),
                source_kept: false
            }
        );
        assert_eq!(std::fs::read(&to).unwrap(), content);
        assert_eq!(std::fs::metadata(&to).unwrap().modified().unwrap(), mtime);
        assert!(!from.exists());
        assert_eq!(files_in(&b.path().join("Jeu")), ["a.mp4"]);
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (from, content, _) = source(a.path());
        let to = b.path().join("Jeu").join("a.mp4");
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(&to, b"already here").unwrap();
        let moved = move_one(&from, &to, false).unwrap();
        assert_eq!(moved.to, b.path().join("Jeu").join("a (2).mp4"));
        assert_eq!(std::fs::read(&to).unwrap(), b"already here");
        assert_eq!(std::fs::read(&moved.to).unwrap(), content);

        // Same with a rename.
        let (from, _, _) = source(a.path());
        let moved = move_one(&from, &to, true).unwrap();
        assert_eq!(moved.to, b.path().join("Jeu").join("a (3).mp4"));
        assert!(!from.exists());
    }

    #[test]
    fn a_rename_keeps_the_file_and_its_time() {
        let dir = tempfile::tempdir().unwrap();
        let (from, content, mtime) = source(dir.path());
        let to = dir.path().join("B").join("Jeu").join("a.mp4");
        let moved = move_one(&from, &to, true).unwrap();
        assert_eq!(moved.to, to);
        assert_eq!(std::fs::read(&to).unwrap(), content);
        assert_eq!(std::fs::metadata(&to).unwrap().modified().unwrap(), mtime);
        assert!(!from.exists());
    }

    #[test]
    fn a_short_copy_leaves_the_source_and_no_part() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (from, content, mtime) = source(a.path());
        let to = b.path().join("Jeu").join("a.mp4");
        TRUNCATE_COPY.with(|t| t.set(true));
        let err = move_one(&from, &to, false).unwrap_err();
        assert!(matches!(err, MoveError::SizeMismatch { .. }), "{err}");
        assert_eq!(std::fs::read(&from).unwrap(), content);
        assert_eq!(std::fs::metadata(&from).unwrap().modified().unwrap(), mtime);
        assert!(files_in(&b.path().join("Jeu")).is_empty());
    }

    #[test]
    fn a_source_that_cannot_be_opened_stays_and_leaves_no_part() {
        use std::os::windows::fs::OpenOptionsExt;
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (from, _, _) = source(a.path());
        let _lock = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&from)
            .unwrap();
        let to = b.path().join("Jeu").join("a.mp4");
        assert!(move_one(&from, &to, false).is_err());
        assert!(move_one(&from, &to, true).is_err());
        assert!(from.exists());
        assert!(files_in(&b.path().join("Jeu")).is_empty());
    }

    #[test]
    fn a_source_that_cannot_be_deleted_is_kept_next_to_its_copy() {
        use std::os::windows::fs::OpenOptionsExt;
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (from, content, _) = source(a.path());
        // Readable by others, but not deletable (no FILE_SHARE_DELETE).
        const FILE_SHARE_READ: u32 = 1;
        let _lock = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&from)
            .unwrap();
        let to = b.path().join("Jeu").join("a.mp4");
        let moved = move_one(&from, &to, false).unwrap();
        assert!(moved.source_kept);
        assert_eq!(std::fs::read(&from).unwrap(), content);
        assert_eq!(std::fs::read(&to).unwrap(), content);
    }

    #[test]
    fn rename_no_replace_never_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(&b, b"b").unwrap();
        let err = rename_no_replace(&a, &b).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&b).unwrap(), b"b");
        assert_eq!(std::fs::read(&a).unwrap(), b"a");
    }

    #[test]
    fn drives_are_compared_case_insensitively() {
        assert!(same_volume(Path::new(r"C:\a\b"), Path::new(r"c:\x")));
        assert!(!same_volume(Path::new(r"C:\a"), Path::new(r"D:\a")));
    }
}
