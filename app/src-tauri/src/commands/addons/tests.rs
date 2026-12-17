//! Tests of the add-on commands: a store in a temporary folder, signed with
//! the development key, as `[addons] catalogue` points to. Nothing here
//! reaches the network.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use clipper_addons::catalogue::{DEV_SECRET_KEY, sign};
use clipper_addons::theme_tokens::REQUIRED_TOKENS;
use clipper_addons::{CatalogueEntry, write_package};
use clipper_core::config::Config;

use super::*;
use crate::commands::testing::Recorder;

/// A theme add-on's manifest, with `modes` (`light`, `dark`).
fn theme_manifest(id: &str, version: &str, min_app: &str, modes: &[&str]) -> String {
    let tokens: serde_json::Map<String, serde_json::Value> = REQUIRED_TOKENS
        .iter()
        .map(|token| ((*token).to_owned(), serde_json::json!("#336699")))
        .collect();
    let modes: serde_json::Map<String, serde_json::Value> = modes
        .iter()
        .map(|mode| {
            (
                (*mode).to_owned(),
                serde_json::Value::Object(tokens.clone()),
            )
        })
        .collect();
    serde_json::json!({
        "id": id, "name": format!("Theme {id}"), "name_fr": format!("Thème {id}"),
        "type": "theme", "version": version, "min_app": min_app, "author": "raid",
        "description": "A theme", "theme": {"modes": modes}
    })
    .to_string()
}

fn theme_package(id: &str, version: &str) -> Vec<u8> {
    write_package(
        &theme_manifest(id, version, "0.1.0", &["light", "dark"]),
        &[],
    )
    .unwrap()
}

fn language_package(code: &str, quit: &str) -> Vec<u8> {
    let manifest = serde_json::json!({
        "id": format!("language-{code}"), "name": "Deutsch", "type": "language",
        "version": "1.0.0", "min_app": "0.1.0", "author": "raid", "description": "German",
        "language": {"code": code, "file": format!("{code}.json")}
    });
    let pack = format!(r#"{{"_language": "Deutsch", "tray.quit": "{quit}"}}"#);
    write_package(
        &manifest.to_string(),
        &[(&format!("{code}.json"), pack.as_bytes())],
    )
    .unwrap()
}

const SXCU: &str =
    include_str!("../../../../../addons/sharing/discord-webhook/Discord webhook.sxcu");
const DISCORD_MANIFEST: &str =
    include_str!("../../../../../addons/sharing/discord-webhook/addon.json");

fn discord_package() -> Vec<u8> {
    write_package(
        DISCORD_MANIFEST,
        &[("Discord webhook.sxcu", SXCU.as_bytes())],
    )
    .unwrap()
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really";

/// A style add-on: `style.css` drawing `a.png`, with `a.png` and
/// `f.woff2`, made for `contract`, with a matching theme (both modes) when
/// `theme`.
fn style_package(id: &str, version: &str, contract: u32, theme: bool) -> Vec<u8> {
    let mut style = serde_json::json!({
        "contract": contract, "css": "style.css", "files": ["a.png", "f.woff2"]
    });
    if theme {
        let modes = serde_json::from_str::<serde_json::Value>(&theme_manifest(
            id,
            version,
            "0.1.0",
            &["light", "dark"],
        ))
        .unwrap()["theme"]
            .clone();
        style["theme"] = modes;
    }
    let manifest = serde_json::json!({
        "id": id, "name": format!("Style {id}"), "type": "style", "version": version,
        "min_app": "0.1.0", "author": "raid", "description": "A style", "style": style
    });
    let css = "[data-part=\"nav\"] { background: url(\"a.png\"); }";
    write_package(
        &manifest.to_string(),
        &[
            ("style.css", css.as_bytes()),
            ("a.png", PNG),
            ("f.woff2", b"wOF2 font"),
        ],
    )
    .unwrap()
}

/// A store in `dir`: each package written, the catalogue signed.
struct Store {
    dir: PathBuf,
    entries: Vec<CatalogueEntry>,
}

impl Store {
    fn new(dir: &Path) -> Store {
        std::fs::create_dir_all(dir).unwrap();
        Store {
            dir: dir.to_owned(),
            entries: Vec::new(),
        }
    }

    /// Adds `bytes`; `min_app` as the catalogue says.
    fn add(&mut self, bytes: &[u8], min_app: &str) -> &mut CatalogueEntry {
        let package = read_package(bytes).unwrap();
        let manifest = package.manifest;
        let file = format!("{}-{}.cwaddon", manifest.id, manifest.version);
        std::fs::write(self.dir.join(&file), bytes).unwrap();
        self.entries.push(CatalogueEntry {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            name_fr: manifest.name_fr.clone(),
            r#type: manifest.r#type,
            version: manifest.version,
            min_app: min_app.parse().unwrap(),
            size: bytes.len() as u64,
            sha256: sha256_hex(bytes),
            file,
            preview: None,
            author: manifest.author.clone(),
            description: manifest.description.clone(),
            description_fr: None,
        });
        self.entries.last_mut().unwrap()
    }

    fn publish(&self) {
        let catalogue = Catalogue {
            version: 1,
            addons: self.entries.clone(),
        };
        let json = serde_json::to_vec_pretty(&catalogue).unwrap();
        std::fs::write(self.dir.join(CATALOGUE_FILE), &json).unwrap();
        std::fs::write(
            self.dir.join(SIGNATURE_FILE),
            sign(&json, DEV_SECRET_KEY, None).unwrap(),
        )
        .unwrap();
    }

    fn source(&self) -> Counting {
        Counting(Folder(self.dir.clone()), AtomicUsize::new(0))
    }
}

/// A folder source that counts its reads.
struct Counting(Folder, AtomicUsize);

impl AddonSource for Counting {
    fn read(&self, name: &str, max: u64) -> Result<Vec<u8>, DownloadError> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.read(name, max)
    }
    fn trusted_keys(&self) -> Vec<&'static str> {
        self.0.trusted_keys()
    }
}

