//! Commands of the shares: « Partager » (library, editor), the « Partages »
//! panel, the destinations of the share menu, the « Partage » section of
//! the settings (Fireshare, its secrets and its connection test, the ShareX
//! uploaders).
//!
//! Secrets (the Fireshare token and password, the secret fields of the
//! uploaders) are only ever written to the Windows Credential Manager
//! ([`SecretStore`]): what goes back to a window says whether one is saved,
//! never its value, and no error holds one.
//!
//! The uploaders imported are kept, their secrets replaced by placeholders
//! ([`sxcu::split_secrets`]), in `%APPDATA%\Captuwured\uploaders\
//! <name>.sxcu` ([`shares::uploaders_dir`]); catbox.moe is built in and never
//! written there.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clipper_core::config::edit::save_config;
use clipper_core::config::{Config, ShareConfig, load_config};
use clipper_library::{LibraryError, ShareStage};
use clipper_upload::fireshare::{Fireshare, PublicError, ServerInfo};
use clipper_upload::sxcu::{self, Uploader};
use clipper_upload::{Http, UploadError, redact};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::settings::{config_stale, config_unreadable};
use super::{CONFIG_CHANGED, Events, blocking, send, titled};
use crate::i18n::tr;
use crate::shares::batch::{BatchView, ManyRequest};
use crate::shares::{
    self, Destination, FIRESHARE_PASSWORD, FIRESHARE_TOKEN, ShareEnv, ShareItem, ShareRequest,
};
use crate::state::{AppState, lock};
use crate::words;
use crate::youtube::Phase;

/// Most shares `shares_list` answers.
const MAX_LIST: u32 = 500;

/// How long the connection test waits for the server to answer.
const TEST_TIMEOUT: Duration = Duration::from_secs(15);

fn no_link() -> String {
    tr("error.share.no_link", &[])
}
fn read_failed() -> String {
    tr("error.share.read", &[])
}
fn not_cleared() -> String {
    tr("error.share.not_cleared", &[])
}
pub(crate) fn not_saved() -> String {
    tr("error.share.not_saved", &[])
}
fn not_imported() -> String {
    tr("error.share.not_imported", &[])
}
fn not_removed() -> String {
    tr("error.share.not_removed", &[])
}
fn not_read() -> String {
    tr("error.share.sxcu_unusable", &[])
}
fn sxcu_too_big() -> String {
    tr("error.share.sxcu_too_big", &[])
}
fn no_fireshare_url() -> String {
    tr("error.share.no_fireshare_url", &[])
}
fn no_fireshare_token() -> String {
    tr("error.share.no_fireshare_token", &[])
}

/// What `share_start` (and `editor_share`) did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StartKind {
    /// A share was recorded: it goes on in the queue (`share-changed`).
    Queued,
    /// Already shared there: nothing is sent, the link (Discord: the copy)
    /// is on the clipboard again.
    AlreadyDone,
    /// This share is in progress.
    InProgress,
    /// Nothing asked: the « fichier public » warning of the ShareX
    /// uploader `name` is to be accepted first (`share_accept_public`),
    /// then the share asked again.
    NeedsPublicOk,
    /// Nothing asked: « Partager » to the destination of the profile (or
    /// the default one), `name`, which is not configured: the window opens
    /// the share settings.
    NeedsSetup,
}

/// Answer of `share_start` and `editor_share`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShareStartResult {
    pub kind: StartKind,
    /// The share queued or in progress; `null` when already done.
    pub share_id: Option<i64>,
    /// The link put on the clipboard again (`already_done`, not Discord).
    pub url: Option<String>,
    /// The uploader whose warning is to be accepted (`needs_public_ok`), or
    /// the destination to configure (`needs_setup`), as shown.
    pub name: Option<String>,
}

impl From<ShareRequest> for ShareStartResult {
    fn from(request: ShareRequest) -> ShareStartResult {
        match request {
            ShareRequest::Queued(id) => ShareStartResult {
                kind: StartKind::Queued,
                share_id: Some(id),
                url: None,
                name: None,
            },
            ShareRequest::AlreadyDone { url } => ShareStartResult {
                kind: StartKind::AlreadyDone,
                share_id: None,
                url,
                name: None,
            },
            ShareRequest::InProgress(id) => ShareStartResult {
                kind: StartKind::InProgress,
                share_id: Some(id),
                url: None,
                name: None,
            },
            ShareRequest::NeedsPublicOk(name) => ShareStartResult {
                kind: StartKind::NeedsPublicOk,
                share_id: None,
                url: None,
                name: Some(name),
            },
            ShareRequest::NeedsSetup(name) => ShareStartResult {
                kind: StartKind::NeedsSetup,
                share_id: None,
                url: None,
                name: Some(name),
            },
        }
    }
}

/// Answer of `share_start_many`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShareManyResult {
    /// `queued`: the batch is asked; else what `share_start` would say
    /// (`needs_public_ok`, `needs_setup`) and nothing is asked.
    pub kind: StartKind,
    /// The batch, whose end `share-batch-done` tells.
    pub batch: Option<u64>,
    /// How many shares it has.
    pub count: u32,
    /// As in [`ShareStartResult`].
    pub name: Option<String>,
}

impl From<ManyRequest> for ShareManyResult {
    fn from(request: ManyRequest) -> ShareManyResult {
        match request {
            ManyRequest::Started { batch, count } => ShareManyResult {
                kind: StartKind::Queued,
                batch: Some(batch),
                count,
                name: None,
            },
            ManyRequest::Answer(answer) => {
                let answer = ShareStartResult::from(answer);
                ShareManyResult {
                    kind: answer.kind,
                    batch: None,
                    count: 0,
                    name: answer.name,
                }
            }
        }
    }
}

