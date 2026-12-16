//! Name of the app's own folders (`%APPDATA%\Captuwured`,
//! `%LOCALAPPDATA%\Captuwured`) and their one-time move from the name the
//! app had before, « Raidtech Clipper ».
//!
//! The move is a rename of the whole folder, done only when the old one is
//! there and the new one is not: nothing is ever merged, deleted or
//! overwritten. When both are there, both stay as they are and the caller
//! logs it. An old `%LOCALAPPDATA%` folder that holds the installed former
//! version (its program and uninstaller) is not moved either: it goes with
//! that version's uninstaller.

use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Name of the app's folders in `%APPDATA%` and `%LOCALAPPDATA%`.
pub const APP_DIR_NAME: &str = "Captuwured";

/// Name of these folders before the app was renamed.
pub const LEGACY_APP_DIR_NAME: &str = "Raidtech Clipper";

/// Files at the top of an old folder that tell an installed former version
/// is there: its uninstaller and its program.
const INSTALLED_MARKERS: [&str; 2] = ["uninstall.exe", "raidtech-clipper.exe"];

/// What [`migrate_dir`] did with the folders of one base folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirMigration {
    /// The old folder was renamed to the new name, with its content.
    Moved { from: PathBuf, to: PathBuf },
    /// Both folders are there: neither was touched.
    BothExist { legacy: PathBuf, current: PathBuf },
    /// The old folder holds the installed former version: not moved, it
    /// is to be uninstalled.
    Installed { legacy: PathBuf },
    /// The rename was refused (a file of the old folder in use…), or the
    /// folders could not even be looked at: the old folder stays where it
    /// was.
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
            DirMigration::Installed { legacy } => write!(
                f,
                "{} holds the installed former version (Raidtech Clipper): not moved; \
                 uninstall it from the Windows settings",
                legacy.display()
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

/// What the one-time move did in each base folder: `None` where there was
/// nothing to do (no old folder, or the variable is not set).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegacyMigration {
    /// `%APPDATA%`: settings, profiles, index, covers, uploaders.
    pub roaming: Option<DirMigration>,
    /// `%LOCALAPPDATA%`: caches, logs, share copies (and the program of an
    /// installed version).
    pub local: Option<DirMigration>,
}

impl LegacyMigration {
    /// Both results, `%APPDATA%` first.
    pub fn results(&self) -> impl Iterator<Item = &DirMigration> {
        self.roaming.iter().chain(self.local.iter())
    }

    /// The `%APPDATA%` folder of the former name is still there and could
    /// not be taken over: the settings it holds would be left behind for a
    /// new, empty folder. Then nothing should be created in the new one.
    pub fn settings_left_behind(&self) -> bool {
        matches!(self.roaming, Some(DirMigration::Failed { .. }))
    }
}

