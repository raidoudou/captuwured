//! Commands of Add-ons: the add-ons installed, the store, installing from
//! the store or from a file, updates, removal, and the daily update check.
//!
//! The catalogue (`catalogue.json`, signed: `catalogue.json.minisig`) and
//! the `.cwaddon` files are read from an [`AddonSource`]: the store online
//! ([`CATALOGUE_URL`]), or a folder on disk when `[addons] catalogue` is set
//! (tests before anything is published). Nothing is read from it until the
//! Store is opened, an add-on is installed or updated, or the update check
//! runs (once a day at most, at start, when `[addons] check_updates`).
//!
//! Every download is checked before anything is installed: the signature
//! of the catalogue, the SHA-256 of the archive against it, then the
//! archive itself ([`clipper_addons::read_package`]). The catalogue last
//! read is kept (`addons-cache`), signature and all, and checked again when
//! read back: the updates shown survive a restart.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use clipper_addons::{
    AddonError, AddonType, Availability, Catalogue, CatalogueEntry, InstalledAddon, Manifest, Mode,
    Origin, Package, RELEASE_PUBLIC_KEY, STYLE_CONTRACT, ThemeSpec, Version, availability,
    read_package, rewrite_style_css, sha256_hex, verify_catalogue,
};
use clipper_core::config::edit::save_config;
use clipper_core::config::{Config, Style, Theme, settle_addon_style, settle_addon_theme};
use clipper_upload::DownloadError;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::share::{CredentialManager, SecretStore, forget_addon_uploader};
use super::{CONFIG_CHANGED, CommandError, Events, blocking, send, titled};
use crate::i18n::{self, LANGUAGE_CHANGED, tr};
use crate::state::{AppState, lock};

#[cfg(test)]
mod tests;

/// Event sent when the add-ons installed or their updates change; payload
/// [`InstalledView`].
pub const ADDONS_CHANGED: &str = "addons-changed";

/// Where the store is published.
// TODO(user): the repository `captuwured-addons` and its release, when the
// add-ons are published; until then the store answers "not available".
pub const CATALOGUE_URL: &str =
    "https://github.com/raidoudou/captuwured-addons/releases/latest/download";

/// The catalogue and its signature, in the store.
const CATALOGUE_FILE: &str = "catalogue.json";
const SIGNATURE_FILE: &str = "catalogue.json.minisig";

/// Largest signature read, in bytes.
const MAX_SIGNATURE_BYTES: u64 = 4096;

/// Largest preview read from the store, in bytes.
const MAX_PREVIEW_BYTES: u64 = 1024 * 1024;

/// Error codes a window tells apart (`CommandError::code`).
pub const UNREACHABLE: &str = "addons.unreachable";
pub const SIGNATURE: &str = "addons.signature";

/// Where the store's files are read: the store online, or a folder.
pub(crate) trait AddonSource: Send + Sync {
    /// The file `name` of the store (a plain file name), at most `max`
    /// bytes.
    fn read(&self, name: &str, max: u64) -> Result<Vec<u8>, DownloadError>;
    /// The keys a catalogue of this source may be signed with.
    fn trusted_keys(&self) -> Vec<&'static str>;
}

/// The store online, under [`CATALOGUE_URL`].
pub(crate) struct Online(pub String);

impl AddonSource for Online {
    fn read(&self, name: &str, max: u64) -> Result<Vec<u8>, DownloadError> {
        if !plain_name(name) {
            return Err(DownloadError::Unreachable(format!(
                "{name}: not a file name"
            )));
        }
        clipper_upload::download(&format!("{}/{name}", self.0), max)
    }

    /// The release key only: never the development one, public with its
    /// secret half.
    fn trusted_keys(&self) -> Vec<&'static str> {
        RELEASE_PUBLIC_KEY.into_iter().collect()
    }
}

/// A folder holding a catalogue and its files.
pub(crate) struct Folder(pub PathBuf);

impl AddonSource for Folder {
    fn read(&self, name: &str, max: u64) -> Result<Vec<u8>, DownloadError> {
        if !plain_name(name) {
            return Err(DownloadError::Unreachable(format!(
                "{name}: not a file name"
            )));
        }
        let file = self.0.join(name);
        let size = std::fs::metadata(&file)
            .map_err(|e| DownloadError::Unreachable(e.to_string()))?
            .len();
        if size > max {
            return Err(DownloadError::TooLarge);
        }
        std::fs::read(&file).map_err(|e| DownloadError::Unreachable(e.to_string()))
    }

    /// A folder set by hand in `config.toml` (a store being made, signed
    /// with the development key), or a copy of the real store.
    fn trusted_keys(&self) -> Vec<&'static str> {
        let mut keys = vec![clipper_addons::DEV_PUBLIC_KEY];
        keys.extend(RELEASE_PUBLIC_KEY);
        keys
    }
}

/// A file name of the store: no folder, no `..`, no drive.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && !name.starts_with('.')
}

/// The source `config` names: its `[addons] catalogue` folder, else the
/// store online.
pub(crate) fn source_of(config: Option<&Config>) -> Box<dyn AddonSource> {
    match config.and_then(|c| c.addons.catalogue.clone()) {
        Some(folder) => Box::new(Folder(folder)),
        None => Box::new(Online(CATALOGUE_URL.into())),
    }
}

/// The version of the app, as the catalogue writes `min_app`.
pub(crate) fn app_version() -> Version {
    env!("CARGO_PKG_VERSION").parse().unwrap_or(Version {
        major: 0,
        minor: 0,
        patch: 0,
    })
}

// What the windows get.

