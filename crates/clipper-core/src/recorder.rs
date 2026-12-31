//! Recorder: the whole pipeline (capture → encoder → replay buffer) and
//! clip saving.
//!
//! One thread owns the capture session and the encoder. A high-resolution
//! timer paces it at the configured frame rate: on every tick it encodes the
//! latest captured frame (the same one again when nothing changed on screen)
//! and pushes the packets into the replay buffer. Saving copies the wanted
//! packets under the buffer lock and writes the file on the caller's thread,
//! so encoding never waits for the disk.
//!
//! The audio tracks are recorded by their own thread
//! ([`crate::audio::recorder`]), which only takes the buffer lock to push
//! its packets: the video never waits for the audio.
//!
//! A screenshot is asked to the encoding thread, which only queues a GPU
//! copy of the latest frame after encoding it; the caller's thread reads
//! the pixels back ([`crate::readback`]).
//!
//! The video is encoded at the captured size, or scaled down on the GPU to
//! the height the settings ask for ([`crate::scale`]). When that size
//! changes, the encoder is recreated and the replay buffer starts again,
//! unless the recorder is frozen ([`Recorder::freeze`]). What it held stays
//! saveable for a while ([`Previous`]).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer,
    TIMER_ALL_ACCESS, WaitForSingleObject,
};
use windows::core::PCWSTR;

use crate::CoreError;
use crate::audio::devices::MissingDevice;
use crate::audio::process::window_process_id;
use crate::audio::recorder::{self as audio_recorder, AudioBackend, AudioSink, WasapiBackend};
use crate::capture::{CaptureSession, CaptureTarget, CapturedFrame};
use crate::clock::Clock;
use crate::d3d;
use crate::encode::{self, VideoEncoder};
use crate::library::{local_now, media_file_name};
use crate::mux::{ClipInfo, StreamParams, write_clip};
use crate::readback::StagedFrame;
use crate::replay::{EncodedPacket, ReplayBuffer, StreamKind};
use crate::scale::{Scaler, output_size};
use crate::screenshot::{BgraImage, NO_COMPLETE_FRAME, NO_FRAME};
use crate::settings::{AudioSettings, VideoSettings, encoder_settings};

/// What [`RecorderStatus::last_error`] says once the captured window or
/// monitor is gone.
pub(crate) const TARGET_CLOSED: &str = "target closed";

/// A snapshot of the recorder's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecorderStatus {
    /// Whether frames are still being encoded. `false` once the recorder
    /// stopped on an error (see `last_error`).
    pub running: bool,
    /// Video time span a clip asked now would have, in microseconds.
    pub buffered_us: i64,
    /// Payload size of the replay buffer.
    pub buffered_bytes: usize,
    /// Size of the encoded video: the captured size, scaled down to the
    /// output height of the settings if any, rounded down to even.
    pub width: u32,
    pub height: u32,
    /// Bitrate of the current video encoder (it follows the encoded size
    /// when the settings say `auto_bitrate`).
    pub bitrate_bps: u64,
    /// Timer ticks skipped because encoding could not keep up.
    pub dropped_frames: u64,
    /// Whether a freeze is asked for: a [`FreezeGuard`] is alive, and the
    /// freeze was not ended for having lasted too long (see
    /// [`Recorder::freeze`]).
    pub frozen: bool,
    /// Why the recorder stopped, if it did.
    pub last_error: Option<String>,
    /// Titles of the audio tracks being recorded, in clip order.
    pub audio_tracks: Vec<String>,
    /// Audio problems: missing tracks, failed sources. The video goes on.
    pub audio_warnings: Vec<String>,
    /// The microphone chosen, while it is not plugged in.
    pub missing_microphone: Option<MissingDevice>,
}

/// Size of the latest frame the recorder captured (the capture, not the
/// encoded video: no scaling, odd sizes included).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureSize {
    pub width: u32,
    pub height: u32,
    /// Whether that frame holds the whole content (see
    /// [`CapturedFrame::complete`]).
    pub complete: bool,
}

/// The replay buffer with the parameters of the streams its packets belong
/// to: the video first, then the audio tracks. The video entry and the
/// packets change together when the video encoder is recreated.
struct Buffered {
    packets: ReplayBuffer,
    streams: Vec<StreamParams>,
    previous: Option<Previous>,
}

/// What the buffer held before its video encoder was recreated (a new size,
/// an encoder that failed, the PC back from sleep): a clip asked right after
/// is of what was played before.
struct Previous {
    packets: ReplayBuffer,
    streams: Vec<StreamParams>,
    since: Instant,
}

/// How long [`Previous`] is kept, at most.
const PREVIOUS_KEPT: Duration = Duration::from_secs(60);
/// Below this much video, a buffer does not take the place of a longer
/// [`Previous`]: a window being resized recreates the encoder time and again.
const MIN_PREVIOUS_US: i64 = 10_000_000;

impl Buffered {
    /// Makes `video` stream 0 and starts the buffer again (a clip cannot
    /// mix two video streams); the audio streams stay. What was buffered
    /// becomes the [`Previous`].
    fn set_video_stream(&mut self, video: StreamParams, now: Instant) {
        let packets = self.packets.take();
        let span = packets.span_us();
        let older = self.previous.as_ref().map_or(0, |p| p.packets.span_us());
        if span > 0 && (span >= MIN_PREVIOUS_US || span >= older) {
            self.previous = Some(Previous {
                packets,
                streams: self.streams.clone(),
                since: now,
            });
        }
        if self.streams.is_empty() {
            self.streams.push(video);
        } else {
            self.streams[0] = video;
        }
    }

    /// The packets a clip is made of, and their streams: those of the
    /// buffer, or the previous ones while they hold more video.
    fn best(&self) -> (&ReplayBuffer, &[StreamParams]) {
        match &self.previous {
            Some(p) if p.packets.span_us() > self.packets.span_us() => (&p.packets, &p.streams),
            _ => (&self.packets, &self.streams),
        }
    }

    /// Drops the previous packets once they are of no more use at `now`.
    fn drop_outdated(&mut self, now: Instant) {
        if self.previous.as_ref().is_some_and(|p| {
            now.saturating_duration_since(p.since) >= PREVIOUS_KEPT
                || p.packets.span_us() <= self.packets.span_us()
        }) {
            self.previous = None;
        }
    }