/// A destination of the share menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DestinationView {
    /// `fireshare`, `discord`, `youtube` or `sxcu:<name>`.
    pub id: String,
    pub label: String,
    /// Usable now: Fireshare has its address and token, an uploader its
    /// secrets.
    pub configured: bool,
    /// The media asked about is already shared there (the menu offers its
    /// link again).
    pub done: bool,
    /// A ShareX uploader whose « fichier public » warning is to be accepted
    /// first (`share_accept_public`).
    pub needs_public_ok: bool,
}

/// An uploader imported, as the settings show it: never a secret value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UploaderView {
    pub name: String,
    /// Where it sends, without its query.
    pub url: String,
    /// The names of its secret fields (`share_set_secret` with
    /// `uploader/<name>/<field>`), never their values.
    pub secrets: Vec<String>,
    /// Those of `secrets` saved in the Credential Manager now (names only).
    pub secrets_saved: Vec<String>,
    /// The name of the add-on it comes from (removed from Add-ons, not
    /// here); `None`: imported by hand.
    pub addon: Option<String>,
}

/// What importing a `.sxcu` would do (`share_preview_sxcu`), read without
/// writing anything: never a secret value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SxcuPreview {
    pub name: String,
    /// Where it sends: scheme and host only (`https://host[:port]`).
    pub host: String,
    /// `POST` or `PUT`.
    pub method: String,
    /// `multipart` or `binary`.
    pub body: &'static str,
    /// The names of the secret fields its import would save.
    pub secrets: Vec<String>,
    /// Named like the built-in catbox.moe: the import is refused.
    pub builtin: bool,
    /// An uploader of that name is imported already: the import replaces it.
    pub replaces: bool,
}

/// What the « Partage » section of the settings shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShareSettingsView {
    pub config: ShareConfig,
    /// Saved, yes or no: the values never leave the Credential Manager.
    pub fireshare_token_set: bool,
    pub fireshare_password_set: bool,
    /// The uploaders imported, by name (catbox.moe, built in, is not one).
    pub uploaders: Vec<UploaderView>,
}

/// What the check of the Fireshare token found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum TokenCheck {
    Ok {
        /// Owner of the token.
        username: String,
        /// The server takes screenshots.
        images_enabled: bool,
    },
    /// In the language in use, an English detail may follow.
    Error { message: String },
}

/// What the check of the Fireshare account found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginCheck {
    Ok,
    /// The account asks for two-factor authentication: videos stay private.
    Mfa,
    /// Account or password refused.
    Bad,
    /// No account, password or address: not checked.
    Skipped,
    Error,
}

/// Answer of `share_test_fireshare`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FireshareTest {
    pub token: TokenCheck,
    pub login: LoginCheck,
    /// Why the login is not `ok` (in the language in use), when it was checked.
    pub message: Option<String>,
}

/// Where the secrets are kept: the Windows Credential Manager
/// ([`CredentialManager`]), or a fake in the tests. Errors name the key,
/// never the value.
pub(crate) trait SecretStore {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str) -> Result<(), String>;
    fn delete(&self, key: &str) -> Result<(), String>;

    fn has(&self, key: &str) -> bool {
        self.get(key).is_some_and(|value| !value.is_empty())
    }
}

/// [`clipper_upload::secrets`].
pub(crate) struct CredentialManager;

impl SecretStore for CredentialManager {
    fn get(&self, key: &str) -> Option<String> {
        match clipper_upload::secrets::get(key) {
            Ok(value) => value,
            Err(e) => {
                tracing::warn!("secret {key} not read: {e}");
                None
            }
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        clipper_upload::secrets::set(key, value).map_err(|e| words::secret(&e))
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        clipper_upload::secrets::delete(key).map_err(|e| words::secret(&e))
    }
}

/// The requests of the connection test: Fireshare over HTTP
/// ([`HttpProbe`]), or a fake in the tests.
pub(crate) trait FireshareProbe {
    fn check(&self, url: &str, token: &str) -> Result<ServerInfo, UploadError>;
    fn login(&self, url: &str, user: &str, password: &str) -> Result<(), PublicError>;
}

/// The real requests.
pub(crate) struct HttpProbe;

impl FireshareProbe for HttpProbe {
    fn check(&self, url: &str, token: &str) -> Result<ServerInfo, UploadError> {
        Fireshare::new(url, token.to_owned())?.check(&Http::new(TEST_TIMEOUT))
    }

