//! « Attribuer à un jeu » : media moved to the folder of another game.
//!
//! The file goes to `<root>\<game>` (a folder of the root whose name is the
//! game whatever its case, else a new one). Its name takes the new game only
//! while it is still the one the app gave it, `<old game> YYYY-MM-DD
//! HH-MM-SS` with its suffixes; a name the user chose is kept. The row keeps
//! its id, upload status and link.

use std::path::{Path, PathBuf};

use crate::LibraryError;
use crate::db::Library;
use crate::model::MediaItem;
use crate::relocate::{Move, rename_to_free_name};
use crate::scan::same_path;

/// Outcome of [`Library::assign_game`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AssignReport {
    /// The media now in the game (those already there included), as indexed.
    pub moved: Vec<MediaItem>,
    /// The media left where they were, with the reason.
    pub kept: Vec<(i64, AssignKept)>,
}

/// Why a media was left where it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignKept {
    /// No media of that id in the index.
    NotFound,
    /// Its file is in no folder.
    NoFolder,
    /// The index could not be read, or the file could not be moved: the
    /// system's message (English).
    Failed(String),
}

/// The name of `file_name` once in `new_game` (see the module).
pub fn reassigned_name(file_name: &str, old_game: &str, new_game: &str) -> String {
    let (stem, extension) = match file_name.rfind('.') {
        Some(dot) if dot > 0 => (&file_name[..dot], &file_name[dot..]),
        _ => (file_name, ""),
    };
    let old_chars = old_game.chars().count();
    let prefix_end = stem
        .char_indices()
        .nth(old_chars)
        .map_or(stem.len(), |(i, _)| i);
    let prefix = &stem[..prefix_end];
    if prefix.chars().count() != old_chars || prefix.to_lowercase() != old_game.to_lowercase() {
        return file_name.to_string();
    }
    let rest = &stem[prefix_end..];
    if !is_default_tail(rest) {
        return file_name.to_string();
    }
    format!("{new_game}{rest}{extension}")
}

/// ` YYYY-MM-DD HH-MM-SS` then any of ` (edited)` (or the French
/// ` (édité)`), ` (vertical)`, ` (Discord)`, ` (n)`.
fn is_default_tail(rest: &str) -> bool {
    const PATTERN: &[u8] = b" 0000-00-00 00-00-00";
    let bytes = rest.as_bytes();
    if bytes.len() < PATTERN.len() {
        return false;
    }
    let stamp_ok = PATTERN.iter().zip(bytes).all(|(p, b)| match p {
        b'0' => b.is_ascii_digit(),
        other => other == b,
    });
    if !stamp_ok {
        return false;
    }
    let mut suffixes = &rest[PATTERN.len()..];
    while !suffixes.is_empty() {
        let Some(inner_end) = suffixes.strip_prefix(" (").and_then(|s| s.find(')')) else {
            return false;
        };
        let inner = &suffixes[2..2 + inner_end];
        let known = clipper_core::library::is_edited_word(inner)
            || matches!(inner, "vertical" | "Discord")
            || (!inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit()));
        if !known {
            return false;
        }
        suffixes = &suffixes[2 + inner_end + 1..];
    }
    true
}