    /// Payload size of all that is held.
    fn len_bytes(&self) -> usize {
        self.packets.len_bytes() + self.previous.as_ref().map_or(0, |p| p.packets.len_bytes())
    }

    /// Replaces the audio streams (everything after the video).
    fn set_audio_streams(&mut self, audio: Vec<StreamParams>) {
        // The video is published before the recorder starts, so it is
        // always there; without it the audio would take its position.
        debug_assert!(!self.streams.is_empty(), "audio streams before the video");
        self.streams.truncate(1);
        self.streams.extend(audio);
    }
}

/// What the encoding thread reports, besides the buffer.
struct Progress {
    running: bool,
    width: u32,
    height: u32,
    bitrate_bps: u64,
    dropped_frames: u64,
    last_error: Option<String>,
    /// The frame captured at the last tick.
    capture: Option<CaptureSize>,
}

/// The freeze asked of the encoding thread, and whether it is in effect.
struct FreezeState {
    /// Live [`FreezeGuard`]s.
    guards: usize,
    /// Since when the encoding thread has been encoding its frozen image,
    /// if it is.
    since: Option<Instant>,
    /// The freeze lasted `limit` and was ended although guards are still
    /// alive. Nothing freezes again until they are all dropped.
    expired: bool,
    /// Longest freeze.
    limit: Duration,
}

/// What the encoding thread does at a tick about the freeze.
#[derive(Debug, PartialEq, Eq)]
enum FreezeStep {
    /// Not frozen: encode what is captured.
    Live,
    /// A freeze is asked for: start it ([`FreezeState::started`]) if an
    /// image was already encoded, else go on live.
    Start,
    /// Frozen: encode the frozen image.
    Frozen,
    /// The freeze just reached its limit: back to live.
    Expire,
}

impl FreezeState {
    fn new() -> Self {
        Self {
            guards: 0,
            since: None,
            expired: false,
            limit: FREEZE_LIMIT,
        }
    }

    /// What to do at the tick of time `now`.
    fn step(&mut self, now: Instant) -> FreezeStep {
        if self.guards == 0 {
            self.since = None;
            self.expired = false;
            return FreezeStep::Live;
        }
        if self.expired {
            return FreezeStep::Live;
        }
        match self.since {
            None => FreezeStep::Start,
            Some(since) if now.saturating_duration_since(since) >= self.limit => {
                self.since = None;
                self.expired = true;
                FreezeStep::Expire
            }
            Some(_) => FreezeStep::Frozen,
        }
    }

    /// The freeze took effect at `now`.
    fn started(&mut self, now: Instant) {
        self.since = Some(now);
    }
}

/// Longest freeze, unless [`Recorder::set_freeze_limit`] says otherwise: a
/// guard that is never dropped (a bug) must not leave the video frozen for
/// good.
const FREEZE_LIMIT: Duration = Duration::from_secs(15);

/// How long [`Recorder::freeze`] waits for the encoding thread (which
/// answers at its next tick once a frame has been encoded).
const FREEZE_WAIT: Duration = Duration::from_secs(1);
/// How often [`Recorder::freeze`] checks that the recorder still runs.
const FREEZE_POLL: Duration = Duration::from_millis(50);

/// What the audio side reports.
#[derive(Default)]
struct AudioStatus {
    tracks: Vec<String>,
    warnings: Vec<String>,
    missing_microphone: Option<MissingDevice>,
}

/// How long [`Recorder::screenshot`] waits for a whole frame.
const SCREENSHOT_WAIT: Duration = Duration::from_secs(1);
/// Added to [`SCREENSHOT_WAIT`] on the caller's side: the recorder's thread
/// answers at the tick that follows the deadline.
const SCREENSHOT_ANSWER_MARGIN: Duration = Duration::from_millis(250);

/// A [`Recorder::screenshot`] call waiting for the recorder's thread.
struct ScreenshotRequest {
    reply: mpsc::Sender<Result<StagedFrame, CoreError>>,
    /// When to give up waiting for a whole frame.
    deadline: Instant,
}

struct Shared {
    buffered: Mutex<Buffered>,
    progress: Mutex<Progress>,
    audio: Mutex<AudioStatus>,
    /// Screenshots asked for, served by the recorder's thread at its next
    /// tick.
    screenshots: Mutex<Vec<ScreenshotRequest>>,
    freeze: Mutex<FreezeState>,
    /// Signalled when the freeze takes effect ([`FreezeState::since`]).
    freeze_changed: Condvar,
    stop: AtomicBool,
}

impl Shared {
    fn screenshots(&self) -> MutexGuard<'_, Vec<ScreenshotRequest>> {
        self.screenshots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn freeze(&self) -> MutexGuard<'_, FreezeState> {
        self.freeze.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn buffered(&self) -> MutexGuard<'_, Buffered> {
        self.buffered.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn audio(&self) -> MutexGuard<'_, AudioStatus> {
        self.audio.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes `audio` the audio streams clips are saved with, after the
    /// video (which keeps position 0).
    fn set_audio_streams(&self, audio: Vec<StreamParams>) {
        self.buffered().set_audio_streams(audio);
    }
}

impl AudioSink for Arc<Shared> {
    fn publish_streams(&self, streams: Vec<StreamParams>) {
        self.set_audio_streams(streams);
    }

    fn push(&self, packets: Vec<EncodedPacket>) {
        let mut buffered = self.buffered();
        for packet in packets {
            buffered.packets.push(packet);
        }
    }

    fn warn(&self, message: String) {
        self.audio().warnings.push(message);
    }

    fn missing_microphone(&self, missing: Option<MissingDevice>) {
        self.audio().missing_microphone = missing;
    }

    /// Asked to stop, or the video stopped on an error: audio alone would
    /// grow the buffer forever (only video keyframes evict it).
    fn stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst) || !self.progress().running
    }
}

/// A clip taken from the buffer, to be written ([`Recorder::take_clip`]).
pub struct TakenClip {
    path: PathBuf,
    streams: Vec<StreamParams>,
    packets: Vec<EncodedPacket>,
}

impl TakenClip {
    /// Writes the file, on the calling thread. Fails with
    /// [`CoreError::NothingToSave`] if nothing was buffered. After a
    /// failure, it can be tried again.
    pub fn write(&self) -> Result<ClipInfo, CoreError> {
        write_clip(&self.path, &self.streams, &self.packets)
    }

