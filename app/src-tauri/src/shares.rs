//! The shares of the app ([`ShareQueue`]): what turns « Partager » into a
//! copy, an upload, a link on the clipboard and a notification.
//!
//! A share is a row of the library ([`clipper_library::Share`]): it
//! survives the app, and an open one goes on at the next launch
//! ([`ShareQueue::start`]). Its stages:
//!
//! 1. `pending`: asked ([`ShareQueue::request`]), its settings frozen
//!    ([`SharePrefs`]);
//! 2. `copying`: its share copy waits or is written in the queue of the
//!    exports ([`crate::exports`]), in `<cache>\<share id>\` (the Discord
//!    copy: beside the original). A screenshot, and an export of the editor
//!    that fits, have no copy: the original is sent as it is;
//! 3. `uploading`, then `linking` (Fireshare: the link is taken only once
//!    the server has the video), then `publishing` (Fireshare, public);
//! 4. `done`: the link on the clipboard, a toast, the media marked shared;
//!    or `failed` (a toast says why), or `cancelled`.
//!
//! Discord has no upload: its copy is indexed and put on the clipboard as
//! a file.
//!
//! A video for YouTube is only ever asked by its own dialog
//! ([`ShareQueue::request_youtube`]). Its copy keeps the picture of the clip.
//! The address of its upload at Google is in `chunk_key` (a secret, gone
//! with the copy), what Google has of it in `chunks_confirmed` (blocks of
//! [`YOUTUBE_BLOCK`]). Its stage is `linking` once every byte was sent:
//! from then on it is not cancelled, for the video may be on the channel.
//! Without the account it waits ([`ShareItem::waits_for_account`]) and goes
//! on with [`ShareQueue::account_changed`].
//!
//! Two threads, so that a copy can be prepared while a file is sent:
//! - `clipper-app-shares` prepares the shares that wait, takes the ends of
//!   their copies and starts the uploads, one at a time;
//! - `clipper-app-upload`, one per upload, sends a file, waits for its link
//!   and makes it public.
//!
//! While a game runs, an automatic share follows `upload_when`:
//! - `after_game` (its own, frozen when it was asked) does not start its
//!   upload (it « waits for the game to end », [`ShareItem::waits_for_game`]);
//! - the rate of the upload that runs follows the profile of the game that
//!   runs now, whatever the share froze: capped for `limited`, and for
//!   `after_game` too (an upload that runs is never paused: servers drop an
//!   idle request body), free for `now`. It is set when the upload starts,
//!   at every game change and every second.
//!
//! A share asked by hand ignores the game; a video for YouTube, much larger,
//! follows the rate but never waits.
//!
//! A transient error is tried again after 30 s, 2 min, 10 min, then every
//! 30 min (`Retry-After` when longer), [`MAX_ATTEMPTS`] times at most.
//!
//! Writes: a share is only ever written through [`ShareQueue::patch`],
//! which reads it again under the lock of the library and leaves it alone
//! once it is closed or gone (cancelled meanwhile, deleted with its media).
//! A failed share is opened again only by
//! [`clipper_library::Library::reopen_share`].
//!
//! Files: only `<cache>\<share id>\` is ever deleted here (and a Discord
//! copy that came out too big, or whose share is gone, before it is
//! indexed). The original is only read.
//!
//! Secrets (Fireshare token and password, keys of the uploaders) are read
//! from the Windows Credential Manager when a request needs them; every
//! error text is masked ([`ShareQueue::scrub`]) before it is stored, shown
//! or sent to a window.
//!
//! Locks: the state of the queue is held for a few statements, never with
//! the library nor across a call to the exports.

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clipper_core::config::profile::{
    GameProfile, UploadWhen, find_profile, find_profile_by_game, load_game_profiles, resolve,
};
use clipper_core::config::{Config, ConfigPaths, ShareConfig};
use clipper_core::library::sanitize_name;
use clipper_core::screenshot::BgraImage;
use clipper_edit::{ExportPlan, ShareAudio, ShareCopy, SoundChoice, SourceInfo};
use clipper_library::{LibraryError, MediaItem, MediaKind, Share, ShareStage, UploadStatus};
use clipper_upload::fireshare::{
    CHUNK, ChunkState, Fireshare, PublicError, SIMPLE_MAX, UploadMeta, UploadOutcome, video_id,
};
use clipper_upload::sxcu::{self, Uploader};
use clipper_upload::youtube::{self as google, Access, Endpoints, Resume, Video, VideoMeta};
use clipper_upload::{Control, Http, Problem, Throttle, UploadError, redact};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::commands::send;
use crate::exports::{self, ExportEnv, ExportJob, Exporter, JobEnd, JobId, OnEnd, Priority};
use crate::i18n::{self, tr};
use crate::state::{LIBRARY_CHANGED, LibraryChange, lock};
use crate::status::{EngineStatus, Toast};
use crate::words;

/// Name of the event that tells a share changed ([`ShareItem`]).
pub const SHARE_CHANGED: &str = "share-changed";

/// Name of the event that tells shares were cleared from the list
/// (`{ ids: [...] }`).
pub const SHARES_CLEARED: &str = "shares-cleared";

/// Most transient failures of one share: the last one fails it.
pub const MAX_ATTEMPTS: u32 = 8;

/// How long a share waits after its first, second, third… transient
/// failure (the last one repeats).
const BACKOFF: [Duration; 4] = [
    Duration::from_secs(30),
    Duration::from_secs(2 * 60),
    Duration::from_secs(10 * 60),
    Duration::from_secs(30 * 60),
];

/// How often the rate of an upload is set again while it runs.
const THROTTLE_EVERY: Duration = Duration::from_secs(1);

/// How often the share being sent is checked to be still there (not
/// cancelled, not deleted with its media).
const WATCH_EVERY: Duration = Duration::from_secs(1);

/// Least progress between two [`SHARE_CHANGED`] of an upload.
const PROGRESS_STEP: f32 = 0.01;

/// Video bitrate of the second Discord copy, when the first came out over
/// the limit.
const DISCORD_RETRY_SCALE: f32 = 0.85;

/// How long a connection to a server may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// When Fireshare is asked whether it has the video, after the upload.
const LINK_SCHEDULE: [Duration; 5] = [
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(15),
    Duration::from_secs(30),
];

/// How long Fireshare is given to publish a video.
const LINK_MAX: Duration = Duration::from_secs(10 * 60);

/// The destination of the videos for YouTube.
pub(crate) const YOUTUBE: &str = "youtube";

/// What a unit of `chunks_confirmed` is for YouTube: Google keeps whole
/// blocks of this size.
const YOUTUBE_BLOCK: u64 = 256 * 1024;

/// The keys of the secrets of Fireshare ([`ShareEnv::secret`]).
pub(crate) const FIRESHARE_TOKEN: &str = "fireshare/token";
pub(crate) const FIRESHARE_PASSWORD: &str = "fireshare/password";

fn media_gone() -> String {
    tr("error.media_gone", &[])
}

fn share_gone() -> String {
    tr("share.gone", &[])
}

fn not_started() -> String {
    tr("share.not_started", &[])
}

fn source_gone() -> String {
    tr("share.source_gone", &[])
}

fn copy_failed() -> String {
    tr("share.copy_failed", &[])
}

fn copy_not_started() -> String {
    tr("share.copy_not_started", &[])
}

fn unreadable_clip() -> String {
    tr("share.unreadable_clip", &[])
}

fn fireshare_unset() -> String {
    tr("share.fireshare_unset", &[])
}

fn discord_ready() -> String {
    tr("toast.discord_ready", &[])
}

fn discord_too_big() -> String {
    tr("share.discord_too_big", &[])
}

fn discord_copy_gone() -> String {
    tr("share.discord_copy_gone", &[])
}

fn clipboard_failed() -> String {
    tr("share.clipboard_failed", &[])
}

fn upload_panicked() -> String {
    tr("share.upload_panicked", &[])
}

/// Every byte was sent, and YouTube never said it has the video.
fn look_first() -> String {
    tr("share.youtube_look_first", &[])
}

fn bad_settings() -> String {
    tr("share.bad_settings", &[])
}

fn already_shared() -> String {
    tr("share.already_shared", &[])
}

fn stayed_private() -> String {
    tr("share.stayed_private", &[])
}

fn mfa() -> String {
    tr("share.mfa", &[])
}

fn bad_login() -> String {
    tr("share.bad_login", &[])
}

fn no_login() -> String {
    tr("share.no_login", &[])
}

/// The settings of a share, frozen when it is asked and kept in its row
/// (`shares.settings`, JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharePrefs {
    /// `fireshare`, `discord`, `youtube` or `sxcu:<name>`.
    pub destination: String,
    /// Fireshare: the video is made public once sent.
    pub public: bool,
    /// The copy has the game track only: never the voice nor the mic.
    pub strip_voice: bool,
    /// What its upload does while a game runs (automatic shares only).
    pub upload_when: UploadWhen,
    /// The executable of the game whose profile gave these settings.
    pub exe: Option<String>,
    /// An export of the editor: sent as it is when it fits, never stripped
    /// of its voice.
    #[serde(default)]
    pub as_is: bool,
    /// YouTube: what was chosen for this video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub youtube: Option<YoutubePrefs>,
}

/// What was chosen for a video sent to YouTube.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YoutubePrefs {
    pub meta: VideoMeta,
    /// `None`: the sound the file has (an export of the editor).
    pub sound: Option<SoundChoice>,
}

/// What [`ShareQueue::request`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareRequest {
    /// A share was recorded (or one whose result is gone starts again).
    Queued(i64),
    /// Already shared there: the link is on the clipboard again (Discord:
    /// the copy, no link).
    AlreadyDone { url: Option<String> },
    /// This share is in progress.
    InProgress(i64),
    /// Nothing asked: a share by hand to the ShareX uploader of this name,
    /// whose « fichier public » warning was never accepted (`public_ok`).
    NeedsPublicOk(String),
    /// Nothing asked: « Partager » without a destination, and the one of
    /// the profile (or the default one), shown by this name, is not
    /// configured. The share settings are to be opened.
    NeedsSetup(String),
}

/// Payload of [`SHARE_CHANGED`], and a line of the « Partages » panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShareItem {
    pub id: i64,
    pub media_id: i64,
    /// File name of the media, extension included.
    pub media_name: String,
    pub destination: String,
    /// The destination as shown: `Fireshare`, `Discord` or the name of the
    /// uploader.
    pub destination_label: String,
    pub stage: ShareStage,
    /// 0 to 1, within the stage.
    pub progress: f32,
    /// Why it failed, or why it waits for another try.
    pub error: Option<String>,
    /// What to tell beside the link (the video stayed private…).
    pub note: Option<String>,
    pub url: Option<String>,
    pub attempts: u32,
    /// When it is tried again, milliseconds since the Unix epoch.
    pub next_try_ms: Option<i64>,
    pub updated_ms: i64,
    /// A Fireshare video asked public, which did not stay private (no
    /// « restée privée » note). A screenshot is never made public.
    pub public: bool,
    /// Held by `after_game` while a game runs: its upload starts once the
    /// game ends (an automatic share, ready to be sent, not being sent).
    pub waits_for_game: bool,
    /// A video ready for YouTube, held until the user signs in again.
    pub waits_for_account: bool,
    /// Open, and still possible to cancel: a video YouTube has whole is
    /// not.
    pub can_cancel: bool,
}

/// Whether YouTube may have the whole video of `share`, without having said
/// so.
fn unconfirmed(share: &Share) -> bool {
    share.destination == YOUTUBE && share.stage == ShareStage::Linking
}

/// Whether `share` may still be cancelled; `waits`: it is held until the user
/// signs in ([`held_by_account`]), which may never come.
fn cancellable(share: &Share, waits: bool) -> bool {
    share.stage.is_open() && (waits || !unconfirmed(share))
}

impl ShareItem {
    /// The share `share` of the media `item`; `waits_for_game`: see
    /// [`ShareQueue::item`].
    pub(crate) fn of(share: &Share, item: &MediaItem, waits_for_game: bool) -> ShareItem {
        let stayed_private = share
            .note
            .as_deref()
            // Stored in the language of the day it was made.
            .is_some_and(|note| {
                i18n::every_text("share.stayed_private")
                    .iter()
                    .any(|text| note.starts_with(text.as_str()))
            });
        let public = share.destination == "fireshare"
            && item.kind != MediaKind::Screenshot
            && !stayed_private
            && prefs_of(share).is_ok_and(|prefs| prefs.public);
        ShareItem {
            id: share.id,
            media_id: share.media_id,
            media_name: item.name.clone(),
            destination: share.destination.clone(),
            destination_label: destination_label(&share.destination),
            stage: share.stage,
            progress: share.progress,
            error: share.error.clone(),
            note: share.note.clone(),
            url: share.url.clone(),
            attempts: share.attempts,
            next_try_ms: share.next_try_ms,
            updated_ms: share.updated_ms,
            public,
            waits_for_game,
            waits_for_account: false,
            can_cancel: cancellable(share, false),
        }
    }
}

/// Where a share goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Destination {
    Fireshare,
    Discord,
    YouTube,
    /// A ShareX uploader, by name (`catbox.moe`: built in).
    Sxcu(String),
}

impl Destination {
    /// Reads `fireshare`, `discord`, `youtube` or `sxcu:<name>`.
    pub(crate) fn parse(destination: &str) -> Option<Destination> {
        match destination {
            "fireshare" => Some(Destination::Fireshare),
            "discord" => Some(Destination::Discord),
            YOUTUBE => Some(Destination::YouTube),
            other => {
                let name = other.strip_prefix("sxcu:")?;
                let valid = !name.is_empty()
                    && name.trim() == name
                    && !name.contains(['/', '\\'])
                    && !name.contains("..");
                valid.then(|| Destination::Sxcu(name.to_owned()))
            }
        }
    }
}

