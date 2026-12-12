//! Media library: where clips and screenshots go and what they are called.
//!
//! `<root>\<Game>\<Game> YYYY-MM-DD HH-MM-SS.<ext>` (local time), with
//! ` (2)`, ` (3)`… when the name is taken. Files are written to `<name>.part`
//! and renamed once complete; the `.part` file is created exclusively first,
//! which reserves the name against concurrent saves.

use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::CoreError;

/// Folder and file-name prefix of what is recorded outside a game.
pub const DESKTOP_NAME: &str = "Bureau";

/// Name used when nothing is left of a name once cleaned.
const FALLBACK_NAME: &str = "Jeu";

/// Longest name, in characters (keeps paths well under the NTFS component limit).
const MAX_NAME_CHARS: usize = 80;

/// `%USERPROFILE%\Videos\Raidtech Clipper`.
pub fn default_library_dir() -> Result<PathBuf, CoreError> {
    let profile = std::env::var_os("USERPROFILE").ok_or_else(|| {
        CoreError::Io(std::io::Error::new(
            ErrorKind::NotFound,
            "USERPROFILE is not set",
        ))
    })?;
    Ok(PathBuf::from(profile)
        .join("Videos")
        .join("Raidtech Clipper"))
}

/// `name` without the characters Windows forbids in file names (and control
/// characters), trimmed and cut to 80 characters; `"Jeu"` if nothing is left.
pub fn sanitize_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .filter(|c| !c.is_control())
        .collect();
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    match name.trim() {
        "" => FALLBACK_NAME.into(),
        name => name.into(),
    }
}

/// Folder of a game's media: `root\<sanitize_name(game)>`.
pub fn media_dir(root: &Path, game: &str) -> PathBuf {
    root.join(sanitize_name(game))
}

/// `<sanitize_name(game)> YYYY-MM-DD HH-MM-SS.<ext>`.
pub fn media_file_name(game: &str, t: &SYSTEMTIME, ext: &str) -> String {
    format!(
        "{} {:04}-{:02}-{:02} {:02}-{:02}-{:02}.{ext}",
        sanitize_name(game),
        t.wYear,
        t.wMonth,
        t.wDay,
        t.wHour,
        t.wMinute,
        t.wSecond
    )
}

/// The current local time.
pub fn local_now() -> SYSTEMTIME {
    // SAFETY: no precondition.
    unsafe { GetLocalTime() }
}

/// Picks the first free name among `path`, `stem (2).ext`, `stem (3).ext`…
/// and reserves it by exclusively creating its `.part` file. Returns the
/// final path and the `.part` path to write to.
pub(crate) fn reserve_path(path: &Path) -> Result<(PathBuf, PathBuf), CoreError> {
    for n in 1u32.. {
        let candidate = numbered(path, n);
        if candidate.exists() {
            continue;
        }
        let part = part_path(&candidate);
        match OpenOptions::new().write(true).create_new(true).open(&part) {
            Ok(_) => {
                // Another writer may have renamed its `.part` onto `candidate`
                // between our existence check and the reservation.
                if candidate.exists() {
                    let _ = std::fs::remove_file(&part);
                    continue;
                }
                return Ok((candidate, part));
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    unreachable!("ran out of file names")
}

/// `dir/stem.ext` for `n == 1`, `dir/stem (n).ext` otherwise.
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
    use super::*;

    fn march_7() -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: 2026,
            wMonth: 3,
            wDay: 7,
            wHour: 9,
            wMinute: 4,
            wSecond: 5,
            ..Default::default()
        }
    }

    #[test]
    fn media_names_carry_the_game_and_the_local_date_and_time() {
        assert_eq!(
            media_file_name("Star Citizen", &march_7(), "png"),
            "Star Citizen 2026-03-07 09-04-05.png"
        );
    }

    #[test]
    fn media_names_clean_their_prefix() {
        assert_eq!(
            media_file_name("Star Citizen: Alpha", &march_7(), "mp4"),
            "Star Citizen Alpha 2026-03-07 09-04-05.mp4"
        );
        assert_eq!(
            media_file_name("??", &march_7(), "png"),
            "Jeu 2026-03-07 09-04-05.png"
        );
    }

    #[test]
    fn media_folders_are_named_after_the_cleaned_game_name() {
        let root = Path::new(r"C:\Library");
        assert_eq!(media_dir(root, "a/b:c"), root.join("abc"));
        assert_eq!(media_dir(root, DESKTOP_NAME), root.join("Bureau"));
    }

    #[test]
    fn names_lose_the_characters_windows_forbids() {
        assert_eq!(
            sanitize_name("  Game: \"Part 2\" <beta>?  "),
            "Game Part 2 beta"
        );
        assert_eq!(sanitize_name("a/b\\c|d*"), "abcd");
        assert_eq!(sanitize_name("tab\there"), "tabhere");
    }

    #[test]
    fn an_empty_name_falls_back_to_jeu() {
        assert_eq!(sanitize_name(" ?? "), "Jeu");
        assert_eq!(sanitize_name(""), "Jeu");
    }

    #[test]
    fn names_are_truncated_at_a_char_boundary() {
        let long = "é".repeat(100);
        assert_eq!(sanitize_name(&long), "é".repeat(80));
        // Trimmed again after the cut.
        let spaced = format!("{} tail", "a".repeat(79));
        assert_eq!(sanitize_name(&spaced), "a".repeat(79));
    }

    #[test]
    fn the_default_library_is_in_the_videos_folder() {
        let dir = default_library_dir().unwrap();
        assert!(
            dir.ends_with(r"Videos\Raidtech Clipper"),
            "{}",
            dir.display()
        );
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Jeu 2026-03-07 09-04-05.png");
        let (first, first_part) = reserve_path(&path).unwrap();
        assert_eq!(first, path);
        assert_eq!(
            first_part,
            dir.path().join("Jeu 2026-03-07 09-04-05.png.part")
        );
        // The first `.part` still reserves its name.
        let (second, _) = reserve_path(&path).unwrap();
        assert_eq!(second, dir.path().join("Jeu 2026-03-07 09-04-05 (2).png"));
    }
}