/// An add-on installed, as Add-ons › Installed shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstalledItem {
    pub id: String,
    /// In the language in use when the add-on has it.
    pub name: String,
    pub r#type: AddonType,
    pub version: String,
    pub author: String,
    pub description: String,
    /// `file`: installed by hand ("Not verified"), never updated from the
    /// store.
    pub origin: Origin,
    /// The newer version of the store, when there is one.
    pub update: Option<String>,
    /// The theme or the language in use.
    pub in_use: bool,
    /// Something to know (a language hidden by a pack put by hand), in the
    /// language in use.
    pub note: Option<String>,
    /// `http://thumb.localhost/addon/…`, when it has a preview.
    pub preview: Option<String>,
}

/// Add-ons › Installed: every add-on installed, by type then name, and how
/// many have an update. Payload of [`ADDONS_CHANGED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstalledView {
    pub addons: Vec<InstalledItem>,
    pub updates: u32,
}

/// What the store offers for an add-on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreAvailability {
    Install,
    Installed,
    Update,
    NeedsApp,
}

/// An add-on of the store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoreItem {
    pub id: String,
    pub name: String,
    pub r#type: AddonType,
    pub version: String,
    pub author: String,
    pub description: String,
    /// Of the download, in bytes.
    pub size: u64,
    /// `http://thumb.localhost/addon-store/…`, read from the store when
    /// shown.
    pub preview: Option<String>,
    pub availability: StoreAvailability,
    /// The version of Captuwured it needs (`needs_app`).
    pub needs: Option<String>,
}

/// Add-ons › Store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoreView {
    pub addons: Vec<StoreItem>,
}

/// What installing a file would do (`addon_inspect_file`): read and
/// checked whole, nothing installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileInstallPreview {
    pub id: String,
    pub name: String,
    pub r#type: AddonType,
    pub version: String,
    pub author: String,
    pub description: String,
    /// The add-on of that id installed now (its name, version and origin):
    /// the install replaces it.
    pub replaces: Option<Replaced>,
    /// Of the file shown: `addon_install_file` installs it only if it is
    /// still that one.
    pub sha256: String,
}

/// The add-on an install from a file replaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Replaced {
    pub name: String,
    pub version: String,
    pub origin: Origin,
}

/// The colours of one mode of a theme add-on: `base` is the built-in theme
/// under them (the tokens an add-on does not set come from it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThemeTokensView {
    pub base: &'static str,
    pub tokens: BTreeMap<String, String>,
}

/// The modes of a theme add-on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThemeModes {
    pub light: Option<ThemeTokensView>,
    pub dark: Option<ThemeTokensView>,
}

/// A theme add-on installed, for the grid of Settings › Appearance (the
/// built-in themes are drawn from `theme.css` by the page).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThemeChoice {
    pub id: String,
    pub name: String,
    pub modes: ThemeModes,
}

/// A style add-on installed, for the style grid of Settings › Appearance
/// (Windows 11, built in, is drawn by the page).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StyleChoice {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Made for the contract of this app ([`STYLE_CONTRACT`]): else it is
    /// shown, but cannot be chosen.
    pub contract_ok: bool,
    /// `http://thumb.localhost/addon/…`, when it has a preview.
    pub preview: Option<String>,
    /// It ships a matching theme (listed with the themes, same id).
    pub has_theme: bool,
    pub origin: Origin,
}

/// The CSS of a style add-on, ready for the page: its files pointed to
/// `http://thumb.localhost/style/<id>@<version>/`, all of it in
/// `@layer style`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StyleCssView {
    pub id: String,
    pub version: String,
    pub css: String,
}

// Words.

fn unreachable_error(why: DownloadError) -> CommandError {
    tracing::warn!("add-on store not read: {why:?}");
    CommandError::coded(UNREACHABLE, tr("addons.error.unreachable", &[]))
}

fn signature_error(why: impl std::fmt::Display) -> CommandError {
    tracing::warn!("add-on catalogue refused: {why}");
    CommandError::coded(SIGNATURE, tr("addons.error.signature", &[]))
}

fn not_installed_error(why: impl std::fmt::Display) -> CommandError {
    titled(&tr("addons.error.not_installed", &[]), why).into()
}

fn needs_app(version: &Version) -> String {
    tr("addons.error.needs_app", &[("version", &version)])
}

/// The name of `manifest` in the language in use.
pub(crate) fn name_of(manifest: &Manifest) -> String {
    match &manifest.name_fr {
        Some(name) if i18n::language() == "fr" => name.clone(),
        _ => manifest.name.clone(),
    }
}

fn description_of(manifest: &Manifest) -> String {
    match &manifest.description_fr {
        Some(text) if i18n::language() == "fr" => text.clone(),
        _ => manifest.description.clone(),
    }
}

// The catalogue.

/// Where the catalogue last read is kept.
fn catalogue_cache(state: &AppState) -> (PathBuf, PathBuf) {
    (
        state.addons_cache.join(CATALOGUE_FILE),
        state.addons_cache.join(SIGNATURE_FILE),
    )
}

/// `json` read if one of `keys` signed it.
fn verify_with(json: &[u8], signature: &str, keys: &[&str]) -> Result<Catalogue, AddonError> {
    let mut refused = AddonError::Signature("no key is trusted for this store".into());
    for key in keys {
        match verify_catalogue(json, signature, key) {
            Ok(catalogue) => return Ok(catalogue),
            Err(e) => refused = e,
        }
    }
    Err(refused)
}