/// `destination` as shown to the user.
pub(crate) fn destination_label(destination: &str) -> String {
    match Destination::parse(destination) {
        Some(Destination::Fireshare) => "Fireshare".into(),
        Some(Destination::Discord) => "Discord".into(),
        Some(Destination::YouTube) => "YouTube".into(),
        Some(Destination::Sxcu(name)) => name,
        None => destination.to_owned(),
    }
}

/// A Fireshare server and its upload token.
pub(crate) struct FireshareAccess {
    pub url: String,
    pub token: String,
}

/// When Fireshare is asked for the link of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkWait {
    /// Once, now: is the file there already?
    Now,
    /// Until the server has analysed it ([`LINK_SCHEDULE`], [`LINK_MAX`]).
    Published,
}

/// The requests of the shares: `clipper-upload` over HTTP
/// ([`HttpTransport`]), or a fake in the tests.
pub(crate) trait Transport: Send + Sync {
    /// [`Fireshare::upload`].
    fn fireshare_upload(
        &self,
        server: &FireshareAccess,
        file: &Path,
        meta: &UploadMeta,
        resume: &mut ChunkState,
        ctl: &mut Control,
    ) -> Result<UploadOutcome, UploadError>;

    /// [`Fireshare::wait_link`]: the link of the file `id`, once the server
    /// has it.
    fn fireshare_link(
        &self,
        server: &FireshareAccess,
        id: &str,
        image: bool,
        cancel: &AtomicBool,
        wait: LinkWait,
    ) -> Result<String, UploadError>;

    /// [`Fireshare::make_public`].
    fn fireshare_public(
        &self,
        server: &FireshareAccess,
        user: &str,
        password: &str,
        id: &str,
    ) -> Result<(), PublicError>;

    /// [`sxcu::upload`] with `uploader`, its secrets filled: the link.
    fn sxcu_upload(
        &self,
        uploader: &Uploader,
        file: &Path,
        ctl: &mut Control,
    ) -> Result<String, UploadError>;

    /// [`sxcu::catbox_album`]: an anonymous album of the catbox.moe files
    /// `files`, its link.
    fn catbox_album(&self, files: &[String], title: &str) -> Result<String, UploadError>;

    /// [`google::upload`].
    #[allow(clippy::too_many_arguments)]
    fn youtube_upload(
        &self,
        endpoints: &Endpoints,
        access: &dyn Access,
        file: &Path,
        meta: &VideoMeta,
        resume: &mut Resume,
        on_change: &mut dyn FnMut(&Resume),
        ctl: &mut Control,
    ) -> Result<Video, UploadError>;
}

/// The real requests.
pub(crate) struct HttpTransport;

impl HttpTransport {
    fn server(access: &FireshareAccess) -> Result<Fireshare, UploadError> {
        Fireshare::new(&access.url, access.token.clone())
    }
}

impl Transport for HttpTransport {
    fn fireshare_upload(
        &self,
        server: &FireshareAccess,
        file: &Path,
        meta: &UploadMeta,
        resume: &mut ChunkState,
        ctl: &mut Control,
    ) -> Result<UploadOutcome, UploadError> {
        Self::server(server)?.upload(&Http::new(CONNECT_TIMEOUT), file, meta, resume, ctl)
    }

    fn fireshare_link(
        &self,
        server: &FireshareAccess,
        id: &str,
        image: bool,
        cancel: &AtomicBool,
        wait: LinkWait,
    ) -> Result<String, UploadError> {
        // `Now`: asked at once, and the second delay is past the limit.
        let now = [Duration::ZERO, Duration::from_secs(1)];
        let (schedule, max): (&[Duration], Duration) = match wait {
            LinkWait::Now => (&now, Duration::from_millis(500)),
            LinkWait::Published => (&LINK_SCHEDULE, LINK_MAX),
        };
        Self::server(server)?.wait_link(
            &Http::new(CONNECT_TIMEOUT),
            id,
            image,
            cancel,
            schedule,
            max,
        )
    }

    fn fireshare_public(
        &self,
        server: &FireshareAccess,
        user: &str,
        password: &str,
        id: &str,
    ) -> Result<(), PublicError> {
        // A client of its own: the session lives only in this call.
        Self::server(server)
            .map_err(PublicError::Other)?
            .make_public(&Http::new(CONNECT_TIMEOUT), user, password, id)
    }

    fn sxcu_upload(
        &self,
        uploader: &Uploader,
        file: &Path,
        ctl: &mut Control,
    ) -> Result<String, UploadError> {
        sxcu::upload(uploader, &Http::new(CONNECT_TIMEOUT), file, ctl)
    }

    fn catbox_album(&self, files: &[String], title: &str) -> Result<String, UploadError> {
        let cancel = AtomicBool::new(false);
        let throttle = Throttle::new();
        let mut progress = |_: u64, _: u64| {};
        let mut ctl = Control {
            cancel: &cancel,
            throttle: &throttle,
            progress: &mut progress,
        };
        let url = sxcu::catbox().url;
        sxcu::catbox_album(&Http::new(CONNECT_TIMEOUT), &url, files, title, &mut ctl)
    }

    fn youtube_upload(
        &self,
        endpoints: &Endpoints,
        access: &dyn Access,
        file: &Path,
        meta: &VideoMeta,
        resume: &mut Resume,
        on_change: &mut dyn FnMut(&Resume),
        ctl: &mut Control,
    ) -> Result<Video, UploadError> {
        let http = Http::new(CONNECT_TIMEOUT);
        google::upload(&http, endpoints, access, file, meta, resume, on_change, ctl)
    }
}

/// What a share works with: the app, or a fake in the tests.
pub(crate) trait ShareEnv: ExportEnv {
    /// The state of the engine: the game detected, if any.
    fn status(&self) -> EngineStatus;
    /// The settings in use; `Err`: `config.toml` could not be read.
    fn config(&self) -> Result<Config, String>;
    /// The game profiles.
    fn profiles(&self) -> Vec<GameProfile>;
    /// The secret kept under `key`, if any. Never logged, never sent to a
    /// window.
    fn secret(&self, key: &str) -> Option<String>;
    fn clipboard_text(&self, text: &str) -> Result<(), ClipboardRefused>;
    fn clipboard_files(&self, files: &[PathBuf]) -> Result<(), ClipboardRefused>;
    /// Puts the picture of the PNG file `png` on the clipboard.
    fn clipboard_image(&self, png: &Path) -> Result<(), ClipboardRefused>;
    fn http(&self) -> Arc<dyn Transport>;
    /// The access to the YouTube account.
    fn youtube(&self) -> Box<dyn Access + '_>;
    /// Whether this version has no YouTube at all.
    fn youtube_absent(&self) -> bool;
    /// Whether a video could be sent to YouTube now.
    fn youtube_ready(&self) -> bool;
    /// YouTube refuses the access for good: the user is to sign in again.
    fn youtube_ended(&self);

    /// Writes the picture of the PNG file `png` as the JPEG file `out`.
    fn jpeg(&self, png: &Path, out: &Path) -> Result<(), String> {
        png_to_jpeg(png, out)
    }

    /// What writes the share copies.
    fn exporter(&self) -> Arc<dyn Exporter> {
        Arc::new(clipper_edit::export)
    }

    /// Now, in milliseconds since the Unix epoch.
    fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as i64)
    }
}

impl ShareEnv for AppHandle {
    fn status(&self) -> EngineStatus {
        self.app_state().host.status()
    }

    fn config(&self) -> Result<Config, String> {
        lock(&self.app_state().config).clone()
    }

    fn profiles(&self) -> Vec<GameProfile> {
        load_game_profiles(&self.app_state().paths).0
    }

    fn secret(&self, key: &str) -> Option<String> {
        match clipper_upload::secrets::get(key) {
            Ok(value) => value,
            Err(e) => {
                tracing::warn!("secret {key} not read: {e}");
                None
            }
        }
    }

    fn clipboard_text(&self, text: &str) -> Result<(), ClipboardRefused> {
        clipper_core::clipboard::copy_text(text).map_err(ClipboardRefused::logged)
    }

    fn clipboard_files(&self, files: &[PathBuf]) -> Result<(), ClipboardRefused> {
        clipper_core::clipboard::copy_files(files).map_err(ClipboardRefused::logged)
    }

    fn clipboard_image(&self, png: &Path) -> Result<(), ClipboardRefused> {
        let (image, bytes) = decode_png(png).map_err(ClipboardRefused::because)?;
        clipper_core::clipboard::copy_image(&image, &bytes).map_err(ClipboardRefused::logged)
    }

    fn http(&self) -> Arc<dyn Transport> {
        Arc::new(HttpTransport)
    }

    fn youtube(&self) -> Box<dyn Access + '_> {
        Box::new(crate::youtube::Live(self))
    }

    fn youtube_absent(&self) -> bool {
        self.app_state().youtube.phase() == crate::youtube::Phase::Absent
    }

    fn youtube_ready(&self) -> bool {
        self.app_state().youtube.connected()
    }

    fn youtube_ended(&self) {
        self.app_state().youtube.end_access();
        crate::youtube::changed(self);
    }
}

/// Why nothing was put on the clipboard: a detail in the language in use (the picture to
/// copy could not be read…), or none when only the log knows (the clipboard
/// itself refused: its English text is logged).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClipboardRefused {
    pub detail: Option<String>,
}

impl ClipboardRefused {
    /// The clipboard refused: logged in English, no detail shown.
    pub(crate) fn logged(error: clipper_core::CoreError) -> ClipboardRefused {
        tracing::warn!("clipboard refused: {error}");
        ClipboardRefused { detail: None }
    }

    /// `detail`, in the language in use.
    pub(crate) fn because(detail: String) -> ClipboardRefused {
        ClipboardRefused {
            detail: Some(detail).filter(|detail| !detail.is_empty()),
        }
    }

    /// What the user is told: « Le presse-papier n'est pas disponible »,
    /// then its detail when there is one.
    pub(crate) fn message(&self) -> String {
        match &self.detail {
            Some(detail) => crate::commands::titled(&clipboard_failed(), detail),
            None => clipboard_failed(),
        }
    }
}

/// The reason of the I/O error `error` about `path`, for the user
/// ([`words::io`]), logged in English.
fn io_failed(path: &Path, error: &std::io::Error) -> String {
    tracing::warn!("{}: {error}", path.display());
    words::io(error.kind())
}

/// The picture of the PNG file `path`, and the file itself. `Err`: why, in
/// the language in use, by the kind of the error (a picture too large to decode, no
/// memory for it, a file that is no PNG), like the export of a screenshot
/// tells it; the English goes to the log.
fn decode_png(path: &Path) -> Result<(BgraImage, Vec<u8>), String> {
    use clipper_core::CoreError;
    let bytes = std::fs::read(path).map_err(|e| io_failed(path, &e))?;
    let image = clipper_core::screenshot::decode_png(&bytes).map_err(|e| {
        tracing::warn!("{}: {e}", path.display());
        match e {
            CoreError::PngTooLarge { .. } => tr("share.image_too_large", &[]),
            CoreError::OutOfMemory { .. } => tr("share.image_no_memory", &[]),
            _ => tr("error.image.not_png", &[]),
        }
    })?;
    Ok((image, bytes))
}

/// Writes the picture of the PNG file `png` as the JPEG file `out`, with
/// the JPEG encoder of the thumbnails ([`clipper_library::encode_jpeg`]).
/// `Err`: why, in the language in use ([`decode_png`]).
fn png_to_jpeg(png: &Path, out: &Path) -> Result<(), String> {
    use clipper_core::ffmpeg_next::format::Pixel;
    use clipper_core::ffmpeg_next::{color, frame};

    let (image, _) = decode_png(png)?;
    let mut picture = frame::Video::new(Pixel::BGRA, image.width, image.height);
    picture.set_color_range(color::Range::JPEG);
    let stride = picture.stride(0);
    let row = image.width as usize * 4;
    let plane = picture.data_mut(0);
    for (y, line) in image.data.chunks_exact(row).enumerate() {
        plane[y * stride..y * stride + row].copy_from_slice(line);
    }
    let not_encoded = |e: &dyn std::fmt::Display| {
        tracing::warn!("{}: JPEG not encoded: {e}", png.display());
        tr("share.jpeg_failed", &[])
    };
    let scaled = clipper_library::scale_for_jpeg(&picture, image.width, image.height)
        .map_err(|e| not_encoded(&e))?;
    let jpeg = clipper_library::encode_jpeg(scaled).map_err(|e| not_encoded(&e))?;
    std::fs::write(out, jpeg).map_err(|e| io_failed(out, &e))
}

/// `%LOCALAPPDATA%\Captuwured\shares`: the share copies, one folder
/// per share.
pub fn default_shares_dir() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(local)
        .join(clipper_core::app_dirs::APP_DIR_NAME)
        .join("shares"))
}

/// `<settings>\uploaders`: the ShareX uploaders imported, one
/// `<name>.sxcu` each, their secrets left out.
pub(crate) fn uploaders_dir(paths: &ConfigPaths) -> PathBuf {
    paths.dir.join("uploaders")
}