impl Counting {
    fn reads(&self) -> usize {
        self.1.load(Ordering::SeqCst)
    }
}

/// A state whose settings are written in `temp\config`.
fn state_in(temp: &Path) -> AppState {
    let state = AppState::for_tests(temp, Err("no library".into()));
    std::fs::create_dir_all(&state.paths.dir).unwrap();
    save_config(&state.paths, &Config::default()).unwrap();
    state
}

/// The SHA-256 of `file` now, as the dialog of a file gives it.
fn sha_of(file: &Path) -> String {
    sha256_hex(&std::fs::read(file).unwrap())
}

fn install_from(state: &AppState, bytes: &[u8], origin: Origin) {
    state
        .addons
        .install(&read_package(bytes).unwrap(), origin)
        .unwrap();
}

#[derive(Default)]
struct FakeSecrets(Mutex<HashMap<String, String>>);

impl SecretStore for FakeSecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

#[test]
fn store_lists_with_availability() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut store = Store::new(&temp.path().join("store"));
    store.add(&theme_package("theme-new", "1.0.0"), "0.1.0");
    store.add(&theme_package("theme-old", "2.0.0"), "0.1.0");
    store.add(&theme_package("theme-future", "1.0.0"), "99.0.0");
    store.add(&theme_package("theme-same", "1.0.0"), "0.1.0");
    store.add(&theme_package("theme-mine", "3.0.0"), "0.1.0");
    store.publish();
    install_from(&state, &theme_package("theme-old", "1.0.0"), Origin::Store);
    install_from(&state, &theme_package("theme-same", "1.0.0"), Origin::Store);
    // Installed by hand: never updated from the store.
    install_from(&state, &theme_package("theme-mine", "1.0.0"), Origin::File);

    let events = Recorder::default();
    let view = addons_store_impl(&state, &events, &store.source()).unwrap();
    let found: Vec<(&str, StoreAvailability, Option<&str>)> = view
        .addons
        .iter()
        .map(|a| (a.id.as_str(), a.availability, a.needs.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            ("theme-new", StoreAvailability::Install, None),
            ("theme-old", StoreAvailability::Update, None),
            ("theme-future", StoreAvailability::NeedsApp, Some("99.0.0")),
            ("theme-same", StoreAvailability::Installed, None),
            ("theme-mine", StoreAvailability::Installed, None),
        ]
    );
    // The badge: one update.
    let sent = events.payloads(ADDONS_CHANGED);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["updates"], 1);
    // Kept: Installed shows it with no request.
    let installed = addons_installed_impl(&state);
    assert_eq!(installed.updates, 1);
    let old = installed
        .addons
        .iter()
        .find(|a| a.id == "theme-old")
        .unwrap();
    assert_eq!(old.update.as_deref(), Some("2.0.0"));
    let mine = installed
        .addons
        .iter()
        .find(|a| a.id == "theme-mine")
        .unwrap();
    assert_eq!((mine.origin, mine.update.as_deref()), (Origin::File, None));
}

#[test]
fn install_from_local_catalogue() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut store = Store::new(&temp.path().join("store"));
    store.add(&theme_package("theme-sauge", "1.0.0"), "0.1.0");
    store.publish();
    let events = Recorder::default();

    let item = addon_install_impl(&state, &events, &store.source(), "theme-sauge").unwrap();
    assert_eq!(item.id, "theme-sauge");
    assert_eq!(item.r#type, AddonType::Theme);
    assert_eq!(item.origin, Origin::Store);
    assert_eq!(item.name, "Theme theme-sauge");
    let installed = state.addons.get("theme-sauge").unwrap();
    assert_eq!(installed.origin, Origin::Store);
    assert_eq!(events.names(), [ADDONS_CHANGED]);
    // Not in the store: refused.
    assert!(addon_install_impl(&state, &events, &store.source(), "theme-none").is_err());
}

#[test]
fn hash_mismatch_installs_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut store = Store::new(&temp.path().join("store"));
    store
        .add(&theme_package("theme-sauge", "1.0.0"), "0.1.0")
        .sha256 = "00".repeat(32);
    store.publish();
    let events = Recorder::default();
    let error = addon_install_impl(&state, &events, &store.source(), "theme-sauge").unwrap_err();
    assert!(
        error
            .message
            .contains(&tr("addons.error.hash", &[("name", &"Theme theme-sauge")])),
        "{error}"
    );
    assert!(state.addons.list().is_empty());
    assert!(events.names().is_empty());

    // The archive swapped after the catalogue was signed: the same.
    let mut store = Store::new(&temp.path().join("store2"));
    store.add(&theme_package("theme-sauge", "1.0.0"), "0.1.0");
    store.publish();
    std::fs::write(
        store.dir.join("theme-sauge-1.0.0.cwaddon"),
        theme_package("theme-sauge", "1.0.1"),
    )
    .unwrap();
    assert!(addon_install_impl(&state, &events, &store.source(), "theme-sauge").is_err());
    assert!(state.addons.list().is_empty());
}