/// The catalogue of `source`, signature checked, kept for later.
fn fetch_catalogue(state: &AppState, source: &dyn AddonSource) -> Result<Catalogue, CommandError> {
    let json = source
        .read(CATALOGUE_FILE, clipper_addons::MAX_CATALOGUE_BYTES)
        .map_err(unreachable_error)?;
    let signature = source
        .read(SIGNATURE_FILE, MAX_SIGNATURE_BYTES)
        .map_err(unreachable_error)?;
    let signature = String::from_utf8(signature).map_err(signature_error)?;
    let catalogue =
        verify_with(&json, &signature, &source.trusted_keys()).map_err(signature_error)?;
    let (json_file, signature_file) = catalogue_cache(state);
    let kept = std::fs::create_dir_all(&state.addons_cache)
        .and_then(|()| std::fs::write(&json_file, &json))
        .and_then(|()| std::fs::write(&signature_file, signature.as_bytes()));
    if let Err(e) = kept {
        tracing::warn!("add-on catalogue not kept: {e}");
    }
    forget_old_previews(state, &catalogue);
    Ok(catalogue)
}

/// The previews kept of add-ons (or versions) no longer in `catalogue`:
/// removed, so that the cache does not grow with every update.
fn forget_old_previews(state: &AppState, catalogue: &Catalogue) {
    let Ok(files) = std::fs::read_dir(state.addons_cache.join("previews")) else {
        return;
    };
    let current: HashSet<String> = catalogue
        .addons
        .iter()
        .map(|e| format!("{}@{}.png", e.id, e.version))
        .collect();
    for file in files.flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if !current.contains(&name)
            && let Err(e) = std::fs::remove_file(file.path())
        {
            tracing::debug!("preview {name} not removed: {e}");
        }
    }
}

/// The catalogue last read, checked again; `None` if there is none (or it
/// no longer checks).
fn cached_catalogue(state: &AppState) -> Option<Catalogue> {
    let (json_file, signature_file) = catalogue_cache(state);
    let json = std::fs::read(json_file).ok()?;
    let signature = std::fs::read_to_string(signature_file).ok()?;
    // Kept only once checked with the keys of the source it came from; read
    // back, any key of a source will do (it guards against a file changed
    // on the disk, not against a source).
    let keys = Folder(PathBuf::new()).trusted_keys();
    verify_with(&json, &signature, &keys).ok()
}

/// The newer version of the store for `addon`, if any.
fn update_of(addon: &InstalledAddon, catalogue: Option<&Catalogue>) -> Option<Version> {
    let entry = catalogue?
        .addons
        .iter()
        .find(|entry| entry.id == addon.manifest.id)?;
    match availability(
        entry,
        Some((addon.manifest.version, addon.origin)),
        &app_version(),
    ) {
        Availability::Update { .. } => Some(entry.version),
        _ => None,
    }
}

// Installed.

fn preview_url(addon: &InstalledAddon) -> Option<String> {
    addon.dir.join("preview.png").is_file().then(|| {
        format!(
            "http://{}.localhost/addon/{}@{}",
            crate::protocol::SCHEME,
            addon.manifest.id,
            addon.manifest.version
        )
    })
}

fn installed_item(
    state: &AppState,
    addon: &InstalledAddon,
    catalogue: Option<&Catalogue>,
) -> InstalledItem {
    let manifest = &addon.manifest;
    let ui = lock(&state.config)
        .as_ref()
        .ok()
        .map(|config| config.ui.clone());
    let theme_in_use = matches!(
        ui.as_ref().map(|ui| &ui.theme),
        Some(Theme::Addon { id, .. }) if *id == manifest.id
    );
    let (in_use, note) = match manifest.r#type {
        AddonType::Theme => (theme_in_use, None),
        AddonType::Style => (
            theme_in_use
                || matches!(
                    ui.as_ref().map(|ui| &ui.style),
                    Some(Style::Addon { id }) if *id == manifest.id
                ),
            None,
        ),
        AddonType::Language => {
            let code = manifest
                .language
                .as_ref()
                .map(|l| l.code.clone())
                .unwrap_or_default();
            let hidden = i18n::hidden_addon_languages()
                .iter()
                .any(|hidden| hidden.eq_ignore_ascii_case(&code));
            (
                !hidden && i18n::language().eq_ignore_ascii_case(&code),
                hidden.then(|| tr("addons.note.hidden", &[("code", &code)])),
            )
        }
        _ => (false, None),
    };
    InstalledItem {
        id: manifest.id.clone(),
        name: name_of(manifest),
        r#type: manifest.r#type,
        version: manifest.version.to_string(),
        author: manifest.author.clone(),
        description: description_of(manifest),
        origin: addon.origin,
        update: update_of(addon, catalogue).map(|v| v.to_string()),
        in_use,
        note,
        preview: preview_url(addon),
    }
}

/// Add-ons › Installed. Reads no network: the updates are those of the
/// catalogue last read.
pub(crate) fn addons_installed_impl(state: &AppState) -> InstalledView {
    let catalogue = cached_catalogue(state);
    let addons: Vec<InstalledItem> = state
        .addons
        .list()
        .iter()
        .map(|addon| installed_item(state, addon, catalogue.as_ref()))
        .collect();
    let updates = addons.iter().filter(|a| a.update.is_some()).count() as u32;
    InstalledView { addons, updates }
}

fn changed(state: &AppState, events: &dyn Events) {
    send(events, ADDONS_CHANGED, &addons_installed_impl(state));
}

// The store.

