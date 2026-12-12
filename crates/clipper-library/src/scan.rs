//! What is on disk under the library root, and what the names say.
//!
//! Only `<root>\<folder>\*.mp4|*.png` are media (depth 1; the game is the
//! folder name). `.part` files there are saves in progress, or leftovers of
//! a crash once old enough.

use std::fs::Metadata;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

use crate::model::MediaKind;

/// Age from which a `.part` file is an orphan (no save takes that long).
pub(crate) const PART_MAX_AGE: Duration = Duration::from_secs(10 * 60);

/// A media file found on disk.
#[derive(Debug, Clone)]
pub(crate) struct DiskFile {
    pub path: PathBuf,
    pub game: String,
    pub kind: MediaKind,
    pub bytes: u64,
    pub mtime_ms: i64,
}

/// Media files under `root` and the number of orphan `.part` files deleted.
pub(crate) fn walk(root: &Path) -> io::Result<(Vec<DiskFile>, u32)> {
    let mut files = Vec::new();
    let mut parts_deleted = 0;
    for dir in std::fs::read_dir(root)? {
        let dir = dir?;
        if !dir.file_type()?.is_dir() {
            continue;
        }
        let Some(game) = dir.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let entries = match std::fs::read_dir(dir.path()) {
            Ok(entries) => entries,
            Err(e) => {
                tracing::warn!("cannot list {}: {e}", dir.path().display());
                continue;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() || path.to_str().is_none() {
                continue;
            }
            if is_part(&path) {
                if is_orphan_part(&meta) {
                    match std::fs::remove_file(&path) {
                        Ok(()) => parts_deleted += 1,
                        Err(e) => tracing::warn!("cannot delete {}: {e}", path.display()),
                    }
                }
                continue;
            }
            let Some(kind) = MediaKind::from_path(&path) else {
                continue;
            };
            files.push(DiskFile {
                path,
                game: game.clone(),
                kind,
                bytes: meta.len(),
                mtime_ms: mtime_ms(&meta),
            });
        }
    }
    Ok((files, parts_deleted))
}

fn is_part(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("part"))
}

fn is_orphan_part(meta: &Metadata) -> bool {
    meta.modified()
        .ok()
        .and_then(|m| SystemTime::now().duration_since(m).ok())
        .is_some_and(|age| age > PART_MAX_AGE)
}

/// Modification time in milliseconds since the Unix epoch (0 if unknown).
pub(crate) fn mtime_ms(meta: &Metadata) -> i64 {
    match meta.modified() {
        Ok(t) => match t.duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_millis() as i64,
            Err(e) => -(e.duration().as_millis() as i64),
        },
        Err(_) => 0,
    }
}

/// Name of the game folder of `path` if it is `<root>\<folder>\<file>`
/// (case ignored, like Windows paths).
pub(crate) fn game_of(root: &Path, path: &Path) -> Option<String> {
    let root: Vec<String> = normal_components(root);
    let path: Vec<String> = normal_components(path);
    if path.len() != root.len() + 2 {
        return None;
    }
    let under = root
        .iter()
        .zip(&path)
        .all(|(a, b)| a.to_lowercase() == b.to_lowercase());
    under.then(|| path[root.len()].clone())
}

fn normal_components(path: &Path) -> Vec<String> {
    path.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect()
}

/// Whether two paths name the same file (case ignored).
pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    path_key(a) == path_key(b)
}

/// Case-insensitive key of a path.
pub(crate) fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// `"YYYY-MM-DD HH:MM:SS"` from a name ending with ` YYYY-MM-DD HH-MM-SS`,
/// optionally followed by ` (n)` (the stem of a library file). `None` if
/// there is no such date or it does not exist.
pub(crate) fn taken_at_from_name(stem: &str) -> Option<String> {
    let stem = strip_number(stem);
    // " YYYY-MM-DD HH-MM-SS" is 20 ASCII bytes.
    let start = stem.len().checked_sub(20)?;
    let tail = stem.get(start..)?;
    let b = tail.as_bytes();
    if b[0] != b' ' {
        return None;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<u32> {
        let s = tail.get(r)?;
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse().ok())?
    };
    let seps = [(5, b'-'), (8, b'-'), (11, b' '), (14, b'-'), (17, b'-')];
    if seps.iter().any(|&(i, c)| b[i] != c) {
        return None;
    }
    let (y, mo, d) = (digits(1..5)?, digits(6..8)?, digits(9..11)?);
    let (h, mi, s) = (digits(12..14)?, digits(15..17)?, digits(18..20)?);
    if !(1..=12).contains(&mo) || d == 0 || d > days_in_month(y, mo) || h > 23 || mi > 59 || s > 59
    {
        return None;
    }
    Some(format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}"))
}