/// The uploader `name` (`catbox.moe`: built in; another one: read from
/// `<settings>\uploaders\<name>.sxcu`, else from the sharing add-on that
/// has it), its secrets filled. The error, in the language in use, holds
/// no secret.
pub(crate) fn load_uploader(env: &dyn ShareEnv, name: &str) -> Result<Uploader, String> {
    let catbox = sxcu::catbox();
    if name == catbox.name {
        return Ok(catbox);
    }
    let state = env.app_state();
    let hand = uploaders_dir(&state.paths).join(format!("{name}.sxcu"));
    let file = if hand.is_file() {
        hand
    } else {
        crate::addons::addon_uploader(&state.addons, name).unwrap_or(hand)
    };
    let unknown = || tr("error.share.not_configured", &[("name", &name)]);
    let size = std::fs::metadata(&file).map_err(|_| unknown())?.len();
    if size > sxcu::MAX_SXCU_BYTES as u64 {
        return Err(tr("share.uploader_too_big", &[("name", &name)]));
    }
    let text = std::fs::read_to_string(&file).map_err(|_| unknown())?;
    let uploader = sxcu::parse_sxcu(&text).map_err(|e| words::sxcu(&e))?;
    sxcu::fill_secrets(&uploader, &|field| {
        env.secret(&format!("uploader/{name}/{field}"))
    })
    .map_err(|e| words::sxcu(&e))
}

/// Why a stage of a share stopped: an upload that failed, or a failure the
/// app found itself.
enum StepError {
    Upload(UploadError),
    Failed(Failure),
}

impl From<UploadError> for StepError {
    fn from(error: UploadError) -> Self {
        StepError::Upload(error)
    }
}

impl From<Failure> for StepError {
    fn from(failure: Failure) -> Self {
        StepError::Failed(failure)
    }
}

/// Why a share fails: a title and, maybe, a detail, in the language in use. The
/// technical text (English) is never shown: it is logged once the failure
/// is reported ([`Failure::report`], [`Failure::permanent`]), not when it is
/// made, so a caller that drops it (a check) logs nothing.
struct Failure {
    title: String,
    detail: Option<String>,
    technical: Option<String>,
}

impl Failure {
    fn new(title: impl Into<String>) -> Failure {
        Failure {
            title: title.into(),
            detail: None,
            technical: None,
        }
    }

    /// `detail`: in the language in use.
    fn with(title: impl Into<String>, detail: impl Into<String>) -> Failure {
        let detail: String = detail.into();
        Failure {
            detail: Some(detail).filter(|detail| !detail.is_empty()),
            ..Failure::new(title)
        }
    }

    /// `title` alone; `technical` (English) for the log.
    fn logged(title: impl Into<String>, technical: impl std::fmt::Display) -> Failure {
        Failure {
            technical: Some(technical.to_string()),
            ..Failure::new(title)
        }
    }

    /// `title`, the reason of the I/O error `error` about `path` as its
    /// detail ([`words::io`]), the error for the log.
    fn io(title: impl Into<String>, path: &Path, error: &std::io::Error) -> Failure {
        Failure {
            technical: Some(format!("{}: {error}", path.display())),
            ..Failure::with(title, words::io(error.kind()))
        }
    }

    /// Logs the technical text, if any: the failure is being reported.
    fn report(&self) {
        if let Some(technical) = &self.technical {
            tracing::warn!("a share fails: {technical}");
        }
    }
}

/// What goes on the clipboard for Discord.
enum ForDiscord {
    File(PathBuf),
    /// The picture of a PNG file.
    Image(PathBuf),
}

/// What [`ShareQueue::ask`] found.
enum Asked {
    /// The share can be recorded.
    Ready(Box<Ready>),
    /// Nothing to record: the answer of the request.
    Answer(ShareRequest),
}

/// A share checked, to record ([`ShareQueue::add`]).
struct Ready {
    item: MediaItem,
    destination: String,
    kind: Destination,
    prefs: SharePrefs,
    config: Config,
}

/// The copy of a share in the queue of the exports.
struct CopyJob {
    job: JobId,
    /// The second copy for Discord (the first came out over the limit).
    retried: bool,
}

/// The share being sent.
struct Sending {
    share_id: i64,
    cancel: Arc<AtomicBool>,
    /// Its rate is the one of the profile of the game that runs.
    follows_game: bool,
}

#[derive(Default)]
struct State {
    /// The app, once started.
    env: Option<Arc<dyn ShareEnv>>,
    /// The app exits: nothing is started any more.
    stopping: bool,
    /// Something happened since the scheduler last looked.
    woken: bool,
    /// The scheduler sleeps: it has nothing to do.
    waiting: bool,
    /// Copies that ended, for the scheduler.
    ends: Vec<(i64, JobEnd)>,
    /// The copies in the queue of the exports, by share.
    copies: HashMap<i64, CopyJob>,
    sending: Option<Sending>,
    /// A game ran when the engine was last read.
    game: bool,
    /// No video could be sent to YouTube when the account was last looked
    /// at (only looked at while a video is open).
    signed_out: bool,
    /// The user was told that videos wait for the account.
    signed_out_told: bool,
    /// The shares last told as waiting for the game to end, or for the
    /// account.
    held: HashSet<i64>,
    scheduler: Option<JoinHandle<()>>,
    /// The last upload thread started.
    sender: Option<JoinHandle<()>>,
}

/// The shares of the app: see the module docs.
pub struct ShareQueue {
    /// Where the share copies are written, one folder per share.
    cache: PathBuf,
    throttle: Arc<Throttle>,
    state: Mutex<State>,
    wake: Condvar,
    /// The Fireshare server refused an image (it has no image folder): the
    /// screenshots are no longer sent there on their own.
    images_refused: AtomicBool,
    /// The shares asked together ([`batch`]). Held for a few statements,
    /// never with the state of the queue nor the library.
    batches: Mutex<batch::Batches>,
}

impl ShareQueue {
    /// A queue whose copies go to `cache`; nothing runs before
    /// [`ShareQueue::start`].
    pub fn new(cache: PathBuf) -> ShareQueue {
        ShareQueue {
            cache,
            throttle: Throttle::new(),
            state: Mutex::default(),
            wake: Condvar::new(),
            images_refused: AtomicBool::new(false),
            batches: Mutex::default(),
        }
    }

    /// Starts the thread `clipper-app-shares`: the open shares go on where
    /// they were (a copy that is missing is made again), the cache folders
    /// of the shares that are gone are deleted, then every share asked is
    /// carried out. Once only.
    pub(crate) fn start(&self, env: Arc<dyn ShareEnv>) {
        let mut state = lock(&self.state);
        if state.env.is_some() || state.stopping {
            return;
        }
        state.env = Some(Arc::clone(&env));
        let spawned = std::thread::Builder::new()
            .name("clipper-app-shares".into())
            .spawn(move || schedule(env));
        match spawned {
            Ok(thread) => state.scheduler = Some(thread),
            Err(e) => tracing::error!("the shares are not started: {e}"),
        }
    }

    /// Asks the share of the media `media_id` to `destination` (`None`: the
    /// one of the profile of its game, else the default one). `manual`:
    /// asked by hand (its copy passes before the automatic ones, its upload
    /// ignores the game). `as_is`: an export of the editor, sent as it is
    /// when it fits. `public`: Fireshare, the video made public or not,
    /// whatever its profile says (`None`: as its profile says).
    ///
    /// Already shared there: nothing is sent, the link (for Discord, the
    /// copy) is put on the clipboard again. By hand to a ShareX uploader
    /// whose public warning is not accepted: nothing is asked
    /// (`NeedsPublicOk`). Without a destination, to one that is not
    /// configured: nothing is asked (`NeedsSetup`). `Err`: a message in the language in use.
    pub(crate) fn request(
        &self,
        env: &dyn ShareEnv,
        media_id: i64,
        destination: Option<&str>,
        manual: bool,
        as_is: bool,
        public: Option<bool>,
    ) -> Result<ShareRequest, String> {
        if destination == Some(YOUTUBE) {
            return self.youtube_again(env, media_id);
        }
        match self.ask(env, media_id, destination, manual, as_is, public)? {
            Asked::Answer(answer) => Ok(answer),
            Asked::Ready(ready) => self.add(env, ready, manual, false).map(|(asked, _)| asked),
        }
    }

    /// Asks the clip `media_id` to be sent to YouTube as `chosen` in its
    /// dialog, by hand. Sent already: its link is copied again. `Err`: a
    /// message in the language in use.
    pub(crate) fn request_youtube(
        &self,
        env: &dyn ShareEnv,
        media_id: i64,
        chosen: YoutubePrefs,
    ) -> Result<ShareRequest, String> {
        chosen.meta.check().map_err(words::video_text)?;
        let config = env.config()?;
        let item = env
            .app_state()
            .with_library(|library| library.get(media_id))?
            .map_err(|e| request_error(&e))?;
        if item.kind != MediaKind::Clip {
            return Err(tr("error.youtube.only_clips", &[]));
        }
        let (profile, exe) = profile_of(env, &config, &item);
        let prefs = SharePrefs {
            destination: YOUTUBE.into(),
            public: false,
            strip_voice: false,
            upload_when: profile.upload_when,
            exe,
            as_is: false,
            youtube: Some(chosen),
        };
        let ready = Box::new(Ready {
            item,
            destination: YOUTUBE.into(),
            kind: Destination::YouTube,
            prefs,
            config,
        });
        self.add(env, ready, true, false).map(|(asked, _)| asked)
    }

    /// YouTube asked as any other destination: only a clip sent already has
    /// an answer, its link. A new video is chosen in its dialog.
    fn youtube_again(&self, env: &dyn ShareEnv, media_id: i64) -> Result<ShareRequest, String> {
        let config = env.config()?;
        let found = env
            .app_state()
            .with_library(|library| -> Result<_, LibraryError> {
                let live = library
                    .shares_of(media_id)?
                    .into_iter()
                    .filter(|share| share.destination == YOUTUBE)
                    .find(|share| share.stage.is_open() || share.stage == ShareStage::Done);
                Ok((library.get(media_id)?, live))
            })?;
        match found.map_err(|e| request_error(&e))? {
            (_, None) => Err(tr("error.youtube.own_window", &[])),
            (_, Some(share)) if share.stage.is_open() => Ok(ShareRequest::InProgress(share.id)),
            (item, Some(share)) => self.again(env, &share, &item, &config, false),
        }
    }

    /// What [`ShareQueue::request`] would do, nothing written: the share is
    /// ready to be recorded, or the answer is known already (a warning to
    /// accept, a destination to configure).
    fn ask(
        &self,
        env: &dyn ShareEnv,
        media_id: i64,
        destination: Option<&str>,
        manual: bool,
        as_is: bool,
        public: Option<bool>,
    ) -> Result<Asked, String> {
        let app = env.app_state();
        let config = env.config()?;
        let item = app
            .with_library(|library| library.get(media_id))?
            .map_err(|e| request_error(&e))?;
        let (profile, exe) = profile_of(env, &config, &item);
        // « Partager »: the destination of the profile, or the default one.
        let chosen = destination.is_none();
        let destination = destination
            .map(str::to_owned)
            .or_else(|| profile.share_destination.clone())
            .unwrap_or_else(|| config.share.default_destination.clone());
        let kind = Destination::parse(&destination).ok_or_else(|| {
            tr(
                "share.unknown_destination",
                &[("destination", &destination)],
            )
        })?;
        let setup = || Asked::Answer(ShareRequest::NeedsSetup(destination_label(&destination)));
        match &kind {
            Destination::Fireshare => {
                if let Err(failure) = fireshare_access(env, &config) {
                    return if chosen {
                        Ok(setup())
                    } else {
                        Err(failure.title)
                    };
                }
            }
            Destination::Sxcu(name) => {
                if let Err(message) = load_uploader(env, name) {
                    return if chosen { Ok(setup()) } else { Err(message) };
                }
                // Its files are public: asked once, before the first share
                // by hand (an automatic one needs it to be chosen already).
                if manual && !config.share.public_ok.contains(name) {
                    return Ok(Asked::Answer(ShareRequest::NeedsPublicOk(name.clone())));
                }
            }
            Destination::Discord => {}
            Destination::YouTube => return Err(tr("error.youtube.own_window", &[])),
        }
        let prefs = SharePrefs {
            destination: destination.clone(),
            public: public.unwrap_or(profile.fireshare_public),
            // An export of the editor keeps the sound its author chose.
            strip_voice: profile.share_strip_voice && !as_is,
            upload_when: profile.upload_when,
            exe,
            as_is,
            youtube: None,
        };
        Ok(Asked::Ready(Box::new(Ready {
            item,
            destination,
            kind,
            prefs,
            config,
        })))
    }

    /// Records the share `ready` ([`ShareQueue::ask`]); with it, the id of
    /// the share it is about (recorded, in progress or done already).
    /// `quiet`: one of several asked together, nothing goes to the
    /// clipboard here ([`ShareQueue::request_many`]).
    fn add(
        &self,
        env: &dyn ShareEnv,
        ready: Box<Ready>,
        manual: bool,
        quiet: bool,
    ) -> Result<(ShareRequest, i64), String> {
        let Ready {
            item,
            destination,
            kind,
            prefs,
            config,
        } = *ready;
        let media_id = item.id;
        let settings = serde_json::to_string(&prefs).map_err(|e| e.to_string())?;
        let added = env
            .app_state()
            .with_library(|library| library.add_share(media_id, &destination, &settings, manual))?;
        match added {
            Ok(share) => {
                tracing::info!("share {} of {} to {destination} asked", share.id, item.name);
                if kind != Destination::Discord {
                    self.settle_media(env, media_id, UploadStatus::Queued);
                }
                send(env.events(), SHARE_CHANGED, &self.item(&share, &item));
                self.wake();
                Ok((ShareRequest::Queued(share.id), share.id))
            }
            Err(LibraryError::ShareExists(existing)) if existing.stage.is_open() => {
                Ok((ShareRequest::InProgress(existing.id), existing.id))
            }
            Err(LibraryError::ShareExists(existing)) => self
                .again(env, &existing, &item, &config, quiet)
                .map(|asked| (asked, existing.id)),
            Err(e) => Err(request_error(&e)),
        }
    }