    fn login(&self, url: &str, user: &str, password: &str) -> Result<(), PublicError> {
        // A client of its own: the session ends with this call.
        Fireshare::new(url, String::new())
            .map_err(PublicError::Other)?
            .login(&Http::new(TEST_TIMEOUT), user, password)
    }
}

/// The key of the secret `field` of the uploader `name`.
fn uploader_key(name: &str, field: &str) -> String {
    format!("uploader/{name}/{field}")
}

/// Whether `name` is the built-in catbox.moe (case ignored: a file
/// `Catbox.moe.sxcu` would be taken for it).
fn is_builtin(name: &str) -> bool {
    name.eq_ignore_ascii_case(&sxcu::catbox().name)
}

/// `name` is a valid name of an uploader: one `sxcu:<name>` reads.
fn check_uploader_name(name: &str) -> Result<(), String> {
    match Destination::parse(&format!("sxcu:{name}")) {
        Some(Destination::Sxcu(_)) => Ok(()),
        _ => Err(tr("error.share.invalid_uploader_name", &[("name", &name)])),
    }
}

/// The file of the uploader `name`.
fn uploader_file(state: &AppState, name: &str) -> PathBuf {
    shares::uploaders_dir(&state.paths).join(format!("{name}.sxcu"))
}

/// Reads the `.sxcu` file `file`: its size first (never more than
/// [`sxcu::MAX_SXCU_BYTES`] read into memory), then its content. The
/// error holds no secret.
fn read_sxcu(file: &Path) -> Result<Uploader, String> {
    let unreadable = |e: std::io::Error| titled(&tr("error.share.sxcu_unreadable", &[]), e);
    let size = std::fs::metadata(file).map_err(unreadable)?.len();
    if size > sxcu::MAX_SXCU_BYTES as u64 {
        return Err(sxcu_too_big());
    }
    let text = std::fs::read_to_string(file).map_err(unreadable)?;
    sxcu::parse_sxcu(&text).map_err(|e| words::sxcu(&e))
}

/// The names of the secret fields of `uploader` (its `{secret:<field>}`
/// placeholders), in order, each once.
fn secret_fields(uploader: &Uploader) -> Vec<String> {
    let fields = RefCell::new(Vec::<String>::new());
    let _ = sxcu::fill_secrets(uploader, &|field| {
        let mut fields = fields.borrow_mut();
        if !fields.iter().any(|known| known == field) {
            fields.push(field.to_owned());
        }
        Some(String::new())
    });
    fields.into_inner()
}

fn uploader_view(
    name: &str,
    uploader: &Uploader,
    addon: Option<&str>,
    secrets: &dyn SecretStore,
) -> UploaderView {
    let url = uploader.url.split(['?', '#']).next().unwrap_or_default();
    let fields = secret_fields(uploader);
    let secrets_saved = fields
        .iter()
        .filter(|field| secrets.has(&uploader_key(name, field)))
        .cloned()
        .collect();
    UploaderView {
        name: name.to_owned(),
        url: url.to_owned(),
        secrets: fields,
        secrets_saved,
        addon: addon.map(str::to_owned),
    }
}

/// `https://host[:port]` of `url`: no user info, path, query or fragment.
fn url_host(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if scheme.is_empty() {
        host.to_owned()
    } else {
        format!("{}://{host}", scheme.to_ascii_lowercase())
    }
}

/// An uploader the app knows besides catbox.moe: its name, itself, and the
/// name of the add-on it comes from (`None`: imported by hand).
type SavedUploader = (String, Uploader, Option<String>);

/// The uploaders imported by hand and those of the sharing add-ons, by
/// name. One imported by hand hides an add-on one of the same name
/// (logged); a file that cannot be read is left out (logged).
fn saved_uploaders(state: &AppState) -> Vec<SavedUploader> {
    let mut found: Vec<SavedUploader> = hand_uploaders(state)
        .into_iter()
        .map(|(name, uploader)| (name, uploader, None))
        .collect();
    for (name, file, addon) in crate::addons::addon_uploader_files(&state.addons) {
        if check_uploader_name(&name).is_err() || is_builtin(&name) {
            tracing::warn!("add-on {addon}: uploader {name} left out (not a valid name)");
            continue;
        }
        if found
            .iter()
            .any(|(known, _, _)| known.eq_ignore_ascii_case(&name))
        {
            tracing::info!("add-on {addon}: uploader {name} hidden by the one imported by hand");
            continue;
        }
        match read_sxcu(&file) {
            Ok(uploader) => found.push((name, uploader, Some(addon))),
            Err(e) => tracing::warn!("{} left out: {e}", file.display()),
        }
    }
    found.sort_by_key(|(name, _, _)| name.to_lowercase());
    found
}

/// The uploaders imported by hand, by name (that of their file); a file
/// that cannot be read is left out (logged).
fn hand_uploaders(state: &AppState) -> Vec<(String, Uploader)> {
    let dir = shares::uploaders_dir(&state.paths);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut found: Vec<(String, Uploader)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("sxcu"))
        })
        .filter_map(|path| {
            let name = path.file_stem()?.to_string_lossy().into_owned();
            if check_uploader_name(&name).is_err() || is_builtin(&name) {
                return None;
            }
            match read_sxcu(&path) {
                Ok(uploader) => Some((name, uploader)),
                Err(e) => {
                    tracing::warn!("{} left out: {e}", path.display());
                    None
                }
            }
        })
        .collect();
    found.sort_by_key(|(name, _)| name.to_lowercase());
    found
}

/// The uploader imported by hand as `name`, if any.
fn hand_uploader(state: &AppState, name: &str) -> Option<Uploader> {
    if check_uploader_name(name).is_err() || is_builtin(name) {
        return None;
    }
    read_sxcu(&uploader_file(state, name)).ok()
}

/// The uploader `name`, imported by hand or else of a sharing add-on.
fn saved_uploader(state: &AppState, name: &str) -> Option<Uploader> {
    hand_uploader(state, name).or_else(|| {
        if check_uploader_name(name).is_err() || is_builtin(name) {
            return None;
        }
        read_sxcu(&crate::addons::addon_uploader(&state.addons, name)?).ok()
    })
}

pub(crate) fn config_of(state: &AppState) -> Result<Config, String> {
    lock(&state.config).clone().map_err(|_| config_unreadable())
}