/// Add-ons › Store: the catalogue read now, each add-on with what can be
/// done with it.
pub(crate) fn addons_store_impl(
    state: &AppState,
    events: &dyn Events,
    source: &dyn AddonSource,
) -> Result<StoreView, CommandError> {
    let catalogue = fetch_catalogue(state, source)?;
    let app = app_version();
    let addons = catalogue
        .addons
        .iter()
        .map(|entry| {
            let installed = state
                .addons
                .get(&entry.id)
                .map(|addon| (addon.manifest.version, addon.origin));
            let (availability, needs) = match availability(entry, installed, &app) {
                Availability::Install => (StoreAvailability::Install, None),
                Availability::Installed => (StoreAvailability::Installed, None),
                Availability::Update { .. } => (StoreAvailability::Update, None),
                Availability::NeedsApp(version) => {
                    (StoreAvailability::NeedsApp, Some(version.to_string()))
                }
            };
            StoreItem {
                id: entry.id.clone(),
                name: match &entry.name_fr {
                    Some(name) if i18n::language() == "fr" => name.clone(),
                    _ => entry.name.clone(),
                },
                r#type: entry.r#type,
                version: entry.version.to_string(),
                author: entry.author.clone(),
                description: match &entry.description_fr {
                    Some(text) if i18n::language() == "fr" => text.clone(),
                    _ => entry.description.clone(),
                },
                size: entry.size,
                preview: entry.preview.as_ref().map(|_| {
                    format!(
                        "http://{}.localhost/addon-store/{}@{}",
                        crate::protocol::SCHEME,
                        entry.id,
                        entry.version
                    )
                }),
                availability,
                needs,
            }
        })
        .collect();
    // The updates found go to the badge at once.
    changed(state, events);
    Ok(StoreView { addons })
}

/// After an add-on is installed or removed: a language add-on takes effect
/// now (the languages read again, the windows told).
fn after_change(state: &AppState, events: &dyn Events, r#type: AddonType) {
    if r#type == AddonType::Language {
        i18n::reload(
            &state.paths.dir.join(i18n::PACKS_DIR),
            &crate::addons::addon_language_packs(&state.addons),
        );
        send(events, LANGUAGE_CHANGED, &i18n::view());
    }
}

/// Installs `package` (checked already), `origin` given, then tells.
fn install_package(
    state: &AppState,
    events: &dyn Events,
    package: &Package,
    origin: Origin,
) -> Result<InstalledItem, CommandError> {
    if package.manifest.min_app > app_version() {
        return Err(not_installed_error(needs_app(&package.manifest.min_app)));
    }
    if let Some(why) = uploader_taken(state, &package.manifest) {
        return Err(not_installed_error(why));
    }
    let addon = state
        .addons
        .install(package, origin)
        .map_err(not_installed_error)?;
    tracing::info!(
        "add-on {} {} installed ({origin:?})",
        addon.manifest.id,
        addon.manifest.version
    );
    if addon.manifest.r#type == AddonType::Theme {
        // A new version without the mode in use: the theme of a first
        // launch now, not at the next start.
        settle_theme(state, events, crate::icons::apps_are_dark());
    }
    after_change(state, events, addon.manifest.r#type);
    changed(state, events);
    Ok(installed_item(
        state,
        &addon,
        cached_catalogue(state).as_ref(),
    ))
}

/// Installs `entry` of `catalogue` from `source`: its download checked
/// against the catalogue, then whole.
fn install_entry(
    state: &AppState,
    events: &dyn Events,
    source: &dyn AddonSource,
    entry: &CatalogueEntry,
) -> Result<InstalledItem, CommandError> {
    if entry.min_app > app_version() {
        return Err(not_installed_error(needs_app(&entry.min_app)));
    }
    let bytes = source
        .read(&entry.file, clipper_addons::MAX_PACKAGE_BYTES)
        .map_err(|e| match e {
            DownloadError::TooLarge => not_installed_error(AddonError::TooLarge {
                what: "the add-on".into(),
                max: clipper_addons::MAX_PACKAGE_BYTES,
            }),
            other => unreachable_error(other),
        })?;
    if sha256_hex(&bytes) != entry.sha256.to_ascii_lowercase() {
        tracing::warn!(
            "add-on {}: the download is not the one of the catalogue",
            entry.id
        );
        return Err(not_installed_error(tr(
            "addons.error.hash",
            &[("name", &entry.name)],
        )));
    }
    let package = read_package(&bytes).map_err(not_installed_error)?;
    if package.manifest.id != entry.id || package.manifest.version != entry.version {
        return Err(not_installed_error(tr(
            "addons.error.hash",
            &[("name", &entry.name)],
        )));
    }
    install_package(state, events, &package, Origin::Store)
}

/// Installs (or updates) the add-on `id` from the store.
pub(crate) fn addon_install_impl(
    state: &AppState,
    events: &dyn Events,
    source: &dyn AddonSource,
    id: &str,
) -> Result<InstalledItem, CommandError> {
    let catalogue = fetch_catalogue(state, source)?;
    let entry = catalogue
        .addons
        .iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| not_installed_error(tr("addons.error.not_in_store", &[("id", &id)])))?;
    install_entry(state, events, source, entry)
}

/// Installs every update the store has. Stops at the first failure (those
/// before it stay installed).
pub(crate) fn addons_update_all_impl(
    state: &AppState,
    events: &dyn Events,
    source: &dyn AddonSource,
) -> Result<Vec<InstalledItem>, CommandError> {
    let catalogue = fetch_catalogue(state, source)?;
    let mut done = Vec::new();
    for addon in state.addons.list() {
        if update_of(&addon, Some(&catalogue)).is_none() {
            continue;
        }
        if let Some(entry) = catalogue.addons.iter().find(|e| e.id == addon.manifest.id) {
            done.push(install_entry(state, events, source, entry)?);
        }
    }
    Ok(done)
}

