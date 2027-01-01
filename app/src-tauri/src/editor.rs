//! The editing session: the clip the editor window shows, and its temporary
//! files (`%LOCALAPPDATA%\Captuwured\editor\<token>\`), served to the
//! window by the `edit` protocol ([`crate::edit_protocol`]).
//!
//! There is one session at most ([`EditorSlot`]): loading another clip, or
//! closing the editor window, closes it: its preview proxy being made is
//! cancelled, its folder deleted, and its token answers `404` from then on.
//! What is left of a session after a crash is deleted when the app starts
//! ([`clean_leftovers`]).
//!
//! Locks: the slot ([`AppState::editor`]) is only held for a few statements,
//! never while a file is read or written and never with another lock of the
//! app. [`PROXY_WORK`] is held while a proxy is made, and taken by
//! [`EditorSession::close`] before the folder is deleted; the slot may be
//! taken under it, never the other way round.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use clipper_edit::{ImageStamp, SourceInfo, SourceStamp};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY};

use crate::state::{AppState, lock};

/// Name of the event that asks the editor window to load a clip
/// ([`EditorLoad`]).
pub const EDITOR_LOAD: &str = "editor-load";

/// Name of the event sent while the preview proxy is made
/// ([`ProxyProgress`]).
pub const EDITOR_PROXY_PROGRESS: &str = "editor-proxy-progress";

/// Where the window reads the files of a session: the `edit` protocol as
/// WebView2 names it.
const URL_BASE: &str = "http://edit.localhost";

/// Payload of [`EDITOR_LOAD`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct EditorLoad {
    pub id: i64,
}

/// Payload of [`EDITOR_PROXY_PROGRESS`]: from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct ProxyProgress {
    pub progress: f32,
}

/// What the editor works on.
#[derive(Default)]
pub struct EditorSlot {
    /// The clip the editor window was last asked to show (`editor_open`);
    /// `None` once the window is gone.
    pub pending: Option<i64>,
    pub session: Option<EditorSession>,
    /// Counts the `editor_open`: a window closed before it changed must not
    /// close what a window opened after it asked for
    /// ([`window_closed_since`]). A session installed is no new generation:
    /// a window closed during its load must close it (and a load that ends
    /// once `pending` is `None` is not installed at all).
    pub generation: u64,
}

/// The media loaded in the editor window: a clip, or a screenshot.
pub struct EditorSession {
    pub media_id: i64,
    /// 16 hexadecimal digits, drawn for this session: the first part of the
    /// path of its URLs.
    pub token: String,
    /// The folder of its temporary files.
    pub dir: PathBuf,
    /// The media itself: read, never written.
    pub source: PathBuf,
    pub media: SessionMedia,
    /// Raised when the session closes: the proxy being made stops.
    pub proxy_cancel: Arc<AtomicBool>,
}

/// What the session knows of its media, as it was loaded: what every edit
/// of this session is made on (the `source` an edit sent by the window
/// carries is replaced by it, never trusted).
pub enum SessionMedia {
    Clip {
        info: SourceInfo,
        stamp: SourceStamp,
    },
    Screenshot {
        stamp: ImageStamp,
        /// The previews made so far: the next one is `preview-<previews>.jpg`.
        previews: u32,
    },
}

/// A file of a session, as the `edit` protocol names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditFile {
    /// `source`: the clip itself.
    Source,
    /// `proxy.mp4`: the preview proxy, once made.
    Proxy,
    /// `track-<stream_index>.m4a`: one audio track of the clip, alone.
    Track(usize),
    /// `filmstrip.jpg`.
    Filmstrip,
    /// `screenshot.jpg`: the whole screenshot, unedited, at most
    /// [`PREVIEW_WIDTH`] wide (the crop and the blur zones are drawn on it).
    Screenshot,
    /// `preview-<n>.jpg`: the `n`-th preview of the edited screenshot.
    Preview(u32),
}

/// The widest picture of the screenshot editor ([`EditFile::Screenshot`],
/// [`EditFile::Preview`]).
pub const PREVIEW_WIDTH: u32 = 1600;

/// The number in `name` between `prefix` and `suffix`: digits only.
fn numbered<T: std::str::FromStr>(
    name: &str,
    prefix: &str,
    suffix: &str,
    max_digits: usize,
) -> Option<T> {
    let digits = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
    let valid = !digits.is_empty()
        && digits.len() <= max_digits
        && digits.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| digits.parse().ok()).flatten()
}

impl EditFile {
    /// The file named `name`, if it is one of a session.
    pub fn parse(name: &str) -> Option<EditFile> {
        match name {
            "source" => Some(EditFile::Source),
            "proxy.mp4" => Some(EditFile::Proxy),
            "filmstrip.jpg" => Some(EditFile::Filmstrip),
            "screenshot.jpg" => Some(EditFile::Screenshot),
            _ => numbered(name, "track-", ".m4a", 4)
                .map(EditFile::Track)
                .or_else(|| numbered(name, "preview-", ".jpg", 9).map(EditFile::Preview)),
        }
    }