/// « Partager » of the library: the media `id` to `destination` (`None`:
/// that of its profile), by hand. `public`: Fireshare, the video made
/// public or left private whatever its profile says (`None`: as it says).
pub(crate) fn share_start_impl(
    env: &dyn ShareEnv,
    id: i64,
    destination: Option<&str>,
    public: Option<bool>,
) -> Result<ShareStartResult, String> {
    env.app_state()
        .shares
        .request(env, id, destination, true, false, public)
        .map(ShareStartResult::from)
}

/// « Partager (n) » of the library: the media `ids` to `destination`
/// (`None`: that of the profile of each), by hand, as one batch.
pub(crate) fn share_start_many_impl(
    env: &dyn ShareEnv,
    ids: &[i64],
    destination: Option<&str>,
    public: Option<bool>,
) -> Result<ShareManyResult, String> {
    env.app_state()
        .shares
        .request_many(env, ids, destination, public)
        .map(ShareManyResult::from)
}

/// « Partager » of the editor: its export `copy_id`, as it is when it
/// fits, to the destination of its profile, public or not as it says.
pub(crate) fn editor_share_impl(
    env: &dyn ShareEnv,
    copy_id: i64,
) -> Result<ShareStartResult, String> {
    env.app_state()
        .shares
        .request(env, copy_id, None, true, true, None)
        .map(ShareStartResult::from)
}

