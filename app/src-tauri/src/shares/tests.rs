//! Tests of the share queue: a fake app ([`TestEnv`]), fake requests
//! ([`FakeTransport`]) and exports that only copy or write files. Nothing
//! here reaches the network nor the real clipboard.

use std::collections::VecDeque;
use std::ops::Deref;
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI64, AtomicU32};

use clipper_core::config::ConfigPaths;
use clipper_core::config::profile::ProfileOverrides;
use clipper_edit::EditError;
use clipper_library::Library;
use clipper_upload::HttpStatus;
use serde_json::Value;

use super::*;
use crate::commands::Events;
use crate::commands::editor::tests::{FakeBuffer, master};
use crate::commands::testing::{Recorder, indexed, write_png};
use crate::exports::BufferWatch;
use crate::state::AppState;

mod youtube;

/// What an upload of a video does ([`FakeTransport::youtube_upload`]).
type VideoTry = Box<
    dyn FnOnce(&mut Resume, &mut dyn FnMut(&Resume), &mut Control) -> Result<Video, UploadError>
        + Send,
>;

const TOKEN: &str = "tok-SECRET-0123456789";
const PASSWORD: &str = "pass-SECRET-9876543210";
const SERVER: &str = "https://fire.example";
const MIB: u64 = 1024 * 1024;

/// What was put on the clipboard.
#[derive(Debug, Clone, PartialEq)]
enum Clip {
    Text(String),
    Files(Vec<PathBuf>),
    Image(PathBuf),
}

/// The requests of the tests: every call is noted, the answers are those
/// queued (by default: accepted, published at once, made public).
#[derive(Default)]
struct FakeTransport {
    calls: Mutex<Vec<String>>,
    /// The answers of the next uploads.
    uploads: Mutex<VecDeque<Result<UploadOutcome, UploadError>>>,
    /// The answers of the next waits for a link.
    links: Mutex<VecDeque<Result<String, UploadError>>>,
    /// The link the server answers when asked whether it has the file now.
    has: Mutex<Option<String>>,
    /// Why the next video stays private.
    public: Mutex<Option<PublicError>>,
    /// Uploads wait while set.
    hold: AtomicBool,
    /// An upload is being sent.
    sending: AtomicBool,
    /// The rate of the throttle, seen while and after the upload waited.
    rates: Mutex<Vec<u64>>,
    /// The chunk state and the meta each upload was given.
    resumes: Mutex<Vec<ChunkState>>,
    metas: Mutex<Vec<UploadMeta>>,
    /// The token and the password every request was given.
    secrets: Mutex<Vec<String>>,
    /// Where the uploaders put their files (default: `https://files.example`).
    sxcu_base: Mutex<Option<String>>,
    /// What the next uploads of a video do (default: sent and taken).
    videos: Mutex<VecDeque<VideoTry>>,
    /// The session and the bytes confirmed each video was given.
    sessions: Mutex<Vec<(Option<String>, u64)>>,
    video_metas: Mutex<Vec<VideoMeta>>,
}

impl FakeTransport {
    fn calls(&self) -> Vec<String> {
        lock(&self.calls).clone()
    }

    fn count(&self, prefix: &str) -> usize {
        self.calls()
            .iter()
            .filter(|call| call.starts_with(prefix))
            .count()
    }

    fn note(&self, call: String) {
        lock(&self.calls).push(call);
    }

    /// Holds the body of an upload: until `hold` is cleared, or cancelled.
    fn body(&self, file: &Path, ctl: &mut Control) -> Result<(), UploadError> {
        self.sending.store(true, Ordering::SeqCst);
        loop {
            lock(&self.rates).push(ctl.throttle.rate());
            if ctl.cancel.load(Ordering::SeqCst) {
                self.sending.store(false, Ordering::SeqCst);
                return Err(UploadError::Cancelled);
            }
            if !self.hold.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let len = std::fs::metadata(file).map_or(1, |meta| meta.len());
        (ctl.progress)(len / 2, len);
        (ctl.progress)(len, len);
        self.sending.store(false, Ordering::SeqCst);
        Ok(())
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Transport for FakeTransport {
    fn fireshare_upload(
        &self,
        server: &FireshareAccess,
        file: &Path,
        meta: &UploadMeta,
        resume: &mut ChunkState,
        ctl: &mut Control,
    ) -> Result<UploadOutcome, UploadError> {
        assert_eq!(server.url, SERVER);
        lock(&self.secrets).push(server.token.clone());
        self.note(format!("upload {}", file_name(file)));
        lock(&self.resumes).push(resume.clone());
        lock(&self.metas).push(meta.clone());
        self.body(file, ctl)?;
        lock(&self.uploads)
            .pop_front()
            .unwrap_or(Ok(UploadOutcome::Accepted))
    }

    fn fireshare_link(
        &self,
        server: &FireshareAccess,
        id: &str,
        image: bool,
        _cancel: &AtomicBool,
        wait: LinkWait,
    ) -> Result<String, UploadError> {
        lock(&self.secrets).push(server.token.clone());
        let kind = if image { "i" } else { "w" };
        if wait == LinkWait::Now {
            self.note(format!("has {id}"));
            return lock(&self.has).clone().ok_or(UploadError::Transient {
                problem: Problem::NotPublished { image },
                retry_after: None,
            });
        }
        self.note(format!("link {id}"));
        lock(&self.links)
            .pop_front()
            .unwrap_or_else(|| Ok(format!("{SERVER}/{kind}/{id}")))
    }

    fn fireshare_public(
        &self,
        server: &FireshareAccess,
        user: &str,
        password: &str,
        id: &str,
    ) -> Result<(), PublicError> {
        lock(&self.secrets).push(server.token.clone());
        lock(&self.secrets).push(password.to_owned());
        self.note(format!("public {id} as {user}"));
        match lock(&self.public).take() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    fn sxcu_upload(
        &self,
        uploader: &Uploader,
        file: &Path,
        ctl: &mut Control,
    ) -> Result<String, UploadError> {
        self.note(format!("sxcu {} {}", uploader.name, file_name(file)));
        self.body(file, ctl)?;
        match lock(&self.uploads).pop_front() {
            Some(Err(error)) => Err(error),
            _ => Ok(format!(
                "{}/{}",
                lock(&self.sxcu_base)
                    .as_deref()
                    .unwrap_or("https://files.example"),
                file_name(file)
            )),
        }
    }

    fn catbox_album(&self, files: &[String], title: &str) -> Result<String, UploadError> {
        self.note(format!("album {} {title}", files.join(" ")));
        Ok("https://catbox.moe/c/album1".into())
    }

    fn youtube_upload(
        &self,
        _endpoints: &Endpoints,
        access: &dyn Access,
        file: &Path,
        meta: &VideoMeta,
        resume: &mut Resume,
        on_change: &mut dyn FnMut(&Resume),
        ctl: &mut Control,
    ) -> Result<Video, UploadError> {
        access.token()?;
        self.note(format!("youtube {}", file_name(file)));
        lock(&self.sessions).push((resume.session.clone(), resume.confirmed));
        lock(&self.video_metas).push(meta.clone());
        let does = lock(&self.videos).pop_front();
        if let Some(does) = does {
            return does(resume, on_change, ctl);
        }
        self.body(file, ctl)?;
        Ok(Video {
            id: "video-1".into(),
            channel: Some("My channel".into()),
            visibility: Some(meta.visibility),
        })
    }
}

/// The app as a share sees it.
struct TestEnv {
    state: AppState,
    events: Recorder<'static>,
    toasts: Mutex<Vec<Toast>>,
    buffer: FakeBuffer,
    status: Mutex<EngineStatus>,
    config: Mutex<Config>,
    profiles: Mutex<Vec<GameProfile>>,
    secrets: Mutex<HashMap<String, String>>,
    clipboard: Mutex<Vec<Clip>>,
    /// The clipboard refuses every copy, so.
    clipboard_refusal: Mutex<Option<ClipboardRefused>>,
    transport: Arc<FakeTransport>,
    exporter: Mutex<Arc<dyn Exporter>>,
    /// How many copies were started.
    copies: Arc<AtomicU32>,
    /// Copies wait while set.
    hold_copies: Arc<AtomicBool>,
    clock: AtomicI64,
    /// The YouTube account is signed in.
    youtube_ready: AtomicBool,
    /// The app is built without YouTube.
    youtube_absent: AtomicBool,
}

/// The access of a test: there while the account is.
struct FakeAccess<'a>(&'a AtomicBool);

impl Access for FakeAccess<'_> {
    fn token(&self) -> Result<String, UploadError> {
        if self.0.load(Ordering::SeqCst) {
            Ok("access".into())
        } else {
            Err(UploadError::Permanent(Problem::SignInAgain))
        }
    }

    fn renew(&self) -> Result<String, UploadError> {
        self.token()
    }
}

impl ExportEnv for TestEnv {
    fn app_state(&self) -> &AppState {
        &self.state
    }

    fn events(&self) -> &dyn Events {
        &self.events
    }

    fn toast(&self, toast: Toast) {
        lock(&self.toasts).push(toast);
    }

    fn buffer(&self) -> &dyn BufferWatch {
        &self.buffer
    }
}

impl TestEnv {
    /// `Err` when the clipboard is set to refuse ([`TestEnv::clipboard_refusal`]).
    fn clipboard_ok(&self) -> Result<(), ClipboardRefused> {
        match lock(&self.clipboard_refusal).clone() {
            Some(refusal) => Err(refusal),
            None => Ok(()),
        }
    }
}

impl ShareEnv for TestEnv {
    fn status(&self) -> EngineStatus {
        lock(&self.status).clone()
    }

    fn config(&self) -> Result<Config, String> {
        Ok(lock(&self.config).clone())
    }

    fn profiles(&self) -> Vec<GameProfile> {
        lock(&self.profiles).clone()
    }

    fn secret(&self, key: &str) -> Option<String> {
        lock(&self.secrets).get(key).cloned()
    }

    fn clipboard_text(&self, text: &str) -> Result<(), ClipboardRefused> {
        self.clipboard_ok()?;
        lock(&self.clipboard).push(Clip::Text(text.to_owned()));
        Ok(())
    }

    fn clipboard_files(&self, files: &[PathBuf]) -> Result<(), ClipboardRefused> {
        self.clipboard_ok()?;
        lock(&self.clipboard).push(Clip::Files(files.to_vec()));
        Ok(())
    }

    fn clipboard_image(&self, png: &Path) -> Result<(), ClipboardRefused> {
        self.clipboard_ok()?;
        lock(&self.clipboard).push(Clip::Image(png.to_path_buf()));
        Ok(())
    }

    fn http(&self) -> Arc<dyn Transport> {
        Arc::clone(&self.transport) as Arc<dyn Transport>
    }

    fn youtube(&self) -> Box<dyn Access + '_> {
        Box::new(FakeAccess(&self.youtube_ready))
    }

    fn youtube_absent(&self) -> bool {
        self.youtube_absent.load(Ordering::SeqCst)
    }

    fn youtube_ready(&self) -> bool {
        self.youtube_ready.load(Ordering::SeqCst)
    }

    fn youtube_ended(&self) {
        self.youtube_ready.store(false, Ordering::SeqCst);
    }

    fn jpeg(&self, _png: &Path, out: &Path) -> Result<(), String> {
        std::fs::write(out, vec![0xff; 1000]).map_err(|e| e.to_string())
    }

    fn exporter(&self) -> Arc<dyn Exporter> {
        Arc::clone(&lock(&self.exporter))
    }

    fn now_ms(&self) -> i64 {
        self.clock.load(Ordering::SeqCst)
    }
}

/// A test app, stopped when the test ends.
struct App {
    env: Arc<TestEnv>,
    _temp: Option<tempfile::TempDir>,
}

impl Deref for App {
    type Target = Arc<TestEnv>;

    fn deref(&self) -> &Arc<TestEnv> {
        &self.env
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.env.state.exports.cancel_all();
        self.env.state.shares.stop(Duration::from_secs(5));
        self.env.state.exports.stop(Duration::from_secs(5));
    }
}

/// [`master`] with its Mix track only: H.264 with one track, as an export
/// of the editor, and without a Game track.
fn mix_only() -> &'static Path {
    static CLIP: OnceLock<PathBuf> = OnceLock::new();
    CLIP.get_or_init(|| {
        let path = master().with_file_name("mix-only.mp4");
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(master())
            .args(["-map", "0:v", "-map", "0:a:0", "-c", "copy"])
            .arg(&path)
            .output()
            .expect("failed to run ffmpeg (is it on PATH?)");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        path
    })
}

