//! The add-ons installed (`<settings>\addons\<id>\`, see
//! [`clipper_addons::AddonStore`]) as the rest of the app uses them: the
//! uploaders of the sharing add-ons, the packs of the language add-ons.

use std::path::{Path, PathBuf};

use clipper_addons::{AddonStore, AddonType};
use clipper_core::config::ConfigPaths;

/// The folder of the installed add-ons, in the settings folder.
pub const ADDONS_DIR: &str = "addons";

/// `<settings>\addons`.
pub(crate) fn addons_dir(paths: &ConfigPaths) -> PathBuf {
    paths.dir.join(ADDONS_DIR)
}

/// `%LOCALAPPDATA%\Captuwured\addons-cache`: the catalogue last read and
/// the previews of the store (nothing that cannot be read again).
pub(crate) fn default_cache_dir() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(local)
        .join(clipper_core::app_dirs::APP_DIR_NAME)
        .join("addons-cache"))
}

/// The `.sxcu` of every sharing add-on installed: the uploader's name (the
/// file's, as for one imported by hand), its file, the add-on's name.
pub(crate) fn addon_uploader_files(store: &AddonStore) -> Vec<(String, PathBuf, String)> {
    store
        .list()
        .into_iter()
        .filter(|addon| addon.manifest.r#type == AddonType::Sharing)
        .filter_map(|addon| {
            let file = &addon.manifest.sharing.as_ref()?.file;
            let name = Path::new(file).file_stem()?.to_string_lossy().into_owned();
            Some((name, addon.dir.join(file), addon.manifest.name.clone()))
        })
        .collect()
}

/// The `.sxcu` of the sharing add-on whose uploader is `name`, if one is
/// installed (case ignored, as the files of a folder).
pub(crate) fn addon_uploader(store: &AddonStore, name: &str) -> Option<PathBuf> {
    addon_uploader_files(store)
        .into_iter()
        .find(|(found, _, _)| found.eq_ignore_ascii_case(name))
        .map(|(_, file, _)| file)
}

/// The packs of the language add-ons installed: (language code, file), for
/// [`crate::i18n::init`] and [`crate::i18n::reload`].
pub(crate) fn addon_language_packs(store: &AddonStore) -> Vec<(String, PathBuf)> {
    store
        .list()
        .into_iter()
        .filter(|addon| addon.manifest.r#type == AddonType::Language)
        .filter_map(|addon| {
            let language = addon.manifest.language.as_ref()?;
            Some((language.code.clone(), addon.dir.join(&language.file)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_addons_give_their_packs() {
        let temp = tempfile::tempdir().unwrap();
        let store = AddonStore::new(temp.path().join("addons"));
        let manifest = r#"{"id": "language-de", "name": "Deutsch", "type": "language",
            "version": "1.0.0", "min_app": "0.1.0", "author": "raid",
            "description": "German", "language": {"code": "de", "file": "de.json"}}"#;
        let bytes =
            clipper_addons::write_package(manifest, &[("de.json", br#"{"_language": "Deutsch"}"#)])
                .unwrap();
        let package = clipper_addons::read_package(&bytes).unwrap();
        store
            .install(&package, clipper_addons::Origin::File)
            .unwrap();
        let packs = addon_language_packs(&store);
        assert_eq!(packs.len(), 1);
        assert_eq!(packs[0].0, "de");
        assert!(packs[0].1.is_file());
        assert!(addon_uploader_files(&store).is_empty());
    }
}
