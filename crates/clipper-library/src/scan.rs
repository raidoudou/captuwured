//! What is on disk under the library root, and what the names say.
//!
//! Only `<root>\<folder>\*.mp4|*.png` are media (depth 1; the game is the
//! folder name). The `.part` files there that are named as the app names
//! its files are saves in progress, or leftovers of a crash once old enough;
//! any other `.part` belongs to another program (a download in progress…)
//! and is never touched.

use std::collections::{HashMap, HashSet};
use std::fs::Metadata;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clipper_core::library::is_edited_word;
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
    /// Creation time (`FILETIME`; the modification time if unknown).
    pub created: u64,
}

/// What [`walk`] found under the root.
#[derive(Debug, Default)]
pub(crate) struct Walk {
    pub files: Vec<DiskFile>,
    /// Orphan `.part` files of the app deleted.
    pub parts_deleted: u32,
    /// Game folders that could not be listed completely, by lowercase name:
    /// a file missing from `files` may still be there.
    pub incomplete: HashMap<String, Incomplete>,
}

/// A game folder that could not be listed completely.
#[derive(Debug)]
pub(crate) struct Incomplete {
    /// Its name, as on disk.
    pub name: String,
    /// Windows refused to list it (`System Volume Information`…), as
    /// opposed to a failure that may not last.
    pub denied: bool,
}

impl Walk {
    /// Whether the game folder `game` was not listed completely.
    pub(crate) fn is_incomplete(&self, game: &str) -> bool {
        self.incomplete.contains_key(&game.to_lowercase())
    }
}

#[cfg(test)]
thread_local! {
    /// Game folders (lowercase) whose listing fails on this thread, and how.
    pub(crate) static FAIL_LISTING: std::cell::RefCell<HashMap<String, io::ErrorKind>> =
        std::cell::RefCell::new(HashMap::new());
}

/// Media files of the game folders of `root`. Orphan `.part` files of the
/// app ([`is_own_part`]) are deleted when `delete_parts`; no other file ever
/// is. An error listing the root itself is returned
/// (nothing is known); an error inside a game folder marks it incomplete.
pub(crate) fn walk(root: &Path, delete_parts: bool) -> io::Result<Walk> {
    let mut walk = Walk::default();
    for dir in std::fs::read_dir(root)? {
        let dir = dir?;
        if !dir.file_type()?.is_dir() {
            continue;
        }
        let Some(game) = dir.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if let Err(e) = walk_game(&dir.path(), &game, delete_parts, &mut walk) {
            tracing::warn!("cannot list {} completely: {e}", dir.path().display());
            let denied = e.kind() == io::ErrorKind::PermissionDenied;
            let key = game.to_lowercase();
            walk.incomplete
                .insert(key, Incomplete { name: game, denied });
        }
    }
    Ok(walk)
}

fn walk_game(dir: &Path, game: &str, delete_parts: bool, walk: &mut Walk) -> io::Result<()> {
    #[cfg(test)]
    if let Some(kind) = FAIL_LISTING.with(|f| f.borrow().get(&game.to_lowercase()).copied()) {
        return Err(io::Error::new(kind, "listing failure (test)"));
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = entry.metadata()?;
        if !meta.is_file() || path.to_str().is_none() {
            continue;
        }
        if is_part(&path) {
            if !is_own_part(&path) {
                note_foreign_part(&path);
            } else if delete_parts && is_orphan_part(&meta) {
                match std::fs::remove_file(&path) {
                    Ok(()) => walk.parts_deleted += 1,
                    Err(e) => tracing::warn!("cannot delete {}: {e}", path.display()),
                }
            }
            continue;
        }
        let Some(kind) = MediaKind::from_path(&path) else {
            continue;
        };
        walk.files.push(DiskFile {
            path,
            game: game.to_owned(),
            kind,
            bytes: meta.len(),
            mtime_ms: mtime_ms(&meta),
            created: created(&meta),
        });
    }
    Ok(())
}

/// Creation time of a file (`FILETIME`), its modification time if unknown.
pub(crate) fn created(meta: &Metadata) -> u64 {
    match meta.creation_time() {
        0 => meta.last_write_time(),
        t => t,
    }
}