/// The app over the folder `dir`: the library `dir\lib` (made when
/// missing: `Jeu\a.mp4`, `b.mp4`, `c.mp4`, copies of [`master`],
/// `Jeu\mix.mp4` ([`mix_only`]) and `Jeu\shot.png`), Fireshare configured.
/// Its exports copy the clip; nothing runs before [`start`].
fn app_in(dir: &Path) -> Arc<TestEnv> {
    clipper_core::init().unwrap();
    let root = dir.join("lib");
    if !root.exists() {
        std::fs::create_dir_all(root.join("Jeu")).unwrap();
        for name in ["a.mp4", "b.mp4", "c.mp4"] {
            std::fs::copy(master(), root.join("Jeu").join(name)).unwrap();
        }
        std::fs::copy(mix_only(), root.join("Jeu").join("mix.mp4")).unwrap();
        write_png(&root.join("Jeu").join("shot.png"));
    }
    let library = Library::open(&dir.join("library.db"), root).unwrap();
    let mut state = AppState::for_tests(dir, Ok(library));
    state.paths = ConfigPaths {
        dir: dir.join("config"),
    };
    state.rescan_and_tidy().unwrap();

    let mut config = Config::default();
    config.share.fireshare_url = Some(SERVER.into());
    config.share.fireshare_user = Some("admin".into());
    // The public warning of the uploaders of the tests is accepted
    // (`a_manual_share_to_a_public_host_asks_first` takes it back).
    config.share.public_ok = vec!["catbox.moe".into(), "zipline".into()];
    let secrets = HashMap::from([
        (FIRESHARE_TOKEN.to_owned(), TOKEN.to_owned()),
        (FIRESHARE_PASSWORD.to_owned(), PASSWORD.to_owned()),
    ]);
    let copies = Arc::new(AtomicU32::new(0));
    let hold_copies = Arc::new(AtomicBool::new(false));
    let exporter = copying(Arc::clone(&copies), Arc::clone(&hold_copies), None);
    Arc::new(TestEnv {
        state,
        events: Recorder::default(),
        toasts: Mutex::default(),
        buffer: FakeBuffer(AtomicBool::new(false)),
        status: Mutex::default(),
        config: Mutex::new(config),
        profiles: Mutex::default(),
        secrets: Mutex::new(secrets),
        clipboard: Mutex::default(),
        clipboard_refusal: Mutex::default(),
        transport: Arc::default(),
        exporter: Mutex::new(exporter),
        copies,
        hold_copies,
        clock: AtomicI64::new(1_000_000),
        youtube_ready: AtomicBool::new(true),
        youtube_absent: AtomicBool::new(false),
    })
}

/// A new app in a folder of its own.
fn app() -> App {
    let temp = tempfile::tempdir().unwrap();
    App {
        env: app_in(temp.path()),
        _temp: Some(temp),
    }
}