#[test]
fn a_catalogue_not_signed_by_the_key_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut store = Store::new(&temp.path().join("store"));
    store.add(&theme_package("theme-sauge", "1.0.0"), "0.1.0");
    store.publish();
    // An add-on slipped in after signing.
    let json = std::fs::read_to_string(store.dir.join(CATALOGUE_FILE)).unwrap();
    std::fs::write(
        store.dir.join(CATALOGUE_FILE),
        json.replace("theme-sauge", "theme-evil"),
    )
    .unwrap();
    let error = addons_store_impl(&state, &Recorder::default(), &store.source()).unwrap_err();
    assert_eq!(error.code, Some(SIGNATURE));
    let error = addon_install_impl(&state, &Recorder::default(), &store.source(), "theme-evil")
        .unwrap_err();
    assert_eq!(error.code, Some(SIGNATURE));
    assert!(state.addons.list().is_empty());
}

#[test]
fn store_unreachable_keeps_installed() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &theme_package("theme-sauge", "1.0.0"),
        Origin::Store,
    );
    let missing = Folder(temp.path().join("no-store"));
    let error = addons_store_impl(&state, &Recorder::default(), &missing).unwrap_err();
    assert_eq!(error.code, Some(UNREACHABLE));
    let error =
        addon_install_impl(&state, &Recorder::default(), &missing, "theme-sauge").unwrap_err();
    assert_eq!(error.code, Some(UNREACHABLE));
    let installed = addons_installed_impl(&state);
    assert_eq!(installed.addons.len(), 1);
    assert_eq!(installed.updates, 0);
    assert!(state.addons.get("theme-sauge").is_some());
}

#[test]
fn update_all_installs_newer() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut store = Store::new(&temp.path().join("store"));
    store.add(&theme_package("theme-a", "1.1.0"), "0.1.0");
    store.add(&theme_package("theme-b", "2.0.0"), "0.1.0");
    store.add(&theme_package("theme-c", "1.0.0"), "0.1.0");
    store.publish();
    install_from(&state, &theme_package("theme-a", "1.0.0"), Origin::Store);
    install_from(&state, &theme_package("theme-b", "2.0.0"), Origin::Store);
    install_from(&state, &theme_package("theme-c", "0.9.0"), Origin::File);

    let done = addons_update_all_impl(&state, &Recorder::default(), &store.source()).unwrap();
    let ids: Vec<&str> = done.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["theme-a"]);
    assert_eq!(
        state
            .addons
            .get("theme-a")
            .unwrap()
            .manifest
            .version
            .to_string(),
        "1.1.0"
    );
    assert_eq!(
        state
            .addons
            .get("theme-c")
            .unwrap()
            .manifest
            .version
            .to_string(),
        "0.9.0"
    );
    assert_eq!(addons_installed_impl(&state).updates, 0);
}

#[test]
fn remove_in_use_theme_resets_config() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &theme_package("theme-sauge", "1.0.0"),
        Origin::Store,
    );
    let mut config = Config::default();
    config.ui.theme = Theme::Addon {
        id: "theme-sauge".into(),
        dark: true,
    };
    save_config(&state.paths, &config).unwrap();
    *lock(&state.config) = Ok(config);
    assert!(addons_installed_impl(&state).addons[0].in_use);

    let events = Recorder::default();
    addon_remove_impl(
        &state,
        &events,
        &FakeSecrets::default(),
        "theme-sauge",
        false,
    )
    .unwrap();
    assert!(state.addons.get("theme-sauge").is_none());
    let theme = lock(&state.config).as_ref().unwrap().ui.theme.clone();
    assert_eq!(theme, Theme::CaptuwuredLight);
    assert_eq!(
        clipper_core::config::load_config(&state.paths)
            .unwrap()
            .ui
            .theme,
        Theme::CaptuwuredLight
    );
    assert_eq!(events.names(), [CONFIG_CHANGED, ADDONS_CHANGED]);
    // Unknown: refused.
    assert!(
        addon_remove_impl(
            &state,
            &events,
            &FakeSecrets::default(),
            "theme-sauge",
            false
        )
        .is_err()
    );
}

#[test]
fn a_theme_whose_mode_is_gone_falls_back() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let light_only = write_package(
        &theme_manifest("theme-sauge", "1.0.0", "0.1.0", &["light"]),
        &[],
    )
    .unwrap();
    install_from(&state, &light_only, Origin::Store);
    let mut config = Config::default();
    config.ui.theme = Theme::Addon {
        id: "theme-sauge".into(),
        dark: true,
    };
    *lock(&state.config) = Ok(config);
    // Said with the add-on's name, not its id.
    assert_eq!(
        settle_theme(&state, &Recorder::default(), true).as_deref(),
        Some("Theme theme-sauge")
    );
    assert_eq!(
        lock(&state.config).as_ref().unwrap().ui.theme,
        Theme::CaptuwuredDark
    );
    // The light mode is there: kept.
    lock(&state.config).as_mut().unwrap().ui.theme = Theme::Addon {
        id: "theme-sauge".into(),
        dark: false,
    };
    assert_eq!(settle_theme(&state, &Recorder::default(), true), None);
}

