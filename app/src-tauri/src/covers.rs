//! The covers of the games: a local image the user picks for the tile of a
//! game (page Jeux), copied to `%APPDATA%\Captuwured\covers` as
//! `<key>.<ext>`. The key is the name of the game, case ignored (the game is
//! its folder, and Windows ignores case). Served by the `thumb` protocol
//! (`cover/<key>-<mtime_ms>`).

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::commands::titled;
use crate::i18n::tr;

/// Images accepted, by extension (lower case).
const EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// Largest image accepted.
pub(crate) const MAX_BYTES: u64 = 10 * 1024 * 1024;

fn not_an_image() -> String {
    tr("error.cover.not_an_image", &[])
}

fn too_big() -> String {
    tr("error.cover.too_big", &[])
}

/// The cover of a game, as the page addresses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cover {
    pub key: String,
    /// Modification time of the copy: a new image is a new URL.
    pub mtime_ms: i64,
}

/// The key of `game`: its name in lower case, UTF-8, in hexadecimal (a
/// file name whatever the name holds).
pub(crate) fn cover_key(game: &str) -> String {
    game.to_lowercase()
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The `Content-Type` of an image by its extension, if accepted.
fn mime_of(extension: &str) -> Option<&'static str> {
    match extension.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// The copies of `key` in `dir` (one, unless a copy failed halfway).
fn copies(dir: &Path, key: &str) -> Vec<PathBuf> {
    EXTENSIONS
        .iter()
        .map(|ext| dir.join(format!("{key}.{ext}")))
        .filter(|path| path.is_file())
        .collect()
}

fn mtime_ms(path: &Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

/// Copies `source` as the cover of `game`, in place of the one before.
pub(crate) fn set_cover(dir: &Path, game: &str, source: &Path) -> Result<Cover, String> {
    let extension = source
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| mime_of(e).is_some())
        .ok_or_else(not_an_image)?;
    let failed = |e: std::io::Error| titled(&tr("error.cover.not_copied", &[]), e);
    let bytes = std::fs::metadata(source).map_err(failed)?.len();
    if bytes > MAX_BYTES {
        return Err(too_big());
    }
    std::fs::create_dir_all(dir).map_err(failed)?;
    let key = cover_key(game);
    let target = dir.join(format!("{key}.{extension}"));
    // Copied beside, then put in place: a copy cut halfway leaves the old
    // cover as it was.
    let part = dir.join(format!("{key}.{extension}.part"));
    // Windows keeps the date of the source in the copy: dated now, so that a
    // new image is a new URL (the old one is cached for good).
    std::fs::copy(source, &part)
        .and_then(|_| {
            std::fs::File::options()
                .write(true)
                .open(&part)?
                .set_modified(std::time::SystemTime::now())
        })
        .map_err(|e| {
            let _ = std::fs::remove_file(&part);
            failed(e)
        })?;
    for old in copies(dir, &key) {
        if old != target {
            let _ = std::fs::remove_file(old);
        }
    }
    std::fs::rename(&part, &target).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        failed(e)
    })?;
    let mtime_ms = mtime_ms(&target).ok_or_else(|| failed(std::io::ErrorKind::NotFound.into()))?;
    Ok(Cover { key, mtime_ms })
}

/// The cover of `game` is removed (the tile shows its latest media again).
pub(crate) fn clear_cover(dir: &Path, game: &str) -> Result<(), String> {
    for copy in copies(dir, &cover_key(game)) {
        std::fs::remove_file(copy).map_err(|e| titled(&tr("error.cover.not_removed", &[]), e))?;
    }
    Ok(())
}

/// The cover of `game`, if it has one.
pub(crate) fn cover_of(dir: &Path, game: &str) -> Option<Cover> {
    let key = cover_key(game);
    let copy = copies(dir, &key).into_iter().next()?;
    Some(Cover {
        mtime_ms: mtime_ms(&copy)?,
        key,
    })
}