/// An export that writes `<out_dir>\<stem>.mp4`: a copy of the source, or
/// the sizes of `sizes` one after the other (the last one repeats). It
/// waits while `hold` is set.
fn copying(
    count: Arc<AtomicU32>,
    hold: Arc<AtomicBool>,
    sizes: Option<Vec<u64>>,
) -> Arc<dyn Exporter> {
    Arc::new(
        move |source: &Path,
              _info: &SourceInfo,
              plan: &ExportPlan,
              out_dir: &Path,
              cancel: &AtomicBool,
              _progress: &mut dyn FnMut(f32)|
              -> Result<PathBuf, EditError> {
            let nth = count.fetch_add(1, Ordering::SeqCst) as usize;
            while hold.load(Ordering::SeqCst) {
                if cancel.load(Ordering::SeqCst) {
                    return Err(EditError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            if cancel.load(Ordering::SeqCst) {
                return Err(EditError::Cancelled);
            }
            let path = out_dir.join(format!("{}.mp4", plan.file_stem));
            match &sizes {
                Some(sizes) => {
                    // The source is read all the same: a copy of nothing fails.
                    std::fs::metadata(source)?;
                    let size = sizes[nth.min(sizes.len() - 1)];
                    std::fs::write(&path, vec![0u8; size as usize])?;
                }
                None => {
                    std::fs::copy(source, &path)?;
                }
            }
            Ok(path)
        },
    )
}

impl TestEnv {
    fn queue(&self) -> &ShareQueue {
        &self.state.shares
    }

    fn media(&self, name: &str) -> MediaItem {
        indexed(&self.state)
            .into_iter()
            .find(|item| item.name == name)
            .unwrap_or_else(|| panic!("no media {name}"))
    }

    fn share(&self, id: i64) -> Share {
        self.state
            .with_library(|library| library.share(id))
            .unwrap()
            .unwrap()
    }

    /// Asks the share of `name` and returns its id.
    fn ask(&self, name: &str, destination: Option<&str>, manual: bool) -> i64 {
        let media = self.media(name);
        match self
            .queue()
            .request(self, media.id, destination, manual, false, None)
        {
            Ok(ShareRequest::Queued(id)) => id,
            other => panic!("not queued: {other:?}"),
        }
    }

    fn toasts(&self) -> Vec<Toast> {
        lock(&self.toasts).clone()
    }

    fn clipboard(&self) -> Vec<Clip> {
        lock(&self.clipboard).clone()
    }

    /// The stages told for the share `id`, without repeats.
    fn stages(&self, id: i64) -> Vec<String> {
        let mut stages: Vec<String> = Vec::new();
        for event in self.events.payloads(SHARE_CHANGED) {
            if event["id"] != id {
                continue;
            }
            let stage = event["stage"].as_str().unwrap().to_owned();
            if stages.last() != Some(&stage) {
                stages.push(stage);
            }
        }
        stages
    }

    fn set_game(&self, game: Option<(&str, &str)>) {
        let mut status = lock(&self.status);
        status.game = game.map(|(name, _)| name.to_owned());
        status.game_exe = game.map(|(_, exe)| exe.to_owned());
        drop(status);
        self.queue().game_changed();
    }

    fn cache(&self, id: i64) -> PathBuf {
        self.queue().cache_of(id)
    }
}

fn start(env: &Arc<TestEnv>) {
    env.queue().start(Arc::clone(env) as Arc<dyn ShareEnv>);
}

/// Waits (10 s at most) for `done`.
fn wait_until(what: &str, done: impl Fn() -> bool) {
    let since = Instant::now();
    while !done() {
        assert!(since.elapsed() < Duration::from_secs(10), "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Waits for the share `id` to be at `stage`.
fn wait_stage(env: &TestEnv, id: i64, stage: ShareStage) -> Share {
    let since = Instant::now();
    loop {
        let share = env.share(id);
        if share.stage == stage {
            // Closed: what follows (clipboard, toast, cache) is done too.
            if !stage.is_open() {
                wait_until("the queue settles", || env.queue().idle());
            }
            return share;
        }
        assert!(
            since.elapsed() < Duration::from_secs(10),
            "share {id} never {stage:?}: {share:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn http_status(code: u16, body: &str) -> HttpStatus {
    HttpStatus {
        code,
        body: body.into(),
    }
}

/// A server unavailable for now, that says `body`.
fn transient(body: &str, retry_after: Option<Duration>) -> UploadError {
    UploadError::Transient {
        problem: Problem::Unavailable(http_status(503, body)),
        retry_after,
    }
}

/// A server that refuses the request, and says `body`.
fn permanent(body: &str) -> UploadError {
    UploadError::Permanent(Problem::Refused(http_status(400, body)))
}

/// An uploader named `name` that answers no link but `body`: both are
/// told, the name in the title.
fn no_link(name: &str, body: &str) -> UploadError {
    UploadError::Permanent(Problem::NoLink {
        uploader: name.into(),
        status: http_status(200, body),
    })
}

#[test]
fn a_share_goes_through_every_stage_and_copies_the_link() {
    let app = app();
    start(&app);
    let media = app.media("a.mp4");
    let original = std::fs::read(&media.path).unwrap();
    app.hold_copies.store(true, Ordering::SeqCst);
    app.transport.hold.store(true, Ordering::SeqCst);

    let id = app.ask("a.mp4", Some("fireshare"), true);
    assert_eq!(app.share(id).stage, ShareStage::Pending);
    let copying = wait_stage(&app, id, ShareStage::Copying);
    assert!(copying.manual);
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::Queued);
    // While it runs: the same share.
    let again = app
        .queue()
        .request(&**app, media.id, Some("fireshare"), true, false, None);
    assert_eq!(again, Ok(ShareRequest::InProgress(id)));

    app.hold_copies.store(false, Ordering::SeqCst);
    let uploading = wait_stage(&app, id, ShareStage::Uploading);
    let copy = uploading.copy_path.unwrap();
    assert_eq!(copy, app.cache(id).join("a.mp4"), "in the share cache");
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::Uploading);
    assert!(
        app.clipboard().is_empty(),
        "no link before the server has it"
    );

    app.transport.hold.store(false, Ordering::SeqCst);
    let done = wait_stage(&app, id, ShareStage::Done);
    let remote = done.remote_id.clone().unwrap();
    assert_eq!(remote.len(), 32);
    let url = format!("{SERVER}/w/{remote}");
    assert_eq!(done.url.as_deref(), Some(url.as_str()));
    assert_eq!((done.progress, done.error, done.note), (1.0, None, None));
    assert_eq!(done.copy_path, None);
    assert_eq!(
        app.stages(id),
        ["pending", "copying", "uploading", "linking", "done"]
    );
    wait_until("the toast", || !app.toasts().is_empty());
    assert_eq!(app.toasts(), [Toast::info(format!("Link copied: {url}"))]);
    assert_eq!(app.clipboard(), [Clip::Text(url.clone())]);
    assert_eq!(
        app.transport.calls(),
        ["upload a.mp4".to_owned(), format!("link {remote}")]
    );
    // The private video is not published.
    let meta = lock(&app.transport.metas)[0].clone();
    assert_eq!(
        (meta.title.as_str(), meta.game.as_deref(), meta.image),
        ("a", Some("Jeu"), false)
    );
    assert_eq!(meta.last_modified_ms, media.mtime_ms);
    // The media is marked, and its windows told.
    let shared = app.media("a.mp4");
    assert_eq!(shared.upload_status, UploadStatus::Done);
    assert_eq!(shared.share_url.as_deref(), Some(url.as_str()));
    let changes = app.events.payloads(LIBRARY_CHANGED);
    assert_eq!(changes.last().unwrap()["updated"][0]["share_url"], url);
    // The copy is gone, the original untouched.
    wait_until("the cache is deleted", || !app.cache(id).exists());
    assert_eq!(std::fs::read(&media.path).unwrap(), original);
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);

    // What the windows are told.
    let last = app.events.payloads(SHARE_CHANGED).pop().unwrap();
    let item: ShareItem = serde_json::from_value(last).unwrap();
    assert_eq!(item, ShareItem::of(&app.share(id), &media, false));
    assert_eq!(item.destination_label, "Fireshare");
}

#[test]
fn fireshare_public_failure_still_copies_the_link_and_says_why() {
    let app = app();
    lock(&app.config).profile.fireshare_public = Some(true);
    start(&app);
    let cases = [
        (
            "a.mp4",
            Some(PublicError::Mfa),
            Some("two-step verification is on"),
        ),
        (
            "b.mp4",
            Some(PublicError::BadLogin),
            Some("username or password refused"),
        ),
        (
            "c.mp4",
            Some(PublicError::Other(permanent("boom"))),
            Some("The server refused the request"),
        ),
        ("mix.mp4", None, None),
    ];
    for (name, error, reason) in cases {
        *lock(&app.transport.public) = error;
        let before = app.toasts().len();
        let id = app.ask(name, None, false);
        let done = wait_stage(&app, id, ShareStage::Done);
        let url = done.url.clone().unwrap();
        wait_until("the toast", || app.toasts().len() > before);
        let toast = app.toasts().pop().unwrap();
        match reason {
            Some(reason) => {
                assert_eq!(
                    toast,
                    Toast::info(format!(
                        "Link copied: {url} — the video stayed private ({reason})"
                    ))
                );
                assert_eq!(
                    done.note,
                    Some(format!("the video stayed private ({reason})"))
                );
            }
            None => {
                assert_eq!(toast, Toast::info(format!("Link copied: {url}")));
                assert_eq!(done.note, None);
            }
        }
        assert_eq!(app.clipboard().pop(), Some(Clip::Text(url.clone())));
        assert_eq!(app.media(name).share_url, Some(url));
        assert_eq!(
            app.stages(id),
            [
                "pending",
                "copying",
                "uploading",
                "linking",
                "publishing",
                "done"
            ]
        );
        let remote = done.remote_id.unwrap();
        assert_eq!(
            app.transport.calls().last(),
            Some(&format!("public {remote} as admin"))
        );
    }
    crate::i18n::set_language("fr");
    assert_eq!(mfa(), "double authentification activée");
    assert_eq!(bad_login(), "identifiant ou mot de passe refusé");
    assert_eq!(tr("toast.link_copied", &[("url", &"u")]), "Lien copié : u");
    crate::i18n::set_language("en");
    assert_eq!(app.toasts().len(), 4, "one toast a share");

    // Without a password: nothing is asked, the link works all the same.
    lock(&app.secrets).remove(FIRESHARE_PASSWORD);
    let id = app.ask("shot.png", None, false);
    // A picture is never made public.
    assert_eq!(wait_stage(&app, id, ShareStage::Done).note, None);
    assert_eq!(app.count("public"), 4);
}

impl TestEnv {
    fn count(&self, prefix: &str) -> usize {
        self.transport.count(prefix)
    }
}

#[test]
fn discord_copy_is_indexed_put_on_the_clipboard_and_reused() {
    let app = app();
    lock(&app.config).share.discord_limit_mib = 1;
    start(&app);
    let media = app.media("a.mp4");
    let id = app.ask("a.mp4", Some("discord"), true);
    let done = wait_stage(&app, id, ShareStage::Done);
    let copy = media.path.with_file_name("a (Discord).mp4");
    assert_eq!(done.copy_path.as_deref(), Some(copy.as_path()));
    assert!(copy.is_file());
    assert_eq!(app.stages(id), ["pending", "copying", "done"]);
    wait_until("the toast", || !app.toasts().is_empty());
    assert_eq!(
        app.toasts(),
        [Toast::info("Ready — paste it in Discord (Ctrl+V)")]
    );
    assert_eq!(app.clipboard(), [Clip::Files(vec![copy.clone()])]);
    // Indexed, dated as its original; nothing was sent, no link.
    let indexed_copy = app.media("a (Discord).mp4");
    assert_eq!(indexed_copy.taken_at, media.taken_at);
    assert!(app.transport.calls().is_empty());
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::None);
    assert_eq!(done.url, None);

    // Asked again: the same copy, not made again.
    let again = app
        .queue()
        .request(&**app, media.id, Some("discord"), true, false, None);
    assert_eq!(again, Ok(ShareRequest::AlreadyDone { url: None }));
    assert_eq!(app.clipboard().len(), 2);
    assert_eq!(app.clipboard()[1], Clip::Files(vec![copy.clone()]));
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);

    // The copy was deleted: made again, by the same share.
    std::fs::remove_file(&copy).unwrap();
    let again = app
        .queue()
        .request(&**app, media.id, Some("discord"), true, false, None);
    assert_eq!(again, Ok(ShareRequest::Queued(id)));
    wait_until("the second copy", || {
        app.share(id).stage == ShareStage::Done && copy.is_file()
    });
    assert_eq!(app.copies.load(Ordering::SeqCst), 2);
    assert_eq!(app.clipboard().len(), 3);

    // Over the limit: once more with less bitrate, then the failure.
    let count = Arc::new(AtomicU32::new(0));
    let sizes = Some(vec![2 * MIB, MIB / 2]);
    *lock(&app.exporter) = copying(Arc::clone(&count), Arc::default(), sizes);
    let id = app.ask("b.mp4", Some("discord"), false);
    wait_stage(&app, id, ShareStage::Done);
    assert_eq!(count.load(Ordering::SeqCst), 2);
    let copy = media.path.with_file_name("b (Discord).mp4");
    assert_eq!(std::fs::metadata(&copy).unwrap().len(), MIB / 2);
    assert_eq!(app.clipboard().pop(), Some(Clip::Files(vec![copy])));

    let count = Arc::new(AtomicU32::new(0));
    *lock(&app.exporter) = copying(Arc::clone(&count), Arc::default(), Some(vec![2 * MIB]));
    let clips = app.clipboard().len();
    let id = app.ask("c.mp4", Some("discord"), false);
    let failed = wait_stage(&app, id, ShareStage::Failed);
    assert_eq!(count.load(Ordering::SeqCst), 2, "one more try, not two");
    // Its detail in French, in the Mo of the setting.
    assert_eq!(
        failed.error.as_deref(),
        Some("The copy is over Discord's limit (2.0 MB, 1 MB at most)"),
    );
    wait_until("the toast", || {
        app.toasts().last().map(|toast| toast.body.clone())
            == Some("Sharing c.mp4 failed: The copy is over Discord's limit".into())
    });
    assert!(!media.path.with_file_name("c (Discord).mp4").exists());
    assert_eq!(app.clipboard().len(), clips);
    assert!(
        indexed(&app.state)
            .iter()
            .all(|item| !item.name.starts_with("c ("))
    );

    // A screenshot: its picture, no file made.
    let shot = app.media("shot.png");
    let id = app.ask("shot.png", Some("discord"), true);
    assert_eq!(wait_stage(&app, id, ShareStage::Done).copy_path, None);
    assert_eq!(app.clipboard().pop(), Some(Clip::Image(shot.path.clone())));
    let again = app
        .queue()
        .request(&**app, shot.id, Some("discord"), true, false, None);
    assert_eq!(again, Ok(ShareRequest::AlreadyDone { url: None }));
    assert_eq!(app.clipboard().pop(), Some(Clip::Image(shot.path)));
}

#[test]
fn a_screenshot_over_the_discord_limit_goes_as_a_jpeg_file() {
    let app = app();
    start(&app);
    let shot = app.media("shot.png");
    // A picture of more than 1 MiB.
    std::fs::write(&shot.path, vec![0u8; (MIB + 1) as usize]).unwrap();
    lock(&app.config).share.discord_limit_mib = 1;
    let id = app.ask("shot.png", Some("discord"), true);
    let done = wait_stage(&app, id, ShareStage::Done);
    let jpeg = app.cache(id).join("shot.jpg");
    assert_eq!(done.copy_path.as_deref(), Some(jpeg.as_path()));
    assert_eq!(app.clipboard(), [Clip::Files(vec![jpeg.clone()])]);
    // Kept: it is what the clipboard points at.
    assert!(jpeg.is_file());
}

#[test]
fn a_refused_clipboard_is_told_without_an_empty_detail() {
    use crate::commands::share::share_copy_link_impl;
    let app = app();
    start(&app);
    let refuse = |detail: Option<&str>| {
        *lock(&app.clipboard_refusal) =
            detail.map(|detail| ClipboardRefused::because(detail.into()));
    };
    let refuse_logged = || {
        *lock(&app.clipboard_refusal) = Some(ClipboardRefused { detail: None });
    };
    const WITH_DETAIL: &str = "The clipboard isn't available: accès refusé";

    // A link that could not be copied (`finish`): the share is done all the same.
    refuse_logged();
    let media = app.media("a.mp4");
    let id = app.ask("a.mp4", None, true);
    let url = wait_stage(&app, id, ShareStage::Done).url.unwrap();
    wait_until("the toast", || !app.toasts().is_empty());
    assert_eq!(
        app.toasts().pop().unwrap(),
        Toast::info(format!("Share done: {url}"))
    );
    // Asked again (`again`), « Copier le lien »: the title alone, no separator.
    let again = app
        .queue()
        .request(&**app, media.id, None, true, false, None);
    assert_eq!(again, Err(clipboard_failed()));
    assert_eq!(
        share_copy_link_impl(&**app, media.id),
        Err(clipboard_failed())
    );
    // With a detail: after its separator.
    refuse(Some("accès refusé"));
    assert_eq!(
        share_copy_link_impl(&**app, media.id),
        Err(WITH_DETAIL.to_owned())
    );
    let again = app
        .queue()
        .request(&**app, media.id, None, true, false, None);
    assert_eq!(again, Err(WITH_DETAIL.to_owned()));

    // Discord, asked again (`again`, the picture of a screenshot done).
    refuse(None);
    let shot = app.media("shot.png");
    let id = app.ask("shot.png", Some("discord"), true);
    wait_stage(&app, id, ShareStage::Done);
    refuse_logged();
    let again = app
        .queue()
        .request(&**app, shot.id, Some("discord"), true, false, None);
    assert_eq!(again, Err(clipboard_failed()));

    // Discord, the copy made (`discord_done`): the share fails, said with
    // its title alone, or with its detail in brackets.
    let id = app.ask("b.mp4", Some("discord"), true);
    let failed = wait_stage(&app, id, ShareStage::Failed);
    assert_eq!(failed.error, Some(clipboard_failed()));
    wait_until("the toast", || {
        app.toasts().last().map(|toast| toast.body.clone())
            == Some(format!("Sharing b.mp4 failed: {}", clipboard_failed()))
    });
    refuse(Some("accès refusé"));
    let id = app.ask("c.mp4", Some("discord"), true);
    let failed = wait_stage(&app, id, ShareStage::Failed);
    assert_eq!(
        failed.error.as_deref(),
        Some("The clipboard isn't available (accès refusé)")
    );
}

#[test]
fn megabytes_are_told_in_the_language_in_use() {
    assert_eq!(megabytes(2 * MIB, MIB), "2.0 MB, 1 MB at most");
    // One decimal, rounded; the limit in whole MB.
    assert_eq!(megabytes(MIB * 126 / 100, 8 * MIB), "1.3 MB, 8 MB at most");
    assert_eq!(megabytes(MIB * 104 / 100, 8 * MIB), "1.0 MB, 8 MB at most");
    assert_eq!(megabytes(10 * MIB + 1, 10 * MIB), "10.0 MB, 10 MB at most");
    assert_eq!(megabytes(0, 25 * MIB), "0.0 MB, 25 MB at most");
    crate::i18n::set_language("fr");
    assert_eq!(megabytes(2 * MIB, MIB), "2,0 Mo, 1 Mo au plus");
    assert_eq!(megabytes(MIB * 126 / 100, 8 * MIB), "1,3 Mo, 8 Mo au plus");
}

#[test]
fn a_second_request_for_a_done_share_returns_the_link() {
    let app = app();
    start(&app);
    let media = app.media("a.mp4");
    let id = app.ask("a.mp4", None, true);
    let url = wait_stage(&app, id, ShareStage::Done).url.unwrap();
    assert_eq!(app.clipboard(), [Clip::Text(url.clone())]);

    let again = app
        .queue()
        .request(&**app, media.id, None, true, false, None);
    assert_eq!(
        again,
        Ok(ShareRequest::AlreadyDone {
            url: Some(url.clone())
        })
    );
    assert_eq!(
        app.clipboard(),
        [Clip::Text(url.clone()), Clip::Text(url.clone())]
    );
    // Nothing was sent again, no other share recorded.
    assert_eq!(app.count("upload"), 1);
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);
    let shares = app
        .state
        .with_library(|library| library.shares_of(media.id))
        .unwrap()
        .unwrap();
    assert_eq!(shares.len(), 1);

    // Another destination is another share; the link of the media stays.
    let other = app.ask("a.mp4", Some("sxcu:catbox.moe"), true);
    let done = wait_stage(&app, other, ShareStage::Done);
    assert_eq!(done.url.as_deref(), Some("https://files.example/a.mp4"));
    assert_eq!(
        app.stages(other),
        ["pending", "copying", "uploading", "done"]
    );
    assert_eq!(app.count("sxcu catbox.moe a.mp4"), 1);
    assert_eq!(app.count("link"), 1, "an uploader gives its link at once");
    assert_eq!(
        ShareItem::of(&done, &media, false).destination_label,
        "catbox.moe"
    );

    // Unknown media, unknown destination, uploader that does not exist.
    let request = |media_id, destination| {
        app.queue()
            .request(&**app, media_id, Some(destination), true, false, None)
            .unwrap_err()
    };
    assert_eq!(request(9999, "fireshare"), media_gone());
    assert!(request(media.id, "s3").contains("s3"));
    assert!(request(media.id, "sxcu:../x").contains("sxcu:../x"));
    assert_eq!(
        request(media.id, "sxcu:nulle-part"),
        "The uploader nulle-part isn't set up"
    );
}

#[test]
fn fireshare_must_be_configured() {
    let app = app();
    start(&app);
    let media = app.media("a.mp4");
    let ask = |destination| {
        app.queue()
            .request(&**app, media.id, destination, true, false, None)
    };
    lock(&app.secrets).remove(FIRESHARE_TOKEN);
    // Asked there: refused with why.
    assert_eq!(ask(Some("fireshare")), Err(fireshare_unset()));
    // « Partager », the default destination: its settings are to be opened.
    assert_eq!(ask(None), Ok(ShareRequest::NeedsSetup("Fireshare".into())));
    lock(&app.secrets).insert(FIRESHARE_TOKEN.into(), TOKEN.into());
    lock(&app.config).share.fireshare_url = None;
    assert_eq!(ask(Some("fireshare")), Err(fireshare_unset()));
    assert_eq!(ask(None), Ok(ShareRequest::NeedsSetup("Fireshare".into())));
    // An uploader of the profile whose secret is missing: the same.
    let uploaders = app.state.paths.dir.join("uploaders");
    std::fs::create_dir_all(&uploaders).unwrap();
    std::fs::write(
        uploaders.join("zipline.sxcu"),
        r#"{"Name":"zipline","RequestURL":"https://zip.example/api/upload",
            "Headers":{"Authorization":"{secret:Authorization}"},
            "Body":"MultipartFormData","FileFormName":"file","URL":"{json:files[0].url}"}"#,
    )
    .unwrap();
    lock(&app.config).share.default_destination = "sxcu:zipline".into();
    assert_eq!(ask(None), Ok(ShareRequest::NeedsSetup("zipline".into())));
    assert!(ask(Some("sxcu:zipline")).is_err());
    // No share was recorded.
    assert!(app.events.payloads(SHARE_CHANGED).is_empty());
    // Discord needs nothing.
    app.ask("a.mp4", Some("discord"), true);
}

#[test]
fn transient_errors_back_off_then_fail_after_8_attempts() {
    let app = app();
    start(&app);
    {
        let mut uploads = lock(&app.transport.uploads);
        for n in 1..=8 {
            // The server asks for an hour once: longer than the usual wait.
            let retry_after = (n == 2).then_some(Duration::from_secs(3600));
            uploads.push_back(Err(transient("busy", retry_after)));
        }
    }
    let id = app.ask("a.mp4", None, false);
    let waits_s = [30, 3600, 600, 1800, 1800, 1800, 1800];
    for (n, wait_s) in waits_s.into_iter().enumerate() {
        let attempts = n as u32 + 1;
        wait_until("the try fails", || app.share(id).attempts == attempts);
        let now = app.clock.load(Ordering::SeqCst);
        wait_until("the next try is planned", || {
            app.share(id).next_try_ms.is_some()
        });
        let share = app.share(id);
        assert_eq!(share.stage, ShareStage::Uploading, "try {attempts}");
        assert_eq!(
            share.next_try_ms,
            Some(now + wait_s * 1000),
            "try {attempts}"
        );
        assert_eq!(
            share.error.as_deref(),
            Some("The server is unavailable for now (HTTP 503: busy)")
        );
        assert_eq!(app.count("upload"), attempts as usize);
        // Not before its time.
        app.clock.store(now + wait_s * 1000 - 1, Ordering::SeqCst);
        app.queue().wake();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(app.count("upload"), attempts as usize);
        assert!(app.toasts().is_empty(), "a try that fails is not told");
        app.clock.store(now + wait_s * 1000, Ordering::SeqCst);
        app.queue().wake();
    }
    let failed = wait_stage(&app, id, ShareStage::Failed);
    assert_eq!(failed.attempts, MAX_ATTEMPTS);
    assert_eq!(MAX_ATTEMPTS, 8);
    assert_eq!(failed.next_try_ms, None);
    assert_eq!(
        failed.error.as_deref(),
        Some("The server is unavailable for now (HTTP 503: busy)")
    );
    assert_eq!(app.count("upload"), 8);
    wait_until("the toast", || !app.toasts().is_empty());
    assert_eq!(
        app.toasts(),
        [Toast::error(
            "Sharing a.mp4 failed: The server is unavailable for now (HTTP 503: busy)"
        )]
    );
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::Failed);
    assert!(!app.cache(id).exists(), "the copy is deleted");
    // The copy was kept between the tries: made once.
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);

    // Started again: a new copy, the tries counted from none.
    app.queue().retry(id).unwrap();
    let done = wait_stage(&app, id, ShareStage::Done);
    assert_eq!(done.attempts, 0);
    assert_eq!(app.copies.load(Ordering::SeqCst), 2);
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::Done);
}