#[test]
fn a_sharing_addon_with_a_damaged_uploader_is_still_removed() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(&state, &discord_package(), Origin::Store);
    let dir = state.addons.get("discord-webhook").unwrap().dir;
    std::fs::write(dir.join("Discord webhook.sxcu"), b"{ not json").unwrap();
    addon_remove_impl(
        &state,
        &Recorder::default(),
        &FakeSecrets::default(),
        "discord-webhook",
        false,
    )
    .unwrap();
    assert!(state.addons.get("discord-webhook").is_none());
}

#[test]
fn a_file_changed_after_it_was_shown_is_not_installed() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let file = temp.path().join("theme.cwaddon");
    std::fs::write(&file, theme_package("theme-sauge", "1.0.0")).unwrap();
    let shown = addon_inspect_file_impl(&state, &file).unwrap();
    assert_eq!(shown.sha256.len(), 64);
    // Replaced on the disk between the dialog and the click.
    std::fs::write(&file, theme_package("theme-other", "1.0.0")).unwrap();
    let error =
        addon_install_file_impl(&state, &Recorder::default(), &file, &shown.sha256).unwrap_err();
    assert!(error.contains("changed"), "{error}");
    assert!(state.addons.list().is_empty());
    // The file shown: installed.
    std::fs::write(&file, theme_package("theme-sauge", "1.0.0")).unwrap();
    addon_install_file_impl(&state, &Recorder::default(), &file, &shown.sha256).unwrap();
    assert!(state.addons.get("theme-sauge").is_some());
}

#[test]
fn previews_of_versions_the_store_no_longer_has_are_removed() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let previews = state.addons_cache.join("previews");
    std::fs::create_dir_all(&previews).unwrap();
    for name in [
        "theme-sauge@1.0.0.png",
        "theme-sauge@0.9.0.png",
        "theme-gone@1.0.0.png",
    ] {
        std::fs::write(previews.join(name), b"png").unwrap();
    }
    let mut store = Store::new(&temp.path().join("store"));
    store.add(&theme_package("theme-sauge", "1.0.0"), "0.1.0");
    store.publish();
    addons_store_impl(&state, &Recorder::default(), &store.source()).unwrap();
    let mut left: Vec<_> = std::fs::read_dir(&previews)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["theme-sauge@1.0.0.png"]);
}

#[test]
fn a_theme_gone_is_named_from_the_store_or_by_its_id() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut store = Store::new(&temp.path().join("store"));
    store.add(&theme_package("theme-sauge", "1.0.0"), "0.1.0");
    store.publish();
    addons_store_impl(&state, &Recorder::default(), &store.source()).unwrap();
    let mut config = Config::default();
    config.ui.theme = Theme::Addon {
        id: "theme-sauge".into(),
        dark: true,
    };
    *lock(&state.config) = Ok(config.clone());
    assert_eq!(
        settle_theme(&state, &Recorder::default(), false).as_deref(),
        Some("Theme theme-sauge")
    );
    config.ui.theme = Theme::Addon {
        id: "theme-other".into(),
        dark: true,
    };
    *lock(&state.config) = Ok(config);
    assert_eq!(
        settle_theme(&state, &Recorder::default(), false).as_deref(),
        Some("theme-other")
    );
}

#[test]
fn installing_an_in_use_theme_without_its_mode_falls_back_at_once() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &theme_package("theme-sauge", "1.0.0"),
        Origin::Store,
    );
    let mut config = Config::default();
    config.ui.theme = Theme::Addon {
        id: "theme-sauge".into(),
        dark: true,
    };
    save_config(&state.paths, &config).unwrap();
    *lock(&state.config) = Ok(config);
    // A version with the light mode only, from a file.
    let file = temp.path().join("light.cwaddon");
    let light = theme_manifest("theme-sauge", "1.1.0", "0.1.0", &["light"]);
    std::fs::write(&file, write_package(&light, &[]).unwrap()).unwrap();
    let events = Recorder::default();
    addon_install_file_impl(&state, &events, &file, &sha_of(&file)).unwrap();
    let theme = lock(&state.config).as_ref().unwrap().ui.theme.clone();
    assert!(
        matches!(theme, Theme::CaptuwuredLight | Theme::CaptuwuredDark),
        "{theme:?}"
    );
    assert!(events.names().iter().any(|n| n == CONFIG_CHANGED));
}

#[test]
fn inspect_file_reports_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let file = temp.path().join("theme-sauge.cwaddon");
    std::fs::write(&file, theme_package("theme-sauge", "1.1.0")).unwrap();

    let preview = addon_inspect_file_impl(&state, &file).unwrap();
    assert_eq!(
        (preview.id.as_str(), preview.version.as_str()),
        ("theme-sauge", "1.1.0")
    );
    assert_eq!(preview.replaces, None);

    install_from(
        &state,
        &theme_package("theme-sauge", "1.0.0"),
        Origin::Store,
    );
    let preview = addon_inspect_file_impl(&state, &file).unwrap();
    assert_eq!(
        preview.replaces,
        Some(Replaced {
            name: "Theme theme-sauge".into(),
            version: "1.0.0".into(),
            origin: Origin::Store,
        })
    );
    // Nothing installed by looking.
    assert_eq!(
        state
            .addons
            .get("theme-sauge")
            .unwrap()
            .manifest
            .version
            .to_string(),
        "1.0.0"
    );

    // Installed by hand: it replaces the store one, and is never updated.
    let events = Recorder::default();
    let item = addon_install_file_impl(&state, &events, &file, &sha_of(&file)).unwrap();
    assert_eq!(
        (item.origin, item.version.as_str()),
        (Origin::File, "1.1.0")
    );
    assert_eq!(events.names(), [ADDONS_CHANGED]);
}