/// Removes the add-on `id`. Its theme in use (a theme add-on's, or the
/// matching theme of a style): the theme of a first launch (Captuwured,
/// light or dark as Windows: `windows_dark`), saved. Its style in use:
/// Windows 11, saved, and its name returned for the notice. Its language
/// in use: English. Its uploader: its warning and secrets forgotten.
pub(crate) fn addon_remove_impl(
    state: &AppState,
    events: &dyn Events,
    secrets: &dyn SecretStore,
    id: &str,
    windows_dark: bool,
) -> Result<Option<String>, String> {
    let not_removed = |e: &dyn std::fmt::Display| titled(&tr("addons.error.not_removed", &[]), e);
    let addon = state
        .addons
        .get(id)
        .ok_or_else(|| not_removed(&tr("addons.error.unknown", &[("id", &id)])))?;
    if addon.manifest.r#type == AddonType::Sharing
        && let Some(sharing) = &addon.manifest.sharing
    {
        let file = addon.dir.join(&sharing.file);
        if let Some(stem) = Path::new(&sharing.file).file_stem() {
            forget_addon_uploader(state, events, secrets, &stem.to_string_lossy(), &file)
                .map_err(|e| not_removed(&e))?;
        }
    }
    state.addons.remove(id).map_err(|e| not_removed(&e))?;
    tracing::info!("add-on {id} removed");
    let dropped = match addon.manifest.r#type {
        AddonType::Theme | AddonType::Style => {
            let (_, style) = settle_looks(state, events, windows_dark);
            style.map(|_| name_of(&addon.manifest))
        }
        _ => None,
    };
    after_change(state, events, addon.manifest.r#type);
    changed(state, events);
    Ok(dropped)
}

/// The theme and the style of the settings still installed and usable:
/// else the theme of a first launch and Windows 11, saved, and the settings
/// sent once. When the theme fell back, the name of the theme left (as the
/// add-on, else the store, names it); the id of the style dropped.
pub(crate) fn settle_looks(
    state: &AppState,
    events: &dyn Events,
    windows_dark: bool,
) -> (Option<String>, Option<String>) {
    let _saving = lock(&state.saving);
    let Ok(config) = lock(&state.config).clone() else {
        return (None, None);
    };
    let theme = config.ui.theme.clone();
    let installed = |id: &str| theme_installed(state, &theme, id);
    let (config, fell) =
        match settle_addon_theme(&state.paths, config.clone(), &installed, windows_dark) {
            Ok(done) => done,
            Err(e) => {
                tracing::warn!("theme not put back: {e}");
                (config, false)
            }
        };
    let contract_of = |id: &str| style_contract(state, id);
    let (config, dropped) =
        match settle_addon_style(&state.paths, config.clone(), &contract_of, STYLE_CONTRACT) {
            Ok(done) => done,
            Err(e) => {
                tracing::warn!("style not put back: {e}");
                (config, None)
            }
        };
    if fell || dropped.is_some() {
        *lock(&state.config) = Ok(config.clone());
        send(events, CONFIG_CHANGED, &config);
    }
    let left = fell.then(|| match &theme {
        Theme::Addon { id, .. } => theme_name(state, id),
        _ => String::new(),
    });
    (left, dropped)
}

/// [`settle_looks`], for the theme: the name of the theme left, when it fell
/// back.
pub(crate) fn settle_theme(
    state: &AppState,
    events: &dyn Events,
    windows_dark: bool,
) -> Option<String> {
    settle_looks(state, events, windows_dark).0
}

/// [`settle_looks`], for the style: the id dropped.
#[cfg(test)]
pub(crate) fn settle_style(state: &AppState, events: &dyn Events) -> Option<String> {
    settle_looks(state, events, false).1
}

/// The style back to Windows 11 (the way out of the tray menu), saved and
/// sent as a settings change. Whether it changed.
pub(crate) fn style_reset_impl(state: &AppState, events: &dyn Events) -> bool {
    let _saving = lock(&state.saving);
    let Ok(mut config) = lock(&state.config).clone() else {
        return false;
    };
    if config.ui.style == Style::Windows11 {
        return false;
    }
    config.ui.style = Style::Windows11;
    if let Err(e) = save_config(&state.paths, &config) {
        tracing::warn!("style not put back to Windows 11: {e}");
        return false;
    }
    tracing::info!("style put back to Windows 11 (tray)");
    *lock(&state.config) = Ok(config.clone());
    send(events, CONFIG_CHANGED, &config);
    true
}

/// A style that hid part of the app (the page's health check): Windows 11
/// saved when it is the style of the settings (a style only tried changes
/// nothing saved). The name to show.
pub(crate) fn style_broken_impl(state: &AppState, events: &dyn Events, id: &str) -> String {
    let saved = matches!(
        lock(&state.config).as_ref().map(|c| &c.ui.style),
        Ok(Style::Addon { id: s }) if s == id
    );
    if saved {
        tracing::warn!("style {id} hid part of the app: back to Windows 11");
        style_reset_impl(state, events);
    }
    state
        .addons
        .get(id)
        .map_or_else(|| id.to_string(), |addon| name_of(&addon.manifest))
}

/// The name of the theme add-on `id`: installed, else in the store, else
/// its id.
fn theme_name(state: &AppState, id: &str) -> String {
    if let Some(addon) = state.addons.get(id) {
        return name_of(&addon.manifest);
    }
    cached_catalogue(state)
        .and_then(|catalogue| catalogue.addons.into_iter().find(|e| e.id == id))
        .map(|entry| match entry.name_fr {
            Some(name) if i18n::language() == "fr" => name,
            _ => entry.name,
        })
        .unwrap_or_else(|| id.to_owned())
}

/// The toast of a theme left for the theme of a first launch.
pub(crate) fn theme_fallback_toast(name: &str) -> crate::status::Toast {
    crate::status::Toast::info(tr("addons.theme_fallback", &[("name", &name)]))
}

/// The colours of `manifest`: a theme add-on's, or the matching theme of a
/// style add-on.
fn theme_spec_of(manifest: &Manifest) -> Option<&ThemeSpec> {
    match manifest.r#type {
        AddonType::Theme => manifest.theme.as_ref(),
        AddonType::Style => manifest.style.as_ref()?.theme.as_ref(),
        _ => None,
    }
}