#[test]
fn a_permanent_error_fails_at_once_and_a_wait_can_be_skipped() {
    let app = app();
    start(&app);
    lock(&app.transport.uploads).push_back(Err(UploadError::Permanent(Problem::AccessDenied(
        http_status(401, ""),
    ))));
    let id = app.ask("a.mp4", None, true);
    let failed = wait_stage(&app, id, ShareStage::Failed);
    assert_eq!(
        failed.error.as_deref(),
        Some("The server refused access (token or credentials) (HTTP 401)")
    );
    assert_eq!(failed.attempts, 0);
    wait_until("the toast", || !app.toasts().is_empty());
    assert_eq!(
        app.toasts(),
        [Toast::error(
            "Sharing a.mp4 failed: The server refused access (token or credentials)"
        )]
    );
    assert_eq!(app.count("upload"), 1);

    // The link that does not come is waited for again, the file not sent
    // again; « Réessayer » skips the wait.
    lock(&app.transport.links).push_back(Err(UploadError::Transient {
        problem: Problem::NotPublished { image: false },
        retry_after: None,
    }));
    let id = app.ask("b.mp4", None, true);
    wait_until("the link is late", || app.share(id).next_try_ms.is_some());
    assert_eq!(app.share(id).stage, ShareStage::Linking);
    app.queue().retry(id).unwrap();
    wait_stage(&app, id, ShareStage::Done);
    assert_eq!(app.count("upload b.mp4"), 1);
    assert_eq!(app.count("link"), 2);

    // A Fireshare without image folder: noted, for the automatic shares.
    assert!(!app.queue().images_refused());
    lock(&app.transport.uploads).push_back(Err(UploadError::Permanent(Problem::ImagesRefused(
        http_status(503, ""),
    ))));
    let id = app.ask("shot.png", None, false);
    wait_stage(&app, id, ShareStage::Failed);
    assert!(app.queue().images_refused());
    app.queue().set_images_refused(false);
    assert!(!app.queue().images_refused());
    // The picture was sent as it is, never copied.
    assert_eq!(app.count("upload shot.png"), 1);
    assert!(lock(&app.transport.metas).last().unwrap().image);
}

/// Records a share of `name` at `stage` in the library of `env`, as an
/// app that stopped would have left it.
fn left_at(env: &TestEnv, name: &str, stage: ShareStage, change: impl FnOnce(&mut Share)) -> i64 {
    let media = env.media(name);
    let prefs = SharePrefs {
        destination: "fireshare".into(),
        public: false,
        strip_voice: false,
        upload_when: UploadWhen::Limited,
        exe: None,
        as_is: false,
        youtube: None,
    };
    let settings = serde_json::to_string(&prefs).unwrap();
    env.state
        .with_library(|library| {
            let mut share = library
                .add_share(media.id, "fireshare", &settings, false)
                .unwrap();
            share.stage = stage;
            change(&mut share);
            library.update_share(&share).unwrap();
            share.id
        })
        .unwrap()
}

#[test]
fn pending_shares_resume_at_startup() {
    let app = app();
    // Asked, never started.
    let pending = app.ask("a.mp4", None, false);
    // Its copy was being written.
    let copying = left_at(&app, "b.mp4", ShareStage::Copying, |_| {});
    // Its copy was written, then lost: with what was known of it.
    let lost = left_at(&app, "c.mp4", ShareStage::Uploading, |share| {
        share.copy_path = Some(app.cache(share.id).join("c.mp4"));
        share.remote_id = Some("0".repeat(32));
        share.chunks_confirmed = 3;
        share.chunk_key = Some("old-key".into());
    });
    // Sent, its link not taken yet: only the server is asked.
    let linking = left_at(&app, "mix.mp4", ShareStage::Linking, |share| {
        share.remote_id = Some("f".repeat(32));
    });
    assert!(app.transport.calls().is_empty(), "nothing before the start");

    start(&app);
    for id in [pending, copying, lost, linking] {
        let done = wait_stage(&app, id, ShareStage::Done);
        assert!(done.url.is_some());
        assert_eq!((done.chunks_confirmed, done.chunk_key), (0, None));
    }
    assert_eq!(app.copies.load(Ordering::SeqCst), 3, "a, b and c");
    assert_eq!(app.count("upload"), 3);
    assert_eq!(app.count("upload mix.mp4"), 0);
    assert_eq!(app.count(&format!("link {}", "f".repeat(32))), 1);
    // A copy made again is another file: nothing of the old one is used.
    assert_ne!(app.share(lost).remote_id, Some("0".repeat(32)));
    assert_eq!(app.count("has"), 0);
    for resume in lock(&app.transport.resumes).iter() {
        assert_eq!((resume.confirmed, resume.check_sum.as_str()), (0, ""));
    }
    assert_eq!(app.stages(copying)[..2], ["pending", "copying"]);
}

#[test]
fn a_chunked_upload_resumes_or_takes_the_link_the_server_has() {
    let app = app();
    // A copy of more than 64 MiB, half sent.
    let big = |env: &TestEnv, name: &str| {
        left_at(env, name, ShareStage::Uploading, |share| {
            let dir = env.cache(share.id);
            std::fs::create_dir_all(&dir).unwrap();
            let copy = dir.join(name);
            let file = std::fs::File::create(&copy).unwrap();
            file.set_len(SIMPLE_MAX + 1).unwrap();
            share.copy_path = Some(copy);
            share.chunks_confirmed = 4;
            share.chunk_key = Some("0123456789abcdef0123456789abcdef".into());
        })
    };
    let resumed = big(&app, "a.mp4");
    start(&app);
    let done = wait_stage(&app, resumed, ShareStage::Done);
    // The server did not have it: sent from the chunk after the last
    // confirmed one, under the same key.
    assert_eq!(app.count("has"), 1);
    let resumes = lock(&app.transport.resumes).clone();
    assert_eq!(
        resumes,
        [ChunkState {
            check_sum: "0123456789abcdef0123456789abcdef".into(),
            confirmed: 4
        }]
    );
    assert_eq!((done.chunks_confirmed, done.chunk_key), (0, None));
    // What the server confirmed was noted as the upload went: all of it,
    // but the chunk whose answer is the end of the upload.
    let chunks: Vec<u64> = app
        .events
        .payloads(SHARE_CHANGED)
        .iter()
        .filter(|event| event["id"] == resumed && event["stage"] == "uploading")
        .filter_map(|event| event["progress"].as_f64())
        .map(|progress| (progress * 100.0).round() as u64)
        .collect();
    assert!(chunks.contains(&50) && chunks.contains(&100), "{chunks:?}");

    // The server has the file (the last answer was lost): not sent again.
    *lock(&app.transport.has) = Some(format!("{SERVER}/w/deja"));
    let had = big(&app, "b.mp4");
    app.queue().wake();
    let done = wait_stage(&app, had, ShareStage::Done);
    assert_eq!(done.url.as_deref(), Some("https://fire.example/w/deja"));
    assert_eq!(app.count("upload b.mp4"), 0);
    assert_eq!(app.count("has"), 2);
    assert_eq!(app.clipboard().pop(), Some(Clip::Text(done.url.unwrap())));

    // A first chunked upload draws its key, kept in the row while it runs.
    *lock(&app.transport.has) = None;
    app.transport.hold.store(true, Ordering::SeqCst);
    let fresh = left_at(&app, "c.mp4", ShareStage::Uploading, |share| {
        let dir = app.cache(share.id);
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("c.mp4");
        std::fs::File::create(&copy)
            .unwrap()
            .set_len(SIMPLE_MAX + 1)
            .unwrap();
        share.copy_path = Some(copy);
    });
    app.queue().wake();
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    let key = app.share(fresh).chunk_key.unwrap();
    assert_eq!(key.len(), 32);
    assert!(key.chars().all(|c| c.is_ascii_hexdigit()), "{key}");
    assert_eq!(lock(&app.transport.resumes).last().unwrap().check_sum, key);
    assert_eq!(app.count("has"), 2, "nothing confirmed: nothing to ask");
    app.transport.hold.store(false, Ordering::SeqCst);
    wait_stage(&app, fresh, ShareStage::Done);
}

#[test]
fn a_share_whose_source_vanished_fails_cleanly() {
    let app = app();
    // Gone before the copy is asked.
    let media = app.media("a.mp4");
    let id = app.ask("a.mp4", None, false);
    std::fs::create_dir_all(app.cache(id)).unwrap();
    std::fs::write(app.cache(id).join("a.mp4.part"), b"half a copy").unwrap();
    std::fs::remove_file(&media.path).unwrap();
    start(&app);
    let failed = wait_stage(&app, id, ShareStage::Failed);
    let error = failed.error.unwrap();
    // The detail in the language in use too, from the kind of the error.
    assert_eq!(error, "The original file can't be found (file not found)");
    wait_until("the toast", || !app.toasts().is_empty());
    assert_eq!(
        app.toasts(),
        [Toast::error(
            "Sharing a.mp4 failed: The original file can't be found"
        )]
    );
    assert!(!app.cache(id).exists(), "the copy in the cache is deleted");
    assert_eq!(app.copies.load(Ordering::SeqCst), 0);
    assert_eq!(failed.copy_path, None);

    // Gone while its copy waits in the queue of the exports.
    app.hold_copies.store(true, Ordering::SeqCst);
    let first = app.ask("b.mp4", None, false);
    let second = app.ask("c.mp4", None, false);
    wait_stage(&app, second, ShareStage::Copying);
    std::fs::remove_file(app.media("c.mp4").path).unwrap();
    app.hold_copies.store(false, Ordering::SeqCst);
    let failed = wait_stage(&app, second, ShareStage::Failed);
    // The English reason of the export stays in the log.
    assert_eq!(
        failed.error.as_deref(),
        Some("The original file can't be found")
    );
    assert!(!app.cache(second).exists());
    assert_eq!(app.count("upload c.mp4"), 0);
    // The others go on.
    wait_stage(&app, first, ShareStage::Done);

    // Gone once its copy is written (an original sent as it is): the same.
    app.transport.hold.store(true, Ordering::SeqCst);
    let held = app.ask("mix.mp4", None, false);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    let shot = app.ask("shot.png", None, false);
    wait_stage(&app, shot, ShareStage::Uploading);
    std::fs::remove_file(app.media("shot.png").path).unwrap();
    app.transport.hold.store(false, Ordering::SeqCst);
    let failed = wait_stage(&app, shot, ShareStage::Failed);
    assert_eq!(failed.error, Some(source_gone()));
    wait_stage(&app, held, ShareStage::Done);
}