#[test]
fn file_install_of_reserved_type_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let manifest = serde_json::json!({
        "id": "tool-crop", "name": "Crop", "type": "tool", "version": "1.0.0",
        "min_app": "0.1.0", "author": "raid", "description": "A tool"
    });
    let file = temp.path().join("tool.cwaddon");
    std::fs::write(&file, write_package(&manifest.to_string(), &[]).unwrap()).unwrap();
    assert!(addon_inspect_file_impl(&state, &file).is_err());
    assert!(addon_install_file_impl(&state, &Recorder::default(), &file, &sha_of(&file)).is_err());
    assert!(state.addons.list().is_empty());

    // Needs a newer app: refused too.
    let file = temp.path().join("future.cwaddon");
    let future = write_package(
        &theme_manifest("theme-x", "1.0.0", "99.0.0", &["dark"]),
        &[],
    )
    .unwrap();
    std::fs::write(&file, future).unwrap();
    let error = addon_inspect_file_impl(&state, &file).unwrap_err();
    assert!(error.contains("99.0.0"), "{error}");
    assert!(addon_install_file_impl(&state, &Recorder::default(), &file, &sha_of(&file)).is_err());
    // Not an add-on at all.
    let file = temp.path().join("junk.cwaddon");
    std::fs::write(&file, b"not a zip").unwrap();
    assert!(addon_inspect_file_impl(&state, &file).is_err());
}

#[test]
fn update_check_runs_once_a_day() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut store = Store::new(&temp.path().join("store"));
    store.add(&theme_package("theme-a", "1.1.0"), "0.1.0");
    store.publish();
    install_from(&state, &theme_package("theme-a", "1.0.0"), Origin::Store);
    let source = store.source();
    let events = Recorder::default();

    assert!(update_check_impl(&state, &events, &source, "2026-12-17"));
    assert_eq!(source.reads(), 2);
    assert_eq!(events.names(), [CONFIG_CHANGED, ADDONS_CHANGED]);
    assert_eq!(events.payloads(ADDONS_CHANGED)[0]["updates"], 1);
    let saved = clipper_core::config::load_config(&state.paths).unwrap();
    assert_eq!(saved.addons.last_check.as_deref(), Some("2026-12-17"));
    // Again the same day: nothing read.
    assert!(!update_check_impl(&state, &events, &source, "2026-12-17"));
    assert_eq!(source.reads(), 2);
    // The next day: read again.
    assert!(update_check_impl(&state, &events, &source, "2026-12-18"));
    assert_eq!(source.reads(), 4);

    // Offline: not noted, tried at the next start.
    let state = state_in(&temp.path().join("other"));
    let missing = Counting(Folder(temp.path().join("none")), AtomicUsize::new(0));
    assert!(!update_check_impl(&state, &events, &missing, "2026-12-17"));
    assert_eq!(
        lock(&state.config).as_ref().unwrap().addons.last_check,
        None
    );
}

#[test]
fn no_request_when_check_updates_off() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let store = Store::new(&temp.path().join("store"));
    store.publish();
    lock(&state.config).as_mut().unwrap().addons.check_updates = false;
    let source = store.source();
    let events = Recorder::default();
    assert!(!update_check_impl(&state, &events, &source, "2026-12-17"));
    assert_eq!(source.reads(), 0);
    assert!(events.names().is_empty());
    // Installed reads nothing either.
    addons_installed_impl(&state);
    assert_eq!(source.reads(), 0);
}

#[test]
fn a_language_addon_takes_effect_at_once() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut store = Store::new(&temp.path().join("store"));
    store.add(&language_package("de", "Beenden"), "0.1.0");
    store.publish();
    let events = Recorder::default();
    addon_install_impl(&state, &events, &store.source(), "language-de").unwrap();
    assert_eq!(events.names(), [LANGUAGE_CHANGED, ADDONS_CHANGED]);
    assert!(i18n::view().languages.iter().any(|l| l.code == "de"));
    assert!(i18n::set_language("de"));
    assert_eq!(tr("tray.quit", &[]), "Beenden");
    assert!(addons_installed_impl(&state).addons[0].in_use);

    addon_remove_impl(
        &state,
        &events,
        &FakeSecrets::default(),
        "language-de",
        false,
    )
    .unwrap();
    assert_eq!(i18n::language(), "en");
    assert_eq!(i18n::view().languages.len(), 2);
}

