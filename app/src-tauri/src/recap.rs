//! The evening being made into a video or a GIF: the frames the page draws,
//! kept in a folder of their own, then encoded in the queue of the exports.
//!
//! One at a time ([`RecapSlot`]): starting another gives up the one that is
//! not done. The page starts it ([`start`]), sends each frame ([`frame`]),
//! then asks for the encoding ([`finish`]); a page that sends nothing for
//! [`STALL`] has failed. Where it is goes to the page as [`SESSION_RECAP`]
//! events. The file made stays in its folder until the next start of the
//! app: once copied, it may be pasted long after.
//!
//! Locks: the slot is held for a few statements and the writing of a frame,
//! never across a call to the queue (which may tell the end of a job on the
//! calling thread, and that takes the slot).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use clipper_edit::{
    EditError, RecapDone, RecapJob, RecapKind, SoundPart, Voices, jpeg_size, recap_sound,
};
use serde::{Deserialize, Serialize};

use crate::commands::recap::{MAX_TOTAL_MS, invalid, missing};
use crate::commands::{send, titled};
use crate::editor::{clean_leftovers, new_token};
use crate::exports::{ExportEnv, JobEnd, JobId, RecapWork, enqueue_recap};
use crate::i18n::tr;
use crate::shares::discord_limit;
use crate::state::{AppState, lock};

/// Name of the event that tells where the file of an evening is
/// ([`RecapEvent`]).
pub const SESSION_RECAP: &str = "session-recap";

/// How long the page may send no frame.
pub const STALL: Duration = Duration::from_secs(10);

/// The largest frame, in bytes.
const MAX_FRAME: usize = 4 * 1024 * 1024;

const VIDEO_BPS: u64 = 8_000_000;

/// What an evening is made into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Video,
    Gif,
}

impl FileKind {
    /// Size of its frames.
    fn size(self) -> (u32, u32) {
        match self {
            FileKind::Video => (1280, 720),
            FileKind::Gif => (640, 360),
        }
    }

    /// Frames a second, `(numerator, denominator)`.
    fn fps(self) -> (i32, i32) {
        match self {
            FileKind::Video => (30, 1),
            FileKind::Gif => (25, 2),
        }
    }

