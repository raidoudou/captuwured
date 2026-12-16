//! Name of the app's own folders (`%APPDATA%\Captuwured`,
//! `%LOCALAPPDATA%\Captuwured`) and their one-time move from the name the
//! app had before, « Raidtech Clipper ».
//!
//! The move is a rename of the whole folder, done only when the old one is
//! there and the new one is not: nothing is ever merged, deleted or
//! overwritten. When both are there, both stay as they are and the caller
//! logs it.

use std::fmt;
use std::path::{Path, PathBuf};

/// Name of the app's folders in `%APPDATA%` and `%LOCALAPPDATA%`.
pub const APP_DIR_NAME: &str = "Captuwured";

/// Name of these folders before the app was renamed.
pub const LEGACY_APP_DIR_NAME: &str = "Raidtech Clipper";

/// What [`migrate_dir`] did with the folders of one base folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirMigration {
    /// The old folder was renamed to the new name, with its content.
    Moved { from: PathBuf, to: PathBuf },
    /// Both folders are there: neither was touched.
    BothExist { legacy: PathBuf, current: PathBuf },
    /// The rename was refused (a file of the old folder in use…): the old
    /// folder stays where it was.
    Failed {
        from: PathBuf,
        to: PathBuf,
        error: String,
    },
}

impl fmt::Display for DirMigration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DirMigration::Moved { from, to } => {
                write!(f, "moved {} to {}", from.display(), to.display())
            }
            DirMigration::BothExist { legacy, current } => write!(
                f,
                "both {} and {} exist: neither was touched, the app uses the second",
                legacy.display(),
                current.display()
            ),
            DirMigration::Failed { from, to, error } => write!(
                f,
                "could not move {} to {}: {error}",
                from.display(),
                to.display()
            ),
        }
    }
}