/// Whether something is at `path`, whatever it is (a link included, even
/// one that leads nowhere).
fn exists(path: &Path) -> std::io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// Whether the old folder `legacy` holds an installed former version.
fn holds_program(legacy: &Path) -> std::io::Result<bool> {
    for marker in INSTALLED_MARKERS {
        if exists(&legacy.join(marker))? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// In `base`: renames `Raidtech Clipper` to `Captuwured` when the first is
/// there and the second is not. `may_hold_program`: `base` is where the
/// installer puts the program (`%LOCALAPPDATA%`); an old folder with an
/// installed program in it is then left in place. `None` when there was
/// nothing to do (no old folder).
pub fn migrate_dir(base: &Path, may_hold_program: bool) -> Option<DirMigration> {
    let legacy = base.join(LEGACY_APP_DIR_NAME);
    let current = base.join(APP_DIR_NAME);
    match std::fs::symlink_metadata(&legacy) {
        Ok(meta) if meta.is_dir() || meta.file_type().is_symlink() => {}
        // No old folder (or a file of that name: not ours).
        Err(e) if e.kind() != ErrorKind::NotFound => {
            return Some(failed(legacy, current, &e));
        }
        _ => return None,
    }
    if may_hold_program {
        match holds_program(&legacy) {
            Ok(true) => return Some(DirMigration::Installed { legacy }),
            Ok(false) => {}
            Err(e) => return Some(failed(legacy, current, &e)),
        }
    }
    match exists(&current) {
        Ok(true) => return Some(DirMigration::BothExist { legacy, current }),
        Ok(false) => {}
        Err(e) => return Some(failed(legacy, current, &e)),
    }
    Some(match std::fs::rename(&legacy, &current) {
        Ok(()) => DirMigration::Moved {
            from: legacy,
            to: current,
        },
        Err(e) => failed(legacy, current, &e),
    })
}

fn failed(from: PathBuf, to: PathBuf, error: &std::io::Error) -> DirMigration {
    DirMigration::Failed {
        from,
        to,
        error: error.to_string(),
    }
}

/// [`migrate_dir`] in the `%APPDATA%` and `%LOCALAPPDATA%` folders given
/// (`None`: not set, nothing done there).
pub fn migrate_dirs(roaming: Option<&Path>, local: Option<&Path>) -> LegacyMigration {
    LegacyMigration {
        roaming: roaming.and_then(|base| migrate_dir(base, false)),
        local: local.and_then(|base| migrate_dir(base, true)),
    }
}

/// The one-time move of the app's folders in `%APPDATA%` and
/// `%LOCALAPPDATA%`. Run before anything opens a file in them.
pub fn migrate_legacy_dirs() -> LegacyMigration {
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    migrate_dirs(roaming.as_deref(), local.as_deref())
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

        let done = migrate_dir(base.path(), false);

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

        assert_eq!(migrate_dir(base.path(), false), None);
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
            migrate_dir(base.path(), false),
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
            migrate_dir(base.path(), false),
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
            migrate_dir(base.path(), false),
            Some(DirMigration::BothExist { .. })
        ));
        assert_eq!(read(&legacy.join("config.toml")), "old");
        assert_eq!(read(&base.path().join("Captuwured")), "a file");
    }

    #[test]
    fn neither_folder_does_nothing() {
        let base = tempfile::tempdir().unwrap();
        assert_eq!(migrate_dir(base.path(), true), None);
        assert_eq!(std::fs::read_dir(base.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_file_with_the_old_name_is_not_ours() {
        let base = tempfile::tempdir().unwrap();
        write(&base.path().join("Raidtech Clipper"), "a file");
        assert_eq!(migrate_dir(base.path(), false), None);
        assert!(!base.path().join("Captuwured").exists());
    }

    #[test]
    fn an_installed_former_version_is_not_moved() {
        for marker in ["uninstall.exe", "raidtech-clipper.exe"] {
            let base = tempfile::tempdir().unwrap();
            let legacy = base.path().join("Raidtech Clipper");
            write(&legacy.join(marker), "MZ");
            write(&legacy.join("logs").join("app.log"), "log");

            assert_eq!(
                migrate_dir(base.path(), true),
                Some(DirMigration::Installed {
                    legacy: legacy.clone()
                }),
                "{marker}"
            );
            assert_eq!(read(&legacy.join(marker)), "MZ");
            assert_eq!(read(&legacy.join("logs").join("app.log")), "log");
            assert!(!base.path().join("Captuwured").exists());
        }
    }

    #[test]
    fn an_installed_version_wins_over_both_folders() {
        let base = tempfile::tempdir().unwrap();
        write(
            &base.path().join("Raidtech Clipper").join("uninstall.exe"),
            "MZ",
        );
        std::fs::create_dir(base.path().join("Captuwured")).unwrap();
        assert!(matches!(
            migrate_dir(base.path(), true),
            Some(DirMigration::Installed { .. })
        ));
    }

    #[test]
    fn a_program_deeper_down_does_not_count() {
        let base = tempfile::tempdir().unwrap();
        let legacy = base.path().join("Raidtech Clipper");
        write(&legacy.join("shares").join("1").join("uninstall.exe"), "x");
        assert!(matches!(
            migrate_dir(base.path(), true),
            Some(DirMigration::Moved { .. })
        ));
    }

    #[test]
    fn the_program_is_only_looked_for_where_it_is_installed() {
        let base = tempfile::tempdir().unwrap();
        write(
            &base.path().join("Raidtech Clipper").join("uninstall.exe"),
            "x",
        );
        assert!(matches!(
            migrate_dir(base.path(), false),
            Some(DirMigration::Moved { .. })
        ));
    }

    #[test]
    fn each_base_folder_is_migrated_on_its_own() {
        let roaming = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        write(&roaming.path().join("Raidtech Clipper").join("a"), "r");
        write(
            &local.path().join("Raidtech Clipper").join("uninstall.exe"),
            "l",
        );

        let done = migrate_dirs(Some(roaming.path()), Some(local.path()));

        assert!(matches!(done.roaming, Some(DirMigration::Moved { .. })));
        assert!(matches!(done.local, Some(DirMigration::Installed { .. })));
        assert_eq!(done.results().count(), 2);
        assert!(!done.settings_left_behind());
        assert_eq!(read(&roaming.path().join("Captuwured").join("a")), "r");
        assert_eq!(
            read(&local.path().join("Raidtech Clipper").join("uninstall.exe")),
            "l"
        );

        assert_eq!(migrate_dirs(None, None), LegacyMigration::default());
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

        let done = migrate_dir(base.path(), false);

        assert!(
            matches!(done, Some(DirMigration::Failed { .. })),
            "{done:?}"
        );
        drop(held);
        assert_eq!(read(&file), "db");
        assert!(!base.path().join("Captuwured").exists());
    }

    #[test]
    fn settings_left_behind_only_for_a_failed_roaming_folder() {
        let failed = DirMigration::Failed {
            from: PathBuf::from(r"C:\a\Raidtech Clipper"),
            to: PathBuf::from(r"C:\a\Captuwured"),
            error: "in use".into(),
        };
        let both = DirMigration::BothExist {
            legacy: PathBuf::from("a"),
            current: PathBuf::from("b"),
        };
        let left = |roaming: Option<DirMigration>, local: Option<DirMigration>| {
            LegacyMigration { roaming, local }.settings_left_behind()
        };
        assert!(left(Some(failed.clone()), None));
        assert!(!left(None, Some(failed.clone())), "caches only");
        assert!(!left(Some(both), Some(failed)));
        assert!(!left(None, None));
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
        let installed = DirMigration::Installed {
            legacy: PathBuf::from(r"C:\l\Raidtech Clipper"),
        };
        assert!(
            installed.to_string().contains("uninstall it"),
            "{installed}"
        );
    }
}