#[test]
fn a_share_deleted_with_its_media_is_dropped() {
    let app = app();
    start(&app);
    // Forgotten while its file is sent.
    app.transport.hold.store(true, Ordering::SeqCst);
    let sent = app.ask("a.mp4", None, false);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    // Forgotten while its copy waits.
    app.hold_copies.store(true, Ordering::SeqCst);
    let copied = app.ask("b.mp4", None, false);
    wait_stage(&app, copied, ShareStage::Copying);
    wait_until("the copy starts", || app.copies.load(Ordering::SeqCst) == 2);
    let (a, b) = (app.media("a.mp4").id, app.media("b.mp4").id);
    app.state
        .with_library(|library| library.forget(&[a, b]))
        .unwrap()
        .unwrap();
    let events = app.events.payloads(SHARE_CHANGED).len();

    // The upload is cut, though its body is still held: nothing of it
    // completes, and the place is free.
    wait_until("the upload stops", || {
        !app.transport.sending.load(Ordering::SeqCst)
    });
    assert!(app.transport.hold.load(Ordering::SeqCst));
    wait_until("the place is free", || {
        lock(&app.queue().state).sending.is_none()
    });
    assert_eq!(app.count("upload"), 1);
    assert_eq!(app.count("link"), 0, "no link is waited for");
    // The queue goes on with the next one, which starts at once.
    app.hold_copies.store(false, Ordering::SeqCst);
    let next = app.ask("c.mp4", None, false);
    wait_until("the next upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    assert_eq!(app.count("upload c.mp4"), 1);
    app.transport.hold.store(false, Ordering::SeqCst);
    wait_stage(&app, next, ShareStage::Done);
    wait_until("the caches are deleted", || {
        !app.cache(sent).exists() && !app.cache(copied).exists()
    });
    // Nothing was told of the shares that are gone.
    let told: Vec<Value> = app.events.payloads(SHARE_CHANGED)[events..]
        .iter()
        .filter(|event| event["id"] != next)
        .cloned()
        .collect();
    assert_eq!(told, Vec::<Value>::new());
    assert_eq!(app.toasts().len(), 1, "{:?}", app.toasts());
    assert!(app.toasts()[0].body.starts_with("Link copied: "));
    assert_eq!(app.clipboard().len(), 1);
    assert_eq!(app.count("upload b.mp4"), 0);
    assert_eq!(app.count("link"), 1);
}

/// The rates seen by the upload since `from`, without repeats.
fn rates(app: &TestEnv, from: usize) -> Vec<u64> {
    let mut seen = lock(&app.transport.rates)[from..].to_vec();
    seen.dedup();
    seen
}

#[test]
fn limited_mode_caps_the_rate_only_while_a_game_runs() {
    let app = app();
    start(&app);
    assert_eq!(lock(&app.config).share.upload_limit_mbps, 5.0);
    app.set_game(Some(("Jeu", "jeu.exe")));
    app.transport.hold.store(true, Ordering::SeqCst);
    let id = app.ask("a.mp4", None, false);
    let prefs: SharePrefs = serde_json::from_str(&app.share(id).settings).unwrap();
    assert_eq!(prefs.upload_when, UploadWhen::Limited);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    // 5 MB/s, never paused.
    assert_eq!(rates(&app, 0), [5_000_000]);
    assert!(!app.queue().throttle.paused());

    // The game stops: free at once; it starts again: capped again, with
    // the cap of the settings as they are now.
    let from = lock(&app.transport.rates).len();
    app.set_game(None);
    wait_until("the cap is lifted", || rates(&app, from).last() == Some(&0));
    lock(&app.config).share.upload_limit_mbps = 0.5;
    app.set_game(Some(("Autre", "autre.exe")));
    wait_until("the cap is back", || {
        rates(&app, from).last() == Some(&500_000)
    });
    assert!(!app.queue().throttle.paused());

    app.transport.hold.store(false, Ordering::SeqCst);
    wait_stage(&app, id, ShareStage::Done);
    // Nothing is sent any more: nothing is capped.
    wait_until("the rate is freed", || app.queue().throttle.rate() == 0);

    // `now`: never capped.
    lock(&app.config).profile.upload_when = Some(UploadWhen::Now);
    app.transport.hold.store(true, Ordering::SeqCst);
    let from = lock(&app.transport.rates).len();
    let id = app.ask("b.mp4", None, false);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    assert_eq!(rates(&app, from), [0]);
    app.transport.hold.store(false, Ordering::SeqCst);
    wait_stage(&app, id, ShareStage::Done);
}

#[test]
fn after_game_waits_for_the_game_to_stop() {
    let app = app();
    lock(&app.config).profile.upload_when = Some(UploadWhen::AfterGame);
    start(&app);
    app.set_game(Some(("Jeu", "jeu.exe")));
    let id = app.ask("a.mp4", None, false);
    // The copy is made at once; the upload does not start.
    wait_stage(&app, id, ShareStage::Uploading);
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);
    std::thread::sleep(Duration::from_millis(50));
    app.queue().wake();
    std::thread::sleep(Duration::from_millis(50));
    assert!(app.transport.calls().is_empty(), "not while the game runs");
    assert_eq!(app.share(id).stage, ShareStage::Uploading);
    assert!(app.toasts().is_empty());

    app.set_game(None);
    wait_stage(&app, id, ShareStage::Done);
    assert_eq!(app.count("upload a.mp4"), 1);
    // Sent at full rate, never paused.
    assert_eq!(rates(&app, 0), [0]);
    assert!(!app.queue().throttle.paused());

    // One that runs when the game starts is not held: a server drops a
    // body that stays idle.
    app.transport.hold.store(true, Ordering::SeqCst);
    let id = app.ask("b.mp4", None, false);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    app.set_game(Some(("Jeu", "jeu.exe")));
    assert!(!app.queue().throttle.paused());
    app.transport.hold.store(false, Ordering::SeqCst);
    wait_stage(&app, id, ShareStage::Done);
}

#[test]
fn manual_shares_ignore_the_game() {
    let app = app();
    start(&app);
    app.set_game(Some(("Jeu", "jeu.exe")));
    for (name, when) in [
        ("a.mp4", UploadWhen::Limited),
        ("b.mp4", UploadWhen::AfterGame),
    ] {
        lock(&app.config).profile.upload_when = Some(when);
        app.transport.hold.store(true, Ordering::SeqCst);
        let from = lock(&app.transport.rates).len();
        let id = app.ask(name, None, true);
        wait_until("the upload starts", || {
            app.transport.sending.load(Ordering::SeqCst)
        });
        // Sent while the game runs, at full rate.
        assert_eq!(rates(&app, from), [0], "{when:?}");
        app.transport.hold.store(false, Ordering::SeqCst);
        wait_stage(&app, id, ShareStage::Done);
    }

    // A share asked by hand is sent before the automatic ones that wait.
    lock(&app.config).profile.upload_when = Some(UploadWhen::Now);
    app.transport.hold.store(true, Ordering::SeqCst);
    let running = app.ask("c.mp4", None, false);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    let auto = app.ask("mix.mp4", None, false);
    let manual = app.ask("shot.png", None, true);
    wait_stage(&app, auto, ShareStage::Uploading);
    wait_stage(&app, manual, ShareStage::Uploading);
    app.transport.hold.store(false, Ordering::SeqCst);
    for id in [running, auto, manual] {
        wait_stage(&app, id, ShareStage::Done);
    }
    let uploads: Vec<String> = app
        .transport
        .calls()
        .into_iter()
        .filter(|call| call.starts_with("upload"))
        .skip(2)
        .collect();
    assert_eq!(
        uploads,
        ["upload c.mp4", "upload shot.png", "upload mix.mp4"]
    );
}

/// The last `share-changed` of the share `id`.
fn last_item(app: &TestEnv, id: i64) -> ShareItem {
    let event = app
        .events
        .payloads(SHARE_CHANGED)
        .into_iter()
        .rev()
        .find(|event| event["id"] == id)
        .unwrap();
    serde_json::from_value(event).unwrap()
}

/// A profile of the game `exe` (folder `name`) whose uploads do `when`.
fn game_profile(exe: &str, name: &str, when: UploadWhen) -> GameProfile {
    GameProfile {
        exe: exe.into(),
        name: Some(name.into()),
        overrides: ProfileOverrides {
            upload_when: Some(when),
            ..ProfileOverrides::default()
        },
        file: PathBuf::new(),
    }
}

#[test]
fn an_after_game_upload_is_capped_when_the_next_game_starts() {
    let app = app();
    lock(&app.config).profile.upload_when = Some(UploadWhen::AfterGame);
    start(&app);
    app.set_game(Some(("Jeu", "jeu.exe")));
    app.transport.hold.store(true, Ordering::SeqCst);
    let id = app.ask("a.mp4", None, false);
    // Ready, held: said so to the windows.
    wait_stage(&app, id, ShareStage::Uploading);
    wait_until("told as waiting", || last_item(&app, id).waits_for_game);
    let listed = crate::commands::share::shares_list_impl(&app.state, 10).unwrap();
    assert!(
        listed
            .iter()
            .any(|item| item.id == id && item.waits_for_game)
    );

    // The game ends: sent, at full rate, no longer waiting.
    app.set_game(None);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    wait_until("told as sent", || !last_item(&app, id).waits_for_game);
    let from = lock(&app.transport.rates).len();
    wait_until("a rate is seen", || !rates(&app, from).is_empty());
    assert_eq!(rates(&app, from), [0]);

    // The next game starts while it runs: capped, not paused.
    let from = lock(&app.transport.rates).len();
    app.set_game(Some(("Jeu", "jeu.exe")));
    wait_until("the cap", || rates(&app, from).last() == Some(&5_000_000));
    assert!(!app.queue().throttle.paused());
    // Being sent: not waiting.
    assert!(!last_item(&app, id).waits_for_game);
    app.transport.hold.store(false, Ordering::SeqCst);
    wait_stage(&app, id, ShareStage::Done);
}

#[test]
fn the_rate_follows_the_profile_of_the_game_that_runs() {
    let app = app();
    lock(&app.config).profile.upload_when = Some(UploadWhen::Now);
    // Another game than the one of the clips (folder `Jeu`).
    *lock(&app.profiles) = vec![game_profile("course.exe", "Course", UploadWhen::Limited)];
    start(&app);
    // Asked with no game: `now`, frozen.
    app.transport.hold.store(true, Ordering::SeqCst);
    let id = app.ask("a.mp4", None, false);
    let prefs: SharePrefs = serde_json::from_str(&app.share(id).settings).unwrap();
    assert_eq!(prefs.upload_when, UploadWhen::Now);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    let from = lock(&app.transport.rates).len();
    // A game whose profile says `limited`: capped.
    app.set_game(Some(("Course", "course.exe")));
    wait_until("the cap", || rates(&app, from).last() == Some(&5_000_000));
    // A game without a profile: the default one says `now`, free.
    app.set_game(Some(("Autre", "autre.exe")));
    wait_until("the cap is lifted", || rates(&app, from).last() == Some(&0));
    app.transport.hold.store(false, Ordering::SeqCst);
    wait_stage(&app, id, ShareStage::Done);

    // By hand, under the `limited` game: free.
    app.set_game(Some(("Course", "course.exe")));
    app.transport.hold.store(true, Ordering::SeqCst);
    let from = lock(&app.transport.rates).len();
    let id = app.ask("b.mp4", None, true);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    app.queue().game_changed();
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(rates(&app, from), [0]);
    app.transport.hold.store(false, Ordering::SeqCst);
    wait_stage(&app, id, ShareStage::Done);
}

#[test]
fn visibility_is_chosen_when_sharing() {
    use crate::commands::share::share_start_impl;

    let app = app();
    start(&app);
    let prefs = |id: i64| -> SharePrefs { serde_json::from_str(&app.share(id).settings).unwrap() };
    let started = |name: &str, public| {
        let media = app.media(name);
        share_start_impl(&**app, media.id, Some("fireshare"), public)
            .unwrap()
            .share_id
            .unwrap()
    };
    // The profile says private: public asked, public made.
    let id = started("a.mp4", Some(true));
    assert!(prefs(id).public);
    wait_stage(&app, id, ShareStage::Done);
    assert_eq!(app.stages(id).last().map(String::as_str), Some("done"));
    assert!(app.stages(id).contains(&"publishing".to_owned()));
    assert!(last_item(&app, id).public);

    // The profile says public: private asked, left private.
    lock(&app.config).profile.fireshare_public = Some(true);
    let id = started("b.mp4", Some(false));
    assert!(!prefs(id).public);
    wait_stage(&app, id, ShareStage::Done);
    assert!(!app.stages(id).contains(&"publishing".to_owned()));
    assert!(!last_item(&app, id).public);

    // Nothing asked: the profile.
    *lock(&app.transport.public) = Some(PublicError::Mfa);
    let id = started("c.mp4", None);
    assert!(prefs(id).public);
    wait_stage(&app, id, ShareStage::Done);
    // It stayed private: not said public.
    assert!(!last_item(&app, id).public);
    assert_eq!(app.count("public"), 2);

    // A screenshot is never made public.
    let id = started("shot.png", Some(true));
    wait_stage(&app, id, ShareStage::Done);
    assert!(!last_item(&app, id).public);
}

#[test]
fn a_discord_copy_over_the_limit_now_is_made_again() {
    let app = app();
    lock(&app.config).share.discord_limit_mib = 1;
    start(&app);
    let media = app.media("a.mp4");
    let id = app.ask("a.mp4", Some("discord"), true);
    let copy = wait_stage(&app, id, ShareStage::Done).copy_path.unwrap();
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);

    // The copy kept is now over the limit (a limit lowered, a file
    // changed): not reused, made again by the same share.
    std::fs::write(&copy, vec![0u8; (MIB + 1) as usize]).unwrap();
    let again = app
        .queue()
        .request(&**app, media.id, Some("discord"), true, false, None);
    assert_eq!(again, Ok(ShareRequest::Queued(id)));
    wait_until("the new copy", || {
        app.share(id).stage == ShareStage::Done && app.copies.load(Ordering::SeqCst) == 2
    });
    let made = app.share(id).copy_path.unwrap();
    assert!(std::fs::metadata(&made).unwrap().len() <= MIB);
    assert_eq!(app.clipboard().pop(), Some(Clip::Files(vec![made])));
}