    /// The share `existing` is done: its result goes to the clipboard
    /// again (`quiet`: not here, its batch does it). A Discord copy that
    /// is gone, or over the limit of the settings as they are now, is made
    /// again.
    fn again(
        &self,
        env: &dyn ShareEnv,
        existing: &Share,
        item: &MediaItem,
        config: &Config,
        quiet: bool,
    ) -> Result<ShareRequest, String> {
        if existing.destination != "discord" {
            if let Some(url) = existing.url.as_ref().filter(|_| !quiet) {
                env.clipboard_text(url).map_err(|e| e.message())?;
            }
            return Ok(ShareRequest::AlreadyDone {
                url: existing.url.clone(),
            });
        }
        let limit = discord_limit(&config.share);
        let fits = |path: &Path| std::fs::metadata(path).is_ok_and(|meta| meta.len() <= limit);
        let what = match &existing.copy_path {
            Some(copy) if copy.is_file() && fits(copy) => Some(ForDiscord::File(copy.clone())),
            Some(_) => None,
            // No copy was needed: the original itself.
            None if fits(&item.path) => Some(match item.kind {
                MediaKind::Screenshot => ForDiscord::Image(item.path.clone()),
                MediaKind::Clip => ForDiscord::File(item.path.clone()),
            }),
            None => None,
        };
        if let Some(what) = what {
            if !quiet {
                put_for_discord(env, &what).map_err(|e| e.message())?;
            }
            return Ok(ShareRequest::AlreadyDone { url: None });
        }
        // Its result is gone: the share is failed, then opened again the
        // way every failed share is.
        let id = existing.id;
        let reopened = env.app_state().with_library(|library| {
            let mut share = library.share(id)?;
            if share.stage == ShareStage::Done {
                share.stage = ShareStage::Failed;
                share.error = Some(discord_copy_gone());
                share.copy_path = None;
                library.update_share(&share)?;
            }
            library.reopen_share(id)
        })?;
        match reopened {
            Ok(share) if share.stage == ShareStage::Pending => {
                self.remove_cache(id);
                send(env.events(), SHARE_CHANGED, &self.item(&share, item));
                self.wake();
                Ok(ShareRequest::Queued(id))
            }
            Ok(share) => Ok(ShareRequest::InProgress(share.id)),
            Err(e) => Err(request_error(&e)),
        }
    }

    /// Cancels the share `share_id` if it is open: its copy is taken out
    /// of the queue of the exports (or stopped), its upload stopped (while
    /// its body is sent; a request that waits for its answer ends first),
    /// its copy in the cache deleted. A video YouTube may have whole is left
    /// alone, unless it waits for the account.
    pub fn cancel(&self, share_id: i64) {
        self.close(share_id, false);
    }

    /// Cancels every open video for YouTube, those it may have whole too:
    /// the account is being disconnected. Returns how many.
    pub(crate) fn cancel_youtube(&self) -> u32 {
        let Some(env) = self.env() else {
            return 0;
        };
        let open = env
            .app_state()
            .with_library(|library| library.open_shares());
        let Ok(Ok(open)) = open else {
            return 0;
        };
        open.iter()
            .filter(|share| share.destination == YOUTUBE)
            .map(|share| u32::from(self.close(share.id, true)))
            .sum()
    }

    /// The YouTube account was connected, or lost: the videos that wait for
    /// it are looked at again.
    pub(crate) fn account_changed(&self) {
        self.wake();
    }

    /// Cancels the share `share_id` if it is open, and if it may still be
    /// (`always`: even if not). Whether it was. A video YouTube may have
    /// whole ends failed: its row says to look before it is sent again.
    fn close(&self, share_id: i64, always: bool) -> bool {
        let Some(env) = self.env() else {
            return false;
        };
        let app = env.app_state();
        let (signed_out, sending) = {
            let state = lock(&self.state);
            let sending = state.sending.as_ref().map(|sending| sending.share_id);
            (state.signed_out, sending)
        };
        let cancelled = app.with_library(|library| -> Result<_, LibraryError> {
            let mut share = library.share(share_id)?;
            let waits = held_by_account(&share, signed_out, sending);
            if !share.stage.is_open() || !(always || cancellable(&share, waits)) {
                return Ok(None);
            }
            let look = unconfirmed(&share);
            share.stage = if look {
                ShareStage::Failed
            } else {
                ShareStage::Cancelled
            };
            share.progress = 0.0;
            share.error = look.then(look_first);
            share.next_try_ms = None;
            share.copy_path = None;
            forget_session(&mut share);
            library.update_share(&share)?;
            let share = library.share(share_id)?;
            let item = library.get(share.media_id)?;
            Ok(Some((share, item)))
        });
        let (share, item) = match cancelled {
            Ok(Ok(Some(cancelled))) => cancelled,
            Ok(Ok(None)) | Ok(Err(LibraryError::NotFound(_))) | Err(_) => return false,
            Ok(Err(e)) => {
                tracing::warn!("share {share_id} not cancelled: {e}");
                return false;
            }
        };
        tracing::info!("share {share_id} cancelled");
        let (copy, sending) = {
            let mut state = lock(&self.state);
            let copy = state.copies.remove(&share_id);
            let sending = state
                .sending
                .as_ref()
                .filter(|sending| sending.share_id == share_id)
                .map(|sending| Arc::clone(&sending.cancel));
            (copy, sending)
        };
        // No lock held: the end of a copy that waits is told right here.
        if let Some(copy) = copy {
            app.exports.cancel_job(copy.job);
        }
        match sending {
            // Its thread deletes the copy once the file is closed.
            Some(cancel) => cancel.store(true, Ordering::SeqCst),
            None => self.remove_cache(share_id),
        }
        if share.destination != "discord" {
            let closed = if share.stage == ShareStage::Failed {
                UploadStatus::Failed
            } else {
                UploadStatus::None
            };
            self.settle_media(&*env, share.media_id, closed);
        }
        send(env.events(), SHARE_CHANGED, &self.item(&share, &item));
        self.batch_check(&*env);
        self.wake();
        true
    }

    /// Starts the failed or cancelled share `share_id` again; one that
    /// waits for its next try is tried now. `Err`: a message in the language in use.
    pub fn retry(&self, share_id: i64) -> Result<(), String> {
        let env = self.env().ok_or_else(not_started)?;
        let app = env.app_state();
        let reopened = app.with_library(|library| -> Result<_, LibraryError> {
            let before = library.share(share_id)?.stage;
            let share = library.reopen_share(share_id)?;
            let item = library.get(share.media_id)?;
            Ok((before, share, item))
        })?;
        let (before, share, item) = reopened.map_err(|e| match e {
            LibraryError::NotFound(_) => share_gone(),
            other => request_error(&other),
        })?;
        if before.is_open() {
            // The stage is asked to nobody: only the wait is dropped.
            self.patch(&*env, share_id, |share| share.next_try_ms = None);
        } else if share.stage == ShareStage::Pending {
            tracing::info!("share {share_id} started again");
            if share.destination != "discord" {
                self.settle_media(&*env, share.media_id, UploadStatus::Queued);
            }
            send(env.events(), SHARE_CHANGED, &self.item(&share, &item));
        }
        self.wake();
        Ok(())
    }

    /// The app is about to exit: from now on nothing is started, and a copy
    /// cut by the exports stays where it was (it goes on at the next
    /// launch). Returns at once; [`ShareQueue::stop`] does the rest. Called
    /// before the copies are cancelled, so that none is asked again.
    pub fn closing(&self) {
        let mut state = lock(&self.state);
        state.stopping = true;
        state.woken = true;
        drop(state);
        self.wake.notify_all();
    }

    /// The app exits: nothing is started any more, the upload that runs is
    /// cut (it goes on at the next launch) and both threads are waited for,
    /// `timeout` at most. `false`: one was still running (the process ends
    /// anyway). The shares stay as they are.
    pub fn stop(&self, timeout: Duration) -> bool {
        let (threads, cancel) = {
            let mut state = lock(&self.state);
            state.stopping = true;
            state.woken = true;
            let cancel = state
                .sending
                .as_ref()
                .map(|sending| Arc::clone(&sending.cancel));
            ([state.scheduler.take(), state.sender.take()], cancel)
        };
        if let Some(cancel) = cancel {
            cancel.store(true, Ordering::SeqCst);
        }
        self.wake.notify_all();
        let since = Instant::now();
        let mut stopped = true;
        for thread in threads.into_iter().flatten() {
            while !thread.is_finished() && since.elapsed() < timeout {
                std::thread::sleep(Duration::from_millis(10));
            }
            if thread.is_finished() {
                let _ = thread.join();
            } else {
                tracing::warn!("the shares did not stop within {timeout:?}");
                stopped = false;
            }
        }
        stopped
    }

    /// A game started or stopped: the rate of the upload that runs follows
    /// at once, and the uploads that waited for the game to end may start.
    pub fn game_changed(&self) {
        if let Some(env) = self.env() {
            self.apply_throttle(&*env);
        }
        self.wake();
    }

    /// Whether the Fireshare server refused an image since the app started
    /// (or since [`ShareQueue::set_images_refused`]).
    pub fn images_refused(&self) -> bool {
        self.images_refused.load(Ordering::SeqCst)
    }

    /// Forgets (or notes) that the Fireshare server refuses images: a
    /// connection test that shows it takes them sets `false`.
    pub fn set_images_refused(&self, refused: bool) {
        self.images_refused.store(refused, Ordering::SeqCst);
    }

    fn env(&self) -> Option<Arc<dyn ShareEnv>> {
        lock(&self.state).env.clone()
    }

    /// The share `share` of the media `item` as the windows see it: waiting
    /// for the game to end ([`held_by_game`]) when a game ran at the last
    /// look at the engine. Takes the state of the queue: never called with
    /// the library held.
    pub(crate) fn item(&self, share: &Share, item: &MediaItem) -> ShareItem {
        let (game, signed_out, sending) = {
            let state = lock(&self.state);
            let sending = state.sending.as_ref().map(|sending| sending.share_id);
            (state.game, state.signed_out, sending)
        };
        let waits_for_account = held_by_account(share, signed_out, sending);
        ShareItem {
            waits_for_account,
            can_cancel: cancellable(share, waits_for_account),
            ..ShareItem::of(share, item, held_by_game(share, game, sending))
        }
    }

    /// Nothing is being prepared nor sent, and nothing waits to be looked
    /// at (copies may still be in the queue of the exports).
    #[cfg(test)]
    fn idle(&self) -> bool {
        let state = lock(&self.state);
        state.waiting && !state.woken && state.ends.is_empty() && state.sending.is_none()
    }

    fn stopping(&self) -> bool {
        lock(&self.state).stopping
    }

    /// Makes the scheduler look again.
    fn wake(&self) {
        lock(&self.state).woken = true;
        self.wake.notify_all();
    }

    /// The end of the copy of the share `id`, told by the exports (on
    /// their thread, or on the one that cancels a copy that waits): left to
    /// the scheduler.
    fn copy_end(&self, id: i64, end: JobEnd) {
        let mut state = lock(&self.state);
        state.ends.push((id, end));
        state.woken = true;
        drop(state);
        self.wake.notify_all();
    }

    fn cache_of(&self, id: i64) -> PathBuf {
        self.cache.join(id.to_string())
    }

    /// What is left of the temporary copy of `share`, deleted from the
    /// list: its `copy_path` when it is in the cache and still there, then
    /// its cache folder. A `copy_path` outside the cache (the original, or
    /// a Discord copy kept in the library) is never touched. Errors are
    /// logged only.
    pub(crate) fn forget_copy_of(&self, share: &Share) {
        if let Some(copy) = &share.copy_path
            && copy.starts_with(&self.cache)
            && copy.is_file()
            && let Err(e) = std::fs::remove_file(copy)
        {
            tracing::warn!("{} not deleted: {e}", copy.display());
        }
        self.remove_cache(share.id);
    }