    /// Like [`write`](Self::write), in the folder `dir` instead of its own.
    pub fn write_in(&self, dir: &Path) -> Result<ClipInfo, CoreError> {
        let name = self.path.file_name().unwrap_or(self.path.as_os_str());
        write_clip(&dir.join(name), &self.streams, &self.packets)
    }
}

/// Records a monitor or a window into an in-memory replay buffer, from
/// which clips are saved.
pub struct Recorder {
    shared: Arc<Shared>,
    clock: Clock,
    buffer_us: i64,
    thread: Option<JoinHandle<()>>,
    audio_thread: Option<JoinHandle<()>>,
}

impl Recorder {
    /// Starts capturing and encoding `target`, with the `audio` tracks that
    /// can be recorded (see [`RecorderStatus::audio_warnings`] for the
    /// others). Returns once the video pipeline is up, or with the error that
    /// prevented it; audio problems never prevent it.
    pub fn start(
        target: CaptureTarget,
        video: VideoSettings,
        audio: AudioSettings,
    ) -> Result<Self, CoreError> {
        let backend = Arc::new(WasapiBackend {
            input: audio.input.clone(),
        });
        Self::start_with_audio_backend(target, video, audio, backend)
    }

    /// [`start`](Self::start), with the audio sources taken from `backend`
    /// instead of WASAPI (simulated sources in tests).
    pub fn start_with_audio_backend(
        target: CaptureTarget,
        video: VideoSettings,
        audio: AudioSettings,
        backend: Arc<dyn AudioBackend>,
    ) -> Result<Self, CoreError> {
        let mut recorder = Self::start_video(target, video)?;
        recorder.audio_thread = recorder.start_audio(target, &audio, backend);
        Ok(recorder)
    }

    /// Resolves the audio tracks and starts the audio thread, if any track
    /// can be recorded. Problems end up in the status, never in an error.
    fn start_audio(
        &self,
        target: CaptureTarget,
        audio: &AudioSettings,
        backend: Arc<dyn AudioBackend>,
    ) -> Option<JoinHandle<()>> {
        if audio.tracks.is_empty() {
            return None;
        }
        let game_pid = audio.game_pid.or_else(|| match target {
            CaptureTarget::Window(hwnd) => window_process_id(hwnd),
            CaptureTarget::Monitor(_) => None,
        });
        let plan = audio_recorder::plan_for(audio, game_pid, backend.as_ref());
        for warning in &plan.warnings {
            tracing::warn!("{warning}");
        }
        self.shared.audio().warnings = plan.warnings.clone();
        match audio_recorder::spawn(&plan, self.clock.clone(), backend, Arc::clone(&self.shared)) {
            Ok(Some(running)) => {
                tracing::info!("recording audio tracks {:?}", running.titles);
                self.shared.audio().tracks = running.titles;
                Some(running.thread)
            }
            Ok(None) => None,
            Err(e) => {
                tracing::warn!("audio disabled: {e}");
                self.shared
                    .audio()
                    .warnings
                    .push(format!("audio disabled: {e}"));
                None
            }
        }
    }