#[test]
fn the_copy_of_a_share_that_is_gone_is_stopped() {
    let app = app();
    start(&app);
    app.hold_copies.store(true, Ordering::SeqCst);
    let id = app.ask("a.mp4", None, false);
    wait_stage(&app, id, ShareStage::Copying);
    wait_until("the copy starts", || app.copies.load(Ordering::SeqCst) == 1);
    // Deleted with its media, behind the queue's back.
    let media = app.media("a.mp4").id;
    app.state
        .with_library(|library| library.forget(&[media]))
        .unwrap()
        .unwrap();
    app.queue().wake();
    // Stopped though the copy is still held.
    wait_until("the export stops", || !app.state.exports.busy());
    assert!(app.hold_copies.load(Ordering::SeqCst));
    wait_until("the cache is deleted", || !app.cache(id).exists());
    assert!(lock(&app.queue().state).copies.is_empty());
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);
    assert!(app.toasts().is_empty());
}

#[test]
fn strip_voice_refusal_fails_with_the_message() {
    let app = app();
    lock(&app.config).profile.share_strip_voice = Some(true);
    start(&app);
    let message = "The voice and the mic can't be removed: this clip has no Game track. Share it from the Editor to choose the sound.";
    for destination in ["fireshare", "discord", "sxcu:catbox.moe"] {
        let toasts = app.toasts().len();
        let id = app.ask("mix.mp4", Some(destination), true);
        let failed = wait_stage(&app, id, ShareStage::Failed);
        assert_eq!(failed.error.as_deref(), Some(message), "{destination}");
        wait_until("the toast", || app.toasts().len() > toasts);
        assert_eq!(
            app.toasts().pop().unwrap(),
            Toast::error(format!("Sharing mix.mp4 failed: {message}"))
        );
    }
    // Refused before anything is encoded or sent.
    assert_eq!(app.copies.load(Ordering::SeqCst), 0);
    assert!(app.transport.calls().is_empty());
    assert!(app.clipboard().is_empty());

    // With a Game track: the copy has it alone.
    let plans = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&plans);
    *lock(&app.exporter) = Arc::new(
        move |source: &Path,
              info: &SourceInfo,
              plan: &ExportPlan,
              out_dir: &Path,
              _: &AtomicBool,
              _: &mut dyn FnMut(f32)|
              -> Result<PathBuf, EditError> {
            lock(&seen).push((info.clone(), plan.clone()));
            let path = out_dir.join(format!("{}.mp4", plan.file_stem));
            std::fs::copy(source, &path)?;
            Ok(path)
        },
    );
    let id = app.ask("a.mp4", None, true);
    wait_stage(&app, id, ShareStage::Done);
    let (info, plan) = lock(&plans)[0].clone();
    let game = info
        .tracks
        .iter()
        .find(|track| track.track == clipper_core::settings::Track::Game)
        .unwrap();
    assert_eq!(plan.audio.len(), 1);
    assert_eq!(plan.audio[0].sources, [(game.stream_index, 1.0)]);
    let prefs: SharePrefs = serde_json::from_str(&app.share(id).settings).unwrap();
    assert!(prefs.strip_voice);
}

#[test]
fn an_export_of_the_editor_is_sent_as_it_is() {
    let app = app();
    // Even with « retirer voix/micro »: its author chose its sound.
    lock(&app.config).profile.share_strip_voice = Some(true);
    lock(&app.config).share.discord_limit_mib = 1;
    start(&app);
    let media = app.media("mix.mp4");
    let ask = |destination| match app.queue().request(
        &**app,
        media.id,
        Some(destination),
        true,
        true,
        None,
    ) {
        Ok(ShareRequest::Queued(id)) => id,
        other => panic!("not queued: {other:?}"),
    };
    let id = ask("fireshare");
    let done = wait_stage(&app, id, ShareStage::Done);
    assert_eq!(app.stages(id), ["pending", "uploading", "linking", "done"]);
    assert_eq!(app.count("upload mix.mp4"), 1);
    assert!(done.url.is_some());
    let prefs: SharePrefs = serde_json::from_str(&done.settings).unwrap();
    assert!(prefs.as_is && !prefs.strip_voice);

    // For Discord: the export itself on the clipboard.
    let id = ask("discord");
    wait_stage(&app, id, ShareStage::Done);
    assert_eq!(
        app.clipboard().pop(),
        Some(Clip::Files(vec![media.path.clone()]))
    );
    assert_eq!(app.copies.load(Ordering::SeqCst), 0, "no copy was made");
    // Never deleted: it is the original.
    assert!(media.path.is_file());

    // An export that does not fit (several tracks) gets a share copy.
    let other = app.media("a.mp4");
    let queued = app
        .queue()
        .request(&**app, other.id, Some("fireshare"), true, true, None);
    let Ok(ShareRequest::Queued(id)) = queued else {
        panic!("{queued:?}");
    };
    wait_stage(&app, id, ShareStage::Done);
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);
}

#[test]
fn orphan_cache_folders_are_removed_at_startup() {
    let app = app();
    let cache = app.cache(1).parent().unwrap().to_path_buf();
    // An open share that waits for another try keeps its copy.
    let kept = left_at(&app, "a.mp4", ShareStage::Uploading, |share| {
        let dir = app.cache(share.id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(master(), dir.join("a.mp4")).unwrap();
        share.copy_path = Some(dir.join("a.mp4"));
        share.next_try_ms = Some(i64::MAX);
    });
    // A failed one, a share that never existed, and stray files.
    let failed = left_at(&app, "b.mp4", ShareStage::Failed, |_| {});
    for dir in [app.cache(failed), app.cache(987), cache.join("vieux")] {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("copie.mp4"), b"orphan").unwrap();
    }
    std::fs::write(cache.join("note.txt"), b"stray").unwrap();
    // The picture of a Discord share that is done may be on the clipboard.
    let discord = left_at(&app, "shot.png", ShareStage::Done, |share| {
        share.destination = "discord".into();
        let dir = app.cache(share.id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("shot.jpg"), b"jpeg").unwrap();
        share.copy_path = Some(dir.join("shot.jpg"));
    });

    start(&app);
    wait_until("the orphans are deleted", || {
        !app.cache(987).exists()
            && !cache.join("note.txt").exists()
            && !cache.join("vieux").exists()
            && !app.cache(failed).exists()
    });
    assert!(!app.cache(failed).exists());
    assert!(!cache.join("vieux").exists());
    assert!(app.cache(kept).join("a.mp4").is_file());
    assert!(app.cache(discord).join("shot.jpg").is_file());
    // The library is no place of the cache.
    assert!(app.media("a.mp4").path.is_file());
    assert_eq!(app.share(kept).stage, ShareStage::Uploading);
}

#[test]
fn secrets_never_reach_events_or_errors() {
    let app = app();
    lock(&app.config).profile.fireshare_public = Some(true);
    // An uploader with a key, imported.
    let uploaders = app.state.paths.dir.join("uploaders");
    std::fs::create_dir_all(&uploaders).unwrap();
    std::fs::write(
        uploaders.join("zipline.sxcu"),
        r#"{"Name":"zipline","RequestURL":"https://zip.example/api/upload",
            "Headers":{"Authorization":"{secret:Authorization}"},
            "Body":"MultipartFormData","FileFormName":"file","URL":"{json:files[0].url}"}"#,
    )
    .unwrap();
    let key = "zip-SECRET-555555";
    lock(&app.secrets).insert("uploader/zipline/Authorization".into(), key.into());
    start(&app);

    // Servers and libraries that would echo what they were given.
    let leak = |what: &str| format!("refused {TOKEN} / {PASSWORD} / *** ({what})");
    let leak_key = |what: &str| format!("refused {TOKEN} / {PASSWORD} / {key} ({what})");
    {
        let mut uploads = lock(&app.transport.uploads);
        uploads.push_back(Err(transient(&leak("try"), None)));
        uploads.push_back(Err(no_link(&leak("title"), &leak("detail"))));
    }
    let failed = app.ask("a.mp4", None, true);
    wait_until("the first try fails", || app.share(failed).attempts == 1);
    assert!(app.share(failed).error.unwrap().contains("refused ***"));
    app.queue().retry(failed).unwrap();
    wait_stage(&app, failed, ShareStage::Failed);

    *lock(&app.transport.public) = Some(PublicError::Other(no_link(&leak("public"), "x")));
    let private = app.ask("b.mp4", None, true);
    wait_stage(&app, private, ShareStage::Done);

    lock(&app.transport.uploads).push_back(Err(no_link(&leak_key("sxcu"), &leak_key("detail"))));
    let sxcu = app.ask("c.mp4", Some("sxcu:zipline"), true);
    wait_stage(&app, sxcu, ShareStage::Failed);
    wait_until("the toasts", || app.toasts().len() == 3);

    // The requests did get them.
    let given = lock(&app.transport.secrets).clone();
    assert!(given.contains(&TOKEN.to_owned()) && given.contains(&PASSWORD.to_owned()));

    // Nowhere else: events, toasts, rows of the index.
    let mut texts = vec![
        serde_json::to_string(&*lock(&app.events.sent)).unwrap(),
        format!("{:?}", app.toasts()),
        format!("{:?}", app.clipboard()),
    ];
    let shares = app
        .state
        .with_library(|library| library.recent_shares(100))
        .unwrap()
        .unwrap();
    assert_eq!(shares.len(), 3);
    texts.push(format!("{shares:?}"));
    texts.push(format!("{:?}", indexed(&app.state)));
    for text in &texts {
        for secret in [TOKEN, PASSWORD, key] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }
    // The errors are told all the same, masked.
    let told = format!("{:?}", app.toasts());
    assert!(told.contains("refused *** / *** / *** (title)"), "{told}");
    assert!(told.contains("refused *** / *** / *** (public)"), "{told}");
    assert!(told.contains("refused *** / *** / *** (sxcu)"), "{told}");
    // The settings frozen with a share hold no secret either.
    let settings: Value = serde_json::from_str(&shares[0].settings).unwrap();
    let mut keys: Vec<&String> = settings.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "as_is",
            "destination",
            "exe",
            "public",
            "strip_voice",
            "upload_when"
        ]
    );
    // An access to a server never shows its token.
    assert_eq!(
        std::mem::size_of::<FireshareAccess>(),
        2 * std::mem::size_of::<String>()
    );
}

#[test]
fn a_copy_cut_when_the_app_exits_leaves_the_share_resumable() {
    let temp = tempfile::tempdir().unwrap();
    let copying;
    let sending;
    let waiting;
    {
        let app = App {
            env: app_in(temp.path()),
            _temp: None,
        };
        start(&app);
        // One is being sent, one is being copied, one waits its copy.
        app.transport.hold.store(true, Ordering::SeqCst);
        sending = app.ask("a.mp4", None, false);
        wait_until("the upload starts", || {
            app.transport.sending.load(Ordering::SeqCst)
        });
        app.hold_copies.store(true, Ordering::SeqCst);
        copying = app.ask("b.mp4", None, false);
        waiting = app.ask("c.mp4", None, true);
        wait_stage(&app, waiting, ShareStage::Copying);
        wait_until("the copy starts", || app.copies.load(Ordering::SeqCst) == 2);

        // The exit of the app, in its order.
        assert!(crate::stop_work(&app.state));

        // Nothing failed, nothing was cancelled, nothing was told.
        assert_eq!(app.share(sending).stage, ShareStage::Uploading);
        // The shares were told before the copies were cut: neither copy
        // is asked again, both stay copying.
        for id in [copying, waiting] {
            assert_eq!(app.share(id).stage, ShareStage::Copying);
        }
        assert_eq!(app.copies.load(Ordering::SeqCst), 2);
        for id in [sending, copying, waiting] {
            assert_eq!(app.share(id).error, None);
        }
        assert!(app.toasts().is_empty());
        assert!(app.clipboard().is_empty());
        // The copy of the upload that was cut is kept.
        assert!(app.cache(sending).join("a.mp4").is_file());
        // Nothing is accepted any more.
        let late = app.ask("mix.mp4", None, true);
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(app.share(late).stage, ShareStage::Pending);
    }

    // The next launch: each one goes on where it was.
    let app = App {
        env: app_in(temp.path()),
        _temp: Some(temp),
    };
    start(&app);
    for id in [sending, copying, waiting] {
        wait_stage(&app, id, ShareStage::Done);
    }
    // `a` kept its copy; `b`, `c` and `mix` are copied.
    wait_until("mix too", || app.count("link") == 4);
    assert_eq!(app.copies.load(Ordering::SeqCst), 3);
    assert_eq!(app.count("upload a.mp4"), 1);
}