/// The `limit` shares last changed, most recent first.
pub(crate) fn shares_list_impl(state: &AppState, limit: u32) -> Result<Vec<ShareItem>, String> {
    let found = state
        .with_library(|library| -> Result<_, LibraryError> {
            let mut found = Vec::new();
            for share in library.recent_shares(limit.min(MAX_LIST))? {
                match library.get(share.media_id) {
                    Ok(media) => found.push((share, media)),
                    // Deleted with its media meanwhile.
                    Err(LibraryError::NotFound(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(found)
        })?
        .map_err(|e| titled(&read_failed(), e))?;
    // The library released: the queue says which wait for the game.
    Ok(found
        .iter()
        .map(|(share, media)| state.shares.item(share, media))
        .collect())
}

/// Which shares `shares_clear` deletes from the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareClear {
    /// « Effacer l'historique »: every share that is not open.
    History,
    /// « Retirer les indisponibles »: failed or cancelled, or whose media
    /// file is gone.
    Unavailable,
}

/// Deletes from the list the shares `which` says (never an open one: those
/// go on), and what is left of their temporary copies. The media keep their
/// share state (`upload_status`, `share_url`): the link stays online. Tells
/// the ids deleted (`shares-cleared`) and returns them.
pub(crate) fn shares_clear_impl(
    state: &AppState,
    events: &dyn Events,
    which: ShareClear,
) -> Result<Vec<i64>, String> {
    let (root, found) = state
        .with_library(|library| -> Result<_, LibraryError> {
            let mut found = Vec::new();
            for share in library.recent_shares(u32::MAX)? {
                if share.stage.is_open() {
                    continue;
                }
                match library.get(share.media_id) {
                    Ok(media) => found.push((share, media.path)),
                    Err(LibraryError::NotFound(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            Ok((library.root().to_path_buf(), found))
        })?
        .map_err(|e| titled(&read_failed(), e))?;
    // The library released: the files are looked at without its lock.
    let mut gone = GoneFiles::new(root);
    let chosen: Vec<_> = found
        .into_iter()
        .filter(|(share, path)| match which {
            ShareClear::History => true,
            ShareClear::Unavailable => {
                matches!(share.stage, ShareStage::Failed | ShareStage::Cancelled)
                    || gone.is_gone(path)
            }
        })
        .map(|(share, _)| share)
        .collect();
    if chosen.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<i64> = chosen.iter().map(|share| share.id).collect();
    // A share reopened meanwhile is kept by `delete_shares`: the ids still
    // there after it are not told.
    let deleted = state
        .with_library(|library| -> Result<_, LibraryError> {
            library.delete_shares(&ids)?;
            Ok(ids
                .iter()
                .copied()
                .filter(|id| matches!(library.share(*id), Err(LibraryError::NotFound(_))))
                .collect::<Vec<i64>>())
        })?
        .map_err(|e| titled(&not_cleared(), e))?;
    for share in chosen.iter().filter(|share| deleted.contains(&share.id)) {
        state.shares.forget_copy_of(share);
    }
    tracing::info!("{} shares cleared ({which:?})", deleted.len());
    if !deleted.is_empty() {
        send(
            events,
            shares::SHARES_CLEARED,
            &serde_json::json!({ "ids": deleted }),
        );
    }
    Ok(deleted)
}

/// What [`GoneFiles`] asks the disk: the real one ([`RealDisk`]), or a fake
/// in the tests.
trait Disk {
    fn exists(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
    /// [`clipper_library::volume_offline`].
    fn volume_offline(&self, path: &Path) -> bool;
}

struct RealDisk;

impl Disk for RealDisk {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn volume_offline(&self, path: &Path) -> bool {
        clipper_library::volume_offline(path)
    }
}

/// Whether the files of media are gone, as the library rescan tells it: a
/// file that cannot be reached is not gone. Under the library root while
/// the root is not there (unplugged disk, share away), or on a drive or a
/// share that cannot be reached now: nothing says the file is gone.
struct GoneFiles<'a> {
    disk: &'a dyn Disk,
    root: PathBuf,
    root_reached: bool,
    /// Whether each drive or share (the first component of the paths)
    /// cannot be reached, asked once: a share that is away answers slowly.
    offline: HashMap<String, bool>,
}

impl GoneFiles<'static> {
    fn new(root: PathBuf) -> Self {
        GoneFiles::with_disk(root, &RealDisk)
    }
}

impl<'a> GoneFiles<'a> {
    fn with_disk(root: PathBuf, disk: &'a dyn Disk) -> Self {
        let root_reached = disk.is_dir(&root);
        Self {
            disk,
            root,
            root_reached,
            offline: HashMap::new(),
        }
    }

    /// The root or the volume first (asked once each), then the file: the
    /// files of a NAS that is away are never looked at one by one.
    fn is_gone(&mut self, path: &Path) -> bool {
        if under_ignoring_case(path, &self.root) {
            // The root there, its volume is too.
            return self.root_reached && !self.disk.exists(path);
        }
        if let Some(volume) = path.components().next() {
            let disk = self.disk;
            let key = volume.as_os_str().to_string_lossy().to_lowercase();
            let offline = *self
                .offline
                .entry(key)
                .or_insert_with(|| disk.volume_offline(path));
            if offline {
                return false;
            }
        }
        !self.disk.exists(path)
    }
}

/// Whether `path` is `root` or under it, case ignored as Windows ignores it.
fn under_ignoring_case(path: &Path, root: &Path) -> bool {
    let mut path = path.components();
    root.components().all(|part| {
        path.next().is_some_and(|other| {
            part.as_os_str()
                .to_string_lossy()
                .to_lowercase()
                .eq(&other.as_os_str().to_string_lossy().to_lowercase())
        })
    })
}

/// « Copier le lien »: the link of the media `id` (its last share done
/// with a link), put on the clipboard and returned.
pub(crate) fn share_copy_link_impl(env: &dyn ShareEnv, id: i64) -> Result<String, String> {
    let found = env
        .app_state()
        .with_library(|library| -> Result<_, LibraryError> {
            let item = library.get(id)?;
            let shared = library
                .shares_of(id)?
                .into_iter()
                .filter(|share| share.stage == ShareStage::Done)
                .max_by_key(|share| share.updated_ms)
                .and_then(|share| share.url);
            Ok(shared.or(item.share_url))
        })?;
    let url = match found {
        Ok(Some(url)) => url,
        Ok(None) => return Err(no_link()),
        Err(LibraryError::NotFound(_)) => {
            return Err(tr("error.media_gone", &[]));
        }
        Err(e) => return Err(titled(&read_failed(), e)),
    };
    env.clipboard_text(&url).map_err(|e| e.message())?;
    Ok(url)
}

/// The destinations of the share menu: Fireshare, Discord, YouTube (when
/// the app has it), catbox.moe, then the uploaders imported. With `id`:
/// whether that media is already shared to each.
pub(crate) fn share_destinations_impl(
    state: &AppState,
    secrets: &dyn SecretStore,
    id: Option<i64>,
) -> Result<Vec<DestinationView>, String> {
    let config = config_of(state)?;
    let done: Vec<String> = match id {
        Some(id) => state
            .with_library(|library| library.shares_of(id))?
            .map_err(|e| titled(&read_failed(), e))?
            .into_iter()
            .filter(|share| share.stage == ShareStage::Done)
            .map(|share| share.destination)
            .collect(),
        None => Vec::new(),
    };
    let view = |id: String, configured: bool| {
        let needs_public_ok = match Destination::parse(&id) {
            Some(Destination::Sxcu(name)) => !config.share.public_ok.contains(&name),
            _ => false,
        };
        DestinationView {
            label: shares::destination_label(&id),
            configured,
            done: done.contains(&id),
            needs_public_ok,
            id,
        }
    };
    let fireshare = config
        .share
        .fireshare_url
        .as_deref()
        .is_some_and(|url| !url.trim().is_empty())
        && secrets.has(FIRESHARE_TOKEN);
    let mut list = vec![
        view("fireshare".into(), fireshare),
        view("discord".into(), true),
    ];
    if state.youtube.phase() != Phase::Absent {
        list.push(view(shares::YOUTUBE.into(), state.youtube.connected()));
    }
    list.push(view(format!("sxcu:{}", sxcu::catbox().name), true));
    for (name, uploader, _) in saved_uploaders(state) {
        let configured = secret_fields(&uploader)
            .iter()
            .all(|field| secrets.has(&uploader_key(&name, field)));
        list.push(view(format!("sxcu:{name}"), configured));
    }
    Ok(list)
}

/// The « Partage » section of the settings.
pub(crate) fn share_settings_impl(
    state: &AppState,
    secrets: &dyn SecretStore,
) -> Result<ShareSettingsView, String> {
    Ok(ShareSettingsView {
        config: config_of(state)?.share,
        fireshare_token_set: secrets.has(FIRESHARE_TOKEN),
        fireshare_password_set: secrets.has(FIRESHARE_PASSWORD),
        uploaders: saved_uploaders(state)
            .iter()
            .map(|(name, uploader, addon)| uploader_view(name, uploader, addon.as_deref(), secrets))
            .collect(),
    })
}

/// Saves (`Some`, not empty) or forgets (`None` or empty) the secret `key`:
/// `fireshare/token`, `fireshare/password`, or `uploader/<name>/<field>` of
/// an uploader imported and one of its secret fields. Any other key is
/// refused. Written to the Credential Manager only.
pub(crate) fn share_set_secret_impl(
    state: &AppState,
    secrets: &dyn SecretStore,
    key: &str,
    value: Option<&str>,
) -> Result<(), String> {
    let known = match key {
        FIRESHARE_TOKEN | FIRESHARE_PASSWORD => true,
        other => other
            .strip_prefix("uploader/")
            .and_then(|rest| rest.split_once('/'))
            .and_then(|(name, field)| {
                let uploader = saved_uploader(state, name)?;
                Some(secret_fields(&uploader).iter().any(|known| known == field))
            })
            .unwrap_or(false),
    };
    if !known {
        return Err(tr("error.share.unknown_secret", &[("key", &key)]));
    }
    match value.filter(|value| !value.is_empty()) {
        Some(value) => secrets.set(key, value),
        None => secrets.delete(key),
    }
    .map_err(|e| titled(&not_saved(), e))
}

/// The connection test of the settings: the token (`GET
/// /api/upload/token`), then the account, when there is one with its
/// password. A token that shows the server takes images lets the
/// screenshots go there on their own again.
pub(crate) fn share_test_fireshare_impl(
    state: &AppState,
    secrets: &dyn SecretStore,
    probe: &dyn FireshareProbe,
) -> Result<FireshareTest, String> {
    let share = config_of(state)?.share;
    let url = share.fireshare_url.filter(|url| !url.trim().is_empty());
    let token = secrets.get(FIRESHARE_TOKEN).filter(|t| !t.is_empty());
    let password = secrets.get(FIRESHARE_PASSWORD).filter(|p| !p.is_empty());
    let mut known = Vec::new();
    for value in [&token, &password].into_iter().flatten() {
        known.push(("secret".to_owned(), value.clone()));
    }
    let scrub = |text: String| redact(&text, &known);

    let token_check = match (&url, &token) {
        (None, _) => TokenCheck::Error {
            message: no_fireshare_url(),
        },
        (Some(_), None) => TokenCheck::Error {
            message: no_fireshare_token(),
        },
        (Some(url), Some(token)) => match probe.check(url, token) {
            Ok(info) => {
                if info.images_enabled {
                    state.shares.set_images_refused(false);
                }
                TokenCheck::Ok {
                    username: info.username,
                    images_enabled: info.images_enabled,
                }
            }
            Err(e) => TokenCheck::Error {
                message: scrub(words::upload_message(&e)),
            },
        },
    };
    let user = share.fireshare_user.filter(|user| !user.trim().is_empty());
    let (login, message) = match (&url, user, &password) {
        (Some(url), Some(user), Some(password)) => match probe.login(url, &user, password) {
            Ok(()) => (LoginCheck::Ok, None),
            Err(e) => {
                let check = match e {
                    PublicError::Mfa => LoginCheck::Mfa,
                    PublicError::BadLogin => LoginCheck::Bad,
                    PublicError::Other(_) => LoginCheck::Error,
                };
                (check, Some(scrub(words::public(&e))))
            }
        },
        _ => (LoginCheck::Skipped, None),
    };
    Ok(FireshareTest {
        token: token_check,
        login,
        message,
    })
}

/// Imports the ShareX uploader of the `.sxcu` file `path`: read (64 KiB
/// at most, checked before it is read), its secrets saved in the
/// Credential Manager, the file kept without them. An uploader imported
/// under the same name is replaced: its new secrets and its file are
/// written first, then the old secret fields it no longer has are deleted;
/// an import that fails leaves the old one as it was. The « fichier
/// public » warning accepted for that name is forgotten
/// ([`forget_public_ok`]): asked again before the next share by hand.
/// catbox.moe is built in: its name is refused.
pub(crate) fn share_import_sxcu_impl(
    state: &AppState,
    events: &dyn Events,
    secrets: &dyn SecretStore,
    path: &Path,
) -> Result<UploaderView, String> {
    let uploader = read_sxcu(path).map_err(|e| titled(&not_imported(), e))?;
    let name = uploader.name.clone();
    if is_builtin(&name) {
        return Err(titled(
            &not_imported(),
            tr("error.share.builtin_import", &[("name", &name)]),
        ));
    }
    check_uploader_name(&name).map_err(|e| titled(&not_imported(), e))?;
    let (public, values) = sxcu::split_secrets(&uploader);
    let file = uploader_file(state, &name);
    let old_fields = hand_uploader(state, &name)
        .map(|old| secret_fields(&old))
        .unwrap_or_default();
    forget_public_ok(state, events, &name).map_err(|e| titled(&not_imported(), e))?;

    // The new secrets, each with the value it replaces: put back if the
    // import does not go through.
    let mut replaced: Vec<(String, Option<String>)> = Vec::new();
    for (field, value) in &values {
        let key = uploader_key(&name, field);
        let before = secrets.get(&key);
        if let Err(e) = secrets.set(&key, value) {
            put_back(secrets, &replaced);
            return Err(titled(&not_imported(), e));
        }
        replaced.push((key, before));
    }
    // Written beside it, then put in its place: the old file stays whole
    // until the new one is.
    let partial = file.with_extension("sxcu.part");
    let written = std::fs::create_dir_all(shares::uploaders_dir(&state.paths))
        .and_then(|()| std::fs::write(&partial, sxcu::to_sxcu(&public)))
        .and_then(|()| std::fs::rename(&partial, &file));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&partial);
        put_back(secrets, &replaced);
        return Err(titled(&not_imported(), e));
    }
    // The secrets of the old one that the new one has not.
    for field in old_fields
        .iter()
        .filter(|field| !values.iter().any(|(new, _)| new == *field))
    {
        if let Err(e) = secrets.delete(&uploader_key(&name, field)) {
            tracing::warn!("old secret of {name} not deleted: {e}");
        }
    }
    tracing::info!("uploader {name} imported ({} secrets)", values.len());
    Ok(uploader_view(&name, &public, None, secrets))
}

/// What importing the `.sxcu` file `path` would do, read as the import
/// reads it (size first, then its content, its secrets split off) and
/// nothing written. Only names leave: never a secret value, not in an
/// error either. An invalid name is refused as the import refuses it.
pub(crate) fn share_preview_sxcu_impl(
    state: &AppState,
    path: &Path,
) -> Result<SxcuPreview, String> {
    let uploader = read_sxcu(path).map_err(|e| titled(&not_read(), e))?;
    let name = uploader.name.clone();
    let builtin = is_builtin(&name);
    if !builtin {
        check_uploader_name(&name).map_err(|e| titled(&not_imported(), e))?;
    }
    let (public, _values) = sxcu::split_secrets(&uploader);
    Ok(SxcuPreview {
        host: url_host(&public.url),
        method: public.method.clone(),
        body: match public.body {
            sxcu::SxcuBody::Multipart { .. } => "multipart",
            sxcu::SxcuBody::Binary => "binary",
        },
        secrets: secret_fields(&public),
        builtin,
        replaces: !builtin && hand_uploader(state, &name).is_some(),
        name,
    })
}

/// Puts back the secrets `replaced` (key, value before: `None`, there was
/// none) of an import that did not go through. Logged by key only.
fn put_back(secrets: &dyn SecretStore, replaced: &[(String, Option<String>)]) {
    for (key, before) in replaced {
        let restored = match before {
            Some(value) => secrets.set(key, value),
            None => secrets.delete(key),
        };
        if let Err(e) = restored {
            tracing::warn!("secret {key} not put back: {e}");
        }
    }
}

/// Forgets that the « fichier public » warning of the uploader `name` was
/// accepted (`[share] public_ok`, the case of its name ignored, as Windows
/// ignores it in its file name): an uploader removed or replaced is a new
/// host, asked again. Written as [`share_accept_public_impl`] writes:
/// under `saving`, never over a `config.toml` changed by hand
/// (`config_stale`), then `config-changed`. Nothing to forget: nothing
/// written.
fn forget_public_ok(state: &AppState, events: &dyn Events, name: &str) -> Result<(), String> {
    let _saving = lock(&state.saving);
    let mut config = config_of(state)?;
    let accepted = |known: &String| known.eq_ignore_ascii_case(name);
    if !config.share.public_ok.iter().any(accepted) {
        return Ok(());
    }
    if load_config(&state.paths).ok().as_ref() != Some(&config) {
        return Err(config_stale());
    }
    config.share.public_ok.retain(|known| !accepted(known));
    save_config(&state.paths, &config).map_err(|e| titled(&not_saved(), e))?;
    *lock(&state.config) = Ok(config.clone());
    send(events, CONFIG_CHANGED, &config);
    tracing::info!("public warning of {name} forgotten");
    Ok(())
}

/// Removes the uploader imported as `name`: the « fichier public »
/// warning accepted for it ([`forget_public_ok`]), its secrets, then its
/// file.
pub(crate) fn share_remove_uploader_impl(
    state: &AppState,
    events: &dyn Events,
    secrets: &dyn SecretStore,
    name: &str,
) -> Result<(), String> {
    if is_builtin(name) {
        return Err(titled(
            &not_removed(),
            tr("error.share.builtin_remove", &[("name", &name)]),
        ));
    }
    let uploader = hand_uploader(state, name).ok_or_else(|| {
        let why = if crate::addons::addon_uploader(&state.addons, name).is_some() {
            tr("error.share.addon_uploader", &[("name", &name)])
        } else {
            tr("error.share.not_an_import", &[("name", &name)])
        };
        titled(&not_removed(), why)
    })?;
    forget_public_ok(state, events, name).map_err(|e| titled(&not_removed(), e))?;
    for field in secret_fields(&uploader) {
        secrets
            .delete(&uploader_key(name, &field))
            .map_err(|e| titled(&not_removed(), e))?;
    }
    std::fs::remove_file(uploader_file(state, name)).map_err(|e| titled(&not_removed(), e))?;
    tracing::info!("uploader {name} removed");
    Ok(())
}

/// Forgets what the app kept for the uploader `name` of a sharing add-on
/// about to be removed (its `.sxcu` is `file`): its « fichier public »
/// warning and its secrets. Nothing when one imported by hand has that
/// name: the add-on one was hidden, the kept values are the hand one's.
pub(crate) fn forget_addon_uploader(
    state: &AppState,
    events: &dyn Events,
    secrets: &dyn SecretStore,
    name: &str,
    file: &Path,
) -> Result<(), String> {
    if hand_uploader(state, name).is_some() {
        return Ok(());
    }
    // Read first: a damaged file does not keep the add-on from going (its
    // secrets, whose names only the file gives, stay in the Credential
    // Manager, unused).
    match read_sxcu(file) {
        Ok(uploader) => {
            for field in secret_fields(&uploader) {
                secrets.delete(&uploader_key(name, &field))?;
            }
        }
        Err(e) => tracing::warn!("uploader {name}: secrets not forgotten, its file is unreadable: {e}"),
    }
    forget_public_ok(state, events, name)
}

/// The « fichier public » warning of the uploader `name` is accepted:
/// added to `[share] public_ok` and written to `config.toml`
/// (`config-changed`). Holds `saving`, as a save of the settings.
pub(crate) fn share_accept_public_impl(
    state: &AppState,
    events: &dyn Events,
    name: &str,
) -> Result<(), String> {
    if !is_builtin(name) && saved_uploader(state, name).is_none() {
        return Err(tr("error.share.not_configured", &[("name", &name)]));
    }
    let name = if is_builtin(name) {
        sxcu::catbox().name
    } else {
        name.to_owned()
    };
    let _saving = lock(&state.saving);
    let mut config = config_of(state)?;
    if config.share.public_ok.contains(&name) {
        return Ok(());
    }
    if load_config(&state.paths).ok().as_ref() != Some(&config) {
        return Err(config_stale());
    }
    config.share.public_ok.push(name);
    save_config(&state.paths, &config).map_err(|e| titled(&not_saved(), e))?;
    *lock(&state.config) = Ok(config.clone());
    send(events, CONFIG_CHANGED, &config);
    Ok(())
}

#[tauri::command]
pub async fn share_start(
    app: AppHandle,
    id: i64,
    destination: Option<String>,
    public: Option<bool>,
) -> Result<ShareStartResult, String> {
    blocking(app, move |app| {
        share_start_impl(app, id, destination.as_deref(), public)
    })
    .await
}

#[tauri::command]
pub async fn share_start_many(
    app: AppHandle,
    ids: Vec<i64>,
    destination: Option<String>,
    public: Option<bool>,
) -> Result<ShareManyResult, String> {
    blocking(app, move |app| {
        share_start_many_impl(app, &ids, destination.as_deref(), public)
    })
    .await
}

#[tauri::command]
pub async fn share_batch_copy_next(app: AppHandle, batch: u64) -> Result<BatchView, String> {
    blocking(app, move |app| {
        app.state::<AppState>().shares.batch_copy_next(app, batch)
    })
    .await
}

#[tauri::command]
pub async fn share_batch_album(app: AppHandle, batch: u64) -> Result<String, String> {
    blocking(app, move |app| {
        app.state::<AppState>().shares.batch_album(app, batch)
    })
    .await
}

#[tauri::command]
pub async fn editor_share(app: AppHandle, copy_id: i64) -> Result<ShareStartResult, String> {
    blocking(app, move |app| editor_share_impl(app, copy_id)).await
}

#[tauri::command]
pub async fn share_cancel(app: AppHandle, share_id: i64) -> Result<(), String> {
    blocking(app, move |app| {
        app.state::<AppState>().shares.cancel(share_id);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn share_retry(app: AppHandle, share_id: i64) -> Result<(), String> {
    blocking(app, move |app| {
        app.state::<AppState>().shares.retry(share_id)
    })
    .await
}

#[tauri::command]
pub async fn shares_list(app: AppHandle, limit: u32) -> Result<Vec<ShareItem>, String> {
    blocking(app, move |app| {
        shares_list_impl(&app.state::<AppState>(), limit)
    })
    .await
}

#[tauri::command]
pub async fn shares_clear(app: AppHandle, which: ShareClear) -> Result<Vec<i64>, String> {
    blocking(app, move |app| {
        shares_clear_impl(&app.state::<AppState>(), app, which)
    })
    .await
}

#[tauri::command]
pub async fn share_copy_link(app: AppHandle, id: i64) -> Result<String, String> {
    blocking(app, move |app| share_copy_link_impl(app, id)).await
}

#[tauri::command]
pub async fn share_destinations(
    app: AppHandle,
    id: Option<i64>,
) -> Result<Vec<DestinationView>, String> {
    blocking(app, move |app| {
        share_destinations_impl(&app.state::<AppState>(), &CredentialManager, id)
    })
    .await
}

#[tauri::command]
pub async fn share_settings(app: AppHandle) -> Result<ShareSettingsView, String> {
    blocking(app, |app| {
        share_settings_impl(&app.state::<AppState>(), &CredentialManager)
    })
    .await
}

#[tauri::command]
pub async fn share_set_secret(
    app: AppHandle,
    key: String,
    value: Option<String>,
) -> Result<(), String> {
    blocking(app, move |app| {
        share_set_secret_impl(
            &app.state::<AppState>(),
            &CredentialManager,
            &key,
            value.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn share_test_fireshare(app: AppHandle) -> Result<FireshareTest, String> {
    blocking(app, |app| {
        share_test_fireshare_impl(&app.state::<AppState>(), &CredentialManager, &HttpProbe)
    })
    .await
}

#[tauri::command]
pub async fn share_import_sxcu(app: AppHandle, path: String) -> Result<UploaderView, String> {
    blocking(app, move |app| {
        share_import_sxcu_impl(
            &app.state::<AppState>(),
            app,
            &CredentialManager,
            Path::new(&path),
        )
    })
    .await
}

#[tauri::command]
pub async fn share_preview_sxcu(app: AppHandle, path: String) -> Result<SxcuPreview, String> {
    blocking(app, move |app| {
        share_preview_sxcu_impl(&app.state::<AppState>(), Path::new(&path))
    })
    .await
}

#[tauri::command]
pub async fn share_remove_uploader(app: AppHandle, name: String) -> Result<(), String> {
    blocking(app, move |app| {
        share_remove_uploader_impl(&app.state::<AppState>(), app, &CredentialManager, &name)
    })
    .await
}

#[tauri::command]
pub async fn share_accept_public(app: AppHandle, name: String) -> Result<(), String> {
    blocking(app, move |app| {
        share_accept_public_impl(&app.state::<AppState>(), app, &name)
    })
    .await
}

#[cfg(test)]
mod tests;