/// The file of the cover `key` whose copy is still `mtime_ms`, and its
/// `Content-Type`; `None` when absent or replaced since.
pub(crate) fn cover_file(dir: &Path, key: &str, mtime_ms: i64) -> Option<(PathBuf, &'static str)> {
    // A key is hexadecimal: nothing else reaches the file system.
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let copy = copies(dir, key).into_iter().next()?;
    if self::mtime_ms(&copy)? != mtime_ms {
        return None;
    }
    let mime = mime_of(copy.extension()?.to_str()?)?;
    Some((copy, mime))
}
#[cfg(test)]
mod tests {
    use super::*;

    fn image(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn a_cover_is_copied_and_replaced() {
        let temp = tempfile::tempdir().unwrap();
        let covers = temp.path().join("covers");
        let png = image(temp.path(), "a.PNG", b"png");
        let cover = set_cover(&covers, "Elden Ring", &png).unwrap();
        assert_eq!(cover.key, cover_key("Elden Ring"));
        assert_eq!(cover_of(&covers, "Elden Ring"), Some(cover.clone()));
        let (file, mime) = cover_file(&covers, &cover.key, cover.mtime_ms).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"png");
        assert_eq!(mime, "image/png");
        assert!(png.exists(), "the image picked stays where it was");

        // Another image, of another type: the old copy goes.
        let jpg = image(temp.path(), "b.jpeg", b"jpg");
        let next = set_cover(&covers, "Elden Ring", &jpg).unwrap();
        let (file, mime) = cover_file(&covers, &next.key, next.mtime_ms).unwrap();
        assert_eq!(std::fs::read(file).unwrap(), b"jpg");
        assert_eq!(mime, "image/jpeg");
        assert_eq!(std::fs::read_dir(&covers).unwrap().count(), 1);

        clear_cover(&covers, "Elden Ring").unwrap();
        assert_eq!(cover_of(&covers, "Elden Ring"), None);
        assert_eq!(cover_file(&covers, &next.key, next.mtime_ms), None);
        // Nothing to clear: not an error.
        clear_cover(&covers, "Elden Ring").unwrap();
    }

    #[test]
    fn a_new_image_of_the_same_date_is_a_new_url() {
        let temp = tempfile::tempdir().unwrap();
        let covers = temp.path().join("covers");
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        let a = image(temp.path(), "a.png", b"a");
        let b = image(temp.path(), "b.png", b"b");
        for path in [&a, &b] {
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        let first = set_cover(&covers, "Elden Ring", &a).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let second = set_cover(&covers, "Elden Ring", &b).unwrap();
        assert_ne!(
            first.mtime_ms, second.mtime_ms,
            "the cached image would stay"
        );
    }

    #[test]
    fn refuses_other_files() {
        let temp = tempfile::tempdir().unwrap();
        let covers = temp.path().join("covers");
        let gif = image(temp.path(), "a.gif", b"gif");
        assert_eq!(
            set_cover(&covers, "Elden Ring", &gif).unwrap_err(),
            not_an_image()
        );
        let big = temp.path().join("big.png");
        std::fs::File::create(&big)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert_eq!(
            set_cover(&covers, "Elden Ring", &big).unwrap_err(),
            "This image is over 10 MB."
        );
        crate::i18n::set_language("fr");
        assert_eq!(
            set_cover(&covers, "Elden Ring", &big).unwrap_err(),
            "Cette image dépasse 10 Mo."
        );
        assert_eq!(cover_of(&covers, "Elden Ring"), None);
        assert!(set_cover(&covers, "Elden Ring", &temp.path().join("missing.png")).is_err());
    }

    #[test]
    fn the_key_ignores_case() {
        assert_eq!(cover_key("ARC Raiders"), cover_key("arc raiders"));
        assert_ne!(cover_key("ARC Raiders"), cover_key("Arc Raider"));
        assert!(
            cover_key("Étoile : 2")
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        );
        let temp = tempfile::tempdir().unwrap();
        let covers = temp.path().join("covers");
        let png = image(temp.path(), "a.webp", b"webp");
        let cover = set_cover(&covers, "ARC Raiders", &png).unwrap();
        assert_eq!(cover_of(&covers, "arc raiders"), Some(cover));
        // A stale or foreign key serves nothing.
        assert_eq!(cover_file(&covers, "zz/..", 0), None);
    }
}