#[test]
fn a_saved_media_is_shared_on_its_own_when_its_profile_asks() {
    let app = app();
    let shares_of = |name: &str| {
        let id = app.media(name).id;
        app.state
            .with_library(|library| library.shares_of(id))
            .unwrap()
            .unwrap()
    };
    let saved = |name: &str| {
        let game_exe = app.status().game_exe;
        crate::host::auto_share(&**app, &app.media(name), game_exe.as_deref());
    };

    // The default profile asks for nothing.
    saved("a.mp4");
    assert!(shares_of("a.mp4").is_empty());

    // The profile of the game that runs asks for its clips.
    *lock(&app.profiles) = vec![GameProfile {
        exe: "Jeu.exe".into(),
        name: Some("Jeu".into()),
        overrides: ProfileOverrides {
            upload_auto: Some(true),
            share_destination: Some("sxcu:catbox.moe".into()),
            ..ProfileOverrides::default()
        },
        file: PathBuf::from(r"C:\profiles\Jeu.toml"),
    }];
    lock(&app.status).game = Some("Jeu".into());
    lock(&app.status).game_exe = Some("Jeu.exe".into());
    // catbox.moe without its « fichier public » warning accepted: never.
    lock(&app.config).share.public_ok.clear();
    saved("a.mp4");
    assert!(shares_of("a.mp4").is_empty());
    lock(&app.config).share.public_ok = vec!["catbox.moe".into()];
    saved("a.mp4");
    let shares = shares_of("a.mp4");
    assert_eq!(shares.len(), 1);
    assert_eq!(shares[0].destination, "sxcu:catbox.moe");
    assert!(!shares[0].manual, "an automatic share");
    // Its screenshots stay.
    saved("shot.png");
    assert!(shares_of("shot.png").is_empty());

    // A share that cannot be asked is told.
    lock(&app.profiles)[0].overrides.share_destination = Some("fireshare".into());
    lock(&app.secrets).clear();
    saved("b.mp4");
    assert!(shares_of("b.mp4").is_empty());
    assert_eq!(
        app.toasts(),
        [Toast::error(format!(
            "Couldn't start the automatic upload: {}",
            fireshare_unset()
        ))]
    );
}

#[test]
fn a_copy_cut_while_the_shares_stop_stays_copying() {
    let app = app();
    start(&app);
    app.hold_copies.store(true, Ordering::SeqCst);
    let id = app.ask("a.mp4", None, false);
    wait_stage(&app, id, ShareStage::Copying);
    wait_until("the copy starts", || app.copies.load(Ordering::SeqCst) == 1);
    // The shares are told first, as when the app exits (`stop_work`): the
    // end of the copy finds them stopping.
    app.queue().closing();
    app.state.exports.cancel_all();
    wait_until("the export stops", || !app.state.exports.busy());
    app.queue().wake();
    std::thread::sleep(Duration::from_millis(50));
    let share = app.share(id);
    assert_eq!((share.stage, share.error), (ShareStage::Copying, None));
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);
    assert!(app.toasts().is_empty());
}

#[test]
fn a_copy_cut_while_the_app_runs_is_asked_again() {
    let app = app();
    start(&app);
    app.hold_copies.store(true, Ordering::SeqCst);
    let id = app.ask("a.mp4", None, false);
    wait_stage(&app, id, ShareStage::Copying);
    wait_until("the copy starts", || app.copies.load(Ordering::SeqCst) == 1);
    // Every export is cancelled, and the app goes on: the share is not
    // left copying for ever.
    app.state.exports.cancel_all();
    wait_until("the copy is asked again", || {
        app.copies.load(Ordering::SeqCst) == 2
    });
    app.hold_copies.store(false, Ordering::SeqCst);
    let done = wait_stage(&app, id, ShareStage::Done);
    assert_eq!((done.error, done.attempts), (None, 0));
    assert_eq!(app.copies.load(Ordering::SeqCst), 2);
    assert_eq!(app.count("upload a.mp4"), 1);
    let stages = app.stages(id);
    assert_eq!(stages[..4], ["pending", "copying", "pending", "copying"]);
    assert_eq!(app.toasts().len(), 1, "only the end is told");
}

#[test]
fn a_discord_share_found_uploading_fails() {
    let app = app();
    // A row that cannot be: nothing is ever sent to Discord.
    let id = left_at(&app, "a.mp4", ShareStage::Uploading, |share| {
        share.destination = "discord".into();
        let dir = app.cache(share.id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(master(), dir.join("a.mp4")).unwrap();
        share.copy_path = Some(dir.join("a.mp4"));
    });
    assert_eq!(app.share(id).destination, "discord");
    start(&app);
    let failed = wait_stage(&app, id, ShareStage::Failed);
    assert_eq!(
        failed.error.as_deref(),
        Some("This share's settings can't be read")
    );
    assert!(app.transport.calls().is_empty());
    assert_eq!(app.toasts().len(), 1, "told once, not in a loop");
    assert!(!app.cache(id).exists());
    // The card of the media is not about Discord.
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::None);
    // The place is free for the next one.
    let next = app.ask("b.mp4", None, false);
    wait_stage(&app, next, ShareStage::Done);
}

#[test]
fn closing_a_share_leaves_the_media_what_its_other_shares_say() {
    let app = app();
    start(&app);
    let status = || app.media("a.mp4").upload_status;
    app.transport.hold.store(true, Ordering::SeqCst);
    let sent = app.ask("a.mp4", Some("fireshare"), true);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    let waiting = app.ask("a.mp4", Some("sxcu:catbox.moe"), true);
    wait_stage(&app, waiting, ShareStage::Uploading);
    assert_eq!(status(), UploadStatus::Uploading);

    // The one that waits is cancelled: the other is still being sent.
    app.queue().cancel(waiting);
    assert_eq!(status(), UploadStatus::Uploading);
    // Asked again, then the one being sent is cancelled: one still waits.
    let waiting = app.ask("a.mp4", Some("sxcu:catbox.moe"), true);
    wait_stage(&app, waiting, ShareStage::Uploading);
    app.queue().cancel(sent);
    assert_eq!(status(), UploadStatus::Queued);
    // A Discord share says nothing of the upload of its media.
    let discord = app.ask("b.mp4", Some("discord"), true);
    app.queue().cancel(discord);
    assert_eq!(app.media("b.mp4").upload_status, UploadStatus::None);

    // The last one fails: failed. Cancelled instead: nothing.
    lock(&app.transport.uploads).push_back(Err(permanent("nope")));
    app.transport.hold.store(false, Ordering::SeqCst);
    wait_stage(&app, waiting, ShareStage::Failed);
    assert_eq!(status(), UploadStatus::Failed);
    app.transport.hold.store(true, Ordering::SeqCst);
    app.queue().retry(waiting).unwrap();
    assert_eq!(status(), UploadStatus::Queued);
    app.queue().cancel(waiting);
    assert_eq!(status(), UploadStatus::None);

    // One that is done keeps its link, whatever happens to another.
    app.transport.hold.store(false, Ordering::SeqCst);
    let done = app.ask("a.mp4", Some("fireshare"), true);
    let url = wait_stage(&app, done, ShareStage::Done).url;
    lock(&app.transport.uploads).push_back(Err(permanent("nope")));
    let other = app.ask("a.mp4", Some("sxcu:catbox.moe"), true);
    wait_stage(&app, other, ShareStage::Failed);
    assert_eq!(status(), UploadStatus::Done);
    assert_eq!(app.media("a.mp4").share_url, url);
}

#[test]
fn a_share_asked_while_the_app_exits_stays_pending() {
    let app = app();
    start(&app);
    // The exports are closed first by nobody but the exit; a copy asked
    // then is refused, and its share is left for the next launch.
    assert!(app.state.exports.stop(Duration::from_secs(3)));
    let id = app.ask("a.mp4", None, true);
    std::thread::sleep(Duration::from_millis(50));
    let share = app.share(id);
    assert_eq!((share.stage, share.error), (ShareStage::Pending, None));
    assert!(app.toasts().is_empty());
    assert!(app.queue().stop(Duration::from_secs(3)));
    // Stopped: nothing is started, even asked.
    start(&app);
    app.queue().wake();
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(app.share(id).stage, ShareStage::Pending);
}

#[test]
fn cancel_stops_a_share_and_retry_starts_it_again() {
    let app = app();
    start(&app);
    // While its copy is written.
    app.hold_copies.store(true, Ordering::SeqCst);
    let id = app.ask("a.mp4", None, true);
    wait_stage(&app, id, ShareStage::Copying);
    wait_until("the copy starts", || app.copies.load(Ordering::SeqCst) == 1);
    app.queue().cancel(id);
    assert_eq!(app.share(id).stage, ShareStage::Cancelled);
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::None);
    wait_until("the export stops", || !app.state.exports.busy());
    app.hold_copies.store(false, Ordering::SeqCst);
    wait_until("the cache is deleted", || !app.cache(id).exists());
    assert_eq!(app.stages(id), ["pending", "copying", "cancelled"]);
    // Cancelling again, or a share that does not exist: nothing.
    app.queue().cancel(id);
    app.queue().cancel(9999);
    assert_eq!(app.queue().retry(9999), Err(share_gone()));

    // Started again, then cancelled while it is sent.
    app.transport.hold.store(true, Ordering::SeqCst);
    app.queue().retry(id).unwrap();
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::Queued);
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    app.queue().cancel(id);
    wait_until("the upload stops", || {
        !app.transport.sending.load(Ordering::SeqCst)
    });
    wait_until("the cache is deleted", || !app.cache(id).exists());
    assert_eq!(app.share(id).stage, ShareStage::Cancelled);
    assert_eq!(app.count("link"), 0);
    app.transport.hold.store(false, Ordering::SeqCst);

    // A cancelled share is asked again as a new one.
    let again = app.ask("a.mp4", None, true);
    assert_ne!(again, id);
    wait_stage(&app, again, ShareStage::Done);
    // The old one cannot start any more: the media is shared there.
    assert_eq!(app.queue().retry(id), Err(already_shared()));
    assert_eq!(app.share(id).stage, ShareStage::Cancelled);
    // Cancelling never tells anything.
    assert_eq!(app.toasts().len(), 1);
}

#[test]
fn the_settings_of_a_share_are_those_of_the_profile_of_its_game() {
    let app = app();
    let profile = |exe: &str, name: Option<&str>, overrides: ProfileOverrides| GameProfile {
        exe: exe.into(),
        name: name.map(str::to_owned),
        overrides,
        file: PathBuf::new(),
    };
    *lock(&app.profiles) = vec![
        profile(
            "jeu.exe",
            Some("Jeu"),
            ProfileOverrides {
                share_destination: Some("discord".into()),
                upload_when: Some(UploadWhen::AfterGame),
                fireshare_public: Some(true),
                share_strip_voice: Some(true),
                ..ProfileOverrides::default()
            },
        ),
        profile(
            "autre.exe",
            None,
            ProfileOverrides {
                share_destination: Some("sxcu:catbox.moe".into()),
                ..ProfileOverrides::default()
            },
        ),
    ];
    let prefs = |id: i64| -> SharePrefs { serde_json::from_str(&app.share(id).settings).unwrap() };

    // No game runs: the profile whose folder is the one of the media.
    let id = app.ask("a.mp4", None, false);
    assert_eq!(
        prefs(id),
        SharePrefs {
            destination: "discord".into(),
            public: true,
            strip_voice: true,
            upload_when: UploadWhen::AfterGame,
            exe: Some("jeu.exe".into()),
            as_is: false,
            youtube: None,
        }
    );
    assert_eq!(app.share(id).destination, "discord");
    assert!(!app.share(id).manual);
    // Another game runs: still the one of the media.
    lock(&app.status).game = Some("Autre".into());
    lock(&app.status).game_exe = Some("autre.exe".into());
    // A destination asked wins over the one of the profile.
    let id = app.ask("b.mp4", Some("fireshare"), true);
    assert_eq!(prefs(id).exe.as_deref(), Some("jeu.exe"));
    assert_eq!(prefs(id).destination, "fireshare");
    assert!(app.share(id).manual);

    // The game of the media runs under another executable: its profile is
    // the one of what runs (here none: the default profile).
    lock(&app.status).game = Some("jeu".into());
    lock(&app.status).game_exe = Some("jeu-dx12.exe".into());
    let id = app.ask("c.mp4", None, false);
    assert_eq!(
        prefs(id),
        SharePrefs {
            destination: "fireshare".into(),
            public: false,
            strip_voice: false,
            upload_when: UploadWhen::Limited,
            exe: Some("jeu-dx12.exe".into()),
            as_is: false,
            youtube: None,
        }
    );
    // Settings written by an older version read as well.
    let old = r#"{"destination":"fireshare","public":false,"strip_voice":false,"upload_when":"now","exe":null}"#;
    let old: SharePrefs = serde_json::from_str(old).unwrap();
    assert!(!old.as_is);
    assert_eq!(old.upload_when, UploadWhen::Now);
}