    /// Deletes the cache folder of the share `id`.
    fn remove_cache(&self, id: i64) {
        let dir = self.cache_of(id);
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::warn!("{} not deleted: {e}", dir.display()),
        }
    }

    /// The share `id` and its media; `None`: gone (deleted with its media),
    /// or no index.
    fn load(&self, env: &dyn ShareEnv, id: i64) -> Option<(Share, MediaItem)> {
        let loaded = env.app_state().with_library(|library| {
            let share = library.share(id)?;
            let item = library.get(share.media_id)?;
            Ok::<_, LibraryError>((share, item))
        });
        match loaded {
            Ok(Ok(loaded)) => Some(loaded),
            Ok(Err(LibraryError::NotFound(_))) | Err(_) => None,
            Ok(Err(e)) => {
                tracing::warn!("share {id} not read: {e}");
                None
            }
        }
    }

    /// Changes the share `id` if it is still open, and tells the windows.
    /// `None`, nothing written: it was cancelled meanwhile, or deleted with
    /// its media (or the index failed): whoever works on it stops.
    fn patch(&self, env: &dyn ShareEnv, id: i64, change: impl FnOnce(&mut Share)) -> Option<Share> {
        let written = env
            .app_state()
            .with_library(|library| -> Result<_, LibraryError> {
                let mut share = library.share(id)?;
                if !share.stage.is_open() {
                    return Ok(None);
                }
                change(&mut share);
                library.update_share(&share)?;
                let share = library.share(id)?;
                let item = library.get(share.media_id)?;
                Ok(Some((share, item)))
            });
        match written {
            Ok(Ok(Some((share, item)))) => {
                send(env.events(), SHARE_CHANGED, &self.item(&share, &item));
                Some(share)
            }
            Ok(Ok(None)) | Ok(Err(LibraryError::NotFound(_))) | Err(_) => None,
            Ok(Err(e)) => {
                tracing::warn!("share {id} not written: {e}");
                None
            }
        }
    }

    /// Sets the upload status of the media `media_id` and tells the
    /// windows. A media shared with a link keeps it, whatever happens to
    /// another share of it.
    fn mark_media(
        &self,
        env: &dyn ShareEnv,
        media_id: i64,
        status: UploadStatus,
        url: Option<&str>,
    ) {
        let marked = env
            .app_state()
            .with_library(|library| -> Result<_, LibraryError> {
                let item = library.get(media_id)?;
                let keep = status != UploadStatus::Done && item.upload_status == UploadStatus::Done;
                if keep || (item.upload_status == status && item.share_url.as_deref() == url) {
                    return Ok(None);
                }
                library.set_upload_state(media_id, status, url)?;
                library.get(media_id).map(Some)
            });
        match marked {
            Ok(Ok(Some(item))) => send(
                env.events(),
                LIBRARY_CHANGED,
                &LibraryChange {
                    updated: vec![item],
                    ..LibraryChange::default()
                },
            ),
            Ok(Ok(None)) | Ok(Err(LibraryError::NotFound(_))) | Err(_) => {}
            Ok(Err(e)) => tracing::warn!("upload state of media {media_id} not written: {e}"),
        }
    }

    /// A share of the media `media_id` was closed without a link
    /// (`closed`: failed, or none when cancelled): its card shows what its
    /// other shares with a link are at. One that is done keeps its link,
    /// one that is open keeps the media queued or uploading.
    fn settle_media(&self, env: &dyn ShareEnv, media_id: i64, closed: UploadStatus) {
        let sending = lock(&self.state)
            .sending
            .as_ref()
            .map(|sending| sending.share_id);
        let others = env
            .app_state()
            .with_library(|library| library.shares_of(media_id));
        let Ok(Ok(others)) = others else {
            return;
        };
        let mut linked = others.iter().filter(|share| share.destination != "discord");
        let status = if linked.clone().any(|share| share.stage == ShareStage::Done) {
            return;
        } else if linked.clone().any(|share| share.stage.is_open()) {
            let uploading = linked.any(|share| share.stage.is_open() && Some(share.id) == sending);
            if uploading {
                UploadStatus::Uploading
            } else {
                UploadStatus::Queued
            }
        } else {
            closed
        };
        self.mark_media(env, media_id, status, None);
    }

    /// Whether the share `id` is still open. `false`: cancelled, or deleted
    /// with its media. An index that fails says nothing: `true`.
    fn alive(&self, env: &dyn ShareEnv, id: i64) -> bool {
        let open = env
            .app_state()
            .with_library(|library| match library.share(id) {
                Ok(share) => share.stage.is_open(),
                Err(e) => !matches!(e, LibraryError::NotFound(_)),
            });
        open.unwrap_or(true)
    }

    /// `text` without the secrets the share `share` uses.
    fn scrub(&self, env: &dyn ShareEnv, share: &Share, text: &str) -> String {
        let mut secrets: Vec<(String, String)> = [FIRESHARE_TOKEN, FIRESHARE_PASSWORD]
            .into_iter()
            .filter_map(|key| env.secret(key).map(|value| (key.to_owned(), value)))
            .collect();
        if let Some(Destination::Sxcu(name)) = Destination::parse(&share.destination)
            && let Ok(uploader) = load_uploader(env, &name)
        {
            secrets.extend(sxcu::split_secrets(&uploader).1);
        }
        if share.destination == YOUTUBE
            && let Some(session) = share.chunk_key.as_ref().filter(|key| !key.is_empty())
        {
            secrets.push((String::new(), session.clone()));
            if let Some((_, query)) = session.split_once('?') {
                secrets.push((String::new(), query.to_owned()));
            }
        }
        redact(text, &secrets)
    }

    /// The share `id` failed for good: said in its row, in a toast and on
    /// the card of its media; its copy in the cache is deleted.
    fn fail(&self, env: &dyn ShareEnv, id: i64, title: &str, detail: Option<&str>) {
        self.remove_cache(id);
        let Some((share, item)) = self.load(env, id) else {
            return;
        };
        let title = self.scrub(env, &share, title);
        let error = match detail.filter(|detail| !detail.is_empty()) {
            Some(detail) => format!("{title} ({})", self.scrub(env, &share, detail)),
            None => title.clone(),
        };
        tracing::warn!("share {id} of {} failed: {error}", item.name);
        let failed = self.patch(env, id, |share| {
            share.stage = ShareStage::Failed;
            share.progress = 0.0;
            share.error = Some(error);
            share.next_try_ms = None;
            share.copy_path = None;
            forget_session(share);
        });
        if failed.is_none() {
            return;
        }
        if share.destination != "discord" {
            self.settle_media(env, share.media_id, UploadStatus::Failed);
        }
        // One of a batch: told with the others, once they are all over.
        if self.in_batch(&share) {
            self.batch_check(env);
            return;
        }
        env.toast(Toast::error(tr(
            "toast.share_failed",
            &[("name", &item.name), ("title", &title)],
        )));
    }

    /// What the scheduler does once, when the app starts.
    fn resume(&self, env: &dyn ShareEnv) {
        let app = env.app_state();
        let open = match app.with_library(|library| library.open_shares()) {
            Ok(Ok(open)) => open,
            Ok(Err(e)) => {
                tracing::warn!("open shares not read: {e}");
                return;
            }
            // No index (told at startup): nothing is known of the cache.
            Err(_) => return,
        };
        let no_youtube = env.youtube_absent();
        for share in &open {
            // Asked with another version: nothing here can end it.
            if no_youtube && share.destination == YOUTUBE {
                let why = if unconfirmed(share) {
                    look_first()
                } else {
                    tr("error.youtube.absent", &[])
                };
                self.fail(env, share.id, &why, None);
                continue;
            }
            let copy_missing = share.copy_path.as_ref().is_none_or(|copy| !copy.is_file());
            let again = match share.stage {
                ShareStage::Pending => false,
                // The export it waited for died with the app.
                ShareStage::Copying => true,
                ShareStage::Uploading => copy_missing,
                // YouTube may have the whole video: never another copy.
                ShareStage::Linking if unconfirmed(share) => false,
                // The file is on the server: only its id is needed.
                ShareStage::Linking | ShareStage::Publishing => share.remote_id.is_none(),
                ShareStage::Done | ShareStage::Failed | ShareStage::Cancelled => false,
            };
            if again {
                tracing::info!("share {}: its copy is made again", share.id);
                self.patch(env, share.id, |share| {
                    share.stage = ShareStage::Pending;
                    forget_copy(share);
                });
            }
        }
        if !open.is_empty() {
            tracing::info!("{} open shares go on", open.len());
        }

        // The folders of the shares that are gone or closed. A Discord
        // share that is done keeps its own: its picture may be on the
        // clipboard. A share that cannot be read now keeps it too: only a
        // share known to be gone or closed loses its copy.
        let Ok(entries) = std::fs::read_dir(&self.cache) else {
            return;
        };
        for entry in entries.flatten() {
            let id = entry.file_name().to_string_lossy().parse::<i64>().ok();
            let kept = id.is_some_and(|id| match app.with_library(|library| library.share(id)) {
                Ok(Ok(share)) => {
                    share.stage.is_open()
                        || (share.stage == ShareStage::Done && share.destination == "discord")
                }
                Ok(Err(LibraryError::NotFound(_))) => false,
                Ok(Err(e)) => {
                    tracing::warn!("share {id} not read, its cache is kept: {e}");
                    true
                }
                Err(_) => true,
            });
            if kept {
                continue;
            }
            let path = entry.path();
            let removed = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            match removed {
                Ok(()) => tracing::info!("orphan share cache {} deleted", path.display()),
                Err(e) => tracing::warn!("{} not deleted: {e}", path.display()),
            }
        }
    }

    /// One look of the scheduler at the open shares: those that wait are
    /// prepared, then an upload is started if none runs. Returns how long
    /// until a share that waits for another try is due.
    fn pass(&self, env: &Arc<dyn ShareEnv>) -> Option<Duration> {
        let app = env.app_state();
        let read = || match app.with_library(|library| library.open_shares()) {
            Ok(Ok(open)) => Some(open),
            Ok(Err(e)) => {
                tracing::warn!("open shares not read: {e}");
                None
            }
            Err(_) => None,
        };
        let due = |share: &Share, now: i64| share.next_try_ms.is_none_or(|at| at <= now);

        // Each one once: one that stays pending is not prepared in a loop.
        let mut prepared = HashSet::new();
        let open = loop {
            let open = read()?;
            let now = env.now_ms();
            let waiting: Vec<&Share> = open
                .iter()
                .filter(|share| share.stage == ShareStage::Pending && due(share, now))
                .filter(|share| !prepared.contains(&share.id))
                .collect();
            if waiting.is_empty() {
                break open;
            }
            for share in waiting {
                if self.stopping() {
                    return None;
                }
                prepared.insert(share.id);
                self.prepare(env, share);
            }
        };

        // The share being sent was cancelled, or deleted with its media:
        // its upload (or the wait for its link) is cut, for the next one.
        // The copy of one that is gone is taken out of the queue of the
        // exports (or stopped), as a cancel does.
        let orphans: Vec<JobId> = {
            let mut state = lock(&self.state);
            let is_open = |id: i64| open.iter().any(|share| share.id == id);
            if let Some(sending) = &state.sending
                && !is_open(sending.share_id)
            {
                sending.cancel.store(true, Ordering::SeqCst);
            }
            let gone: Vec<i64> = state
                .copies
                .keys()
                .copied()
                .filter(|id| !is_open(*id))
                .collect();
            gone.iter()
                .filter_map(|id| state.copies.remove(id))
                .map(|copy| copy.job)
                .collect()
        };
        // No lock held: the end of a copy that waits is told right here.
        for job in orphans {
            tracing::info!("the copy of a share that is gone is stopped");
            app.exports.cancel_job(job);
        }

        let now = env.now_ms();
        let game = env.status().game.is_some();
        let signed_out =
            open.iter().any(|share| share.destination == YOUTUBE) && !env.youtube_ready();
        {
            let mut state = lock(&self.state);
            state.game = game;
            state.signed_out = signed_out;
        }
        let next = open
            .iter()
            .filter(|share| {
                matches!(
                    share.stage,
                    ShareStage::Uploading | ShareStage::Linking | ShareStage::Publishing
                )
            })
            .filter(|share| due(share, now))
            // `after_game`: not started while a game runs.
            .filter(|share| !held_by_game(share, game, None))
            .filter(|share| !held_by_account(share, signed_out, None))
            .min_by_key(|share| (!share.manual, share.created_ms, share.id));
        if let Some(share) = next {
            self.start_upload(env, share);
        }

        // The shares that wait for the game to end or for the account, or no
        // longer do: told.
        let (changed, tell): (Vec<i64>, bool) = {
            let mut state = lock(&self.state);
            let sending = state.sending.as_ref().map(|sending| sending.share_id);
            let waits = |share: &Share| held_by_account(share, signed_out, sending);
            let held: HashSet<i64> = open
                .iter()
                .filter(|share| held_by_game(share, game, sending) || waits(share))
                .map(|share| share.id)
                .collect();
            let before = std::mem::replace(&mut state.held, held);
            let waiting = open.iter().any(waits);
            let tell = waiting && !state.signed_out_told;
            state.signed_out_told = waiting;
            let changed = before.symmetric_difference(&state.held).copied().collect();
            (changed, tell)
        };
        // Once, however many wait.
        if tell {
            env.toast(Toast::error(tr("toast.youtube_sign_in", &[])));
        }
        for id in changed {
            if let Some((share, item)) = self.load(&**env, id) {
                send(env.events(), SHARE_CHANGED, &self.item(&share, &item));
            }
        }

        open.iter()
            .filter_map(|share| share.next_try_ms)
            .filter(|at| *at > now)
            .min()
            .map(|at| Duration::from_millis((at - now).unsigned_abs()))
    }

    /// Starts the thread that sends `share`, unless one runs.
    fn start_upload(&self, env: &Arc<dyn ShareEnv>, share: &Share) {
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut state = lock(&self.state);
            if state.stopping || state.sending.is_some() {
                return;
            }
            state.sending = Some(Sending {
                share_id: share.id,
                cancel: Arc::clone(&cancel),
                follows_game: !share.manual || share.destination == YOUTUBE,
            });
        }
        self.apply_throttle(&**env);
        let (id, thread_env) = (share.id, Arc::clone(env));
        let spawned = std::thread::Builder::new()
            .name("clipper-app-upload".into())
            .spawn(move || send_share(thread_env, id, cancel));
        let mut state = lock(&self.state);
        match spawned {
            Ok(thread) => state.sender = Some(thread),
            Err(e) => {
                tracing::error!("share {id} not sent: {e}");
                state.sending = None;
            }
        }
    }

    /// Sets the rate of the upload that runs. An automatic share, while a
    /// game runs, follows the profile of that game (not the one it froze):
    /// capped for `limited`, and for `after_game` (an upload that runs is
    /// not paused); free for `now`. A share asked by hand (but a video for
    /// YouTube, that follows it too), or no game: free.
    /// Never paused: a server drops a request body that stays idle.
    fn apply_throttle(&self, env: &dyn ShareEnv) {
        let status = env.status();
        let game = status.game.is_some();
        let follows = |state: &State| state.sending.as_ref().is_some_and(|s| s.follows_game);
        let config = env.config().ok();
        let mbps = config
            .as_ref()
            .map_or(ShareConfig::default().upload_limit_mbps, |config| {
                config.share.upload_limit_mbps
            });
        // The profiles are read only when they may cap something.
        let capped = game && follows(&lock(&self.state)) && {
            let profiles = env.profiles();
            let running = status
                .game_exe
                .as_deref()
                .and_then(|exe| find_profile(&profiles, exe));
            let default = config.map(|config| config.profile).unwrap_or_default();
            let when = resolve(&default, running.map(|game| &game.overrides)).upload_when;
            when != UploadWhen::Now
        };
        // Under the lock: the rate set is the one of the upload that runs
        // now, never the one of the upload before it.
        let mut state = lock(&self.state);
        state.game = game;
        let rate = if capped && follows(&state) {
            ((f64::from(mbps) * 1_000_000.0) as u64).max(1)
        } else {
            0
        };
        self.throttle.set_rate(rate);
        self.throttle.set_paused(false);
    }

    /// The share `share` waits: its copy is asked (or it needs none).
    fn prepare(&self, env: &Arc<dyn ShareEnv>, share: &Share) {
        if let Err(failure) = self.try_prepare(env, share) {
            failure.report();
            self.fail(&**env, share.id, &failure.title, failure.detail.as_deref());
        }
    }

    fn try_prepare(&self, env: &Arc<dyn ShareEnv>, share: &Share) -> Result<(), Failure> {
        let app = env.app_state();
        let item = match app.with_library(|library| library.get(share.media_id)) {
            Ok(Ok(item)) => item,
            // Deleted with its media (its row goes with it), or no index.
            _ => return Ok(()),
        };
        let prefs = prefs_of(share)?;
        let kind = Destination::parse(&share.destination).ok_or_else(|| {
            Failure::logged(
                bad_settings(),
                format!("unknown destination {}", share.destination),
            )
        })?;
        let bytes = std::fs::metadata(&item.path)
            .map_err(|e| Failure::io(source_gone(), &item.path, &e))?
            .len();
        let config = env.config().map_err(Failure::new)?;
        if kind == Destination::Discord {
            return self.prepare_discord(env, share, &item, &prefs, bytes, &config);
        }

        // The copy of an earlier try, kept while the share waited.
        if share.copy_path.as_ref().is_some_and(|copy| copy.is_file()) {
            self.patch(&**env, share.id, |share| {
                share.stage = ShareStage::Uploading;
                share.progress = 0.0;
            });
            return Ok(());
        }
        // The file sent is the original: only read, never deleted.
        let as_it_is = |file: &Path| {
            self.patch(&**env, share.id, |share| {
                forget_copy(share);
                share.stage = ShareStage::Uploading;
                share.copy_path = Some(file.to_path_buf());
            });
        };
        if item.kind == MediaKind::Screenshot {
            as_it_is(&item.path);
            return Ok(());
        }
        let info =
            clipper_edit::analyze(&item.path).map_err(|e| Failure::logged(unreadable_clip(), e))?;
        if kind == Destination::YouTube {
            let sound = prefs.youtube.as_ref().and_then(|chosen| chosen.sound);
            let plan = clipper_edit::original_plan(&info, sound, &stem(&item))
                .map_err(|refusal| Failure::new(words::share_refusal(&refusal)))?;
            let Some(plan) = plan else {
                as_it_is(&item.path);
                return Ok(());
            };
            let dir = self.cache_of(share.id);
            std::fs::create_dir_all(&dir).map_err(|e| Failure::io(copy_not_started(), &dir, &e))?;
            return self.enqueue(env, share, &item, info, plan, dir, false);
        }
        if prefs.as_is && clipper_edit::fits_as_is(&info, ShareCopy::Web, bytes) {
            as_it_is(&item.path);
            return Ok(());
        }
        let plan =
            clipper_edit::share_plan(&info, ShareCopy::Web, audio_of(&prefs), &stem(&item), 1.0)
                .map_err(|refusal| Failure::new(words::share_refusal(&refusal)))?;
        // Refused before anything is encoded when the copy cannot fit.
        if let Destination::Sxcu(name) = &kind {
            let uploader = load_uploader(&**env, name).map_err(Failure::new)?;
            let expected = expected_bytes(&plan);
            if let Some(max) = uploader.max_bytes.filter(|max| expected > *max) {
                return Err(Failure::logged(
                    tr(
                        "share.too_big_for",
                        &[
                            ("name", &uploader.name),
                            ("size", &expected.div_ceil(1_000_000)),
                            ("max", &(max / 1_000_000)),
                        ],
                    ),
                    format!("about {expected} bytes expected, limit {max} bytes"),
                ));
            }
        }
        let dir = self.cache_of(share.id);
        std::fs::create_dir_all(&dir).map_err(|e| Failure::io(copy_not_started(), &dir, &e))?;
        self.enqueue(env, share, &item, info, plan, dir, false)
    }

    /// A share to Discord that waits: a picture goes to the clipboard at
    /// once (as a JPEG file when the PNG is over the limit), an export of
    /// the editor that fits too; a clip gets its copy, beside the original.
    fn prepare_discord(
        &self,
        env: &Arc<dyn ShareEnv>,
        share: &Share,
        item: &MediaItem,
        prefs: &SharePrefs,
        bytes: u64,
        config: &Config,
    ) -> Result<(), Failure> {
        let limit = discord_limit(&config.share);
        if item.kind == MediaKind::Screenshot {
            if bytes <= limit {
                self.discord_done(&**env, share.id, ForDiscord::Image(item.path.clone()), None);
                return Ok(());
            }
            let dir = self.cache_of(share.id);
            std::fs::create_dir_all(&dir).map_err(|e| Failure::io(copy_not_started(), &dir, &e))?;
            let jpeg = dir.join(format!("{}.jpg", stem(item)));
            env.jpeg(&item.path, &jpeg)
                .map_err(|e| Failure::with(copy_failed(), e))?;
            let size = std::fs::metadata(&jpeg).map_or(u64::MAX, |meta| meta.len());
            if size > limit {
                return Err(Failure::with(discord_too_big(), megabytes(size, limit)));
            }
            self.discord_done(&**env, share.id, ForDiscord::File(jpeg.clone()), Some(jpeg));
            return Ok(());
        }
        let info =
            clipper_edit::analyze(&item.path).map_err(|e| Failure::logged(unreadable_clip(), e))?;
        let copy = ShareCopy::Discord { limit_bytes: limit };
        if prefs.as_is && clipper_edit::fits_as_is(&info, copy, bytes) {
            self.discord_done(&**env, share.id, ForDiscord::File(item.path.clone()), None);
            return Ok(());
        }
        let plan = clipper_edit::share_plan(&info, copy, audio_of(prefs), &stem(item), 1.0)
            .map_err(|refusal| Failure::new(words::share_refusal(&refusal)))?;
        let dir = item
            .path
            .parent()
            .ok_or_else(|| Failure::logged(copy_not_started(), "the clip has no folder"))?
            .to_path_buf();
        self.enqueue(env, share, item, info, plan, dir, false)
    }

    /// Puts the copy `plan` of the share `share` in the queue of the
    /// exports; it is then `copying`. The exports closed (the app exits):
    /// left as it is, for the next launch.
    #[allow(clippy::too_many_arguments)]
    fn enqueue(
        &self,
        env: &Arc<dyn ShareEnv>,
        share: &Share,
        item: &MediaItem,
        info: SourceInfo,
        plan: ExportPlan,
        out_dir: PathBuf,
        retried: bool,
    ) -> Result<(), Failure> {
        let id = share.id;
        let end_env = Arc::clone(env);
        let on_end: OnEnd = Box::new(move |end| end_env.app_state().shares.copy_end(id, end));
        let job = ExportJob {
            media_id: item.id,
            source: item.path.clone(),
            info,
            plan,
            out_dir,
            created: None,
            priority: if share.manual {
                Priority::ManualShare
            } else {
                Priority::AutoShare
            },
            // A Discord copy is indexed once it is known to fit.
            index: false,
            replace: false,
            on_end: Some(on_end),
        };
        let export_env: Arc<dyn ExportEnv> = Arc::clone(env) as Arc<dyn ExportEnv>;
        let job = match exports::enqueue(export_env, env.exporter(), job) {
            Ok(job) => job,
            // The app exits (told by the state of the queue, not by its text).
            Err(_) if env.app_state().exports.is_closed() || self.stopping() => return Ok(()),
            Err(message) => return Err(Failure::logged(copy_not_started(), message)),
        };
        lock(&self.state)
            .copies
            .insert(id, CopyJob { job, retried });
        let copying = self.patch(&**env, id, |share| {
            // A new copy is a new file for the server.
            forget_copy(share);
            share.stage = ShareStage::Copying;
            share.error = None;
            share.next_try_ms = None;
        });
        if copying.is_none() {
            // Cancelled meanwhile.
            lock(&self.state).copies.remove(&id);
            env.app_state().exports.cancel_job(job);
        }
        Ok(())
    }

    /// The copy of the share `id` ended (on the scheduler thread).
    fn copy_ended(&self, env: &Arc<dyn ShareEnv>, id: i64, end: JobEnd) {
        let retried = lock(&self.state)
            .copies
            .remove(&id)
            .is_some_and(|copy| copy.retried);
        let loaded = self
            .load(&**env, id)
            .filter(|(share, _)| share.stage == ShareStage::Copying);
        let Some((share, item)) = loaded else {
            // Cancelled, or deleted with its media: its copy has no use.
            if let JobEnd::Done(path) = &end {
                let _ = std::fs::remove_file(path);
            }
            self.remove_cache(id);
            return;
        };
        match end {
            // The app exits: the share stays as it is, and its copy is made
            // again at the next launch.
            JobEnd::Cancelled if self.stopping() => {
                tracing::info!("share {id}: its copy was cut, it will go on");
            }
            // Cut by something else (a share cancelled by hand is closed
            // before its copy is): its copy is asked again.
            JobEnd::Cancelled => {
                tracing::info!("share {id}: its copy was cut, it is asked again");
                self.remove_cache(id);
                self.patch(&**env, id, |share| {
                    share.stage = ShareStage::Pending;
                    forget_copy(share);
                });
            }
            // Its reason, in English, is in the log of the exports.
            JobEnd::Failed(_) => {
                let title = if item.path.is_file() {
                    copy_failed()
                } else {
                    source_gone()
                };
                self.fail(&**env, id, &title, None);
            }
            JobEnd::Done(path) if share.destination == "discord" => {
                self.discord_copied(env, &share, &item, path, retried);
            }
            JobEnd::Done(path) => {
                let ready = self.patch(&**env, id, |share| {
                    share.stage = ShareStage::Uploading;
                    share.progress = 0.0;
                    share.copy_path = Some(path);
                });
                if ready.is_none() {
                    self.remove_cache(id);
                }
            }
        }
    }

    /// The Discord copy `path` is written: over the limit, it is deleted
    /// and made once more with less bitrate; else it is indexed and put on
    /// the clipboard.
    fn discord_copied(
        &self,
        env: &Arc<dyn ShareEnv>,
        share: &Share,
        item: &MediaItem,
        path: PathBuf,
        retried: bool,
    ) {
        let limit = env
            .config()
            .map_or(discord_limit(&ShareConfig::default()), |config| {
                discord_limit(&config.share)
            });
        let size = std::fs::metadata(&path).map_or(u64::MAX, |meta| meta.len());
        if size <= limit {
            let created = std::fs::metadata(&item.path)
                .and_then(|meta| meta.created())
                .ok();
            exports::index(&**env, &path, created);
            self.discord_done(&**env, share.id, ForDiscord::File(path.clone()), Some(path));
            return;
        }
        let _ = std::fs::remove_file(&path);
        let too_big = || Failure::with(discord_too_big(), megabytes(size, limit));
        let again = if retried {
            Err(too_big())
        } else {
            tracing::info!(
                "share {}: Discord copy over the limit, made again",
                share.id
            );
            let copy = ShareCopy::Discord { limit_bytes: limit };
            prefs_of(share).and_then(|prefs| {
                let info = clipper_edit::analyze(&item.path)
                    .map_err(|e| Failure::logged(unreadable_clip(), e))?;
                let plan = clipper_edit::share_plan(
                    &info,
                    copy,
                    audio_of(&prefs),
                    &stem(item),
                    DISCORD_RETRY_SCALE,
                )
                .map_err(|_| too_big())?;
                let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
                self.enqueue(env, share, item, info, plan, dir, true)
            })
        };
        if let Err(failure) = again {
            failure.report();
            self.fail(&**env, share.id, &failure.title, failure.detail.as_deref());
        }
    }

    /// A share to Discord is ready: `what` goes to the clipboard, the
    /// share is done (`copy`: the file made for it, kept).
    fn discord_done(&self, env: &dyn ShareEnv, id: i64, what: ForDiscord, copy: Option<PathBuf>) {
        // One of a batch: its files go to the clipboard together, once all
        // are ready.
        let quiet = self
            .load(env, id)
            .is_some_and(|(share, _)| self.in_batch(&share));
        if !quiet && let Err(e) = put_for_discord(env, &what) {
            self.fail(env, id, &clipboard_failed(), e.detail.as_deref());
            return;
        }
        let done = self.patch(env, id, |share| {
            share.stage = ShareStage::Done;
            share.progress = 1.0;
            share.error = None;
            share.next_try_ms = None;
            share.copy_path = copy;
        });
        if done.is_some() {
            tracing::info!("share {id}: ready for Discord");
            if quiet {
                self.batch_check(env);
            } else {
                env.toast(Toast::info(discord_ready()));
            }
        }
    }

    /// The upload thread: the share `id` from its stage to its end, or to
    /// its next wait. A share that is closed or gone when it stops (done,
    /// failed, cancelled, deleted with its media) leaves no copy behind.
    fn send(&self, env: &dyn ShareEnv, id: i64, cancel: &AtomicBool) {
        self.run_stages(env, id, cancel);
        let closed = env
            .app_state()
            .with_library(|library| match library.share(id) {
                Ok(share) => !share.stage.is_open(),
                Err(e) => matches!(e, LibraryError::NotFound(_)),
            });
        if closed == Ok(true) {
            self.remove_cache(id);
        }
    }

    fn run_stages(&self, env: &dyn ShareEnv, id: i64, cancel: &AtomicBool) {
        loop {
            if self.stopping() {
                return;
            }
            let Some((share, item)) = self.load(env, id) else {
                self.remove_cache(id);
                return;
            };
            let step = match share.stage {
                ShareStage::Uploading => self.upload(env, &share, &item, cancel),
                // YouTube is asked what it has, by the upload itself.
                ShareStage::Linking if share.destination == YOUTUBE => {
                    self.upload(env, &share, &item, cancel)
                }
                ShareStage::Linking => self.link(env, &share, &item, cancel),
                ShareStage::Publishing => self.publish(env, &share, &item),
                ShareStage::Pending | ShareStage::Copying => return,
                // Cancelled meanwhile.
                ShareStage::Done | ShareStage::Failed | ShareStage::Cancelled => {
                    self.remove_cache(id);
                    return;
                }
            };
            match step {
                Ok(true) => {}
                Ok(false) => return,
                Err(error) => {
                    self.step_failed(env, id, error);
                    return;
                }
            }
        }
    }

    /// Sends the file of `share`. `Ok(true)`: sent, the next stage is to
    /// run; `Ok(false)`: nothing more to do here.
    fn upload(
        &self,
        env: &dyn ShareEnv,
        share: &Share,
        item: &MediaItem,
        cancel: &AtomicBool,
    ) -> Result<bool, StepError> {
        let id = share.id;
        let prefs = prefs_of(share)?;
        let file = share
            .copy_path
            .clone()
            .filter(|file| file.is_file())
            .ok_or_else(|| {
                Failure::new(if share.stage == ShareStage::Linking {
                    look_first()
                } else {
                    source_gone()
                })
            })?;
        let unreadable = |e: std::io::Error| Failure::io(source_gone(), &file, &e);
        let name = match Destination::parse(&share.destination) {
            Some(Destination::Fireshare) => None,
            Some(Destination::Sxcu(name)) => Some(name),
            Some(Destination::YouTube) => {
                return self.upload_youtube(env, share, item, &prefs, &file, cancel);
            }
            // Nothing is ever sent to Discord: a row that says so is wrong.
            Some(Destination::Discord) | None => {
                let detail = format!("nothing to upload to {}", share.destination);
                return Err(Failure::logged(bad_settings(), detail).into());
            }
        };
        let transport = env.http();
        self.mark_media(env, share.media_id, UploadStatus::Uploading, None);
        let mut last_rate = Instant::now();
        let mut shown = 0.0f32;

        if let Some(name) = name {
            let uploader = load_uploader(env, &name).map_err(Failure::new)?;
            let mut progress = |sent: u64, total: u64| {
                if last_rate.elapsed() >= THROTTLE_EVERY {
                    last_rate = Instant::now();
                    self.apply_throttle(env);
                }
                let done = fraction(sent, total);
                if done >= shown + PROGRESS_STEP {
                    shown = done;
                    let written = self.patch(env, id, |share| share.progress = done);
                    // Cancelled, or deleted with its media: nothing more
                    // is sent.
                    if written.is_none() && !self.alive(env, id) {
                        cancel.store(true, Ordering::SeqCst);
                    }
                }
            };
            let mut ctl = Control {
                cancel,
                throttle: &self.throttle,
                progress: &mut progress,
            };
            let url = transport.sxcu_upload(&uploader, &file, &mut ctl)?;
            return Ok(self.finish(env, id, item, Some(url), None));
        }

        let config = env.config().map_err(Failure::new)?;
        let server = fireshare_access(env, &config)?;
        let image = item.kind == MediaKind::Screenshot;
        let remote_id = video_id(&file).map_err(unreadable)?;
        let after_link = if prefs.public && !image {
            ShareStage::Publishing
        } else {
            ShareStage::Linking
        };

        // Chunks were confirmed by an earlier try: the last answer may be
        // the one that was lost. A file the server has is not sent again.
        if share.chunks_confirmed > 0
            && let Ok(url) =
                transport.fireshare_link(&server, &remote_id, image, cancel, LinkWait::Now)
        {
            tracing::info!("share {id}: the server has the file already");
            let linked = self.patch(env, id, |share| {
                share.remote_id = Some(remote_id.clone());
                share.url = Some(url.clone());
                share.chunks_confirmed = 0;
                share.chunk_key = None;
                share.progress = 0.0;
                share.stage = after_link;
            });
            return Ok(match linked {
                Some(_) if after_link == ShareStage::Publishing => true,
                Some(_) => self.finish(env, id, item, None, None),
                None => false,
            });
        }

        let chunked = std::fs::metadata(&file).map_err(unreadable)?.len() > SIMPLE_MAX;
        // The chunks confirmed belong to their key: without it, from the
        // first one again, under a new key.
        let kept = share
            .chunk_key
            .clone()
            .filter(|key| chunked && !key.is_empty() && share.chunks_confirmed > 0);
        let mut resume = ChunkState {
            confirmed: if kept.is_some() {
                share.chunks_confirmed
            } else {
                0
            },
            check_sum: match kept {
                Some(key) => key,
                None if chunked => new_chunk_key(),
                None => String::new(),
            },
        };
        let key = Some(resume.check_sum.clone()).filter(|key| !key.is_empty());
        let started = self.patch(env, id, |share| {
            share.remote_id = Some(remote_id.clone());
            share.chunk_key = key.clone();
            share.chunks_confirmed = resume.confirmed;
            share.error = None;
            share.next_try_ms = None;
        });
        if started.is_none() {
            return Ok(false);
        }

        let meta = UploadMeta {
            title: stem(item),
            game: Some(item.game.clone()),
            last_modified_ms: item.mtime_ms,
            image,
        };
        // What the server confirmed, kept as the upload goes: a crash, or
        // a PC switched off, resumes after it.
        let mut confirmed = resume.confirmed;
        let mut restarted = false;
        let mut progress = |sent: u64, total: u64| {
            if last_rate.elapsed() >= THROTTLE_EVERY {
                last_rate = Instant::now();
                self.apply_throttle(env);
            }
            let done = fraction(sent, total);
            let mut chunks = None;
            if chunked && !restarted && key.is_some() {
                // The chunk a byte is sent of follows the confirmed ones.
                let n = u32::try_from(sent.saturating_sub(1) / CHUNK).unwrap_or(u32::MAX);
                if n > confirmed {
                    confirmed = n;
                    chunks = Some((n, key.clone()));
                } else if n + 1 < confirmed {
                    // The server lost the set: the upload started again
                    // under a key known when it ends.
                    restarted = true;
                    chunks = Some((0, None));
                }
            }
            if chunks.is_some() || done >= shown + PROGRESS_STEP || done < shown {
                shown = done;
                let written = self.patch(env, id, |share| {
                    share.progress = done;
                    if let Some((n, key)) = chunks {
                        share.chunks_confirmed = n;
                        share.chunk_key = key;
                    }
                });
                // Cancelled, or deleted with its media: nothing more is
                // sent.
                if written.is_none() && !self.alive(env, id) {
                    cancel.store(true, Ordering::SeqCst);
                }
            }
        };
        let mut ctl = Control {
            cancel,
            throttle: &self.throttle,
            progress: &mut progress,
        };
        let sent = transport.fireshare_upload(&server, &file, &meta, &mut resume, &mut ctl);
        match sent {
            Ok(outcome) => {
                tracing::info!("share {id}: sent to Fireshare ({outcome:?})");
                let linking = self.patch(env, id, |share| {
                    share.stage = ShareStage::Linking;
                    share.progress = 0.0;
                    share.chunks_confirmed = 0;
                    share.chunk_key = None;
                });
                Ok(linking.is_some())
            }
            Err(error) => {
                // Where it stands, for the next try.
                self.patch(env, id, |share| {
                    share.chunks_confirmed = resume.confirmed;
                    share.chunk_key =
                        Some(resume.check_sum.clone()).filter(|key| chunked && !key.is_empty());
                });
                Err(error.into())
            }
        }
    }

    /// Sends the video `file` of `share` to YouTube, from where the last try
    /// stopped. `Ok(false)`: done, or it waits for the account.
    fn upload_youtube(
        &self,
        env: &dyn ShareEnv,
        share: &Share,
        item: &MediaItem,
        prefs: &SharePrefs,
        file: &Path,
        cancel: &AtomicBool,
    ) -> Result<bool, StepError> {
        let id = share.id;
        let chosen = prefs
            .youtube
            .as_ref()
            .ok_or_else(|| Failure::logged(bad_settings(), "nothing chosen for YouTube"))?;
        self.mark_media(env, share.media_id, UploadStatus::Uploading, None);
        let started = self.patch(env, id, |share| {
            share.error = None;
            share.next_try_ms = None;
        });
        if started.is_none() {
            return Ok(false);
        }
        // Cancelled, or deleted with its media: nothing more is sent.
        let check = |written: Option<Share>| {
            if written.is_none() && !self.alive(env, id) {
                cancel.store(true, Ordering::SeqCst);
            }
        };
        let mut resume = Resume {
            session: share.chunk_key.clone().filter(|key| !key.is_empty()),
            confirmed: u64::from(share.chunks_confirmed) * YOUTUBE_BLOCK,
            whole: unconfirmed(share),
        };
        let mut known = share.chunks_confirmed;
        let mut on_change = |now: &Resume| {
            let confirmed = u32::try_from(now.confirmed / YOUTUBE_BLOCK).unwrap_or(u32::MAX);
            // The try before went forward: it does not count.
            let forward = confirmed > known;
            known = confirmed;
            check(self.patch(env, id, |share| {
                share.chunk_key = now.session.clone();
                share.chunks_confirmed = confirmed;
                if forward {
                    share.attempts = 0;
                }
            }));
        };
        let mut last_rate = Instant::now();
        let mut shown = 0.0f32;
        let mut stage = share.stage;
        // Bytes left this time; else YouTube was only asked what it has.
        let mut left = false;
        let mut progress = |sent: u64, total: u64| {
            left = true;
            if last_rate.elapsed() >= THROTTLE_EVERY {
                last_rate = Instant::now();
                self.apply_throttle(env);
            }
            // Told before the last bytes leave: from then on YouTube may
            // have the whole video.
            let now = if sent >= total {
                ShareStage::Linking
            } else {
                ShareStage::Uploading
            };
            let done = fraction(sent, total);
            if now != stage || done >= shown + PROGRESS_STEP {
                shown = done;
                stage = now;
                check(self.patch(env, id, |share| {
                    share.stage = now;
                    share.progress = if now == ShareStage::Linking {
                        0.0
                    } else {
                        done
                    };
                }));
            }
        };
        let mut ctl = Control {
            cancel,
            throttle: &self.throttle,
            progress: &mut progress,
        };
        let sent = env.http().youtube_upload(
            env.app_state().youtube.endpoints(),
            &*env.youtube(),
            file,
            &chosen.meta,
            &mut resume,
            &mut on_change,
            &mut ctl,
        );
        match sent {
            Ok(video) => {
                // Not after a disconnection: the name was just forgotten.
                if let Some(channel) = &video.channel
                    && self.alive(env, id)
                    && let Err(e) =
                        crate::youtube::set_channel(env.app_state(), env.events(), Some(channel))
                {
                    tracing::warn!("the name of the YouTube channel is not kept: {e}");
                }
                let private = google::Visibility::Private;
                let hidden = video.visibility == Some(private) && chosen.meta.visibility != private;
                let url = format!("https://youtu.be/{}", video.id);
                Ok(self.finish(env, id, item, Some(url), hidden.then(stayed_private)))
            }
            // It waits for the account, with its copy and its session.
            Err(UploadError::Permanent(Problem::SignInAgain)) => {
                // Cancelled by a disconnection: another account may be
                // signed in by now.
                if self.alive(env, id) {
                    tracing::info!("share {id} waits for the YouTube account");
                    env.youtube_ended();
                }
                Ok(false)
            }
            // Taken without the id of the video, or perhaps taken: only a
            // refusal of the bytes that just left says it was not.
            Err(UploadError::Permanent(problem))
                if matches!(problem, Problem::NoLink { .. })
                    || (stage == ShareStage::Linking
                        && !(left && matches!(problem, Problem::YouTube(_)))) =>
            {
                Err(Failure::logged(look_first(), problem).into())
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Waits for Fireshare to have the file of `share`, and takes its link.
    fn link(
        &self,
        env: &dyn ShareEnv,
        share: &Share,
        item: &MediaItem,
        cancel: &AtomicBool,
    ) -> Result<bool, StepError> {
        let prefs = prefs_of(share)?;
        let config = env.config().map_err(Failure::new)?;
        let server = fireshare_access(env, &config)?;
        let image = item.kind == MediaKind::Screenshot;
        let remote_id = share
            .remote_id
            .clone()
            .ok_or_else(|| Failure::logged(bad_settings(), "no remote id"))?;
        let url =
            env.http()
                .fireshare_link(&server, &remote_id, image, cancel, LinkWait::Published)?;
        if prefs.public && !image {
            let publishing = self.patch(env, share.id, |share| {
                share.url = Some(url);
                share.stage = ShareStage::Publishing;
            });
            return Ok(publishing.is_some());
        }
        Ok(self.finish(env, share.id, item, Some(url), None))
    }

    /// Makes the video of `share` public; whatever happens, the share is
    /// done: its link works, and a note says why the video stayed private.
    fn publish(
        &self,
        env: &dyn ShareEnv,
        share: &Share,
        item: &MediaItem,
    ) -> Result<bool, StepError> {
        let config = env.config().map_err(Failure::new)?;
        let login = config
            .share
            .fireshare_user
            .clone()
            .filter(|user| !user.trim().is_empty())
            .zip(env.secret(FIRESHARE_PASSWORD));
        let made = match (login, &share.remote_id) {
            (Some((user, password)), Some(remote_id)) => fireshare_access(env, &config)
                .map_err(|failure| failure.title)
                .and_then(|server| {
                    env.http()
                        .fireshare_public(&server, &user, &password, remote_id)
                        .map_err(|error| match error {
                            PublicError::Mfa => mfa(),
                            PublicError::BadLogin => bad_login(),
                            PublicError::Other(error) => words::upload(&error).0,
                        })
                }),
            _ => Err(no_login()),
        };
        let note = made.err().map(|reason| {
            let reason = self.scrub(env, share, &reason);
            tracing::warn!("share {}: the video stayed private ({reason})", share.id);
            format!("{} ({reason})", stayed_private())
        });
        Ok(self.finish(env, share.id, item, None, note))
    }

    /// The share `id` has its link (`url`, or the one in its row): done.
    /// The link goes to the clipboard and in a toast, the media is marked
    /// shared, the copy in the cache is deleted. Always `false`: nothing
    /// more to do.
    fn finish(
        &self,
        env: &dyn ShareEnv,
        id: i64,
        item: &MediaItem,
        url: Option<String>,
        note: Option<String>,
    ) -> bool {
        let done = self.patch(env, id, |share| {
            if url.is_some() {
                share.url = url;
            }
            share.note = note;
            share.stage = ShareStage::Done;
            share.progress = 1.0;
            share.error = None;
            share.next_try_ms = None;
            share.copy_path = None;
            share.chunks_confirmed = 0;
            share.chunk_key = None;
        });
        self.remove_cache(id);
        let Some(share) = done else {
            return false;
        };
        let url = share.url.clone().unwrap_or_default();
        tracing::info!("share {id} of {} done", item.name);
        self.mark_media(env, share.media_id, UploadStatus::Done, Some(&url));
        // One of a batch: its link goes to the clipboard with the others.
        if self.in_batch(&share) {
            self.batch_check(env);
            return false;
        }
        let told = match env.clipboard_text(&url) {
            Ok(()) => tr("toast.link_copied", &[("url", &url)]),
            // Why is in the log ([`ClipboardRefused::logged`]).
            Err(_) => {
                tracing::warn!("share {id}: link not copied");
                tr("toast.share_done", &[("url", &url)])
            }
        };
        let told = if share.destination == YOUTUBE {
            format!("{told} — {}", tr("toast.youtube_preparing", &[]))
        } else {
            told
        };
        env.toast(Toast::info(match &share.note {
            Some(note) => format!("{told} — {note}"),
            None => told,
        }));
        false
    }

    /// A stage of the share `id` failed on the upload thread.
    fn step_failed(&self, env: &dyn ShareEnv, id: i64, error: StepError) {
        let error = match error {
            StepError::Upload(error) => error,
            StepError::Failed(failure) => {
                failure.report();
                self.fail(env, id, &failure.title, failure.detail.as_deref());
                return;
            }
        };
        match error {
            // The app exits: the share stays as it is. Cancelled by hand:
            // its row is closed already, `send` deletes its copy.
            UploadError::Cancelled => {
                if self
                    .load(env, id)
                    .is_none_or(|(share, _)| !share.stage.is_open())
                {
                    self.remove_cache(id);
                }
            }
            UploadError::Transient { retry_after, .. } => {
                let (message, _) = words::upload(&error);
                let Some((share, _)) = self.load(env, id) else {
                    self.remove_cache(id);
                    return;
                };
                let attempts = share.attempts + 1;
                if attempts >= MAX_ATTEMPTS {
                    self.patch(env, id, |share| share.attempts = attempts);
                    if unconfirmed(&share) {
                        self.fail(env, id, &look_first(), Some(&message));
                    } else {
                        self.fail(env, id, &message, None);
                    }
                    return;
                }
                let step = (attempts as usize - 1).min(BACKOFF.len() - 1);
                let wait = BACKOFF[step].max(retry_after.unwrap_or_default());
                let message = self.scrub(env, &share, &message);
                tracing::info!("share {id}: try {attempts} failed ({message}), again in {wait:?}");
                let at = env.now_ms() + i64::try_from(wait.as_millis()).unwrap_or(i64::MAX / 2);
                self.patch(env, id, |share| {
                    share.attempts = attempts;
                    share.error = Some(message);
                    share.next_try_ms = Some(at);
                    share.progress = 0.0;
                });
            }
            UploadError::Permanent(ref problem) => {
                if matches!(problem, Problem::ImagesRefused(_)) {
                    self.set_images_refused(true);
                }
                let (title, detail) = words::upload(&error);
                self.fail(env, id, &title, detail.as_deref());
            }
        }
    }
}

/// The scheduler thread (`clipper-app-shares`).
fn schedule(env: Arc<dyn ShareEnv>) {
    let queue = &env.app_state().shares;
    let guarded = |what: &str, work: &mut dyn FnMut()| {
        if catch_unwind(AssertUnwindSafe(work)).is_err() {
            tracing::error!("the shares go on after a panic ({what})");
        }
    };
    guarded("resume", &mut || queue.resume(&*env));
    loop {
        let ends = {
            let mut state = lock(&queue.state);
            if state.stopping {
                return;
            }
            state.woken = false;
            std::mem::take(&mut state.ends)
        };
        for (id, end) in ends {
            let mut end = Some(end);
            guarded("copy end", &mut || {
                if let Some(end) = end.take() {
                    queue.copy_ended(&env, id, end);
                }
            });
        }
        let mut next = None;
        guarded("pass", &mut || next = queue.pass(&env));

        let mut state = lock(&queue.state);
        if state.stopping {
            return;
        }
        if state.woken {
            continue;
        }
        state.waiting = true;
        // Woken by a request, the end of a copy or of an upload, a game
        // change; or when a share that waits is due. While a share is
        // sent: every second, to see that it is still there.
        let next = match (next, state.sending.is_some()) {
            (Some(wait), true) => Some(wait.min(WATCH_EVERY)),
            (None, true) => Some(WATCH_EVERY),
            (next, false) => next,
        };
        let mut state = match next {
            Some(wait) => {
                queue
                    .wake
                    .wait_timeout(state, wait)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
            }
            None => queue
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner),
        };
        state.waiting = false;
    }
}

/// The upload thread (`clipper-app-upload`): sends the share `id`, then
/// frees the place and wakes the scheduler.
fn send_share(env: Arc<dyn ShareEnv>, id: i64, cancel: Arc<AtomicBool>) {
    let queue = &env.app_state().shares;
    if catch_unwind(AssertUnwindSafe(|| queue.send(&*env, id, &cancel))).is_err() {
        tracing::error!("the upload of share {id} panicked");
        let look = queue
            .load(&*env, id)
            .is_some_and(|(share, _)| unconfirmed(&share));
        let why = if look {
            look_first()
        } else {
            upload_panicked()
        };
        queue.fail(&*env, id, &why, None);
    }
    let mut state = lock(&queue.state);
    state.sending = None;
    state.woken = true;
    // Under the lock, as every change of the rate: the next upload sets
    // its own after this.
    queue.throttle.set_rate(0);
    drop(state);
    queue.wake.notify_all();
}

/// What the user is told when a request cannot be recorded.
fn request_error(error: &LibraryError) -> String {
    match error {
        LibraryError::NotFound(_) => media_gone(),
        LibraryError::ShareExists(_) => already_shared(),
        other => {
            tracing::warn!("share not recorded: {other}");
            tr("share.not_recorded", &[])
        }
    }
}

/// The resolved profile of the media `item`, and the executable of its
/// game: the game that runs if it is its game, else the game profile whose
/// folder is the one of the media, else the default profile.
pub(crate) fn profile_of(
    env: &dyn ShareEnv,
    config: &Config,
    item: &MediaItem,
) -> (clipper_core::config::profile::Profile, Option<String>) {
    let status = env.status();
    let profiles = env.profiles();
    let folder = item.game.to_lowercase();
    let running = status.game_exe.filter(|_| {
        status
            .game
            .as_deref()
            .is_some_and(|name| sanitize_name(name).to_lowercase() == folder)
    });
    let (game, exe) = match running {
        Some(exe) => (find_profile(&profiles, &exe), Some(exe)),
        None => {
            let game = find_profile_by_game(&profiles, &item.game);
            (game, game.map(|game| game.exe.clone()))
        }
    };
    (
        resolve(&config.profile, game.map(|game| &game.overrides)),
        exe,
    )
}

/// The Fireshare server of the settings and its token.
fn fireshare_access(env: &dyn ShareEnv, config: &Config) -> Result<FireshareAccess, Failure> {
    let url = config
        .share
        .fireshare_url
        .clone()
        .filter(|url| !url.trim().is_empty());
    match (url, env.secret(FIRESHARE_TOKEN)) {
        (Some(url), Some(token)) if !token.is_empty() => Ok(FireshareAccess { url, token }),
        _ => Err(Failure::new(fireshare_unset())),
    }
}

/// The frozen settings of `share`.
fn prefs_of(share: &Share) -> Result<SharePrefs, Failure> {
    serde_json::from_str(&share.settings).map_err(|e| Failure::logged(bad_settings(), e))
}

/// What the upload of `share` does while a game runs.
fn upload_when(share: &Share) -> UploadWhen {
    prefs_of(share).map_or(UploadWhen::default(), |prefs| prefs.upload_when)
}

/// Whether `share` waits for the game to end: an automatic share whose
/// settings say `after_game`, ready to be sent (`uploading`, `linking`,
/// `publishing`) but not being sent (`sending`), while a game runs (`game`).
fn held_by_game(share: &Share, game: bool, sending: Option<i64>) -> bool {
    game && !share.manual
        && Some(share.id) != sending
        && matches!(
            share.stage,
            ShareStage::Uploading | ShareStage::Linking | ShareStage::Publishing
        )
        && upload_when(share) == UploadWhen::AfterGame
}

/// Whether `share`, a video ready for YouTube but not being sent
/// (`sending`), waits for the user to sign in (`signed_out`).
fn held_by_account(share: &Share, signed_out: bool, sending: Option<i64>) -> bool {
    signed_out
        && share.destination == YOUTUBE
        && Some(share.id) != sending
        && matches!(share.stage, ShareStage::Uploading | ShareStage::Linking)
}

fn audio_of(prefs: &SharePrefs) -> ShareAudio {
    if prefs.strip_voice {
        ShareAudio::StripVoice
    } else {
        ShareAudio::Default
    }
}

/// The name of the media without its extension: the name of its copy, and
/// its title on the server.
fn stem(item: &MediaItem) -> String {
    Path::new(&item.name).file_stem().map_or_else(
        || item.name.clone(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

/// The size the copy `plan` should have, in bytes.
fn expected_bytes(plan: &ExportPlan) -> u64 {
    let audio: u64 = plan.audio.iter().map(|track| track.bitrate_bps).sum();
    let bits = u128::from(plan.video_bitrate_bps + audio) * u128::from(plan.duration_ms) / 1000;
    u64::try_from(bits / 8).unwrap_or(u64::MAX)
}

/// `size` against `limit` (bytes), in MB of 1 MiB, the unit of the
/// Discord limit of the settings: `10.4 MB, 10 MB at most`.
fn megabytes(size: u64, limit: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    let size = i18n::number(size as f64 / MIB, 1);
    let limit = i18n::number((limit as f64 / MIB).round(), 0);
    tr("share.megabytes", &[("size", &size), ("limit", &limit)])
}

/// Discord's file size limit of the settings, in bytes.
pub(crate) fn discord_limit(share: &ShareConfig) -> u64 {
    u64::from(share.discord_limit_mib) * 1024 * 1024
}

fn put_for_discord(env: &dyn ShareEnv, what: &ForDiscord) -> Result<(), ClipboardRefused> {
    match what {
        ForDiscord::File(file) => env.clipboard_files(std::slice::from_ref(file)),
        ForDiscord::Image(png) => env.clipboard_image(png),
    }
}

/// The copy of `share` is to be made (again): what was known of the file
/// sent (its id on the server, its chunks) is about another file.
fn forget_copy(share: &mut Share) {
    share.progress = 0.0;
    share.copy_path = None;
    share.remote_id = None;
    share.chunks_confirmed = 0;
    share.chunk_key = None;
}

/// A video closed without its link: the address of its upload is a secret
/// with no use left.
fn forget_session(share: &mut Share) {
    if share.destination == YOUTUBE {
        share.chunks_confirmed = 0;
        share.chunk_key = None;
    }
}

fn fraction(sent: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (sent as f64 / total as f64).clamp(0.0, 1.0) as f32
    }
}

/// A new name for a set of chunks on the server: 128 random bits, in
/// hexadecimal. Empty when the system gives none: the upload draws its own
/// (and nothing is resumed before it has ended once).
fn new_chunk_key() -> String {
    let mut bytes = [0u8; 16];
    match getrandom::fill(&mut bytes) {
        Ok(()) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        Err(e) => {
            tracing::warn!("no random chunk key: {e}");
            String::new()
        }
    }
}

pub(crate) mod batch;

#[cfg(test)]
mod tests;