fn is_part(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("part"))
}

/// The ends of the `.part` files the app writes: `reserve_path` (and the
/// export muxer) add `.part` to the whole name, `<name>.<ext>.part`. The
/// clips and screenshots, the copies exported in every container, the
/// pictures exported.
const OWN_PART_SUFFIXES: [&str; 8] = [
    ".mp4.part",
    ".png.part",
    ".mkv.part",
    ".webm.part",
    ".gif.part",
    ".m4a.part",
    ".jpg.part",
    ".webp.part",
];

/// Whether the `.part` file `path` is one the app wrote: `<name>.<ext>.part`
/// ([`OWN_PART_SUFFIXES`]: the clips and screenshots, the exported copies
/// in every container, the pictures exported) where `<name>` ends with the
/// date the app puts in its file names, possibly followed by ` (n)`,
/// ` (edited)` or ` (édité)`, ` (vertical)`, ` (Discord)` (see [`taken_at_from_name`]:
/// exported copies too). The library folder is any folder the user chose, so any
/// other `.part` there (a download of a browser, of yt-dlp…) is someone
/// else's file. A leftover of a file the user renamed is not recognized
/// either: it stays.
fn is_own_part(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_lowercase();
    OWN_PART_SUFFIXES
        .iter()
        .filter(|suffix| lower.ends_with(*suffix))
        // The suffixes are ASCII: as long in `name` as in `lower`.
        .filter_map(|suffix| name.get(..name.len().checked_sub(suffix.len())?))
        .any(|stem| taken_at_from_name(stem).is_some())
}