#[test]
fn a_manual_share_to_a_public_host_asks_first() {
    use crate::commands::share::{StartKind, editor_share_impl, share_start_impl};

    let app = app();
    lock(&app.config).share.public_ok.clear();
    // Its game sends to catbox.moe: the destination of the profile counts,
    // not the default one.
    *lock(&app.profiles) = vec![GameProfile {
        exe: "jeu.exe".into(),
        name: Some("Jeu".into()),
        overrides: ProfileOverrides {
            share_destination: Some("sxcu:catbox.moe".into()),
            ..ProfileOverrides::default()
        },
        file: PathBuf::new(),
    }];
    let media = app.media("a.mp4");
    let shares = || {
        app.state
            .with_library(|library| library.shares_of(media.id))
            .unwrap()
            .unwrap()
    };
    let refused = |result: Result<_, String>| {
        let result: crate::commands::share::ShareStartResult = result.unwrap();
        assert_eq!(result.kind, StartKind::NeedsPublicOk);
        assert_eq!(result.name.as_deref(), Some("catbox.moe"));
        assert_eq!(result.share_id, None);
    };

    // By hand, asked or from the profile, and from the editor: refused,
    // nothing recorded nor told.
    refused(share_start_impl(
        &**app,
        media.id,
        Some("sxcu:catbox.moe"),
        None,
    ));
    refused(share_start_impl(&**app, media.id, None, None));
    refused(editor_share_impl(&**app, media.id));
    assert_eq!(
        app.queue()
            .request(&**app, media.id, None, true, false, None),
        Ok(ShareRequest::NeedsPublicOk("catbox.moe".into()))
    );
    assert!(shares().is_empty());
    assert!(app.events.payloads(SHARE_CHANGED).is_empty());
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::None);
    // Fireshare and Discord never ask.
    let fireshare = share_start_impl(&**app, media.id, Some("fireshare"), None).unwrap();
    assert_eq!(fireshare.kind, StartKind::Queued);

    // Accepted: the share goes.
    lock(&app.config).share.public_ok.push("catbox.moe".into());
    let started = share_start_impl(&**app, media.id, None, None).unwrap();
    assert_eq!(started.kind, StartKind::Queued);
    assert_eq!(
        app.share(started.share_id.unwrap()).destination,
        "sxcu:catbox.moe"
    );
    let other = app.media("b.mp4");
    let edited = editor_share_impl(&**app, other.id).unwrap();
    assert_eq!(edited.kind, StartKind::Queued);
    let prefs: SharePrefs =
        serde_json::from_str(&app.share(edited.share_id.unwrap()).settings).unwrap();
    assert!(prefs.as_is);
    assert_eq!(prefs.destination, "sxcu:catbox.moe");
}

#[test]
fn a_copy_too_big_for_the_uploader_is_refused_before_it_is_made() {
    let app = app();
    start(&app);
    // 320×180: 4 Mbit/s at least, 2 s: about 1 MB. catbox takes 200 MB.
    let id = app.ask("a.mp4", Some("sxcu:catbox.moe"), true);
    wait_stage(&app, id, ShareStage::Done);
    let plan = clipper_edit::share_plan(
        &clipper_edit::analyze(master()).unwrap(),
        ShareCopy::Web,
        ShareAudio::Default,
        "a",
        1.0,
    )
    .unwrap();
    assert_eq!(expected_bytes(&plan), (4_000_000 + 192_000) * 2 / 8);
    let mut long = plan.clone();
    long.duration_ms = 600_000;
    assert!(expected_bytes(&long) > sxcu::CATBOX_MAX_BYTES);
}

#[test]
fn the_share_item_and_its_names() {
    assert_eq!(SHARE_CHANGED, "share-changed");
    assert_eq!(destination_label("fireshare"), "Fireshare");
    assert_eq!(destination_label("discord"), "Discord");
    assert_eq!(destination_label("sxcu:catbox.moe"), "catbox.moe");
    assert_eq!(destination_label("s3"), "s3");
    assert_eq!(Destination::parse("sxcu:"), None);
    assert_eq!(Destination::parse("sxcu: x"), None);
    assert_eq!(Destination::parse("sxcu:a/b"), None);
    assert_eq!(Destination::parse("sxcu:a\\b"), None);
    assert_eq!(
        Destination::parse("sxcu:Mon hébergeur"),
        Some(Destination::Sxcu("Mon hébergeur".into()))
    );
    let app = app();
    let id = app.ask("a.mp4", Some("sxcu:catbox.moe"), true);
    let event = app.events.payloads(SHARE_CHANGED).pop().unwrap();
    let share = app.share(id);
    assert_eq!(
        event,
        serde_json::json!({
            "id": id, "media_id": share.media_id, "media_name": "a.mp4",
            "destination": "sxcu:catbox.moe", "destination_label": "catbox.moe",
            "stage": "pending", "progress": 0.0, "error": null, "note": null, "url": null,
            "attempts": 0, "next_try_ms": null, "updated_ms": share.updated_ms,
            "public": false, "waits_for_game": false, "waits_for_account": false,
            "can_cancel": true
        })
    );
    // Before the start: recorded, nothing else; no way to cancel.
    app.queue().cancel(id);
    assert_eq!(app.share(id).stage, ShareStage::Pending);
    assert_eq!(app.queue().retry(id), Err(not_started()));
    assert!(
        default_shares_dir()
            .unwrap()
            .ends_with(r"Captuwured\shares")
    );
}

#[test]
fn a_png_is_decoded_for_the_clipboard_and_made_a_jpeg() {
    clipper_core::init().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let png = temp.path().join("shot.png");
    write_png(&png);
    let (image, bytes) = decode_png(&png).unwrap();
    assert_eq!((image.width, image.height), (64, 36));
    assert_eq!(image.data.len(), 64 * 36 * 4);
    // Grey, opaque.
    assert_eq!(image.data[..4], [128, 128, 128, 255]);
    assert_eq!(bytes, std::fs::read(&png).unwrap());

    let jpeg = temp.path().join("shot.jpg");
    png_to_jpeg(&png, &jpeg).unwrap();
    let written = std::fs::read(&jpeg).unwrap();
    assert_eq!(written[..3], [0xff, 0xd8, 0xff], "a JPEG file");
    // Why, in the language in use, by the kind of the error.
    assert_eq!(
        decode_png(&temp.path().join("absent.png")).unwrap_err(),
        "file not found"
    );
    crate::i18n::set_language("fr");
    assert_eq!(
        decode_png(&temp.path().join("absent.png")).unwrap_err(),
        "fichier introuvable"
    );
    crate::i18n::set_language("en");
    assert_eq!(
        decode_png(&jpeg).unwrap_err(),
        "This file isn't a readable PNG."
    );

    // A file whose header claims 100 000 x 100 000 pixels is refused, not
    // given 40 GB.
    let mut huge = vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    huge.extend_from_slice(&13u32.to_be_bytes());
    huge.extend_from_slice(b"IHDR");
    huge.extend_from_slice(&100_000u32.to_be_bytes());
    huge.extend_from_slice(&100_000u32.to_be_bytes());
    huge.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    std::fs::write(&png, huge).unwrap();
    // Told like the export of a screenshot does.
    let refused = decode_png(&png).unwrap_err();
    assert_eq!(refused, "This image is too large.");
    assert_eq!(
        png_to_jpeg(&png, &jpeg).unwrap_err(),
        "This image is too large."
    );
}

// Shares asked together.

/// The ids of the media `names`.
fn ids(app: &TestEnv, names: &[&str]) -> Vec<i64> {
    names.iter().map(|name| app.media(name).id).collect()
}

/// Waits for the end of a batch and returns what it told.
fn batch_done(app: &TestEnv) -> Value {
    wait_until("the batch ends", || {
        !app.events.payloads(batch::BATCH_DONE).is_empty()
    });
    wait_until("the queue settles", || app.queue().idle());
    app.events.payloads(batch::BATCH_DONE).remove(0)
}

#[test]
fn shares_asked_together_copy_their_links_together() {
    let app = app();
    *lock(&app.transport.sxcu_base) = Some("https://files.catbox.moe".into());
    start(&app);
    let media = ids(&app, &["a.mp4", "b.mp4", "shot.png", "a.mp4"]);
    let asked = app
        .queue()
        .request_many(&**app, &media, Some("sxcu:catbox.moe"), None)
        .unwrap();
    let batch::ManyRequest::Started { batch, count } = asked else {
        panic!("not started: {asked:?}");
    };
    assert_eq!(count, 3, "each media once");
    let done = batch_done(&app);
    assert_eq!(done["batch"], batch);
    assert_eq!(done["done"], 3);
    assert_eq!(done["failed"], 0);
    assert_eq!(done["album"], true);
    let links = [
        "https://files.catbox.moe/a.mp4",
        "https://files.catbox.moe/b.mp4",
        "https://files.catbox.moe/shot.png",
    ];
    assert_eq!(done["links"], serde_json::json!(links));
    // Once, all together, in the order of the selection.
    assert_eq!(app.clipboard(), [Clip::Text(links.join("\r\n"))]);
    let toasts = app.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert_eq!(toasts[0].body, "3 links copied, one per line");

    // The album, once: asked again, the same link.
    let album = app.queue().batch_album(&**app, batch).unwrap();
    assert_eq!(album, "https://catbox.moe/c/album1");
    assert_eq!(app.queue().batch_album(&**app, batch).unwrap(), album);
    assert_eq!(app.count("album a.mp4 b.mp4 shot.png"), 1);
    assert_eq!(app.clipboard().last(), Some(&Clip::Text(album)));

    // Asked again: done already, told together again, nothing sent.
    let again = app
        .queue()
        .request_many(&**app, &media, Some("sxcu:catbox.moe"), None)
        .unwrap();
    assert!(matches!(
        again,
        batch::ManyRequest::Started { count: 3, .. }
    ));
    wait_until("the second batch ends", || {
        app.events.payloads(batch::BATCH_DONE).len() == 2
    });
    assert_eq!(app.count("sxcu"), 3);
    assert_eq!(
        app.clipboard().last(),
        Some(&Clip::Text(links.join("\r\n")))
    );
}

#[test]
fn a_batch_to_a_host_not_accepted_asks_nothing() {
    let app = app();
    lock(&app.config).share.public_ok.clear();
    start(&app);
    let media = ids(&app, &["a.mp4", "b.mp4"]);
    let asked = app
        .queue()
        .request_many(&**app, &media, Some("sxcu:catbox.moe"), None)
        .unwrap();
    assert_eq!(
        asked,
        batch::ManyRequest::Answer(ShareRequest::NeedsPublicOk("catbox.moe".into()))
    );
    let shares = app
        .state
        .with_library(|library| library.recent_shares(10))
        .unwrap()
        .unwrap();
    assert!(shares.is_empty(), "{shares:?}");
}

#[test]
fn a_failure_in_a_batch_is_told_with_the_others() {
    let app = app();
    start(&app);
    lock(&app.transport.uploads).push_back(Err(permanent("nope")));
    let media = ids(&app, &["a.mp4", "b.mp4"]);
    app.queue()
        .request_many(&**app, &media, Some("sxcu:catbox.moe"), None)
        .unwrap();
    let done = batch_done(&app);
    assert_eq!(done["done"], 1);
    assert_eq!(done["failed"], 1);
    assert_eq!(done["album"], false, "one link only");
    let toasts = app.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert_eq!(
        toasts[0].body,
        "1 link copied · 1 share failed (see Shares)"
    );
}

#[test]
fn a_batch_for_discord_copies_its_files_together() {
    let app = app();
    start(&app);
    let media = ids(&app, &["a.mp4", "shot.png", "b.mp4"]);
    app.queue()
        .request_many(&**app, &media, Some("discord"), None)
        .unwrap();
    let done = batch_done(&app);
    assert_eq!(done["files"], 3);
    assert_eq!(done["files_copied"], 3);
    assert_eq!(done["links"], serde_json::json!([]));
    let clipboard = app.clipboard();
    assert_eq!(clipboard.len(), 1, "{clipboard:?}");
    let Clip::Files(files) = &clipboard[0] else {
        panic!("not files: {clipboard:?}");
    };
    let names: Vec<String> = files.iter().map(|f| file_name(f)).collect();
    assert_eq!(names.len(), 3);
    assert!(
        names[0].starts_with('a') && names[0].ends_with(".mp4"),
        "{names:?}"
    );
    assert_eq!(names[1], "shot.png", "a screenshot that fits: itself");
    let toasts = app.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert_eq!(
        toasts[0].body,
        "3 files copied — paste them in Discord (Ctrl+V)"
    );

    // « Copier les suivants » after the last: the first ones again.
    let batch = done["batch"].as_u64().unwrap();
    let view = app.queue().batch_copy_next(&**app, batch).unwrap();
    assert_eq!(view.files_copied, 3);
    assert_eq!(app.clipboard().len(), 2);
    assert!(app.queue().batch_album(&**app, batch).is_err());
}

#[test]
fn discord_files_go_ten_at_a_time() {
    let app = app();
    let temp = tempfile::tempdir().unwrap();
    let files: Vec<PathBuf> = (0..23)
        .map(|n| {
            let file = temp.path().join(format!("{n}.png"));
            std::fs::write(&file, b"x").unwrap();
            file
        })
        .collect();
    assert_eq!(batch::copy_files(&**app, &files, 0), Ok(10));
    assert_eq!(batch::copy_files(&**app, &files, 10), Ok(10));
    std::fs::remove_file(&files[21]).unwrap();
    assert_eq!(
        batch::copy_files(&**app, &files, 20),
        Ok(3),
        "a file gone still counts"
    );
    let clipboard = app.clipboard();
    assert_eq!(clipboard[0], Clip::Files(files[..10].to_vec()));
    assert_eq!(clipboard[1], Clip::Files(files[10..20].to_vec()));
    assert_eq!(
        clipboard[2],
        Clip::Files(vec![files[20].clone(), files[22].clone()])
    );
    assert!(batch::copy_files(&**app, &files[21..22], 0).is_err());
}
