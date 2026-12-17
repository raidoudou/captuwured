//! The folder add-ons are installed in (`%APPDATA%\Captuwured\addons`): one
//! folder per add-on, `<id>\`, holding its `addon.json`, its files and its
//! preview, and `installed.json` beside them (version, origin, date).
//!
//! An install never leaves a half add-on: it is unpacked into
//! `<id>.part-<n>`, then swapped with the old folder (kept as `<id>.old-<n>`
//! until the new one is in place). [`AddonStore::clean_leftovers`] removes
//! what a crash left.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::manifest::id_ok;
use crate::{AddonError, Manifest, Origin, Package, Version, parse_manifest};

const INDEX: &str = "installed.json";

/// An add-on installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledAddon {
    pub manifest: Manifest,
    pub origin: Origin,
    pub dir: PathBuf,
    /// Seconds since 1970 (UTC) when it was installed.
    pub installed_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IndexEntry {
    version: Version,
    origin: Origin,
    installed_at: u64,
}

/// The install folder.
#[derive(Debug)]
pub struct AddonStore {
    pub root: PathBuf,
    /// Tests: fail an install once its files are unpacked.
    #[doc(hidden)]
    pub fail_after_unpack: AtomicBool,
    /// Held by an install or a removal: the index is read, changed and
    /// written whole, one change at a time.
    writing: std::sync::Mutex<()>,
}

fn io(e: std::io::Error) -> AddonError {
    AddonError::Io(e.to_string())
}

fn unique() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{}{nanos}", std::process::id())
}

impl AddonStore {
    pub fn new(root: PathBuf) -> Self {
        AddonStore {
            root,
            fail_after_unpack: AtomicBool::new(false),
            writing: std::sync::Mutex::new(()),
        }
    }