#[test]
fn a_language_hidden_by_a_hand_pack_says_so() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let packs = state.paths.dir.join(i18n::PACKS_DIR);
    std::fs::create_dir_all(&packs).unwrap();
    std::fs::write(packs.join("de.json"), r#"{"_language": "Deutsch"}"#).unwrap();
    let file = temp.path().join("de.cwaddon");
    std::fs::write(&file, language_package("de", "Beenden")).unwrap();
    addon_install_file_impl(&state, &Recorder::default(), &file, &sha_of(&file)).unwrap();
    let item = &addons_installed_impl(&state).addons[0];
    assert_eq!(
        item.note,
        Some(tr("addons.note.hidden", &[("code", &"de")]))
    );
    assert!(!item.in_use);
}

#[test]
fn removing_a_sharing_addon_forgets_its_secrets() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(&state, &discord_package(), Origin::Store);
    let secrets = FakeSecrets::default();
    secrets
        .set(
            "uploader/Discord webhook/webhook_url",
            "https://discord.com/api/webhooks/1/x",
        )
        .unwrap();
    secrets.set("uploader/Other/key", "kept").unwrap();
    addon_remove_impl(
        &state,
        &Recorder::default(),
        &secrets,
        "discord-webhook",
        false,
    )
    .unwrap();
    assert_eq!(secrets.get("uploader/Discord webhook/webhook_url"), None);
    assert_eq!(secrets.get("uploader/Other/key").as_deref(), Some("kept"));
    assert!(state.addons.get("discord-webhook").is_none());
}

#[test]
fn theme_tokens_and_choices() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let dark_only = write_package(
        &theme_manifest("theme-nuit", "1.0.0", "0.1.0", &["dark"]),
        &[],
    )
    .unwrap();
    install_from(&state, &dark_only, Origin::Store);
    install_from(&state, &discord_package(), Origin::Store);

    let view = addon_theme_tokens_impl(&state, "theme-nuit", true).unwrap();
    assert_eq!(view.base, "system-dark");
    assert_eq!(view.tokens["--acc"], "#336699");
    assert_eq!(view.tokens.len(), REQUIRED_TOKENS.len());
    assert!(addon_theme_tokens_impl(&state, "theme-nuit", false).is_err());
    assert!(addon_theme_tokens_impl(&state, "discord-webhook", true).is_err());

    let choices = addons_themes_impl(&state);
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].id, "theme-nuit");
    assert!(choices[0].modes.light.is_none());
    assert!(choices[0].modes.dark.is_some());
}

#[test]
fn styles_list_marks_wrong_contract() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &style_package("style-new", "1.0.0", STYLE_CONTRACT, true),
        Origin::Store,
    );
    install_from(
        &state,
        &style_package("style-old", "1.0.0", STYLE_CONTRACT + 1, false),
        Origin::File,
    );
    install_from(
        &state,
        &theme_package("theme-sauge", "1.0.0"),
        Origin::Store,
    );
    let styles = addons_styles_impl(&state);
    let ids: Vec<(&str, bool, bool)> = styles
        .iter()
        .map(|s| (s.id.as_str(), s.contract_ok, s.has_theme))
        .collect();
    assert_eq!(
        ids,
        [("style-new", true, true), ("style-old", false, false)]
    );
    assert_eq!(styles[1].origin, Origin::File);
    assert_eq!(styles[0].version, "1.0.0");
    assert_eq!(styles[0].name, "Style style-new");
    // Made for another contract: no CSS.
    assert!(addon_style_css_impl(&state, "style-old").is_err());
    assert!(addon_style_css_impl(&state, "theme-sauge").is_err());
    assert!(addon_style_css_impl(&state, "style-gone").is_err());
}

#[test]
fn style_css_is_rewritten() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &style_package("style-x", "1.0.0", STYLE_CONTRACT, false),
        Origin::Store,
    );
    let view = addon_style_css_impl(&state, "style-x").unwrap();
    assert_eq!(
        (view.id.as_str(), view.version.as_str()),
        ("style-x", "1.0.0")
    );
    assert!(view.css.contains("@layer style {"), "{}", view.css);
    assert!(
        view.css
            .contains("http://thumb.localhost/style/style-x@1.0.0/a.png"),
        "{}",
        view.css
    );
}

#[test]
fn style_file_served_only_if_named() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &style_package("style-x", "1.0.0", STYLE_CONTRACT, false),
        Origin::Store,
    );
    let response = crate::protocol::style_file_response(&state, "/style/style-x@1.0.0/f.woff2");
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "font/woff2");
    assert_eq!(response.body(), b"wOF2 font");
    let png = crate::protocol::style_file_response(&state, "/style/style-x@1.0.0/a%2Epng");
    assert_eq!(png.headers()["content-type"], "image/png");
    assert_eq!(response.headers()["access-control-allow-origin"], "*");
    for missing in [
        "/style/style-x@1.0.0/style.css",
        "/style/style-x@1.0.0/addon.json",
        "/style/style-x@1.0.1/a.png",
        "/style/style-x@1.0.0/../addon.json",
        "/style/style-x@1.0.0/",
        "/style/style-y@1.0.0/a.png",
        "/style/style-x/a.png",
        "/style/style-x@1.0.0/a%2",
        "/style/style-x@1.0.0/%2e%2e%2faddon.json",
    ] {
        assert_eq!(
            crate::protocol::style_file_response(&state, missing).status(),
            404,
            "{missing}"
        );
    }
}