/// Whether the add-on `id` is installed with a theme in the mode `theme`
/// asks.
fn theme_installed(state: &AppState, theme: &Theme, id: &str) -> bool {
    let Some(addon) = state.addons.get(id) else {
        return false;
    };
    let mode = match theme {
        Theme::Addon { dark: true, .. } => Mode::Dark,
        _ => Mode::Light,
    };
    theme_spec_of(&addon.manifest).is_some_and(|spec| spec.modes.contains_key(&mode))
}

/// The contract the style add-on `id` is made for, when it is installed.
fn style_contract(state: &AppState, id: &str) -> Option<u32> {
    let addon = state.addons.get(id)?;
    (addon.manifest.r#type == AddonType::Style)
        .then(|| addon.manifest.style.as_ref().map(|spec| spec.contract))
        .flatten()
}

/// Why `manifest` cannot be installed beside the add-ons installed: its
/// uploader has the name (case aside) of another add-on's. Its shares would
/// use that one's secrets, and removing either would forget them.
fn uploader_taken(state: &AppState, manifest: &Manifest) -> Option<String> {
    let stem = |m: &Manifest| {
        let file = &m.sharing.as_ref()?.file;
        Some(Path::new(file).file_stem()?.to_string_lossy().into_owned())
    };
    let name = stem(manifest)?;
    state
        .addons
        .list()
        .iter()
        .filter(|other| other.manifest.id != manifest.id)
        .any(|other| stem(&other.manifest).is_some_and(|s| s.eq_ignore_ascii_case(&name)))
        .then(|| tr("addons.error.uploader_taken", &[("name", &name)]))
}

// From a file.

/// Reads and checks the add-on file `path` whole; with its SHA-256.
fn read_file(path: &Path) -> Result<(Package, String), String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > clipper_addons::MAX_PACKAGE_BYTES {
        return Err(AddonError::TooLarge {
            what: "the add-on".into(),
            max: clipper_addons::MAX_PACKAGE_BYTES,
        }
        .to_string());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    // Made for a later Captuwured: that is the reason, before whatever of
    // it this one cannot read.
    if let Some(min_app) = clipper_addons::manifest_min_app(&bytes)
        && min_app > app_version()
    {
        return Err(needs_app(&min_app));
    }
    let package = read_package(&bytes).map_err(|e| e.to_string())?;
    if package.manifest.min_app > app_version() {
        return Err(needs_app(&package.manifest.min_app));
    }
    Ok((package, sha256_hex(&bytes)))
}

/// What installing the file `path` would do; nothing installed.
pub(crate) fn addon_inspect_file_impl(
    state: &AppState,
    path: &Path,
) -> Result<FileInstallPreview, String> {
    let (package, sha256) =
        read_file(path).map_err(|e| titled(&tr("addons.error.file", &[]), e))?;
    let manifest = &package.manifest;
    if let Some(why) = uploader_taken(state, manifest) {
        return Err(titled(&tr("addons.error.file", &[]), why));
    }
    Ok(FileInstallPreview {
        id: manifest.id.clone(),
        name: name_of(manifest),
        r#type: manifest.r#type,
        version: manifest.version.to_string(),
        author: manifest.author.clone(),
        description: description_of(manifest),
        replaces: state.addons.get(&manifest.id).map(|old| Replaced {
            name: name_of(&old.manifest),
            version: old.manifest.version.to_string(),
            origin: old.origin,
        }),
        sha256,
    })
}

/// Installs the file `path` (checked again), as installed by hand: only if
/// it is still the one shown (`sha256`, from `addon_inspect_file`).
pub(crate) fn addon_install_file_impl(
    state: &AppState,
    events: &dyn Events,
    path: &Path,
    sha256: &str,
) -> Result<InstalledItem, String> {
    let not_installed = |e: &dyn std::fmt::Display| titled(&tr("addons.error.file", &[]), e);
    let (package, now) = read_file(path).map_err(|e| not_installed(&e))?;
    if !now.eq_ignore_ascii_case(sha256) {
        return Err(not_installed(&tr("addons.error.file_changed", &[])));
    }
    install_package(state, events, &package, Origin::File).map_err(|e| e.message)
}

// Themes.

fn tokens_view(manifest: &Manifest, mode: Mode) -> Option<ThemeTokensView> {
    let tokens = theme_spec_of(manifest)?.modes.get(&mode)?.clone();
    Some(ThemeTokensView {
        base: match mode {
            Mode::Light => "system-light",
            Mode::Dark => "system-dark",
        },
        tokens,
    })
}

/// The colours of the theme add-on `id` in one mode.
pub(crate) fn addon_theme_tokens_impl(
    state: &AppState,
    id: &str,
    dark: bool,
) -> Result<ThemeTokensView, String> {
    let mode = if dark { Mode::Dark } else { Mode::Light };
    state
        .addons
        .get(id)
        .and_then(|addon| tokens_view(&addon.manifest, mode))
        .ok_or_else(|| tr("addons.error.no_theme", &[("id", &id)]))
}

/// The theme add-ons installed, and the matching themes of the style
/// add-ons, by name.
pub(crate) fn addons_themes_impl(state: &AppState) -> Vec<ThemeChoice> {
    state
        .addons
        .list()
        .iter()
        .filter(|addon| theme_spec_of(&addon.manifest).is_some())
        .map(|addon| ThemeChoice {
            id: addon.manifest.id.clone(),
            name: name_of(&addon.manifest),
            modes: ThemeModes {
                light: tokens_view(&addon.manifest, Mode::Light),
                dark: tokens_view(&addon.manifest, Mode::Dark),
            },
        })
        .collect()
}

// Styles.

/// The style add-ons installed, in the order of the add-ons.
pub(crate) fn addons_styles_impl(state: &AppState) -> Vec<StyleChoice> {
    state
        .addons
        .list()
        .iter()
        .filter_map(|addon| {
            let spec = addon.manifest.style.as_ref()?;
            (addon.manifest.r#type == AddonType::Style).then(|| StyleChoice {
                id: addon.manifest.id.clone(),
                name: name_of(&addon.manifest),
                version: addon.manifest.version.to_string(),
                contract_ok: spec.contract == STYLE_CONTRACT,
                preview: preview_url(addon),
                has_theme: spec.theme.is_some(),
                origin: addon.origin,
            })
        })
        .collect()
}

