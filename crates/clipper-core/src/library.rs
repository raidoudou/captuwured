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

/// Folder and file-name prefix of what is recorded outside a game, in a
/// library without a [`LEGACY_DESKTOP_NAME`] folder ([`desktop_name`]).
pub const DESKTOP_NAME: &str = "Desktop";

/// The desktop's folder in the libraries written while the app named it in
/// French: a library that has it goes on using it (nothing is renamed).
pub const LEGACY_DESKTOP_NAME: &str = "Bureau";

/// Name used when nothing is left of a name once cleaned. Media named
/// before with the former French name, `Jeu`, keep it.
const FALLBACK_NAME: &str = "Game";

/// The word of the suffix ` (<word>)` of an edited copy when the app gives
/// none ([`is_edited_word`]): the app passes the word of its language.
pub const EDITED_WORD: &str = "edited";

/// The words of the suffix of edited copies written before, in French:
/// still recognized, never renamed.
const LEGACY_EDITED_WORDS: [&str; 1] = ["édité"];

/// The desktop's folder and file-name prefix in the library `root`:
/// [`LEGACY_DESKTOP_NAME`] when the library has that folder (any case),
/// else [`DESKTOP_NAME`].
pub fn desktop_name(root: &Path) -> &'static str {
    if root.join(LEGACY_DESKTOP_NAME).is_dir() {
        LEGACY_DESKTOP_NAME
    } else {
        DESKTOP_NAME
    }
}

/// Whether `game`, a folder of the library, is the desktop's (either name,
/// any case).
pub fn is_desktop(game: &str) -> bool {
    game.eq_ignore_ascii_case(DESKTOP_NAME) || game.eq_ignore_ascii_case(LEGACY_DESKTOP_NAME)
}

/// Whether `word` is that of the suffix ` (<word>)` of an edited copy, in
/// English or French (exact case). The word of a language pack is not
/// known here: such a copy reads as a name the user gave.
pub fn is_edited_word(word: &str) -> bool {
    word == EDITED_WORD || LEGACY_EDITED_WORDS.contains(&word)
}

/// Longest name, in characters (keeps paths well under the NTFS component limit).
const MAX_NAME_CHARS: usize = 80;

/// `%USERPROFILE%\Videos\Captuwured` (see [`library_dir_in`]).
pub fn default_library_dir() -> Result<PathBuf, CoreError> {
    let profile = std::env::var_os("USERPROFILE").ok_or_else(|| {
        CoreError::Io(std::io::Error::new(
            ErrorKind::NotFound,
            "USERPROFILE is not set",
        ))
    })?;
    Ok(library_dir_in(&PathBuf::from(profile).join("Videos")))
}

/// The default library in the `videos` folder: `Captuwured`, unless it is
/// not there and the one of the app's former name, `Raidtech Clipper`, is.
/// That one is kept, not moved: the index holds the files' full paths. The
/// fallback lasts only while `Captuwured` is missing: as soon as that folder
/// exists (made by hand, say), the default library is it again.
pub fn library_dir_in(videos: &Path) -> PathBuf {
    let current = videos.join(crate::app_dirs::APP_DIR_NAME);
    let legacy = videos.join(crate::app_dirs::LEGACY_APP_DIR_NAME);
    if !current.exists() && legacy.is_dir() {
        legacy
    } else {
        current
    }
}

/// Names Windows reserves for devices, whatever the case and the extension.
const RESERVED_STEMS: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// [`clean_name`], or `"Game"` if nothing is left.
pub fn sanitize_name(name: &str) -> String {
    clean_name(name).unwrap_or_else(|| FALLBACK_NAME.into())
}