#[test]
fn matching_theme_listed_with_style() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &style_package("style-retro95", "1.0.0", STYLE_CONTRACT, true),
        Origin::Store,
    );
    install_from(
        &state,
        &style_package("style-plain", "1.0.0", STYLE_CONTRACT, false),
        Origin::Store,
    );
    let themes = addons_themes_impl(&state);
    assert_eq!(themes.len(), 1);
    assert_eq!(themes[0].id, "style-retro95");
    assert!(themes[0].modes.light.is_some() && themes[0].modes.dark.is_some());
    let view = addon_theme_tokens_impl(&state, "style-retro95", true).unwrap();
    assert_eq!(view.tokens["--acc"], "#336699");
    assert!(addon_theme_tokens_impl(&state, "style-plain", true).is_err());
    // In use, it stays.
    lock(&state.config).as_mut().unwrap().ui.theme = Theme::Addon {
        id: "style-retro95".into(),
        dark: false,
    };
    assert_eq!(settle_theme(&state, &Recorder::default(), false), None);
}

#[test]
fn remove_style_in_use_resets_style_and_theme() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &style_package("style-retro95", "1.0.0", STYLE_CONTRACT, true),
        Origin::Store,
    );
    let mut config = Config::default();
    config.ui.style = Style::Addon {
        id: "style-retro95".into(),
    };
    config.ui.theme = Theme::Addon {
        id: "style-retro95".into(),
        dark: true,
    };
    save_config(&state.paths, &config).unwrap();
    *lock(&state.config) = Ok(config);
    assert!(addons_installed_impl(&state).addons[0].in_use);

    let events = Recorder::default();
    let dropped = addon_remove_impl(
        &state,
        &events,
        &FakeSecrets::default(),
        "style-retro95",
        false,
    )
    .unwrap();
    assert_eq!(dropped.as_deref(), Some("Style style-retro95"));
    let ui = lock(&state.config).as_ref().unwrap().ui.clone();
    assert_eq!(
        (ui.style, ui.theme),
        (Style::Windows11, Theme::CaptuwuredLight)
    );
    let saved = clipper_core::config::load_config(&state.paths).unwrap().ui;
    assert_eq!(
        (saved.style, saved.theme),
        (Style::Windows11, Theme::CaptuwuredLight)
    );
    assert_eq!(events.names(), [CONFIG_CHANGED, ADDONS_CHANGED]);

    // A style not in use: nothing said.
    install_from(
        &state,
        &style_package("style-plain", "1.0.0", STYLE_CONTRACT, false),
        Origin::Store,
    );
    let events = Recorder::default();
    let dropped = addon_remove_impl(
        &state,
        &events,
        &FakeSecrets::default(),
        "style-plain",
        false,
    )
    .unwrap();
    assert_eq!(dropped, None);
    assert_eq!(events.names(), [ADDONS_CHANGED]);
}

#[test]
fn style_reset_goes_back_to_windows11() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut config = Config::default();
    config.ui.style = Style::Addon {
        id: "style-retro95".into(),
    };
    save_config(&state.paths, &config).unwrap();
    *lock(&state.config) = Ok(config);
    let events = Recorder::default();
    assert!(style_reset_impl(&state, &events));
    assert_eq!(
        lock(&state.config).as_ref().unwrap().ui.style,
        Style::Windows11
    );
    assert_eq!(
        clipper_core::config::load_config(&state.paths)
            .unwrap()
            .ui
            .style,
        Style::Windows11
    );
    assert_eq!(events.names(), [CONFIG_CHANGED]);
    // Already there: nothing.
    let events = Recorder::default();
    assert!(!style_reset_impl(&state, &events));
    assert!(events.names().is_empty());
}

#[test]
fn a_broken_style_saved_goes_back_to_windows11() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &style_package("style-x", "1.0.0", STYLE_CONTRACT, false),
        Origin::Store,
    );
    let mut config = Config::default();
    config.ui.style = Style::Addon {
        id: "style-x".into(),
    };
    save_config(&state.paths, &config).unwrap();
    *lock(&state.config) = Ok(config);
    let events = Recorder::default();
    // A style tried (not the saved one): only its name, nothing saved.
    assert_eq!(style_broken_impl(&state, &events, "style-y"), "style-y");
    assert!(events.names().is_empty());
    let name = style_broken_impl(&state, &events, "style-x");
    assert_eq!(name, "Style style-x");
    assert_eq!(
        lock(&state.config).as_ref().unwrap().ui.style,
        Style::Windows11
    );
    assert_eq!(events.names(), [CONFIG_CHANGED]);
}

#[test]
fn settle_style_at_start_drops_a_missing_style() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(
        &state,
        &style_package("style-old", "1.0.0", STYLE_CONTRACT + 1, false),
        Origin::Store,
    );
    for (id, dropped) in [("style-old", true), ("style-gone", true)] {
        lock(&state.config).as_mut().unwrap().ui.style = Style::Addon { id: id.into() };
        let events = Recorder::default();
        assert_eq!(
            settle_style(&state, &events).as_deref(),
            dropped.then_some(id)
        );
        assert_eq!(
            lock(&state.config).as_ref().unwrap().ui.style,
            Style::Windows11
        );
        assert_eq!(events.names(), [CONFIG_CHANGED]);
    }
    install_from(
        &state,
        &style_package("style-new", "1.0.0", STYLE_CONTRACT, false),
        Origin::Store,
    );
    lock(&state.config).as_mut().unwrap().ui.style = Style::Addon {
        id: "style-new".into(),
    };
    assert_eq!(settle_style(&state, &Recorder::default()), None);
}