    fn start_video(target: CaptureTarget, settings: VideoSettings) -> Result<Self, CoreError> {
        let buffer_us = i64::from(settings.buffer_seconds) * 1_000_000;
        let clock = Clock::start();
        let shared = Arc::new(Shared {
            buffered: Mutex::new(Buffered {
                packets: ReplayBuffer::new(buffer_us),
                streams: Vec::new(),
                previous: None,
            }),
            progress: Mutex::new(Progress {
                running: false,
                width: 0,
                height: 0,
                bitrate_bps: 0,
                dropped_frames: 0,
                last_error: None,
                capture: None,
            }),
            audio: Mutex::new(AudioStatus::default()),
            screenshots: Mutex::new(Vec::new()),
            freeze: Mutex::new(FreezeState::new()),
            freeze_changed: Condvar::new(),
            stop: AtomicBool::new(false),
        });

        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let thread = {
            let shared = Arc::clone(&shared);
            let clock = clock.clone();
            std::thread::Builder::new()
                .name("clipper-recorder".into())
                .spawn(move || {
                    // Captured frames are not `Send`: the capture session
                    // lives and dies on this thread.
                    let mut pipeline = match Pipeline::new(target, settings, shared, clock) {
                        Ok(pipeline) => pipeline,
                        Err(e) => {
                            let _ = ready_tx.send(Err(e));
                            return;
                        }
                    };
                    let _ = ready_tx.send(Ok(()));
                    let result = pipeline.run();
                    {
                        let mut progress = pipeline.shared.progress();
                        progress.running = false;
                        if let Err(e) = result {
                            tracing::error!("recording stopped: {e}");
                            progress.last_error = Some(match e {
                                CoreError::TargetClosed => TARGET_CLOSED.to_owned(),
                                e => e.to_string(),
                            });
                        }
                    }
                    // After `running` is cleared: a request left here was
                    // seen by no tick, and dropping it tells its caller that
                    // the recorder stopped.
                    pipeline.shared.screenshots().clear();
                })?
        };
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                shared,
                clock,
                buffer_us,
                thread: Some(thread),
                audio_thread: None,
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(thread_panicked())
            }
        }
    }

    /// Saves the last `buffer_seconds` of video (less if the recording is
    /// shorter) as `<dir>/<name_prefix> YYYY-MM-DD HH-MM-SS.mp4` (local
    /// time; ` (2)`, ` (3)`… is appended if that name is taken; the prefix
    /// is cleaned by [`crate::library::sanitize_name`]).
    ///
    /// The file is written on the calling thread while recording goes on.
    /// Fails with [`CoreError::NothingToSave`] if nothing is buffered yet.
    pub fn save_clip(&self, dir: &Path, name_prefix: &str) -> Result<ClipInfo, CoreError> {
        self.take_clip(dir, name_prefix).write()
    }

    /// The clip [`save_clip`](Self::save_clip) would save now, named after
    /// now, not written yet: what is recorded afterwards is not in it. Costs
    /// a few milliseconds; it keeps its packets in memory until dropped.
    pub fn take_clip(&self, dir: &Path, name_prefix: &str) -> TakenClip {
        let (streams, mut packets) = {
            let buffered = self.shared.buffered();
            let (packets, streams) = buffered.best();
            (streams.to_vec(), packets.snapshot(self.buffer_us))
        };
        end_with_the_audio(&mut packets);
        TakenClip {
            path: dir.join(media_file_name(name_prefix, &local_now(), "mp4")),
            streams,
            packets,
        }
    }

    /// Reads the latest captured frame, as displayed (not the encoded
    /// video): the whole content, odd sizes included.
    ///
    /// The recorder's thread only queues a GPU copy of the frame, at its
    /// next tick and after encoding it; the pixels are brought to the CPU on
    /// the calling thread, so recording goes on undisturbed. Right after a
    /// start or an enlargement of the target, waits up to 1 s for a whole
    /// frame.
    ///
    /// The image is what is recorded, so a monitor recording has the cursor
    /// in it (a window recording does not): for a screenshot without it,
    /// use [`crate::screenshot::capture_once`].
    ///
    /// Fails with [`CoreError::Screenshot`]: `recorder stopped`, `no frame
    /// captured yet`, or `no complete frame` (only partial frames since an
    /// enlargement).
    pub fn screenshot(&self) -> Result<BgraImage, CoreError> {
        let (reply, staged) = mpsc::channel();
        self.shared.screenshots().push(ScreenshotRequest {
            reply,
            deadline: Instant::now() + SCREENSHOT_WAIT,
        });
        // Checked after the request is in: the thread drops the pending
        // requests once it has cleared `running`, so either it does that
        // for this one or this sees it stopped.
        if !self.shared.progress().running {
            self.shared.screenshots().clear();
            return Err(recorder_stopped());
        }
        match staged.recv_timeout(SCREENSHOT_WAIT + SCREENSHOT_ANSWER_MARGIN) {
            Ok(staged) => staged?.read(),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(recorder_stopped()),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(CoreError::Screenshot(
                "the recorder did not answer in time".into(),
            )),
        }
    }

    /// Freezes the video until the returned guard is dropped: at every tick
    /// the recorder encodes a GPU copy of the last image it encoded, and
    /// ignores what is captured. The size of the capture can then change
    /// and come back (hotsampling: the window is enlarged for a screenshot)
    /// without the encoder being recreated, so the replay buffer stays
    /// whole and clips show a still image for that time. The audio and
    /// [`screenshot`](Self::screenshot), which reads the live capture, go
    /// on.
    ///
    /// Returns once the freeze is in effect, so the target may be resized
    /// right away. It is not if nothing was encoded yet within 1 s (the
    /// freeze then starts with the first image) or if the recorder stopped.
    ///
    /// Dropping the guard unfreezes at the next tick: if the capture then
    /// has another size than before, the encoder is recreated as usual, so
    /// wait for the target to be back to its size
    /// ([`capture_size`](Self::capture_size)) before dropping it.
    /// Guards may overlap: the video stays frozen until the last one drops.
    ///
    /// The frozen image is taken at the tick that starts the freeze. A
    /// freeze asked again before the tick that follows the drop of the last
    /// guard continues the previous one, with the same image: nothing
    /// captured in between is encoded.
    ///
    /// A freeze lasts 15 s at most ([`set_freeze_limit`](Self::set_freeze_limit)):
    /// after that the recorder follows the capture again, with a warning in
    /// the log, and does not freeze again until every guard is dropped. A
    /// guard that is never dropped thus cannot stop the video for good.
    pub fn freeze(&self) -> FreezeGuard<'_> {
        let mut state = self.shared.freeze();
        state.guards += 1;
        let deadline = Instant::now() + FREEZE_WAIT;
        while state.since.is_none() && !state.expired {
            let now = Instant::now();
            // The thread never takes the freeze lock while holding the
            // progress one.
            if now >= deadline || !self.shared.progress().running {
                break;
            }
            let wait = FREEZE_POLL.min(deadline - now);
            state = self
                .shared
                .freeze_changed
                .wait_timeout(state, wait)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        FreezeGuard {
            shared: &self.shared,
        }
    }

    /// Changes how long a freeze may last (15 s by default), from the next
    /// tick on, for the freeze in effect too.
    pub fn set_freeze_limit(&self, limit: Duration) {
        self.shared.freeze().limit = limit;
    }

    /// How long a freeze may last ([`set_freeze_limit`](Self::set_freeze_limit)).
    pub fn freeze_limit(&self) -> Duration {
        self.shared.freeze().limit
    }

    /// Size of the frame captured at the last tick, whole or not; `None`
    /// before the first frame. Costs nothing on the GPU: this is what to
    /// poll, after the target was resized back, before dropping a
    /// [`FreezeGuard`].
    pub fn capture_size(&self) -> Option<CaptureSize> {
        self.shared.progress().capture
    }

    /// The clock the buffered packets are dated with (microseconds since
    /// the recorder started).
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    pub fn status(&self) -> RecorderStatus {
        let (buffered_us, buffered_bytes) = {
            let buffered = self.shared.buffered();
            (buffered.best().0.span_us(), buffered.len_bytes())
        };
        let (audio_tracks, audio_warnings, missing_microphone) = {
            let audio = self.shared.audio();
            (
                audio.tracks.clone(),
                audio.warnings.clone(),
                audio.missing_microphone.clone(),
            )
        };
        let frozen = {
            let freeze = self.shared.freeze();
            freeze.guards > 0 && !freeze.expired
        };
        let progress = self.shared.progress();
        RecorderStatus {
            running: progress.running,
            buffered_us,
            buffered_bytes,
            width: progress.width,
            height: progress.height,
            bitrate_bps: progress.bitrate_bps,
            dropped_frames: progress.dropped_frames,
            frozen,
            last_error: progress.last_error.clone(),
            audio_tracks,
            audio_warnings,
            missing_microphone,
        }
    }

    /// Stops capturing and encoding, within one tick, and releases the
    /// capture and the encoder; the replay buffer stays and
    /// [`save_clip`](Self::save_clip) still works. [`status`](Self::status)
    /// then says `running: false` with no `last_error`. The threads are
    /// joined when the recorder is dropped.
    pub fn halt(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }

    /// Stops recording and releases the capture and the encoder. The replay
    /// buffer is discarded.
    pub fn stop(mut self) -> Result<(), CoreError> {
        self.shutdown().map_err(|_| thread_panicked())
    }

    fn shutdown(&mut self) -> std::thread::Result<()> {
        self.shared.stop.store(true, Ordering::SeqCst);
        let audio = self.audio_thread.take().map_or(Ok(()), JoinHandle::join);
        let video = self.thread.take().map_or(Ok(()), JoinHandle::join);
        video.and(audio)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

/// Keeps a [`Recorder`] frozen (see [`Recorder::freeze`]) until dropped.
#[must_use = "the recorder unfreezes as soon as the guard is dropped"]
pub struct FreezeGuard<'a> {
    shared: &'a Shared,
}