    pub fn name(self) -> String {
        match self {
            EditFile::Source => "source".into(),
            EditFile::Proxy => "proxy.mp4".into(),
            EditFile::Track(index) => format!("track-{index}.m4a"),
            EditFile::Filmstrip => "filmstrip.jpg".into(),
            EditFile::Screenshot => "screenshot.jpg".into(),
            EditFile::Preview(n) => format!("preview-{n}.jpg"),
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            EditFile::Source | EditFile::Proxy => "video/mp4",
            EditFile::Track(_) => "audio/mp4",
            EditFile::Filmstrip | EditFile::Screenshot | EditFile::Preview(_) => "image/jpeg",
        }
    }
}

/// The overlay layer of a session: a transparent PNG of the size of the
/// copy, drawn by the window and sent with `editor_overlay_put`. Not served
/// by the `edit` protocol: only the export reads it.
pub const OVERLAY_LAYER: &str = "overlay.png";

impl EditorSession {
    /// `(analysis, stamp)` of the clip of the session; `None` for a
    /// screenshot.
    pub fn clip(&self) -> Option<(&SourceInfo, SourceStamp)> {
        match &self.media {
            SessionMedia::Clip { info, stamp } => Some((info, *stamp)),
            SessionMedia::Screenshot { .. } => None,
        }
    }

    /// The stamp of the screenshot of the session; `None` for a clip.
    pub fn screenshot(&self) -> Option<ImageStamp> {
        match &self.media {
            SessionMedia::Screenshot { stamp, .. } => Some(*stamp),
            SessionMedia::Clip { .. } => None,
        }
    }

    /// Where the overlay layer of the session is ([`OVERLAY_LAYER`]; it may
    /// not exist).
    pub fn overlay_layer(&self) -> PathBuf {
        self.dir.join(OVERLAY_LAYER)
    }

    /// Where `file` is on the disk (it may not exist).
    pub fn path(&self, file: EditFile) -> PathBuf {
        match file {
            EditFile::Source => self.source.clone(),
            other => self.dir.join(other.name()),
        }
    }

    /// The URL of `file` for the editor window.
    pub fn url(&self, file: EditFile) -> String {
        format!("{URL_BASE}/{}/{}", self.token, file.name())
    }

    /// Ends the session, already taken out of its slot: the proxy being
    /// made is cancelled and waited for, then the folder is deleted. Blocks:
    /// not for the UI thread.
    pub fn close(self) {
        self.proxy_cancel.store(true, Ordering::SeqCst);
        // Its `.part` file is closed once the proxy has returned.
        let _stopped = proxy_work();
        // The screenshot decoded for its previews (tens to hundreds of MB).
        clipper_edit::forget_preview_source(&self.source);
        remove_dir(&self.dir);
    }
}

/// Held while a preview proxy is made: one at a time, and a session folder
/// is only deleted once its proxy has stopped.
static PROXY_WORK: Mutex<()> = Mutex::new(());

pub(crate) fn proxy_work() -> MutexGuard<'static, ()> {
    lock(&PROXY_WORK)
}

/// Deletes the folder `dir` and what it holds; what stays goes to the log
/// (and is deleted when the app starts next).
fn remove_dir(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("editor folder {} not deleted: {e}", dir.display()),
    }
}

/// `%LOCALAPPDATA%\Captuwured\editor`.
pub fn default_editor_dir() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(local)
        .join(clipper_core::app_dirs::APP_DIR_NAME)
        .join("editor"))
}

/// When the app starts: the folders of the sessions of an app that did not
/// close its editor (crash, power cut) are deleted.
pub fn clean_leftovers(root: &Path) {
    remove_dir(root);
}

/// A new session token: 16 hexadecimal digits from the random number
/// generator of the system, which nobody can guess.
pub(crate) fn new_token() -> String {
    let mut bytes = [0u8; 8];
    if let Err(e) = getrandom::fill(&mut bytes) {
        // Never seen on Windows (`ProcessPrng` does not fail); the clock,
        // mixed by the keys of `RandomState`, is still hard to guess.
        tracing::warn!("no random token: {e}");
        use std::hash::{BuildHasher, Hasher};
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        hasher.write_u128(now);
        bytes = hasher.finish().to_le_bytes();
    }
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What identifies the version of the file at `path`, analysed as `info`.
pub(crate) fn stamp(path: &Path, info: &SourceInfo) -> std::io::Result<SourceStamp> {
    let meta = std::fs::metadata(path)?;
    Ok(SourceStamp {
        bytes: meta.len(),
        mtime_ms: mtime_ms(&meta),
        duration_ms: u64::try_from(info.duration_us / 1000).unwrap_or(0),
    })
}

/// The modification time of a file, in milliseconds since 1970, as the
/// library reads it.
pub(crate) fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    match meta.modified() {
        Ok(time) => match time.duration_since(UNIX_EPOCH) {
            Ok(since) => since.as_millis() as i64,
            Err(e) => -(e.duration().as_millis() as i64),
        },
        Err(_) => 0,
    }
}