/// Says once per file that a `.part` that is not the app's is left alone.
fn note_foreign_part(path: &Path) {
    static NOTED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
    let mut noted = NOTED.lock().unwrap_or_else(PoisonError::into_inner);
    if noted
        .get_or_insert_with(HashSet::new)
        .insert(path.to_path_buf())
    {
        tracing::info!("{} is not a save of the app: left alone", path.display());
    }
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

/// The root of the drive or of the network share `path` is on (`D:\`,
/// `\\server\share\`); `None` for a path that names neither.
pub(crate) fn volume_root(path: &Path) -> Option<PathBuf> {
    match path.components().next()? {
        Component::Prefix(prefix) => {
            let mut root = prefix.as_os_str().to_owned();
            root.push(r"\");
            Some(PathBuf::from(root))
        }
        _ => None,
    }
}

/// Whether the drive or the network share `path` is on cannot be reached
/// now (unplugged disk, share away): nothing then says its files are gone.
/// A path that names no drive nor share is never offline.
pub fn volume_offline(path: &Path) -> bool {
    volume_root(path).is_some_and(|volume| !volume.is_dir())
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
/// optionally followed by any sequence of ` (n)`, ` (edited)` or ` (édité)`, ` (vertical)`
/// and ` (Discord)` (exact case: the names the app gives to files, exported
/// copies and Discord copies). `None` if there is no such date or it does
/// not exist.
pub(crate) fn taken_at_from_name(stem: &str) -> Option<String> {
    let stem = strip_suffixes(stem);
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

/// Whether `stem` is the name of a copy the app made: its ending holds
/// ` (edited)` (or its French form), ` (vertical)` or ` (Discord)`, a number
/// maybe after or before it.
pub fn is_copy_name(stem: &str) -> bool {
    let mut rest = stem;
    while let Some((before, inner)) = split_suffix(rest) {
        if !is_number(inner) {
            return true;
        }
        rest = before;
    }
    false
}

/// The name of the media the copy `stem` was made of: without the suffixes
/// of [`is_copy_name`], a number that is part of that name kept.
pub(crate) fn original_name(mut stem: &str) -> &str {
    while is_copy_name(stem)
        && let Some((before, _)) = split_suffix(stem)
    {
        stem = before;
    }
    stem
}

/// The name the user gave to the file `stem` of the game `game`, without
/// the suffixes of the copies the app makes; `None` when it is the one the
/// app gives (`<game> YYYY-MM-DD HH-MM-SS`).
pub fn given_name<'a>(stem: &'a str, game: &str) -> Option<&'a str> {
    let name = if is_copy_name(stem) {
        strip_suffixes(stem)
    } else {
        stem
    };
    if taken_at_from_name(name).is_some() {
        let dated = strip_suffixes(name);
        // " YYYY-MM-DD HH-MM-SS": 20 ASCII bytes.
        let before = &dated[..dated.len() - 20];
        if before.to_lowercase() == game.to_lowercase() {
            return None;
        }
    }
    Some(name)
}

/// `stem` without its trailing ` (n)`, ` (edited)` (or the French
/// ` (édité)`: [`is_edited_word`]), ` (vertical)` and ` (Discord)`, in any
/// number and order.
fn strip_suffixes(mut stem: &str) -> &str {
    while let Some((before, _)) = split_suffix(stem) {
        stem = before;
    }
    stem
}

/// `stem` cut before its last suffix the app gives, and what is between the
/// parentheses of that suffix; `None` when it ends with none.
fn split_suffix(stem: &str) -> Option<(&str, &str)> {
    let open = stem.rfind(" (")?;
    let inner = stem[open + 2..].strip_suffix(')')?;
    let known =
        is_edited_word(inner) || matches!(inner, "vertical" | "Discord") || is_number(inner);
    known.then_some((&stem[..open], inner))
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit())
}

fn days_in_month(y: u32, m: u32) -> u32 {
    match m {
        2 if (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// When the file was taken: from its name, otherwise `created` (see
/// [`created`]) in local time.
pub(crate) fn taken_at(path: &Path, created: u64) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if let Some(t) = taken_at_from_name(stem) {
        return t;
    }
    local_time(created).unwrap_or_else(|| "1970-01-01 00:00:00".into())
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
    fn copy_names_keep_the_date() {
        for name in [
            "Star Citizen 2026-12-12 21-14-03 (édité)",
            "Star Citizen 2026-12-12 21-14-03 (edited)",
            "Star Citizen 2026-12-12 21-14-03 (edited) (vertical) (2)",
            "Star Citizen 2026-12-12 21-14-03 (vertical) (2)",
            "Star Citizen 2026-12-12 21-14-03 (2) (édité) (3)",
            "Star Citizen 2026-12-12 21-14-03 (vertical)",
            "Star Citizen 2026-12-12 21-14-03 (Discord)",
            "Star Citizen 2026-12-12 21-14-03 (Discord) (2)",
        ] {
            assert_eq!(
                taken_at_from_name(name).as_deref(),
                Some("2026-12-12 21:14:03"),
                "{name}"
            );
        }
        for name in [
            "Star Citizen 2026-12-12 21-14-03 (Édité)",
            "Star Citizen 2026-12-12 21-14-03 (édité",
            "Star Citizen 2026-12-12 21-14-03 (Edited)",
            "Star Citizen 2026-12-12 21-14-03 (Vertical)",
            "Star Citizen 2026-12-12 21-14-03 (discord)",
            "Star Citizen 2026-12-12 21-14-03 (édité)(2)",
            "Star Citizen 2026-12-12 21-14-03  (édité)",
            "Star Citizen 2026-12-12 21-14-03 ()",
        ] {
            assert_eq!(taken_at_from_name(name), None, "{name}");
        }
    }

    #[test]
    fn a_given_name_is_told_from_the_one_of_the_app() {
        for (stem, name) in [
            ("Star Citizen 2026-12-12 21-14-03", None),
            ("star citizen 2026-12-12 21-14-03 (2)", None),
            ("Star Citizen 2026-12-12 21-14-03 (edited) (vertical)", None),
            ("Le saut", Some("Le saut")),
            ("Le saut (2)", Some("Le saut (2)")),
            ("Le saut (edited)", Some("Le saut")),
            (
                "Le saut 2026-12-12 21-14-03",
                Some("Le saut 2026-12-12 21-14-03"),
            ),
            ("Star Citizen", Some("Star Citizen")),
        ] {
            assert_eq!(given_name(stem, "Star Citizen"), name, "{stem}");
        }
    }

    #[test]
    fn an_orphan_copy_part_is_the_apps() {
        assert!(is_own_part(Path::new(
            "Jeu 2026-12-12 21-14-03 (vertical).mp4.part"
        )));
        assert!(is_own_part(Path::new(
            r"C:\Lib\Jeu\Jeu 2026-12-12 21-14-03 (édité) (2).mp4.part"
        )));
        assert!(is_own_part(Path::new(
            "Jeu 2026-12-12 21-14-03 (Discord).mp4.part"
        )));
        assert!(!is_own_part(Path::new(
            "Jeu 2026-12-12 21-14-03 (Vertical).mp4.part"
        )));
        assert!(!is_own_part(Path::new("video.mp4.part")));
    }

    #[test]
    fn a_drive_not_mounted_is_offline() {
        let here = std::env::current_dir().unwrap();
        assert!(!volume_offline(&here.join("absent.mp4")));
        assert!(!volume_offline(Path::new(r"relative\a.mp4")));
        let unmounted = ('D'..='Z')
            .map(|letter| PathBuf::from(format!(r"{letter}:\")))
            .find(|drive| !drive.is_dir())
            .expect("a drive letter not mounted");
        assert!(volume_offline(&unmounted.join(r"Clips\Jeu\a.mp4")));
    }

    #[test]
    fn the_parts_of_every_export_format_are_the_apps() {
        for ext in ["mkv", "webm", "gif", "m4a", "jpg", "webp", "MKV", "Jpg"] {
            let name = format!("Jeu 2026-12-12 21-14-03 (édité) (2).{ext}.part");
            assert!(is_own_part(Path::new(&name)), "{name}");
            let shot = format!("Jeu 2026-12-12 21-14-03.{ext}.part");
            assert!(is_own_part(Path::new(&shot)), "{shot}");
            // Without the date of the app: someone else's.
            let foreign = format!("film.{ext}.part");
            assert!(!is_own_part(Path::new(&foreign)), "{foreign}");
        }
        assert!(!is_own_part(Path::new("Jeu 2026-12-12 21-14-03.avi.part")));
        assert!(!is_own_part(Path::new("Jeu 2026-12-12 21-14-03.part")));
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

    /// Seconds of a `"YYYY-MM-DD HH:MM:SS"` since 1970-01-01 (same zone).
    fn seconds(t: &str) -> i64 {
        let n = |r: std::ops::Range<usize>| t[r].parse::<i64>().unwrap();
        let (y, m, d) = (n(0..4), n(5..7), n(8..10));
        // Days from the civil date (Howard Hinnant's algorithm).
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        days * 86_400 + n(11..13) * 3600 + n(14..16) * 60 + n(17..19)
    }

    #[test]
    fn the_creation_time_is_local_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sans date.png");
        std::fs::write(&path, b"x").unwrap();
        let t = taken_at(&path, created(&std::fs::metadata(&path).unwrap()));
        let now = clipper_core::library::local_now();
        let now = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
        );
        // UTC would be off by the zone offset (hours) outside UTC.
        let diff = (seconds(&t) - seconds(&now)).abs();
        assert!(diff <= 5, "file created at {t}, local time now {now}");
    }

    #[test]
    fn the_civil_date_helper_counts_seconds() {
        assert_eq!(seconds("1970-01-01 00:00:00"), 0);
        assert_eq!(seconds("2000-03-01 00:00:01"), 951_868_801);
    }

    #[test]
    fn the_names_of_copies() {
        for copy in [
            "(edited)",
            "(édité)",
            "(vertical)",
            "(Discord)",
            "(edited) (2)",
            "(2) (edited)",
            "(edited) (vertical)",
        ] {
            assert!(
                is_copy_name(&format!("A 2026-12-20 21-40-12 {copy}")),
                "{copy}"
            );
        }
        for not in [
            "A 2026-12-20 21-40-12",
            "A 2026-12-20 21-40-12 (2)",
            "A (my cut)",
            "(edited) A",
        ] {
            assert!(!is_copy_name(not), "{not}");
        }
    }
}