impl Library {
    /// Moves the media `ids` to the folder of `game` (see the module). A
    /// media that cannot be moved (file locked, gone…) stays with its row and
    /// goes to [`AssignReport::kept`]; the others go on. `game` is cleaned
    /// like a file name; nothing left of it: [`LibraryError::InvalidName`].
    pub fn assign_game(&mut self, ids: &[i64], game: &str) -> Result<AssignReport, LibraryError> {
        let game = clipper_core::library::clean_name(game).ok_or(LibraryError::InvalidName)?;
        let root = self.root().to_path_buf();
        let dir = existing_folder(&root, &game).unwrap_or_else(|| root.join(&game));
        let folder_name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| game.clone());
        let mut report = AssignReport::default();
        let mut sources: Vec<PathBuf> = Vec::new();
        for &id in ids {
            let item = match self.get(id) {
                Ok(item) => item,
                Err(LibraryError::NotFound(_)) => {
                    report.kept.push((id, AssignKept::NotFound));
                    continue;
                }
                Err(e) => {
                    report.kept.push((id, AssignKept::Failed(e.to_string())));
                    continue;
                }
            };
            let Some(from_dir) = item.path.parent().map(Path::to_path_buf) else {
                report.kept.push((id, AssignKept::NoFolder));
                continue;
            };
            if same_path(&from_dir, &dir) {
                report.moved.push(item);
                continue;
            }
            let name = reassigned_name(&item.name, &item.game, &folder_name);
            let moved = std::fs::create_dir_all(&dir)
                .and_then(|()| rename_to_free_name(&item.path, &dir.join(&name)));
            match moved {
                Ok(to) => {
                    self.set_paths(&[Move {
                        id,
                        from: item.path.clone(),
                        to,
                    }])?;
                    if !sources.iter().any(|d| same_path(d, &from_dir)) {
                        sources.push(from_dir);
                    }
                    report.moved.push(self.get(id)?);
                }
                Err(e) => {
                    tracing::warn!(
                        "cannot move {} to {}: {e}",
                        item.path.display(),
                        dir.display()
                    );
                    report.kept.push((id, AssignKept::Failed(e.to_string())));
                }
            }
        }
        for source in sources {
            if !same_path(&source, &root) {
                // Fails (and is meant to) while the folder holds anything.
                let _ = std::fs::remove_dir(&source);
            }
        }
        Ok(report)
    }
}

/// A folder of `root` named `game` whatever its case.
fn existing_folder(root: &Path, game: &str) -> Option<PathBuf> {
    let wanted = game.to_lowercase();
    std::fs::read_dir(root)
        .ok()?
        .flatten()
        .find(|entry| {
            entry.file_type().is_ok_and(|t| t.is_dir())
                && entry.file_name().to_string_lossy().to_lowercase() == wanted
        })
        .map(|entry| entry.path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_name_takes_the_new_game() {
        assert_eq!(
            reassigned_name("Bureau 2026-12-14 10-00-00.mp4", "Bureau", "ARC Raiders"),
            "ARC Raiders 2026-12-14 10-00-00.mp4"
        );
    }

    #[test]
    fn the_suffixes_stay() {
        assert_eq!(
            reassigned_name(
                "Bureau 2026-12-14 10-00-00 (édité) (2).mp4",
                "Bureau",
                "Jeu X"
            ),
            "Jeu X 2026-12-14 10-00-00 (édité) (2).mp4"
        );
        assert_eq!(
            reassigned_name(
                "Desktop 2026-12-14 10-00-00 (edited) (2).mp4",
                "Desktop",
                "Jeu X"
            ),
            "Jeu X 2026-12-14 10-00-00 (edited) (2).mp4"
        );
        assert_eq!(
            reassigned_name(
                "bureau 2026-12-14 10-00-00 (Discord).mp4",
                "Bureau",
                "Jeu X"
            ),
            "Jeu X 2026-12-14 10-00-00 (Discord).mp4"
        );
    }

    #[test]
    fn a_name_the_user_changed_is_kept() {
        for name in [
            "Mon ace.mp4",
            "Bureau ace 2026-12-14 10-00-00.mp4",
            "Bureau 2026-12-14 10-00-00 ace.mp4",
            "Autre 2026-12-14 10-00-00.png",
            "Bureau 2026-12-14 10-00-00 ().mp4",
        ] {
            assert_eq!(reassigned_name(name, "Bureau", "Jeu X"), name);
        }
    }

    #[test]
    fn a_game_with_accents() {
        assert_eq!(
            reassigned_name("Été 2026-12-14 10-00-00.png", "été", "Hiver"),
            "Hiver 2026-12-14 10-00-00.png"
        );
    }
}