    fn extension(self) -> &'static str {
        match self {
            FileKind::Video => "mp4",
            FileKind::Gif => "gif",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecapPhase {
    /// Behind an export.
    Waiting,
    Running,
    Done,
    /// No file; `error` says why.
    Failed,
    /// No file; nothing to tell.
    Cancelled,
}

/// Payload of [`SESSION_RECAP`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecapEvent {
    pub token: String,
    pub phase: RecapPhase,
    /// Of the encoding, from 0 to 1.
    pub progress: f32,
    /// Size of the file, once done.
    pub bytes: Option<u64>,
    /// Whether it is under the limit of Discord, once done.
    pub fits: Option<bool>,
    pub error: Option<String>,
}

/// What the page asks to make.
pub(crate) struct Ask {
    pub kind: FileKind,
    pub frames: u32,
    /// Empty: no sound.
    pub sound: Vec<SoundPart>,
    pub voices: Voices,
    /// The name of the file, without its extension.
    pub name: String,
}

/// Encodes the frames: [`clipper_edit::encode_recap`], or a fake.
pub(crate) type Encode = dyn Fn(&RecapJob, &AtomicBool, &mut dyn FnMut(f32)) -> Result<RecapDone, EditError>
    + Send
    + Sync;

/// The evening being made, or the last one made.
pub type RecapSlot = Mutex<Option<Recap>>;

pub struct Recap {
    token: String,
    dir: PathBuf,
    ask: Ask,
    /// Frames received.
    received: u32,
    /// When the last one was.
    last: Instant,
    stage: Stage,
}

enum Stage {
    Drawing,
    /// In the queue; its job once known.
    Encoding(Option<JobId>),
    Done {
        file: PathBuf,
        copied: bool,
    },
}

/// How long `frames` frames of `kind` last, in ms, rounded up.
pub(crate) fn total_ms(kind: FileKind, frames: u32) -> u64 {
    let (num, den) = kind.fps();
    (u64::from(frames) * 1_000 * den as u64).div_ceil(num as u64)
}

fn failed(why: impl std::fmt::Display) -> String {
    titled(&tr("error.recap.failed", &[]), why)
}

fn event(token: &str, phase: RecapPhase) -> RecapEvent {
    RecapEvent {
        token: token.to_owned(),
        phase,
        progress: 0.0,
        bytes: None,
        fits: None,
        error: None,
    }
}

fn tell(env: &dyn ExportEnv, event: &RecapEvent) {
    send(env.events(), SESSION_RECAP, event);
}

/// Ends an evening taken out of the slot. One in the queue is told, and its
/// folder deleted, by the end of its job.
fn give_up(env: &dyn ExportEnv, recap: Recap) {
    match recap.stage {
        Stage::Drawing => {
            clean_leftovers(&recap.dir);
            tell(env, &event(&recap.token, RecapPhase::Cancelled));
        }
        // Without its job yet, [`finish`] sees that it left the slot.
        Stage::Encoding(job) => {
            if let Some(job) = job {
                env.app_state().exports.cancel_job(job);
            }
        }
        Stage::Done { copied: true, .. } => {}
        Stage::Done { .. } => clean_leftovers(&recap.dir),
    }
}

/// Takes the evening `token` out of the slot when `which` picks it.
fn take(state: &AppState, token: &str, which: impl Fn(&Recap) -> bool) -> Option<Recap> {
    lock(&state.recap).take_if(|recap| recap.token == token && which(recap))
}

/// Starts an evening: its frames may come. Answers its token. Refused while
/// a game runs, and for a video when nothing here can encode it.
pub(crate) fn start(
    env: &dyn ExportEnv,
    game: bool,
    can_encode: &dyn Fn() -> bool,
    ask: Ask,
    now: Instant,
) -> Result<String, String> {
    if ask.frames == 0 || total_ms(ask.kind, ask.frames) > MAX_TOTAL_MS {
        return Err(invalid());
    }
    if game {
        return Err(tr("error.recap.game", &[]));
    }
    if ask.kind == FileKind::Video && !can_encode() {
        return Err(tr("error.recap.no_encoder", &[]));
    }
    let state = env.app_state();
    let previous = lock(&state.recap).take();
    if let Some(previous) = previous {
        give_up(env, previous);
    }
    let token = new_token();
    let dir = state.recap_dir.join(&token);
    std::fs::create_dir_all(&dir).map_err(failed)?;
    *lock(&state.recap) = Some(Recap {
        token: token.clone(),
        dir,
        ask,
        received: 0,
        last: now,
        stage: Stage::Drawing,
    });
    Ok(token)
}

fn frame_path(dir: &Path, index: u32) -> PathBuf {
    dir.join(format!("{index:05}.jpg"))
}

/// Keeps the frame `index` of the evening `token`: the next one, a JPEG of
/// the size of its kind.
pub(crate) fn frame(
    state: &AppState,
    token: &str,
    index: u32,
    jpeg: &[u8],
    now: Instant,
) -> Result<(), String> {
    let mut slot = lock(&state.recap);
    let recap = slot
        .as_mut()
        .filter(|recap| recap.token == token && matches!(recap.stage, Stage::Drawing))
        .filter(|recap| index == recap.received && index < recap.ask.frames)
        .ok_or_else(invalid)?;
    if jpeg.len() > MAX_FRAME || jpeg_size(jpeg) != Some(recap.ask.kind.size()) {
        return Err(invalid());
    }
    std::fs::write(frame_path(&recap.dir, index), jpeg).map_err(failed)?;
    recap.received += 1;
    recap.last = now;
    Ok(())
}

/// Whether the evening `token` is still to be watched; given up when the
/// page has sent nothing for [`STALL`].
pub(crate) fn watch(env: &dyn ExportEnv, token: &str, now: Instant) -> bool {
    let state = env.app_state();
    let drawing = |recap: &Recap| matches!(recap.stage, Stage::Drawing);
    let stalled = |recap: &Recap| drawing(recap) && now.duration_since(recap.last) >= STALL;
    if let Some(recap) = take(state, token, stalled) {
        tracing::warn!(
            "the page sent {} frames of {}",
            recap.received,
            recap.ask.frames
        );
        clean_leftovers(&recap.dir);
        let mut event = event(token, RecapPhase::Failed);
        event.error = Some(tr("error.recap.stalled", &[]));
        tell(env, &event);
        return false;
    }
    lock(&state.recap)
        .as_ref()
        .is_some_and(|recap| recap.token == token && drawing(recap))
}

/// Every frame of the evening `token` is there: it goes in the queue.
pub(crate) fn finish(
    env: Arc<dyn ExportEnv>,
    encode: Arc<Encode>,
    token: &str,
) -> Result<(), String> {
    let state = env.app_state();
    let (dir, kind, frames, name, parts, voices) = {
        let mut slot = lock(&state.recap);
        let recap = slot
            .as_mut()
            .filter(|recap| recap.token == token && matches!(recap.stage, Stage::Drawing))
            .filter(|recap| recap.received == recap.ask.frames)
            .ok_or_else(invalid)?;
        recap.stage = Stage::Encoding(None);
        (
            recap.dir.clone(),
            recap.ask.kind,
            recap.ask.frames,
            format!("{}.{}", recap.ask.name, recap.ask.kind.extension()),
            std::mem::take(&mut recap.ask.sound),
            recap.ask.voices,
        )
    };
    tell(&*env, &event(token, RecapPhase::Waiting));
    let max_bytes = discord_limit(&lock(&state.config).clone().unwrap_or_default().share);
    // Why it failed, when a clip was deleted meanwhile.
    let gone = Arc::new(OnceLock::new());
    let run = {
        let (env, dir, token) = (Arc::clone(&env), dir.clone(), token.to_owned());
        let gone = Arc::clone(&gone);
        let out = dir.join(&name);
        move |cancel: &AtomicBool| {
            let mut event = event(&token, RecapPhase::Running);
            tell(&*env, &event);
            let total_us = total_ms(kind, frames) as i64 * 1_000;
            let sound = match kind {
                FileKind::Video if !parts.is_empty() => {
                    let sound = recap_sound(&parts, voices, total_us, cancel);
                    Some(sound.inspect_err(|_| {
                        if let Some(part) = parts.iter().find(|part| !part.clip.is_file()) {
                            let _ = gone.set(missing(&part.clip));
                        }
                    })?)
                }
                _ => None,
            };
            let job = RecapJob {
                frames: (0..frames).map(|index| frame_path(&dir, index)).collect(),
                fps: kind.fps(),
                voices,
                kind: match kind {
                    FileKind::Video => RecapKind::Video {
                        bitrate_bps: VIDEO_BPS,
                    },
                    FileKind::Gif => RecapKind::Gif,
                },
                sound,
                max_bytes,
                out,
            };
            let done = encode(&job, cancel, &mut |done| {
                if done >= event.progress + 0.01 && done < 1.0 {
                    event.progress = done;
                    tell(&*env, &event);
                }
            })?;
            for frame in &job.frames {
                if let Err(e) = std::fs::remove_file(frame) {
                    tracing::warn!("{} not deleted: {e}", frame.display());
                }
            }
            Ok(done.path)
        }
    };
    let on_end = {
        let (env, dir, token) = (Arc::clone(&env), dir.clone(), token.to_owned());
        move |end| ended(&*env, &token, &dir, max_bytes, end, gone.get())
    };
    let work = RecapWork {
        name,
        encodes: kind == FileKind::Video,
        run: Box::new(run),
        on_end: Box::new(on_end),
    };
    let job = enqueue_recap(Arc::clone(&env), work).inspect_err(|_| {
        take(state, token, |_| true);
        clean_leftovers(&dir);
    })?;
    let mut slot = lock(&state.recap);
    let kept = slot.as_mut().filter(|recap| recap.token == token);
    match kept {
        Some(recap) => {
            // Unless it has ended already.
            if let Stage::Encoding(id) = &mut recap.stage {
                *id = Some(job);
            }
        }
        // Given up meanwhile.
        None => {
            drop(slot);
            state.exports.cancel_job(job);
        }
    }
    Ok(())
}

/// The job of the evening `token` ended; `gone`: what to say of a failure
/// instead of its error.
fn ended(
    env: &dyn ExportEnv,
    token: &str,
    dir: &Path,
    max_bytes: u64,
    end: JobEnd,
    gone: Option<&String>,
) {
    let state = env.app_state();
    let mut last = event(token, RecapPhase::Cancelled);
    if let JobEnd::Done(file) = &end {
        let mut slot = lock(&state.recap);
        if let Some(recap) = slot.as_mut().filter(|recap| recap.token == token) {
            recap.stage = Stage::Done {
                file: file.clone(),
                copied: false,
            };
            drop(slot);
            let bytes = std::fs::metadata(file).map_or(0, |meta| meta.len());
            last.phase = RecapPhase::Done;
            last.progress = 1.0;
            last.bytes = Some(bytes);
            last.fits = Some(bytes <= max_bytes);
            return tell(env, &last);
        }
    }
    take(state, token, |_| true);
    clean_leftovers(dir);
    if let JobEnd::Failed(why) = end {
        last.phase = RecapPhase::Failed;
        last.error = Some(gone.cloned().unwrap_or_else(|| failed(why)));
    }
    tell(env, &last);
}

/// Gives up the evening `token`; nothing once it is done.
pub(crate) fn cancel(env: &dyn ExportEnv, token: &str) {
    let under_way = |recap: &Recap| !matches!(recap.stage, Stage::Done { .. });
    if let Some(recap) = take(env.app_state(), token, under_way) {
        give_up(env, recap);
    }
}

/// The file of the evening `token`.
pub(crate) fn made(state: &AppState, token: &str) -> Result<PathBuf, String> {
    lock(&state.recap)
        .as_ref()
        .filter(|recap| recap.token == token)
        .and_then(|recap| match &recap.stage {
            Stage::Done { file, .. } => Some(file.clone()),
            _ => None,
        })
        .filter(|file| file.is_file())
        .ok_or_else(|| tr("error.recap.gone", &[]))
}

/// Puts the file of the evening `token` on the clipboard with `put`: it
/// then stays until the next start of the app.
pub(crate) fn copy(
    state: &AppState,
    token: &str,
    put: &dyn Fn(&[PathBuf]) -> Result<(), String>,
) -> Result<(), String> {
    put(&[made(state, token)?])?;
    if let Some(recap) = lock(&state.recap).as_mut().filter(|r| r.token == token)
        && let Stage::Done { copied, .. } = &mut recap.stage
    {
        *copied = true;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use serde_json::Value;

    use super::*;
    use crate::commands::Events;
    use crate::commands::editor::tests::FakeBuffer;
    use crate::commands::testing::Recorder;
    use crate::exports::BufferWatch;
    use crate::status::Toast;

    struct Env {
        state: AppState,
        events: Recorder<'static>,
        toasts: Mutex<Vec<Toast>>,
        buffer: FakeBuffer,
    }

    impl ExportEnv for Env {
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

    impl Env {
        fn new(temp: &Path) -> Arc<Env> {
            Arc::new(Env {
                state: AppState::for_tests(temp, Err("no library".into())),
                events: Recorder::default(),
                toasts: Mutex::default(),
                buffer: FakeBuffer(AtomicBool::new(false)),
            })
        }

        fn told(&self) -> Vec<Value> {
            self.events.payloads(SESSION_RECAP)
        }

        fn phases(&self) -> Vec<String> {
            let phase = |event: &Value| event["phase"].as_str().unwrap().to_owned();
            self.told().iter().map(phase).collect()
        }

        /// The files in the folder of the recaps, by name.
        fn files(&self) -> Vec<String> {
            let mut names = Vec::new();
            let dirs = std::fs::read_dir(&self.state.recap_dir);
            for dir in dirs.into_iter().flatten().flatten() {
                for file in std::fs::read_dir(dir.path()).unwrap().flatten() {
                    names.push(file.file_name().into_string().unwrap());
                }
            }
            names.sort();
            names
        }
    }

    fn ask(kind: FileKind, frames: u32) -> Ask {
        Ask {
            kind,
            frames,
            sound: Vec::new(),
            voices: Voices::Without,
            name: "Session 2026-12-22".into(),
        }
    }

    fn begin(env: &Env, frames: u32) -> String {
        start(
            env,
            false,
            &|| true,
            ask(FileKind::Gif, frames),
            Instant::now(),
        )
        .unwrap()
    }

    /// The header of a JPEG of this size, then `more` bytes.
    fn jpeg(width: u16, height: u16, more: usize) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xC0, 0, 17, 8];
        bytes.extend(height.to_be_bytes());
        bytes.extend(width.to_be_bytes());
        bytes.resize(bytes.len() + more, 0);
        bytes
    }

    fn draw(env: &Env, token: &str, frames: u32) {
        for index in 0..frames {
            frame(&env.state, token, index, &jpeg(640, 360, 9), Instant::now()).unwrap();
        }
    }

    /// Writes 3 bytes.
    fn quick() -> Arc<Encode> {
        Arc::new(|job, _, progress| {
            assert!(job.frames.iter().all(|frame| frame.is_file()));
            progress(0.5);
            std::fs::write(&job.out, b"gif")?;
            Ok(RecapDone {
                path: job.out.clone(),
                bytes: 3,
                fits: true,
            })
        })
    }

    fn done(env: &Arc<Env>, frames: u32) -> String {
        let token = begin(env, frames);
        draw(env, &token, frames);
        finish(env.clone(), quick(), &token).unwrap();
        env.state.exports.join();
        token
    }

    #[test]
    fn the_frames_become_a_file_told_as_it_goes() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let token = done(&env, 3);
        assert_eq!(env.phases(), ["waiting", "running", "running", "done"]);
        let told = env.told();
        assert!(told.iter().all(|event| event["token"] == *token));
        assert_eq!(told[2]["progress"], 0.5);
        assert_eq!(
            (&told[3]["bytes"], &told[3]["fits"]),
            (&3.into(), &true.into())
        );
        // The frames are gone, no toast, no event of the editor.
        assert_eq!(env.files(), ["Session 2026-12-22.gif"]);
        assert!(lock(&env.toasts).is_empty());
        assert!(env.events.names().iter().all(|name| name == SESSION_RECAP));
    }