/// The CSS of the style add-on `id`, rewritten for the page. Refused when
/// it is not installed, not a style, or made for another contract.
pub(crate) fn addon_style_css_impl(state: &AppState, id: &str) -> Result<StyleCssView, String> {
    let no_style = || tr("addons.error.no_style", &[("id", &id)]);
    let addon = state.addons.get(id).ok_or_else(no_style)?;
    let spec = addon
        .manifest
        .style
        .as_ref()
        .filter(|_| addon.manifest.r#type == AddonType::Style)
        .ok_or_else(no_style)?;
    if spec.contract != STYLE_CONTRACT {
        return Err(no_style());
    }
    let text = std::fs::read_to_string(addon.dir.join(&spec.css)).map_err(|e| {
        tracing::warn!("style {id}: CSS not read: {e}");
        no_style()
    })?;
    let version = addon.manifest.version.to_string();
    let base = format!(
        "http://{}.localhost/style/{id}@{version}",
        crate::protocol::SCHEME
    );
    Ok(StyleCssView {
        id: id.to_owned(),
        version,
        css: rewrite_style_css(&text, &base),
    })
}

/// A file of the style add-on installed `id` at `version`
/// (`/style/<id>@<version>/<file>`): only one its manifest names.
pub(crate) fn style_file(state: &AppState, key: &str, file: &str) -> Option<Vec<u8>> {
    let (id, version) = parse_preview_key(key)?;
    let addon = state.addons.get(id)?;
    let spec = addon.manifest.style.as_ref()?;
    if addon.manifest.r#type != AddonType::Style
        || addon.manifest.version.to_string() != version
        || !spec.files.iter().any(|named| named == file)
    {
        return None;
    }
    std::fs::read(addon.dir.join(file)).ok()
}

// The update check.

/// Today, `YYYY-MM-DD`, local time.
pub(crate) fn today() -> String {
    let t = clipper_core::library::local_now();
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

/// The update check of a start: only with `[addons] check_updates`, and
/// once on `today` at most. The day is written to `[addons] last_check`
/// once the catalogue is read; the badge follows ([`ADDONS_CHANGED`]).
/// Whether the store was read.
pub(crate) fn update_check_impl(
    state: &AppState,
    events: &dyn Events,
    source: &dyn AddonSource,
    today: &str,
) -> bool {
    let Ok(config) = lock(&state.config).clone() else {
        return false;
    };
    if !config.addons.check_updates || config.addons.last_check.as_deref() == Some(today) {
        return false;
    }
    if let Err(e) = fetch_catalogue(state, source) {
        tracing::info!("add-on updates not checked: {}", e.message);
        return false;
    }
    {
        let _saving = lock(&state.saving);
        let current = lock(&state.config).clone();
        if let Ok(mut config) = current {
            config.addons.last_check = Some(today.to_owned());
            match save_config(&state.paths, &config) {
                Ok(()) => {
                    *lock(&state.config) = Ok(config.clone());
                    send(events, CONFIG_CHANGED, &config);
                }
                Err(e) => tracing::warn!("add-on update check not noted: {e}"),
            }
        }
    }
    changed(state, events);
    true
}

/// At start, before the windows: the leftovers of an install that did not
/// end are removed. Then, on a thread, the update check.
pub(crate) fn start(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.addons.clean_leftovers();
    let app = app.clone();
    crate::spawn("addons-update-check", move || {
        let state = app.state::<AppState>();
        let source = source_of(lock(&state.config).as_ref().ok());
        update_check_impl(&state, &app, source.as_ref(), &today());
    });
}

/// The theme setting now.
fn theme_now(state: &AppState) -> Option<Theme> {
    lock(&state.config)
        .as_ref()
        .ok()
        .map(|c| c.ui.theme.clone())
}

/// A theme add-on in use `before` an install and no longer after (its new
/// version lacks the mode): said once.
fn tell_theme_fallback(app: &AppHandle, before: Option<Theme>) {
    let state = app.state::<AppState>();
    let Some(Theme::Addon { id, .. }) = before else {
        return;
    };
    let kept =
        theme_now(&state).is_some_and(|now| matches!(&now, Theme::Addon { id: n, .. } if *n == id));
    if !kept {
        crate::host::notify(app, theme_fallback_toast(&theme_name(&state, &id)));
    }
}

/// After a change that may touch the tray menu (a language) or the icons
/// (a theme): both follow.
fn refresh_shell(app: &AppHandle) {
    app.state::<AppState>().host.republish(app);
    crate::icons::follow(app);
}

// The commands.

#[tauri::command]
pub async fn addons_installed(app: AppHandle) -> Result<InstalledView, String> {
    blocking(app, |app| {
        Ok(addons_installed_impl(&app.state::<AppState>()))
    })
    .await
}

#[tauri::command]
pub async fn addons_store(app: AppHandle) -> Result<StoreView, CommandError> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let source = source_of(lock(&state.config).as_ref().ok());
        addons_store_impl(&state, app, source.as_ref())
    })
    .await
}