    fn index(&self) -> BTreeMap<String, IndexEntry> {
        let path = self.root.join(INDEX);
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                // Kept aside, so that the next install does not write over
                // what may still be put back by hand.
                let aside = self.root.join(format!("{INDEX}.unreadable-{}", unique()));
                match std::fs::rename(&path, &aside) {
                    Ok(()) => tracing::warn!(
                        "{} unreadable ({e}): kept as {}",
                        path.display(),
                        aside.display()
                    ),
                    Err(why) => {
                        tracing::warn!("{} unreadable ({e}), not kept: {why}", path.display())
                    }
                }
                BTreeMap::new()
            }),
            Err(_) => BTreeMap::new(),
        }
    }

    fn write_index(&self, index: &BTreeMap<String, IndexEntry>) -> Result<(), AddonError> {
        let part = self.root.join(format!("{INDEX}.part"));
        let text = serde_json::to_vec_pretty(index).map_err(|e| AddonError::Io(e.to_string()))?;
        std::fs::write(&part, text).map_err(io)?;
        std::fs::rename(&part, self.root.join(INDEX)).map_err(io)
    }

    fn read_one(&self, id: &str, entry: &IndexEntry) -> Option<InstalledAddon> {
        let dir = self.root.join(id);
        let text = std::fs::read_to_string(dir.join("addon.json")).ok()?;
        match parse_manifest(&text) {
            Ok(manifest) if manifest.id == id => Some(InstalledAddon {
                manifest,
                origin: entry.origin,
                dir,
                installed_at: entry.installed_at,
            }),
            Ok(_) => None,
            Err(e) => {
                tracing::warn!("add-on {id} left out: {e}");
                None
            }
        }
    }

    /// Every add-on installed and readable, by type then name.
    pub fn list(&self) -> Vec<InstalledAddon> {
        let mut list: Vec<InstalledAddon> = self
            .index()
            .iter()
            .filter(|(id, _)| id_ok(id))
            .filter_map(|(id, entry)| self.read_one(id, entry))
            .collect();
        list.sort_by(|a, b| {
            (a.manifest.r#type, a.manifest.name.to_lowercase())
                .cmp(&(b.manifest.r#type, b.manifest.name.to_lowercase()))
        });
        list
    }

    /// The add-on `id`, if installed and readable.
    pub fn get(&self, id: &str) -> Option<InstalledAddon> {
        if !id_ok(id) {
            return None;
        }
        let index = self.index();
        self.read_one(id, index.get(id)?)
    }

    /// Installs `package` (a new add-on, or another version of one): its
    /// files are in place, or nothing changed.
    pub fn install(&self, package: &Package, origin: Origin) -> Result<InstalledAddon, AddonError> {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let id = &package.manifest.id;
        if !id_ok(id) {
            return Err(AddonError::BadId(id.clone()));
        }
        std::fs::create_dir_all(&self.root).map_err(io)?;
        let n = unique();
        let part = self.root.join(format!("{id}.part-{n}"));
        let unpacked = self.unpack(package, &part);
        let unpacked = unpacked.and_then(|()| {
            if self
                .fail_after_unpack
                .load(std::sync::atomic::Ordering::SeqCst)
            {
                Err(AddonError::Io("failure asked by a test".into()))
            } else {
                Ok(())
            }
        });
        if let Err(e) = unpacked {
            let _ = std::fs::remove_dir_all(&part);
            return Err(e);
        }
        let target = self.root.join(id);
        let old = self.root.join(format!("{id}.old-{n}"));
        let had_old = target.exists();
        if had_old && let Err(e) = std::fs::rename(&target, &old) {
            let _ = std::fs::remove_dir_all(&part);
            return Err(io(e));
        }
        if let Err(e) = std::fs::rename(&part, &target) {
            if had_old {
                let _ = std::fs::rename(&old, &target);
            }
            let _ = std::fs::remove_dir_all(&part);
            return Err(io(e));
        }
        let mut index = self.index();
        let installed_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        index.insert(
            id.clone(),
            IndexEntry {
                version: package.manifest.version,
                origin,
                installed_at,
            },
        );
        if let Err(e) = self.write_index(&index) {
            let _ = std::fs::remove_dir_all(&target);
            if had_old {
                let _ = std::fs::rename(&old, &target);
            }
            return Err(e);
        }
        if had_old {
            let _ = std::fs::remove_dir_all(&old);
        }
        Ok(InstalledAddon {
            manifest: package.manifest.clone(),
            origin,
            dir: target,
            installed_at,
        })
    }

    fn unpack(&self, package: &Package, dir: &Path) -> Result<(), AddonError> {
        std::fs::create_dir_all(dir).map_err(io)?;
        let manifest = serde_json::to_vec_pretty(&package.manifest)
            .map_err(|e| AddonError::Io(e.to_string()))?;
        std::fs::write(dir.join("addon.json"), manifest).map_err(io)?;
        if let Some(png) = &package.preview {
            std::fs::write(dir.join("preview.png"), png).map_err(io)?;
        }
        for (name, data) in &package.files {
            std::fs::write(dir.join(name), data).map_err(io)?;
        }
        Ok(())
    }

    /// Removes the add-on `id`; one not installed is not an error.
    pub fn remove(&self, id: &str) -> Result<(), AddonError> {
        let _writing = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        if !id_ok(id) {
            return Err(AddonError::BadId(id.to_owned()));
        }
        let mut index = self.index();
        if index.remove(id).is_some() {
            self.write_index(&index)?;
        }
        let dir = self.root.join(id);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(io)?;
        }
        Ok(())
    }

    /// Removes the `<id>.part-<n>` and `<id>.old-<n>` folders a crash left.
    pub fn clean_leftovers(&self) {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if (name.contains(".part-") || name.contains(".old-"))
                && entry.path().is_dir()
                && let Err(e) = std::fs::remove_dir_all(entry.path())
            {
                tracing::warn!("{name} not removed: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::tests::theme_package;
    use crate::{Origin, read_package};

    fn store() -> (tempfile::TempDir, AddonStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = AddonStore::new(dir.path().join("addons"));
        (dir, store)
    }

    fn with_version(v: &str) -> crate::Package {
        let mut p = read_package(&theme_package()).unwrap();
        p.manifest.version = v.parse().unwrap();
        p
    }

    #[test]
    fn install_then_list() {
        let (_d, s) = store();
        assert!(s.list().is_empty());
        let item = s.install(&with_version("1.0.0"), Origin::Store).unwrap();
        assert_eq!(item.manifest.id, "theme-sauge");
        assert!(item.dir.join("addon.json").is_file());
        assert!(item.dir.join("preview.png").is_file());
        let list = s.list();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].origin, Origin::Store);
        assert_eq!(
            s.get("theme-sauge").unwrap().manifest.version.to_string(),
            "1.0.0"
        );
    }

    #[test]
    fn install_new_version_replaces() {
        let (_d, s) = store();
        s.install(&with_version("1.0.0"), Origin::Store).unwrap();
        s.install(&with_version("1.1.0"), Origin::Store).unwrap();
        assert_eq!(s.list().len(), 1);
        assert_eq!(
            s.get("theme-sauge").unwrap().manifest.version.to_string(),
            "1.1.0"
        );
        let names: Vec<_> = std::fs::read_dir(&s.root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}"); // theme-sauge + installed.json
    }

    #[test]
    fn failed_install_keeps_previous_version() {
        let (_d, s) = store();
        s.install(&with_version("1.0.0"), Origin::Store).unwrap();
        s.fail_after_unpack
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(s.install(&with_version("2.0.0"), Origin::Store).is_err());
        s.fail_after_unpack
            .store(false, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            s.get("theme-sauge").unwrap().manifest.version.to_string(),
            "1.0.0"
        );
        s.clean_leftovers();
        let names: Vec<_> = std::fs::read_dir(&s.root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
    }

    #[test]
    fn install_over_store_addon_becomes_file() {
        let (_d, s) = store();
        s.install(&with_version("1.0.0"), Origin::Store).unwrap();
        s.install(&with_version("1.0.0"), Origin::File).unwrap();
        assert_eq!(s.get("theme-sauge").unwrap().origin, Origin::File);
    }

    #[test]
    fn remove_deletes_folder_and_entry() {
        let (_d, s) = store();
        let item = s.install(&with_version("1.0.0"), Origin::Store).unwrap();
        s.remove("theme-sauge").unwrap();
        assert!(!item.dir.exists());
        assert!(s.get("theme-sauge").is_none());
        assert!(
            s.remove("theme-sauge").is_ok(),
            "removing twice is not an error"
        );
    }

    #[test]
    fn broken_folder_is_skipped() {
        let (_d, s) = store();
        let item = s.install(&with_version("1.0.0"), Origin::Store).unwrap();
        std::fs::write(item.dir.join("addon.json"), "{").unwrap();
        assert!(s.list().is_empty());
        assert!(s.get("theme-sauge").is_none());
    }

    #[test]
    fn leftovers_are_cleaned() {
        let (_d, s) = store();
        s.install(&with_version("1.0.0"), Origin::Store).unwrap();
        std::fs::create_dir_all(s.root.join("theme-x.part-123")).unwrap();
        std::fs::create_dir_all(s.root.join("theme-y.old-456")).unwrap();
        s.clean_leftovers();
        assert!(!s.root.join("theme-x.part-123").exists());
        assert!(!s.root.join("theme-y.old-456").exists());
        assert!(s.get("theme-sauge").is_some());
    }

    #[test]
    fn bad_id_is_never_a_path() {
        let (_d, s) = store();
        assert!(s.get("../x").is_none());
        assert!(s.remove("..").is_err());
    }
}