impl Drop for FreezeGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.shared.freeze();
        state.guards = state.guards.saturating_sub(1);
    }
}

fn thread_panicked() -> CoreError {
    CoreError::Encoder("the recorder thread panicked".into())
}

fn recorder_stopped() -> CoreError {
    CoreError::Screenshot("recorder stopped".into())
}

/// Most video dropped from the end of a clip to end it with its audio.
const MAX_VIDEO_TAIL_TRIM_US: i64 = 500_000;

/// Ends the clip where its audio ends. The audio is encoded about 150 ms
/// behind the video (margin for late chunks, AAC look-ahead), so the last
/// video frames would have no sound: the video packets decoded at or after
/// the end of the shortest audio track are dropped (decode order, so what
/// remains still decodes). Left whole without audio, or when that would drop
/// more than [`MAX_VIDEO_TAIL_TRIM_US`] or all the video (stalled audio).
fn end_with_the_audio(packets: &mut Vec<EncodedPacket>) {
    let mut track_ends: Vec<(StreamKind, i64)> = Vec::new();
    let mut video_end = None;
    for p in packets.iter() {
        let end = p.pts + p.duration;
        if p.stream == StreamKind::Video {
            video_end = Some(video_end.map_or(end, |v: i64| v.max(end)));
        } else if let Some(entry) = track_ends.iter_mut().find(|(k, _)| *k == p.stream) {
            entry.1 = entry.1.max(end);
        } else {
            track_ends.push((p.stream, end));
        }
    }
    let (Some(audio_end), Some(video_end)) = (track_ends.iter().map(|&(_, e)| e).min(), video_end)
    else {
        return;
    };
    if video_end <= audio_end || video_end - audio_end > MAX_VIDEO_TAIL_TRIM_US {
        return;
    }
    let cut = |p: &EncodedPacket| p.stream == StreamKind::Video && p.dts >= audio_end;
    if packets
        .iter()
        .all(|p| p.stream != StreamKind::Video || cut(p))
    {
        return;
    }
    packets.retain(|p| !cut(p));
}

/// Presentation time of tick `tick` at `fps`, in microseconds (rounded).
fn pts_us(tick: u64, fps: u32) -> i64 {
    let fps = u128::from(fps);
    ((u128::from(tick) * 1_000_000 + fps / 2) / fps) as i64
}

/// Time of tick `tick` at `fps`, from the start of the recording.
fn tick_offset(tick: u64, fps: u32) -> Duration {
    let nanos = u128::from(tick) * 1_000_000_000 / u128::from(fps);
    Duration::from_nanos(nanos as u64)
}

/// The tick to run after `tick` when `elapsed` has passed since the start,
/// and how many ticks are skipped to get there. A tick that is merely late
/// still runs; those a whole period behind are dropped to stay real-time.
fn next_tick(tick: u64, elapsed: Duration, fps: u32) -> (u64, u64) {
    let current = (elapsed.as_nanos() * u128::from(fps) / 1_000_000_000) as u64;
    let next = tick + 1;
    if current > next {
        (current, current - next)
    } else {
        (next, 0)
    }
}

/// Ticks skipped for longer than this: the PC was asleep.
const SLEEP_GAP: Duration = Duration::from_secs(5);

/// Waits with sub-millisecond precision, without spinning.
struct TickTimer(HANDLE);

impl TickTimer {
    fn new() -> Result<Self, CoreError> {
        let create = |flags| {
            // SAFETY: no attributes, no name; the handle is closed on drop.
            unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), flags, TIMER_ALL_ACCESS.0) }
        };
        // High-resolution timers need Windows 10 1803.
        create(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION)
            .or_else(|_| create(0))
            .map(Self)
            .map_err(|e| CoreError::Encoder(format!("CreateWaitableTimerExW: {e}")))
    }

    fn wait_until(&self, deadline: Instant) {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return;
        }
        // Negative: relative, in 100 ns units.
        let due = -((remaining.as_nanos() / 100).max(1) as i64);
        // SAFETY: the handle is a live timer and `due` outlives the call.
        let armed = unsafe { SetWaitableTimer(self.0, &due, 0, None, None, false) }.is_ok();
        if armed {
            // SAFETY: as above.
            unsafe { WaitForSingleObject(self.0, INFINITE) };
        } else {
            std::thread::sleep(remaining);
        }
    }
}