#[tauri::command]
pub async fn addon_install(app: AppHandle, id: String) -> Result<InstalledItem, CommandError> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let source = source_of(lock(&state.config).as_ref().ok());
        let before = theme_now(&state);
        let done = addon_install_impl(&state, app, source.as_ref(), &id);
        tell_theme_fallback(app, before);
        refresh_shell(app);
        done
    })
    .await
}

#[tauri::command]
pub async fn addons_update_all(app: AppHandle) -> Result<Vec<InstalledItem>, CommandError> {
    blocking(app, |app| {
        let state = app.state::<AppState>();
        let source = source_of(lock(&state.config).as_ref().ok());
        let before = theme_now(&state);
        let done = addons_update_all_impl(&state, app, source.as_ref());
        tell_theme_fallback(app, before);
        refresh_shell(app);
        done
    })
    .await
}

#[tauri::command]
pub async fn addon_remove(app: AppHandle, id: String) -> Result<(), String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let dark = crate::icons::apps_are_dark();
        let done = addon_remove_impl(&state, app, &CredentialManager, &id, dark);
        refresh_shell(app);
        let name = done?;
        if let Some(name) = name {
            crate::host::notify(
                app,
                crate::status::Toast::info(tr("addons.style_fallback", &[("name", &name)])),
            );
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn addons_styles(app: AppHandle) -> Result<Vec<StyleChoice>, String> {
    blocking(app, |app| Ok(addons_styles_impl(&app.state::<AppState>()))).await
}

#[tauri::command]
pub async fn addon_style_css(app: AppHandle, id: String) -> Result<StyleCssView, String> {
    blocking(app, move |app| {
        addon_style_css_impl(&app.state::<AppState>(), &id)
    })
    .await
}

/// The page's health check found a style hiding part of the app: Windows 11
/// saved if it was the saved style, every window told, one notice.
#[tauri::command]
pub async fn style_broken(app: AppHandle, id: String) -> Result<(), String> {
    blocking(app, move |app| {
        let name = style_broken_impl(&app.state::<AppState>(), app, &id);
        refresh_shell(app);
        crate::host::notify(
            app,
            crate::status::Toast::info(tr("addons.style_broken", &[("name", &name)])),
        );
        Ok(())
    })
    .await
}

/// The way out of the tray menu: the style back to Windows 11, every window
/// told, the menu following. On a thread of its own.
pub(crate) fn style_reset(app: &AppHandle) {
    let app = app.clone();
    crate::spawn("clipper-app-style-reset", move || {
        if style_reset_impl(&app.state::<AppState>(), &app) {
            app.state::<AppState>().host.republish(&app);
        }
    });
}

#[tauri::command]
pub async fn addon_inspect_file(
    app: AppHandle,
    path: String,
) -> Result<FileInstallPreview, String> {
    blocking(app, move |app| {
        addon_inspect_file_impl(&app.state::<AppState>(), Path::new(&path))
    })
    .await
}

#[tauri::command]
pub async fn addon_install_file(
    app: AppHandle,
    path: String,
    sha256: String,
) -> Result<InstalledItem, String> {
    blocking(app, move |app| {
        let before = theme_now(&app.state::<AppState>());
        let done =
            addon_install_file_impl(&app.state::<AppState>(), app, Path::new(&path), &sha256);
        tell_theme_fallback(app, before);
        refresh_shell(app);
        done
    })
    .await
}

#[tauri::command]
pub async fn addon_theme_tokens(
    app: AppHandle,
    id: String,
    dark: bool,
) -> Result<ThemeTokensView, String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let tokens = addon_theme_tokens_impl(&state, &id, dark);
        // The theme in use is gone (its folder deleted by hand while the
        // app runs): the theme of a first launch now, saved and said.
        if tokens.is_err()
            && let Some(name) = settle_theme(&state, app, crate::icons::apps_are_dark())
        {
            crate::host::notify(app, theme_fallback_toast(&name));
            refresh_shell(app);
        }
        tokens
    })
    .await
}

#[tauri::command]
pub async fn addons_themes(app: AppHandle) -> Result<Vec<ThemeChoice>, String> {
    blocking(app, |app| Ok(addons_themes_impl(&app.state::<AppState>()))).await
}

// Previews (served by the `thumb` protocol).

/// The preview of the add-on installed `id` (`/addon/<id>@<version>`).
pub(crate) fn installed_preview(state: &AppState, id: &str) -> Option<Vec<u8>> {
    let addon = state.addons.get(id)?;
    std::fs::read(addon.dir.join("preview.png")).ok()
}

/// The preview of the add-on of the store `id` at `version`
/// (`/addon-store/<id>@<version>`): kept once read. Blocks while it is
/// read from the store.
pub(crate) fn store_preview(state: &AppState, id: &str, version: &str) -> Option<Vec<u8>> {
    if !clipper_addons::id_ok(id) || version.parse::<Version>().is_err() {
        return None;
    }
    let dir = state.addons_cache.join("previews");
    let file = dir.join(format!("{id}@{version}.png"));
    if let Ok(bytes) = std::fs::read(&file) {
        return Some(bytes);
    }
    let catalogue = cached_catalogue(state)?;
    let entry = catalogue
        .addons
        .iter()
        .find(|e| e.id == id && e.version.to_string() == version)?;
    let source = source_of(lock(&state.config).as_ref().ok());
    let bytes = source
        .read(entry.preview.as_deref()?, MAX_PREVIEW_BYTES)
        .ok()?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, &bytes)) {
        tracing::debug!("preview of {id} not kept: {e}");
    }
    Some(bytes)
}

/// `(id, version)` of `<id>@<version>`.
pub(crate) fn parse_preview_key(key: &str) -> Option<(&str, &str)> {
    let (id, version) = key.split_once('@')?;
    (clipper_addons::id_ok(id) && version.parse::<Version>().is_ok()).then_some((id, version))
}