/// Sets the priority of the calling thread; a refusal goes to the log.
pub(crate) fn set_priority(priority: THREAD_PRIORITY) {
    // SAFETY: the pseudo-handle of the calling thread is always valid.
    if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), priority) } {
        tracing::warn!("editor thread at normal priority: {e}");
    }
}

/// Runs `work` on a thread of its own named `name`, at `priority`, and
/// waits for it: the work of the editor never takes the CPU from a game,
/// and the thread that asks (Tauri's pool) keeps its priority.
pub(crate) fn in_background<T: Send>(
    name: &str,
    priority: THREAD_PRIORITY,
    work: impl FnOnce() -> T + Send,
) -> Result<T, String> {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name(name.into())
            .spawn_scoped(scope, move || {
                set_priority(priority);
                work()
            })
            .map_err(|e| format!("thread {name} not started: {e}"))?;
        worker.join().map_err(|_| format!("thread {name} panicked"))
    })
}

/// Takes the session out of its slot, if there is one; the caller closes
/// it ([`EditorSession::close`]) once the lock is released.
fn take_session(state: &AppState) -> Option<EditorSession> {
    lock(&state.editor).session.take()
}

/// Closes the session, if there is one: the editor loads another clip.
/// Blocks: not for the UI thread.
pub(crate) fn close_session(state: &AppState) {
    if let Some(session) = take_session(state) {
        session.close();
    }
}

/// Closes the session if it is that of the media `id`: its file is about to
/// be replaced. Blocks: not for the UI thread.
pub(crate) fn close_session_of(state: &AppState, id: i64) {
    let session = lock(&state.editor)
        .session
        .take_if(|session| session.media_id == id);
    if let Some(session) = session {
        session.close();
    }
}

/// The editor window is gone: nothing is pending any more, and its session
/// closes. Blocks: not for the UI thread.
pub(crate) fn window_closed(state: &AppState) {
    let session = {
        let mut slot = lock(&state.editor);
        slot.pending = None;
        slot.session.take()
    };
    if let Some(session) = session {
        session.close();
    }
}

/// Where the editor is when its window is destroyed: read at once (on the
/// UI thread, the lock is only held for an instant), for
/// [`window_closed_since`].
pub(crate) fn generation(state: &AppState) -> u64 {
    lock(&state.editor).generation
}

/// [`window_closed`], unless the editor was opened again (« Éditer ») or
/// loaded a clip since `generation` was read: what the new window asked for
/// stays, and its own loads close the old session. Blocks: not for the UI
/// thread.
pub(crate) fn window_closed_since(state: &AppState, generation: u64) {
    let session = {
        let mut slot = lock(&state.editor);
        if slot.generation != generation {
            return;
        }
        slot.pending = None;
        slot.session.take()
    };
    if let Some(session) = session {
        session.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_a_session_have_fixed_names() {
        for (name, file, content_type) in [
            ("source", EditFile::Source, "video/mp4"),
            ("proxy.mp4", EditFile::Proxy, "video/mp4"),
            ("track-2.m4a", EditFile::Track(2), "audio/mp4"),
            ("track-0.m4a", EditFile::Track(0), "audio/mp4"),
            ("filmstrip.jpg", EditFile::Filmstrip, "image/jpeg"),
            ("screenshot.jpg", EditFile::Screenshot, "image/jpeg"),
            ("preview-0.jpg", EditFile::Preview(0), "image/jpeg"),
            ("preview-17.jpg", EditFile::Preview(17), "image/jpeg"),
        ] {
            assert_eq!(EditFile::parse(name), Some(file), "{name}");
            assert_eq!(file.name(), name);
            assert_eq!(file.content_type(), content_type);
        }
        for bad in [
            "",
            "autre",
            "Source",
            "track-.m4a",
            "track--1.m4a",
            "track-1.mp4",
            "track-12345.m4a",
            "track-1.m4a.part",
            "proxy.mp4.part",
            "preview-.jpg",
            "preview--1.jpg",
            "preview-1.png",
            "preview-1234567890.jpg",
            "preview-1.jpg.part",
            "Screenshot.jpg",
            "..",
        ] {
            assert_eq!(EditFile::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_token_is_16_hexadecimal_digits_and_changes() {
        let token = new_token();
        assert_eq!(token.len(), 16);
        assert!(
            token
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
        assert_ne!(token, new_token());
    }

    #[test]
    fn leftovers_are_cleaned_at_startup() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("editor");
        let old = root.join("0123456789abcdef");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("proxy.mp4.part"), b"half a proxy").unwrap();
        std::fs::write(old.join("track-1.m4a"), b"a track").unwrap();
        clean_leftovers(&root);
        assert!(!root.exists());
        // Nothing to clean: not an error.
        clean_leftovers(&root);
    }

    #[test]
    fn background_work_returns_its_result() {
        use windows::Win32::System::Threading::{GetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        let priority = in_background("clipper-test", THREAD_PRIORITY_BELOW_NORMAL, || {
            // SAFETY: the pseudo-handle of the calling thread is always valid.
            unsafe { GetThreadPriority(GetCurrentThread()) }
        })
        .unwrap();
        assert_eq!(priority, THREAD_PRIORITY_BELOW_NORMAL.0);
    }
}