impl Drop for TickTimer {
    fn drop(&mut self) {
        // SAFETY: we own the handle. Nothing useful to do on failure.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Everything the encoding thread owns.
struct Pipeline {
    settings: VideoSettings,
    shared: Arc<Shared>,
    clock: Clock,
    timer: TickTimer,
    // Field order is drop order: the encoder and the capture go before the
    // device they use.
    encoder: Box<dyn VideoEncoder>,
    /// Bitrate `encoder` was created with.
    bitrate_bps: u64,
    /// Encoder-sized copy target for captures of odd size.
    cropped: Option<ID3D11Texture2D>,
    /// Scales captures of the size it is stored with to the encoder's size.
    scaler: Option<((u32, u32), Scaler)>,
    /// The texture last given to `encoder` (of its size). It may be written
    /// again by the capture or the scaler.
    last_input: Option<ID3D11Texture2D>,
    /// While frozen ([`Recorder::freeze`]): our copy of `last_input` at the
    /// time of the freeze, encoded at every tick.
    frozen: Option<ID3D11Texture2D>,
    capture: CaptureSession,
    context: ID3D11DeviceContext,
    device: ID3D11Device,
}

impl Pipeline {
    fn new(
        target: CaptureTarget,
        settings: VideoSettings,
        shared: Arc<Shared>,
        clock: Clock,
    ) -> Result<Self, CoreError> {
        let timer = TickTimer::new()?;
        let (device, context) = d3d::create_device()?;
        let capture = CaptureSession::start(target, &device, settings.fps)?;
        let size = output_size(capture.size(), settings.output_height);
        let (encoder, bitrate_bps) = new_encoder(&device, &settings, size)?;
        let pipeline = Self {
            settings,
            shared,
            clock,
            timer,
            encoder,
            bitrate_bps,
            cropped: None,
            scaler: None,
            last_input: None,
            frozen: None,
            capture,
            context,
            device,
        };
        pipeline.publish_encoder();
        pipeline.shared.progress().running = true;
        Ok(pipeline)
    }

    /// Encodes one frame per tick until asked to stop (`Ok`) or until the
    /// capture or the encoder fails.
    fn run(&mut self) -> Result<(), CoreError> {
        let fps = self.settings.fps;
        let start = Instant::now();
        // Frames are dated on the recorder's clock, shared with the audio.
        let base_us = self.clock.instant_to_us(start);
        let mut tick = 0;
        loop {
            self.timer.wait_until(start + tick_offset(tick, fps));
            if self.shared.stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            if self.capture.is_closed() {
                return Err(CoreError::TargetClosed);
            }
            if let Some(e) = self.capture.error() {
                return Err(e);
            }
            // Nothing before the first frame arrives; afterwards the latest
            // frame, again if the screen did not change.
            let frame = self.capture.latest();
            self.shared.progress().capture = frame.as_ref().map(|frame| CaptureSize {
                width: frame.width,
                height: frame.height,
                complete: frame.complete,
            });
            let pts = base_us + pts_us(tick, fps);
            self.sync_freeze()?;
            if let Some(frozen) = self.frozen.clone() {
                // Whatever the capture shows, at whatever size.
                self.encode_texture(&frozen, pts)?;
            } else if let Some(frame) = &frame {
                self.encode_frame(frame, pts)?;
            }
            // From the live capture, frozen or not.
            self.serve_screenshots(frame.as_ref());
            let (next, skipped) = next_tick(tick, start.elapsed(), fps);
            if skipped > 0 {
                self.shared.progress().dropped_frames += skipped;
            }
            if tick_offset(skipped, fps) >= SLEEP_GAP {
                // A clip across the gap would show a still image for hours.
                tracing::info!("no frame for {:?}: new buffer", tick_offset(skipped, fps));
                self.rebuild_encoder(self.encoder.size())?;
            }
            tick = next;
        }
    }

    /// Answers the pending [`Recorder::screenshot`] requests with a staged
    /// copy of `frame`, the latest captured one (a GPU copy is queued: no
    /// wait). Without a whole frame the requests stay for the next ticks,
    /// until their deadline.
    fn serve_screenshots(&self, frame: Option<&CapturedFrame>) {
        let mut requests = self.shared.screenshots();
        if requests.is_empty() {
            return;
        }
        match frame.filter(|frame| frame.complete) {
            Some(frame) => {
                for request in requests.drain(..) {
                    // A caller that gave up is not an error.
                    let _ =
                        request
                            .reply
                            .send(StagedFrame::stage(&self.device, &self.context, frame));
                }
            }
            None => {
                let reason = if frame.is_some() {
                    NO_COMPLETE_FRAME
                } else {
                    NO_FRAME
                };
                let now = Instant::now();
                requests.retain(|request| {
                    if now < request.deadline {
                        return true;
                    }
                    let _ = request
                        .reply
                        .send(Err(CoreError::Screenshot(reason.into())));
                    false
                });
            }
        }
    }

    /// Starts or ends the freeze as the live [`FreezeGuard`]s say. Starting
    /// it needs an image already encoded: until then the recorder goes on
    /// (nothing is buffered that a new encoder would drop). A freeze that
    /// reaches its limit ends, whatever the guards.
    fn sync_freeze(&mut self) -> Result<(), CoreError> {
        let mut state = self.shared.freeze();
        let now = Instant::now();
        match state.step(now) {
            FreezeStep::Frozen => return Ok(()),
            FreezeStep::Live => {
                self.frozen = None;
                return Ok(());
            }
            FreezeStep::Expire => {
                tracing::warn!(
                    "the video was frozen for {:?}: following the capture again \
                     (a freeze guard was not dropped)",
                    state.limit
                );
                self.frozen = None;
                return Ok(());
            }
            FreezeStep::Start => {}
        }
        let Some(last_input) = &self.last_input else {
            return Ok(());
        };
        let (width, height) = self.encoder.size();
        let copy = d3d::bgra_texture(&self.device, width, height)?;
        // SAFETY: both are live BGRA textures of `device`, of the encoder's
        // size, and the context is multithread-protected.
        unsafe { self.context.CopyResource(&copy, last_input) };
        self.frozen = Some(copy);
        state.started(now);
        self.shared.freeze_changed.notify_all();
        Ok(())
    }

    fn encode_frame(&mut self, frame: &CapturedFrame, pts: i64) -> Result<(), CoreError> {
        let size = output_size((frame.width, frame.height), self.settings.output_height);
        if size.0 == 0 || size.1 == 0 {
            return Ok(()); // too small to encode: wait for a usable size
        }
        if size != self.encoder.size() {
            tracing::info!(
                "capture size changed to {}x{}, encoded as {}x{}",
                frame.width,
                frame.height,
                size.0,
                size.1
            );
            // Not flushed: its last packets are dropped with the old stream.
            self.rebuild_encoder(size)?;
        }
        let texture = self.encoder_input(frame, size)?;
        self.encode_texture(&texture, pts)
    }

    /// Encodes `texture` (of the encoder's size) and buffers the packets.
    fn encode_texture(&mut self, texture: &ID3D11Texture2D, pts: i64) -> Result<(), CoreError> {
        let packets = match self.encoder.encode(texture, pts) {
            Ok(packets) => packets,
            Err(e) => {
                // A failed encoder may have lost packets: start a new stream
                // once; a second failure in a row stops the recording.
                tracing::warn!("encoder failed, restarting it: {e}");
                self.rebuild_encoder(self.encoder.size())?;
                self.encoder.encode(texture, pts)?
            }
        };
        self.last_input = Some(texture.clone());
        self.push(packets);
        Ok(())
    }

    /// The texture to encode for `frame`, of the encoder's `size`: itself;
    /// or, when only the odd row or column is to be left out, its top-left
    /// `size` region copied into a texture of ours; or else the frame
    /// scaled down to `size` by the [`Scaler`]. All on the GPU.
    fn encoder_input(
        &mut self,
        frame: &CapturedFrame,
        size: (u32, u32),
    ) -> Result<ID3D11Texture2D, CoreError> {
        let captured = (frame.width, frame.height);
        if captured == size {
            return Ok(frame.texture.clone());
        }
        if size != output_size(captured, None) {
            let scaler = match &mut self.scaler {
                Some((input, scaler)) if *input == captured => scaler,
                // First use, or the captured size changed.
                slot => {
                    let scaler = Scaler::new(&self.device, &self.context, captured, size)?;
                    &mut slot.insert((captured, scaler)).1
                }
            };
            return scaler.scale(&frame.texture);
        }
        let cropped = match &self.cropped {
            Some(texture) => texture.clone(),
            None => {
                let texture = d3d::bgra_texture(&self.device, size.0, size.1)?;
                self.cropped = Some(texture.clone());
                texture
            }
        };
        let region = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: size.0,
            bottom: size.1,
            back: 1,
        };
        // SAFETY: both are live BGRA textures of `device`, the box lies
        // inside both, and the context is multithread-protected.
        unsafe {
            self.context.CopySubresourceRegion(
                &cropped,
                0,
                0,
                0,
                0,
                &frame.texture,
                0,
                Some(&region),
            );
        }
        Ok(cropped)
    }

    /// Replaces the encoder by a new one for frames of `size` and starts
    /// the replay buffer again: a clip cannot mix two streams.
    fn rebuild_encoder(&mut self, size: (u32, u32)) -> Result<(), CoreError> {
        let (encoder, bitrate_bps) = new_encoder(&self.device, &self.settings, size)?;
        self.encoder = encoder;
        self.bitrate_bps = bitrate_bps;
        self.cropped = None;
        self.scaler = None;
        self.last_input = None;
        self.publish_encoder();
        Ok(())
    }

    /// Makes the current encoder's stream the one clips are saved with.
    fn publish_encoder(&self) {
        self.shared
            .buffered()
            .set_video_stream(self.encoder.stream_params(), Instant::now());
        let (width, height) = self.encoder.size();
        let mut progress = self.shared.progress();
        progress.width = width;
        progress.height = height;
        progress.bitrate_bps = self.bitrate_bps;
    }

    fn push(&self, packets: Vec<EncodedPacket>) {
        if packets.is_empty() {
            return;
        }
        let mut buffered = self.shared.buffered();
        for packet in packets {
            buffered.packets.push(packet);
        }
        buffered.drop_outdated(Instant::now());
    }
}

/// An encoder for frames of `size`, with the bitrate it was given: the one
/// of the settings, or the one for `size` when they say `auto_bitrate`.
fn new_encoder(
    device: &ID3D11Device,
    settings: &VideoSettings,
    size: (u32, u32),
) -> Result<(Box<dyn VideoEncoder>, u64), CoreError> {
    let settings = encoder_settings(settings, size);
    let encoder = encode::open(device, size.0, size.1, &settings)?;
    Ok((Box::new(encoder), settings.bitrate_bps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_freeze_starts_with_a_guard_and_ends_with_the_last_one() {
        let t0 = Instant::now();
        let mut state = FreezeState::new();
        assert_eq!(state.step(t0), FreezeStep::Live);
        state.guards = 2;
        // Asked at every tick until an image can be frozen.
        assert_eq!(state.step(t0), FreezeStep::Start);
        assert_eq!(state.step(t0), FreezeStep::Start);
        state.started(t0);
        assert_eq!(state.step(t0 + Duration::from_secs(1)), FreezeStep::Frozen);
        state.guards = 1;
        assert_eq!(state.step(t0 + Duration::from_secs(2)), FreezeStep::Frozen);
        state.guards = 0;
        assert_eq!(state.step(t0 + Duration::from_secs(3)), FreezeStep::Live);
        assert_eq!(state.since, None);
        // A new freeze is a new one.
        state.guards = 1;
        assert_eq!(state.step(t0 + Duration::from_secs(4)), FreezeStep::Start);
    }

    #[test]
    fn a_freeze_ends_at_its_limit_until_every_guard_is_dropped() {
        let t0 = Instant::now();
        let s = Duration::from_secs;
        let mut state = FreezeState::new();
        assert_eq!(state.limit, s(15));
        state.guards = 1;
        state.started(t0);
        assert_eq!(
            state.step(t0 + Duration::from_millis(14_999)),
            FreezeStep::Frozen
        );
        assert_eq!(state.step(t0 + s(15)), FreezeStep::Expire);
        // The guard is still there: no new freeze, even with one more.
        assert_eq!(state.step(t0 + s(16)), FreezeStep::Live);
        state.guards = 2;
        assert_eq!(state.step(t0 + s(17)), FreezeStep::Live);
        assert!(state.expired);
        // All dropped: freezing works again.
        state.guards = 0;
        assert_eq!(state.step(t0 + s(18)), FreezeStep::Live);
        state.guards = 1;
        assert_eq!(state.step(t0 + s(19)), FreezeStep::Start);
    }

    #[test]
    fn recorder_can_be_shared_between_threads() {
        // The hotkey thread saves clips while another thread owns the recorder.
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Recorder>();
    }

    fn stream(kind: StreamKind) -> StreamParams {
        StreamParams {
            kind,
            parameters: ffmpeg_next::codec::Parameters::new(),
            title: None,
            default: true,
        }
    }

    fn kinds(buffered: &Buffered) -> Vec<StreamKind> {
        buffered.streams.iter().map(|s| s.kind).collect()
    }

    #[test]
    fn video_stays_first_and_audio_survives_a_video_rebuild() {
        let mut buffered = Buffered {
            packets: ReplayBuffer::new(1_000_000),
            streams: Vec::new(),
            previous: None,
        };
        let now = Instant::now();
        buffered.set_video_stream(stream(StreamKind::Video), now);
        buffered.set_audio_streams(vec![
            stream(StreamKind::Audio(1)),
            stream(StreamKind::Audio(2)),
        ]);
        assert_eq!(
            kinds(&buffered),
            [
                StreamKind::Video,
                StreamKind::Audio(1),
                StreamKind::Audio(2)
            ]
        );
        // A video encoder rebuild replaces only the video stream.
        buffered.set_video_stream(stream(StreamKind::Video), now);
        assert_eq!(
            kinds(&buffered),
            [
                StreamKind::Video,
                StreamKind::Audio(1),
                StreamKind::Audio(2)
            ]
        );
        // New audio streams replace the old ones.
        buffered.set_audio_streams(vec![stream(StreamKind::Audio(1))]);
        assert_eq!(kinds(&buffered), [StreamKind::Video, StreamKind::Audio(1)]);
        buffered.set_audio_streams(Vec::new());
        assert_eq!(kinds(&buffered), [StreamKind::Video]);
    }

    fn packet(stream: StreamKind, pts: i64, duration: i64) -> EncodedPacket {
        EncodedPacket {
            stream,
            data: bytes::Bytes::from_static(&[0]),
            pts,
            dts: pts,
            duration,
            keyframe: true,
        }
    }

    /// 1 s of video at 60 fps, with audio tracks ending at `audio_ends`.
    fn clip(audio_ends: &[i64]) -> Vec<EncodedPacket> {
        let mut packets: Vec<_> = (0..60)
            .map(|i| packet(StreamKind::Video, pts_us(i, 60), 16_667))
            .collect();
        for (track, &end) in audio_ends.iter().enumerate() {
            let mut pts = 0;
            while pts + 21_333 <= end {
                packets.push(packet(StreamKind::Audio(track as u8 + 1), pts, 21_333));
                pts += 21_333;
            }
        }
        packets.sort_by_key(|p| p.dts);
        packets
    }

    fn video_end(packets: &[EncodedPacket]) -> i64 {
        packets
            .iter()
            .filter(|p| p.stream == StreamKind::Video)
            .map(|p| p.pts + p.duration)
            .max()
            .unwrap()
    }

    #[test]
    fn a_new_size_leaves_what_was_played_before_saveable() {
        const S: i64 = 1_000_000;
        let mut buffered = Buffered {
            packets: ReplayBuffer::new(120 * S),
            streams: Vec::new(),
            previous: None,
        };
        let t0 = Instant::now();
        let fill = |buffered: &mut Buffered, from: i64, seconds: i64| {
            for s in from..=from + seconds {
                buffered
                    .packets
                    .push(packet(StreamKind::Video, s * S, S / 60));
            }
        };
        let first_pts = |buffered: &Buffered| buffered.best().0.snapshot(120 * S)[0].pts;
        buffered.set_video_stream(stream(StreamKind::Video), t0);
        assert!(buffered.previous.is_none());
        fill(&mut buffered, 0, 60);
        // The window is resized, in several steps: the 60 s stay.
        buffered.set_video_stream(stream(StreamKind::Video), t0);
        fill(&mut buffered, 100, 2);
        buffered.set_video_stream(stream(StreamKind::Video), t0);
        fill(&mut buffered, 200, 5);
        assert_eq!(first_pts(&buffered), 0);
        // Until the new buffer holds as much…
        fill(&mut buffered, 206, 54);
        buffered.drop_outdated(t0);
        assert_eq!(first_pts(&buffered), 200 * S);
        assert!(buffered.previous.is_none());
        // … or a minute has passed.
        buffered.set_video_stream(stream(StreamKind::Video), t0);
        fill(&mut buffered, 300, 5);
        buffered.drop_outdated(t0 + PREVIOUS_KEPT / 2);
        assert_eq!(first_pts(&buffered), 200 * S);
        buffered.drop_outdated(t0 + PREVIOUS_KEPT);
        assert_eq!(first_pts(&buffered), 300 * S);
    }

    #[test]
    fn a_clip_ends_with_its_audio() {
        // Audio encoded ~150 ms behind the video: the tail is cut where the
        // shortest track ends, to the frame.
        let mut packets = clip(&[853_320, 874_653]);
        end_with_the_audio(&mut packets);
        let end = video_end(&packets);
        assert!(
            (853_320..853_320 + 16_667).contains(&end),
            "video ends at {end}"
        );
        // The audio is untouched.
        assert_eq!(
            packets
                .iter()
                .filter(|p| p.stream != StreamKind::Video)
                .count(),
            clip(&[853_320, 874_653]).len() - 60
        );
    }

    #[test]
    fn a_clip_without_audio_or_with_stalled_audio_is_left_whole() {
        for audio_ends in [&[][..], &[213_330], &[1_100_000]] {
            let mut packets = clip(audio_ends);
            end_with_the_audio(&mut packets);
            assert_eq!(packets, clip(audio_ends), "audio ends {audio_ends:?}");
        }
    }

    #[test]
    fn clip_names_carry_the_local_date_and_time() {
        let t = windows::Win32::Foundation::SYSTEMTIME {
            wYear: 2026,
            wMonth: 3,
            wDay: 7,
            wHour: 9,
            wMinute: 4,
            wSecond: 5,
            ..Default::default()
        };
        assert_eq!(
            crate::library::media_file_name("Raidtech", &t, "mp4"),
            "Raidtech 2026-03-07 09-04-05.mp4"
        );
    }

    #[test]
    fn pts_follow_the_frame_rate_without_drift() {
        assert_eq!(pts_us(0, 60), 0);
        assert_eq!(pts_us(1, 60), 16_667);
        assert_eq!(pts_us(2, 60), 33_333);
        assert_eq!(pts_us(60, 60), 1_000_000);
        // 24 h at 60 fps: still exact.
        assert_eq!(pts_us(60 * 86_400, 60), 86_400_000_000);
        assert_eq!(tick_offset(3, 60), Duration::from_millis(50));
    }

    #[test]
    fn late_ticks_run_and_missed_ticks_are_dropped() {
        let ms = Duration::from_millis;
        // On time: tick 1 is due at 16.67 ms.
        assert_eq!(next_tick(0, ms(5), 60), (1, 0));
        // Late by less than a period: runs at once, nothing dropped.
        assert_eq!(next_tick(0, ms(20), 60), (1, 0));
        // 100 ms in: ticks 1 to 5 were missed, tick 6 (due at 100 ms) runs.
        assert_eq!(next_tick(0, ms(100), 60), (6, 5));
        assert_eq!(next_tick(10, ms(1000), 60), (60, 49));
    }
}