/// Whether something is at `path`, whatever it is (a link included, even
/// one that leads nowhere). An error to look counts as « something »: then
/// nothing is done.
fn is_taken(path: &Path) -> bool {
    !matches!(
        std::fs::symlink_metadata(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    )
}

/// In `base`: renames `Raidtech Clipper` to `Captuwured` when the first is
/// there and the second is not. `None` when there was nothing to do (no old
/// folder).
pub fn migrate_dir(base: &Path) -> Option<DirMigration> {
    let legacy = base.join(LEGACY_APP_DIR_NAME);
    let current = base.join(APP_DIR_NAME);
    match std::fs::symlink_metadata(&legacy) {
        Ok(meta) if meta.is_dir() || meta.file_type().is_symlink() => {}
        // No old folder (or a file of that name: not ours).
        _ => return None,
    }
    if is_taken(&current) {
        return Some(DirMigration::BothExist { legacy, current });
    }
    Some(match std::fs::rename(&legacy, &current) {
        Ok(()) => DirMigration::Moved {
            from: legacy,
            to: current,
        },
        Err(e) => DirMigration::Failed {
            from: legacy,
            to: current,
            error: e.to_string(),
        },
    })
}

/// [`migrate_dir`] in each of `bases`, in order; what was done or found.
pub fn migrate_dirs_in(bases: &[PathBuf]) -> Vec<DirMigration> {
    bases.iter().filter_map(|base| migrate_dir(base)).collect()
}

/// The one-time move of the app's folders in `%APPDATA%` and
/// `%LOCALAPPDATA%` (those of the two variables that are set). Run before
/// anything opens a file in them.
pub fn migrate_legacy_dirs() -> Vec<DirMigration> {
    let bases: Vec<PathBuf> = ["APPDATA", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect();
    migrate_dirs_in(&bases)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, content: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn the_old_folder_alone_is_moved_with_its_content() {
        let base = tempfile::tempdir().unwrap();
        let legacy = base.path().join("Raidtech Clipper");
        write(&legacy.join("config.toml"), "fps = 60");
        write(&legacy.join("profiles").join("game.exe.toml"), "x");

        let done = migrate_dir(base.path());

        let current = base.path().join("Captuwured");
        assert_eq!(
            done,
            Some(DirMigration::Moved {
                from: legacy.clone(),
                to: current.clone()
            })
        );
        assert!(!legacy.exists());
        assert_eq!(read(&current.join("config.toml")), "fps = 60");
        assert_eq!(read(&current.join("profiles").join("game.exe.toml")), "x");
    }

    #[test]
    fn the_new_folder_alone_is_left_alone() {
        let base = tempfile::tempdir().unwrap();
        let current = base.path().join("Captuwured");
        write(&current.join("config.toml"), "new");

        assert_eq!(migrate_dir(base.path()), None);
        assert_eq!(read(&current.join("config.toml")), "new");
        assert!(!base.path().join("Raidtech Clipper").exists());
    }

    #[test]
    fn both_folders_are_left_untouched() {
        let base = tempfile::tempdir().unwrap();
        let legacy = base.path().join("Raidtech Clipper");
        let current = base.path().join("Captuwured");
        write(&legacy.join("config.toml"), "old");
        write(&legacy.join("only-old.txt"), "o");
        write(&current.join("config.toml"), "new");

        assert_eq!(
            migrate_dir(base.path()),
            Some(DirMigration::BothExist {
                legacy: legacy.clone(),
                current: current.clone()
            })
        );
        assert_eq!(read(&legacy.join("config.toml")), "old");
        assert_eq!(read(&legacy.join("only-old.txt")), "o");
        assert_eq!(read(&current.join("config.toml")), "new");
        assert!(!current.join("only-old.txt").exists(), "nothing merged");
    }

    #[test]
    fn an_empty_new_folder_still_blocks_the_move() {
        let base = tempfile::tempdir().unwrap();
        let legacy = base.path().join("Raidtech Clipper");
        write(&legacy.join("config.toml"), "old");
        std::fs::create_dir(base.path().join("Captuwured")).unwrap();

        assert!(matches!(
            migrate_dir(base.path()),
            Some(DirMigration::BothExist { .. })
        ));
        assert_eq!(read(&legacy.join("config.toml")), "old");
    }

    #[test]
    fn a_file_with_the_new_name_blocks_the_move() {
        let base = tempfile::tempdir().unwrap();
        let legacy = base.path().join("Raidtech Clipper");
        write(&legacy.join("config.toml"), "old");
        write(&base.path().join("Captuwured"), "a file");

        assert!(matches!(
            migrate_dir(base.path()),
            Some(DirMigration::BothExist { .. })
        ));
        assert_eq!(read(&legacy.join("config.toml")), "old");
        assert_eq!(read(&base.path().join("Captuwured")), "a file");
    }

    #[test]
    fn neither_folder_does_nothing() {
        let base = tempfile::tempdir().unwrap();
        assert_eq!(migrate_dir(base.path()), None);
        assert_eq!(std::fs::read_dir(base.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_file_with_the_old_name_is_not_ours() {
        let base = tempfile::tempdir().unwrap();
        write(&base.path().join("Raidtech Clipper"), "a file");
        assert_eq!(migrate_dir(base.path()), None);
        assert!(!base.path().join("Captuwured").exists());
    }

    #[test]
    fn each_base_folder_is_migrated_on_its_own() {
        let roaming = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        let nothing = tempfile::tempdir().unwrap();
        write(&roaming.path().join("Raidtech Clipper").join("a"), "r");
        write(&local.path().join("Raidtech Clipper").join("b"), "l");
        write(&local.path().join("Captuwured").join("c"), "n");

        let done = migrate_dirs_in(&[
            roaming.path().to_path_buf(),
            nothing.path().to_path_buf(),
            local.path().to_path_buf(),
        ]);

        assert_eq!(done.len(), 2, "{done:?}");
        assert!(matches!(done[0], DirMigration::Moved { .. }));
        assert!(matches!(done[1], DirMigration::BothExist { .. }));
        assert_eq!(read(&roaming.path().join("Captuwured").join("a")), "r");
        assert_eq!(read(&local.path().join("Raidtech Clipper").join("b")), "l");
    }

    #[test]
    fn a_refused_rename_leaves_the_old_folder() {
        let base = tempfile::tempdir().unwrap();
        let legacy = base.path().join("Raidtech Clipper");
        let file = legacy.join("library.db");
        write(&file, "db");
        // A file of the folder open without any sharing keeps the folder
        // from being renamed (as the index open by a running app does).
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&file)
            .unwrap();

        let done = migrate_dir(base.path());

        assert!(
            matches!(done, Some(DirMigration::Failed { .. })),
            "{done:?}"
        );
        drop(held);
        assert_eq!(read(&file), "db");
        assert!(!base.path().join("Captuwured").exists());
    }

    #[test]
    fn what_was_done_reads_in_the_log() {
        let moved = DirMigration::Moved {
            from: PathBuf::from(r"C:\a\Raidtech Clipper"),
            to: PathBuf::from(r"C:\a\Captuwured"),
        };
        assert_eq!(
            moved.to_string(),
            r"moved C:\a\Raidtech Clipper to C:\a\Captuwured"
        );
    }
}