/// `stem` without a trailing ` (n)`.
fn strip_number(stem: &str) -> &str {
    if let Some(open) = stem.rfind(" (")
        && let Some(inner) = stem[open + 2..].strip_suffix(')')
        && !inner.is_empty()
        && inner.bytes().all(|c| c.is_ascii_digit())
    {
        return &stem[..open];
    }
    stem
}

fn days_in_month(y: u32, m: u32) -> u32 {
    match m {
        2 if (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// When the file was taken: from its name, otherwise its creation time
/// (local time; modification time if the creation time is unknown).
pub(crate) fn taken_at(path: &Path, meta: &Metadata) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if let Some(t) = taken_at_from_name(stem) {
        return t;
    }
    let filetime = match meta.creation_time() {
        0 => meta.last_write_time(),
        t => t,
    };
    local_time(filetime).unwrap_or_else(|| "1970-01-01 00:00:00".into())
}

/// A `FILETIME` (UTC, 100 ns since 1601) as local `"YYYY-MM-DD HH:MM:SS"`,
/// with the daylight saving rule of that date.
fn local_time(filetime: u64) -> Option<String> {
    let ft = FILETIME {
        dwLowDateTime: filetime as u32,
        dwHighDateTime: (filetime >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: valid pointers to local values.
    unsafe {
        FileTimeToSystemTime(&ft, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute, local.wSecond
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_comes_from_the_end_of_the_name() {
        assert_eq!(
            taken_at_from_name("Star Citizen 2026-03-07 09-04-05").as_deref(),
            Some("2026-03-07 09:04:05")
        );
        assert_eq!(
            taken_at_from_name("Star Citizen 2026-03-07 09-04-05 (2)").as_deref(),
            Some("2026-03-07 09:04:05")
        );
        assert_eq!(
            taken_at_from_name("2026-03-07 09-04-05 (12)").as_deref(),
            None,
            "the date is preceded by a space"
        );
        assert_eq!(
            taken_at_from_name("Jeu 2024-02-29 23-59-59").as_deref(),
            Some("2024-02-29 23:59:59")
        );
    }

    #[test]
    fn names_without_a_valid_date_have_none() {
        assert_eq!(taken_at_from_name("Mon clip"), None);
        assert_eq!(taken_at_from_name("Star Citizen 2026-13-40 09-04-05"), None);
        assert_eq!(taken_at_from_name("Jeu 2025-02-29 10-00-00"), None);
        assert_eq!(taken_at_from_name("Jeu 2026-03-07 24-00-00"), None);
        assert_eq!(taken_at_from_name("Jeu 2026-03-07 09:04:05"), None);
        assert_eq!(taken_at_from_name("Jeu 2026-03-07 09-04-05 (x)"), None);
        assert_eq!(taken_at_from_name("ééééééééééééééééééééé"), None);
    }

    #[test]
    fn only_files_in_a_game_folder_have_a_game() {
        let root = Path::new(r"C:\Lib");
        assert_eq!(
            game_of(root, Path::new(r"C:\Lib\Jeu A\a.mp4")).as_deref(),
            Some("Jeu A")
        );
        assert_eq!(
            game_of(root, Path::new(r"c:\lib\Jeu A\a.mp4")).as_deref(),
            Some("Jeu A")
        );
        assert_eq!(game_of(root, Path::new(r"C:\Lib\a.mp4")), None);
        assert_eq!(game_of(root, Path::new(r"C:\Lib\Jeu A\sous\a.mp4")), None);
        assert_eq!(game_of(root, Path::new(r"C:\Other\Jeu A\a.mp4")), None);
        assert_eq!(
            game_of(Path::new(r"C:\Lib\"), Path::new(r"C:\Lib\J\a.mp4")).as_deref(),
            Some("J")
        );
    }

    #[test]
    fn the_creation_time_is_local_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sans date.png");
        std::fs::write(&path, b"x").unwrap();
        let t = taken_at(&path, &std::fs::metadata(&path).unwrap());
        assert_eq!(t.len(), 19, "{t}");
        assert!(t.starts_with("20"), "{t}");
    }
}