#[test]
fn previews_are_served_by_key() {
    assert_eq!(
        parse_preview_key("theme-sauge@1.2.3"),
        Some(("theme-sauge", "1.2.3"))
    );
    assert_eq!(parse_preview_key("../x@1.0.0"), None);
    assert_eq!(parse_preview_key("theme-sauge@bad"), None);
    assert_eq!(parse_preview_key("theme-sauge"), None);
    assert!(!plain_name("../catalogue.json"));
    assert!(!plain_name("C:x"));
    assert!(plain_name("theme-sauge-1.0.0.cwaddon"));
}

#[test]
fn the_views_as_json() {
    let item = InstalledItem {
        id: "theme-sauge".into(),
        name: "Sauge".into(),
        r#type: AddonType::Theme,
        version: "1.0.0".into(),
        author: "raid".into(),
        description: "d".into(),
        origin: Origin::File,
        update: None,
        in_use: false,
        note: None,
        preview: None,
    };
    let json = serde_json::to_value(&item).unwrap();
    assert_eq!(json["type"], "theme");
    assert_eq!(json["origin"], "file");
    assert_eq!(
        serde_json::to_value(StoreAvailability::NeedsApp).unwrap(),
        "needs_app"
    );
}

#[test]
fn a_future_addon_with_fields_this_app_does_not_know_needs_a_newer_app() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    // Made for a later Captuwured: a field and a token this one refuses.
    let mut manifest: serde_json::Value =
        serde_json::from_str(&theme_manifest("theme-x", "1.0.0", "99.0.0", &["dark"])).unwrap();
    manifest["badge"] = serde_json::json!("new");
    manifest["theme"]["modes"]["dark"]["--glow"] = serde_json::json!("#FFFFFF");
    let file = temp.path().join("future.cwaddon");
    std::fs::write(&file, write_package(&manifest.to_string(), &[]).unwrap()).unwrap();
    let error = addon_inspect_file_impl(&state, &file).unwrap_err();
    assert!(error.contains("99.0.0"), "{error}");
    let error =
        addon_install_file_impl(&state, &Recorder::default(), &file, &sha_of(&file)).unwrap_err();
    assert!(error.contains("99.0.0"), "{error}");
    assert!(state.addons.list().is_empty());
}

#[test]
fn a_catalogue_with_what_this_app_does_not_know_is_still_read() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    let mut store = Store::new(&temp.path().join("store"));
    store.add(&theme_package("theme-new", "1.0.0"), "0.1.0");
    store.publish();
    // A later store: a field of its own, a field per entry, a type unknown.
    let path = store.dir.join(CATALOGUE_FILE);
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    json["updated"] = serde_json::json!("2027-01-01");
    json["addons"][0]["tags"] = serde_json::json!(["green"]);
    let mut widget = json["addons"][0].clone();
    widget["id"] = serde_json::json!("widget-clock");
    widget["type"] = serde_json::json!("widget");
    json["addons"].as_array_mut().unwrap().push(widget);
    let bytes = serde_json::to_vec_pretty(&json).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    std::fs::write(
        store.dir.join(SIGNATURE_FILE),
        sign(&bytes, DEV_SECRET_KEY, None).unwrap(),
    )
    .unwrap();
    let view = addons_store_impl(&state, &Recorder::default(), &store.source()).unwrap();
    let ids: Vec<&str> = view.addons.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["theme-new"]);
}

#[test]
fn a_sharing_addon_whose_uploader_name_is_taken_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let state = state_in(temp.path());
    install_from(&state, &discord_package(), Origin::Store);
    // Another add-on with an uploader of the same name (case aside): its
    // shares would use the secrets of Discord webhook.
    let other = DISCORD_MANIFEST.replace("\"discord-webhook\"", "\"discord-copy\"");
    let file = temp.path().join("copy.cwaddon");
    std::fs::write(
        &file,
        write_package(
            &other.replace("Discord webhook.sxcu", "discord WEBHOOK.sxcu"),
            &[("discord WEBHOOK.sxcu", SXCU.as_bytes())],
        )
        .unwrap(),
    )
    .unwrap();
    let error = addon_inspect_file_impl(&state, &file).unwrap_err();
    assert!(error.contains("discord WEBHOOK"), "{error}");
    assert!(addon_install_file_impl(&state, &Recorder::default(), &file, &sha_of(&file)).is_err());
    assert!(state.addons.get("discord-copy").is_none());
    // The same add-on from a file: it replaces itself, fine.
    let file = temp.path().join("same.cwaddon");
    std::fs::write(&file, discord_package()).unwrap();
    assert!(addon_install_file_impl(&state, &Recorder::default(), &file, &sha_of(&file)).is_ok());
}

#[test]
fn the_online_store_never_trusts_the_development_key() {
    assert!(
        !Online(String::new())
            .trusted_keys()
            .contains(&clipper_addons::DEV_PUBLIC_KEY)
    );
    // A local store (`[addons] catalogue`, set by hand): the development key.
    assert!(
        Folder(PathBuf::new())
            .trusted_keys()
            .contains(&clipper_addons::DEV_PUBLIC_KEY)
    );
}