/// `name` made usable as a Windows file or folder name: without the
/// characters Windows forbids (and control characters), trimmed, cut to 80
/// characters, without trailing dots and spaces (Windows drops them), and
/// with `_` after a reserved device stem (`CON`, `nul.txt`, `COM1`…: stem =
/// before the first `.`). `None` if nothing is left.
pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .filter(|c| !c.is_control())
        .collect();
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = name
        .trim_start()
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() {
        return None;
    }
    let (stem, rest) = name.split_at(name.find('.').unwrap_or(name.len()));
    if RESERVED_STEMS.iter().any(|r| r.eq_ignore_ascii_case(stem)) {
        return Some(format!("{stem}_{rest}"));
    }
    Some(name.to_string())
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
pub fn reserve_path(path: &Path) -> Result<(PathBuf, PathBuf), CoreError> {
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
            "Game 2026-03-07 09-04-05.png"
        );
    }

    #[test]
    fn media_folders_are_named_after_the_cleaned_game_name() {
        let root = Path::new(r"C:\Library");
        assert_eq!(media_dir(root, "a/b:c"), root.join("abc"));
        assert_eq!(media_dir(root, DESKTOP_NAME), root.join("Desktop"));
    }

    #[test]
    fn the_desktop_keeps_its_former_folder() {
        let root = tempfile::tempdir().unwrap();
        // A new library: in English.
        assert_eq!(desktop_name(root.path()), "Desktop");
        // A library that has the French folder goes on with it.
        std::fs::create_dir(root.path().join("Bureau")).unwrap();
        assert_eq!(desktop_name(root.path()), "Bureau");
        // Either name is the desktop, any case; another name is not.
        for name in ["Desktop", "desktop", "Bureau", "BUREAU"] {
            assert!(is_desktop(name), "{name}");
        }
        assert!(!is_desktop("Bureau 2") && !is_desktop("Star Citizen"));
    }

    #[test]
    fn edited_copies_are_known_in_english_and_french() {
        assert!(is_edited_word("edited") && is_edited_word("édité"));
        assert!(!is_edited_word("Edited") && !is_edited_word("Édité") && !is_edited_word(""));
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
    fn an_empty_name_falls_back_to_game() {
        assert_eq!(sanitize_name(" ?? "), "Game");
        assert_eq!(sanitize_name(""), "Game");
    }

    #[test]
    fn reserved_windows_names_get_an_underscore() {
        assert_eq!(sanitize_name("CON"), "CON_");
        assert_eq!(sanitize_name("nul"), "nul_");
        assert_eq!(sanitize_name("Com1.beta"), "Com1_.beta");
        assert_eq!(sanitize_name("LPT9"), "LPT9_");
        assert_eq!(sanitize_name("aux.txt.bak"), "aux_.txt.bak");
        assert_eq!(sanitize_name("PRN"), "PRN_");
        // Not a reserved stem.
        assert_eq!(sanitize_name("Console"), "Console");
        assert_eq!(sanitize_name("COM10"), "COM10");
        assert_eq!(sanitize_name("COM0"), "COM0");
        assert_eq!(sanitize_name("CON beta"), "CON beta");
    }

    #[test]
    fn trailing_dots_and_spaces_are_removed() {
        assert_eq!(sanitize_name("Game..."), "Game");
        assert_eq!(sanitize_name("Game. . "), "Game");
        assert_eq!(sanitize_name("..."), "Game");
        // Leading dots stay (".hidden" is a valid name).
        assert_eq!(sanitize_name(".hidden."), ".hidden");
        // A cut that ends on a dot is trimmed again.
        let dotted = format!("{}. tail", "a".repeat(79));
        assert_eq!(sanitize_name(&dotted), "a".repeat(79));
    }

    #[test]
    fn clean_name_has_no_fallback() {
        assert_eq!(clean_name("??"), None);
        assert_eq!(clean_name(" . . "), None);
        assert_eq!(clean_name(""), None);
        assert_eq!(clean_name("nul"), Some("nul_".into()));
        assert_eq!(
            clean_name("Star Citizen: Alpha"),
            Some("Star Citizen Alpha".into())
        );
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
        let videos = dir.parent().unwrap();
        assert!(videos.ends_with("Videos"), "{}", dir.display());
        assert_eq!(dir, library_dir_in(videos));
    }

    #[test]
    fn the_default_library_is_named_after_the_app() {
        let videos = tempfile::tempdir().unwrap();
        let current = videos.path().join("Captuwured");
        assert_eq!(library_dir_in(videos.path()), current);
        // Not created by asking.
        assert!(!current.exists());

        std::fs::create_dir(&current).unwrap();
        assert_eq!(library_dir_in(videos.path()), current);
    }

    #[test]
    fn the_library_of_the_former_name_is_kept_while_alone() {
        let videos = tempfile::tempdir().unwrap();
        let legacy = videos.path().join("Raidtech Clipper");
        let current = videos.path().join("Captuwured");
        std::fs::create_dir(&legacy).unwrap();
        assert_eq!(library_dir_in(videos.path()), legacy);
        assert!(legacy.exists() && !current.exists(), "nothing is moved");

        // Once the new one is there, it wins.
        std::fs::create_dir(&current).unwrap();
        assert_eq!(library_dir_in(videos.path()), current);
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