    #[test]
    fn a_file_copied_stays_until_the_next_start_of_the_app() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let token = done(&env, 1);
        let put = Mutex::new(Vec::new());
        copy(&env.state, &token, &|files| {
            lock(&put).extend_from_slice(files);
            Ok(())
        })
        .unwrap();
        let file = lock(&put)[0].clone();
        assert_eq!(made(&env.state, &token), Ok(file.clone()));
        // Another evening, a cancel after the end, the app that stops.
        let next = begin(&env, 1);
        cancel(&*env, &token);
        cancel(&*env, &next);
        env.state.exports.stop(Duration::from_secs(5));
        assert!(file.is_file());
        crate::editor::clean_leftovers(&env.state.recap_dir);
        assert!(!file.exists());

        // Not copied: the next one takes its place.
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        done(&env, 1);
        begin(&env, 1);
        assert_eq!(env.files(), [""; 0]);
    }

    #[test]
    fn nothing_starts_while_a_game_runs_nor_a_video_without_an_encoder() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let begin = |game, can: bool, kind| {
            start(&*env, game, &|| can, ask(kind, 10), Instant::now()).map(|_| ())
        };
        let game = Err(tr("error.recap.game", &[]));
        assert_eq!(begin(true, true, FileKind::Video), game);
        assert_eq!(begin(true, true, FileKind::Gif), game);
        let encoder = Err(tr("error.recap.no_encoder", &[]));
        assert_eq!(begin(false, false, FileKind::Video), encoder);
        assert_eq!(begin(false, false, FileKind::Gif), Ok(()));
        assert_eq!(begin(false, true, FileKind::Video), Ok(()));
    }

    #[test]
    fn a_length_out_of_bounds_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let begin = |kind, frames| {
            start(&*env, false, &|| true, ask(kind, frames), Instant::now()).map(|_| ())
        };
        assert_eq!(begin(FileKind::Video, 0), Err(invalid()));
        assert_eq!(begin(FileKind::Video, 1801), Err(invalid()));
        assert_eq!(begin(FileKind::Video, 1800), Ok(()));
        assert_eq!(begin(FileKind::Gif, 751), Err(invalid()));
    }

    #[test]
    fn a_frame_that_is_not_the_one_awaited_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let token = begin(&env, 2);
        let give = |token: &str, index, bytes: &[u8]| {
            frame(&env.state, token, index, bytes, Instant::now())
        };
        let good = jpeg(640, 360, 9);
        assert_eq!(give("other", 0, &good), Err(invalid()));
        assert_eq!(give(&token, 1, &good), Err(invalid()));
        assert_eq!(give(&token, 0, &jpeg(1280, 720, 9)), Err(invalid()));
        assert_eq!(give(&token, 0, b"\x89PNG"), Err(invalid()));
        assert_eq!(give(&token, 0, &jpeg(640, 360, MAX_FRAME)), Err(invalid()));
        assert_eq!(env.files(), [""; 0]);
        give(&token, 0, &good).unwrap();
        assert_eq!(finish(env.clone(), quick(), &token), Err(invalid()));
        give(&token, 1, &good).unwrap();
        assert_eq!(give(&token, 2, &good), Err(invalid()));
        finish(env.clone(), quick(), &token).unwrap();
        assert_eq!(finish(env.clone(), quick(), &token), Err(invalid()));
        env.state.exports.join();
        assert_eq!(env.phases().last().unwrap(), "done");
    }

    #[test]
    fn a_page_that_stops_drawing_has_failed() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let token = begin(&env, 2);
        let after = |seconds| Instant::now() + Duration::from_secs(seconds);
        frame(&env.state, &token, 0, &jpeg(640, 360, 9), after(5)).unwrap();
        assert!(watch(&*env, &token, after(14)));
        assert_eq!(env.files().len(), 1);
        assert!(!watch(&*env, &token, after(16)));
        assert_eq!(env.phases(), ["failed"]);
        assert_eq!(env.told()[0]["error"], tr("error.recap.stalled", &[]));
        assert_eq!(env.files(), [""; 0]);
        let late = frame(&env.state, &token, 1, &jpeg(640, 360, 9), after(16));
        assert_eq!(late, Err(invalid()));

        // Once drawn, the encoding takes the time it needs.
        let token = done(&env, 1);
        assert!(!watch(&*env, &token, after(60)));
        assert_eq!(env.phases().last().unwrap(), "done");
    }

    #[test]
    fn a_start_gives_up_the_one_that_is_not_done() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let first = begin(&env, 2);
        draw(&env, &first, 1);
        let second = begin(&env, 1);
        assert_eq!(env.files(), [""; 0]);
        assert_eq!(env.told()[0]["token"], *first);
        assert_eq!(env.phases(), ["cancelled"]);
        cancel(&*env, &first);
        draw(&env, &second, 1);
    }

    #[test]
    fn a_cancel_while_it_is_encoded_leaves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let token = begin(&env, 1);
        draw(&env, &token, 1);
        let started = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&started);
        let encode: Arc<Encode> = Arc::new(move |_, cancel, _| {
            told.store(true, Ordering::SeqCst);
            while !cancel.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(EditError::Cancelled)
        });
        finish(env.clone(), encode, &token).unwrap();
        while !started.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(2));
        }
        cancel(&*env, &token);
        env.state.exports.join();
        assert_eq!(env.phases().last().unwrap(), "cancelled");
        assert_eq!(env.files(), [""; 0]);
        assert_eq!(made(&env.state, &token), Err(tr("error.recap.gone", &[])));
    }

    #[test]
    fn a_failure_is_told_and_leaves_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let failures: [Arc<Encode>; 2] = [
            Arc::new(|_, _, _| Err(EditError::Ffmpeg("no room".into()))),
            Arc::new(|_, _, _| panic!("no room")),
        ];
        for encode in failures {
            let token = begin(&env, 1);
            draw(&env, &token, 1);
            finish(env.clone(), encode, &token).unwrap();
            env.state.exports.join();
            let last = env.told().pop().unwrap();
            assert_eq!(last["phase"], "failed");
            let error = last["error"].as_str().unwrap();
            assert!(error.starts_with(&tr("error.recap.failed", &[])), "{error}");
            assert!(error.contains("no room"), "{error}");
            assert_eq!(env.files(), [""; 0]);
        }
    }

    #[test]
    fn a_clip_deleted_while_it_was_drawn_is_named() {
        clipper_core::init().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let clip = temp.path().join("Hades 21-40.mp4");
        let mut ask = ask(FileKind::Video, 1);
        ask.sound = vec![SoundPart {
            clip: clip.clone(),
            start_us: 0,
            length_us: 33_000,
            at_us: 0,
        }];
        let token = start(&*env, false, &|| true, ask, Instant::now()).unwrap();
        frame(&env.state, &token, 0, &jpeg(1280, 720, 9), Instant::now()).unwrap();
        finish(env.clone(), quick(), &token).unwrap();
        env.state.exports.join();
        let last = env.told().pop().unwrap();
        assert_eq!(last["phase"], "failed");
        assert_eq!(last["error"], missing(&clip));
        assert_eq!(env.files(), [""; 0]);
    }

    #[test]
    fn an_app_that_closes_refuses_it() {
        let temp = tempfile::tempdir().unwrap();
        let env = Env::new(temp.path());
        let token = begin(&env, 1);
        draw(&env, &token, 1);
        env.state.exports.stop(Duration::from_secs(5));
        assert_eq!(
            finish(env.clone(), quick(), &token),
            Err(crate::exports::closed())
        );
        assert_eq!(env.files(), [""; 0]);
    }
}
