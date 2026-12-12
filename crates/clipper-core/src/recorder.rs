//! Recorder: the whole pipeline (capture → encoder → replay buffer) and
//! clip saving.
//!
//! One thread owns the capture session and the encoder. A high-resolution
//! timer paces it at the configured frame rate: on every tick it encodes the
//! latest captured frame (the same one again when nothing changed on screen)
//! and pushes the packets into the replay buffer. Saving copies the wanted
//! packets under the buffer lock and writes the file on the caller's thread,
//! so encoding never waits for the disk.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, SYSTEMTIME};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer,
    TIMER_ALL_ACCESS, WaitForSingleObject,
};
use windows::core::PCWSTR;

use crate::CoreError;
use crate::capture::{CaptureSession, CaptureTarget, CapturedFrame};
use crate::clock::Clock;
use crate::d3d;
use crate::encode::VideoEncoder;
use crate::encode::amf::AmfEncoder;
use crate::mux::{ClipInfo, StreamParams, write_clip};
use crate::replay::{EncodedPacket, ReplayBuffer};
use crate::settings::VideoSettings;

/// What [`RecorderStatus::last_error`] says once the captured window or
/// monitor is gone.
const TARGET_CLOSED: &str = "target closed";

/// A snapshot of the recorder's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecorderStatus {
    /// Whether frames are still being encoded. `false` once the recorder
    /// stopped on an error (see `last_error`).
    pub running: bool,
    /// Video time span currently in the replay buffer, in microseconds.
    pub buffered_us: i64,
    /// Payload size of the replay buffer.
    pub buffered_bytes: usize,
    /// Size of the encoded video (the captured size rounded down to even).
    pub width: u32,
    pub height: u32,
    /// Timer ticks skipped because encoding could not keep up.
    pub dropped_frames: u64,
    /// Why the recorder stopped, if it did.
    pub last_error: Option<String>,
}

/// The replay buffer with the parameters of the streams its packets belong
/// to: the video first, then the audio tracks. The video entry and the
/// packets change together when the video encoder is recreated.
struct Buffered {
    packets: ReplayBuffer,
    streams: Vec<StreamParams>,
}

impl Buffered {
    /// Makes `video` stream 0, dropping the buffered packets (a clip cannot
    /// mix two video streams); the audio streams stay.
    fn set_video_stream(&mut self, video: StreamParams) {
        self.packets.clear();
        if self.streams.is_empty() {
            self.streams.push(video);
        } else {
            self.streams[0] = video;
        }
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
    dropped_frames: u64,
    last_error: Option<String>,
}

struct Shared {
    buffered: Mutex<Buffered>,
    progress: Mutex<Progress>,
    stop: AtomicBool,
}

impl Shared {
    fn buffered(&self) -> MutexGuard<'_, Buffered> {
        self.buffered.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes `audio` the audio streams clips are saved with, after the
    /// video (which keeps position 0).
    #[allow(dead_code)] // called by the audio thread (Plan 2, Task 6)
    fn set_audio_streams(&self, audio: Vec<StreamParams>) {
        self.buffered().set_audio_streams(audio);
    }
}

/// Records a monitor or a window into an in-memory replay buffer, from
/// which clips are saved.
pub struct Recorder {
    shared: Arc<Shared>,
    clock: Clock,
    buffer_us: i64,
    thread: Option<JoinHandle<()>>,
}

impl Recorder {
    /// Starts capturing and encoding `target`. Returns once the pipeline is
    /// up, or with the error that prevented it.
    pub fn start(target: CaptureTarget, settings: VideoSettings) -> Result<Self, CoreError> {
        let buffer_us = i64::from(settings.buffer_seconds) * 1_000_000;
        let clock = Clock::start();
        let shared = Arc::new(Shared {
            buffered: Mutex::new(Buffered {
                packets: ReplayBuffer::new(buffer_us),
                streams: Vec::new(),
            }),
            progress: Mutex::new(Progress {
                running: false,
                width: 0,
                height: 0,
                dropped_frames: 0,
                last_error: None,
            }),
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
                    let mut progress = pipeline.shared.progress();
                    progress.running = false;
                    if let Err(e) = result {
                        tracing::error!("recording stopped: {e}");
                        progress.last_error = Some(match e {
                            CoreError::TargetClosed => TARGET_CLOSED.to_owned(),
                            e => e.to_string(),
                        });
                    }
                })?
        };
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                shared,
                clock,
                buffer_us,
                thread: Some(thread),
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
    /// time; ` (2)`, ` (3)`… is appended if that name is taken).
    ///
    /// The file is written on the calling thread while recording goes on.
    /// Fails with [`CoreError::NothingToSave`] if nothing is buffered yet.
    pub fn save_clip(&self, dir: &Path, name_prefix: &str) -> Result<ClipInfo, CoreError> {
        let (streams, packets) = {
            let buffered = self.shared.buffered();
            (
                buffered.streams.clone(),
                buffered.packets.snapshot(self.buffer_us),
            )
        };
        // SAFETY: no precondition.
        let now = unsafe { GetLocalTime() };
        let path = dir.join(clip_file_name(name_prefix, &now));
        write_clip(&path, &streams, &packets)
    }

    /// The clock the buffered packets are dated with (microseconds since
    /// the recorder started).
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    pub fn status(&self) -> RecorderStatus {
        let (buffered_us, buffered_bytes) = {
            let buffered = self.shared.buffered();
            (buffered.packets.span_us(), buffered.packets.len_bytes())
        };
        let progress = self.shared.progress();
        RecorderStatus {
            running: progress.running,
            buffered_us,
            buffered_bytes,
            width: progress.width,
            height: progress.height,
            dropped_frames: progress.dropped_frames,
            last_error: progress.last_error.clone(),
        }
    }

    /// Stops recording and releases the capture and the encoder. The replay
    /// buffer is discarded.
    pub fn stop(mut self) -> Result<(), CoreError> {
        self.shutdown().map_err(|_| thread_panicked())
    }

    fn shutdown(&mut self) -> std::thread::Result<()> {
        self.shared.stop.store(true, Ordering::SeqCst);
        match self.thread.take() {
            Some(thread) => thread.join(),
            None => Ok(()),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn thread_panicked() -> CoreError {
    CoreError::Encoder("the recorder thread panicked".into())
}

/// `<prefix> YYYY-MM-DD HH-MM-SS.mp4`
fn clip_file_name(prefix: &str, t: &SYSTEMTIME) -> String {
    format!(
        "{prefix} {:04}-{:02}-{:02} {:02}-{:02}-{:02}.mp4",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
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

/// The size the encoder is given for a captured size: rounded down to even.
fn even_size(width: u32, height: u32) -> (u32, u32) {
    (width & !1, height & !1)
}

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
    /// Encoder-sized copy target for captures of odd size.
    cropped: Option<ID3D11Texture2D>,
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
        let (width, height) = capture.size();
        let (width, height) = even_size(width, height);
        let encoder = AmfEncoder::new(&device, width, height, &settings)?;
        let pipeline = Self {
            settings,
            shared,
            clock,
            timer,
            encoder: Box::new(encoder),
            cropped: None,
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
            if let Some(frame) = self.capture.latest() {
                self.encode_frame(&frame, base_us + pts_us(tick, fps))?;
            }
            let (next, skipped) = next_tick(tick, start.elapsed(), fps);
            if skipped > 0 {
                self.shared.progress().dropped_frames += skipped;
            }
            tick = next;
        }
    }

    fn encode_frame(&mut self, frame: &CapturedFrame, pts: i64) -> Result<(), CoreError> {
        let size = even_size(frame.width, frame.height);
        if size.0 == 0 || size.1 == 0 {
            return Ok(()); // too small to encode: wait for a usable size
        }
        if size != self.encoder.size() {
            tracing::info!("capture size changed to {}x{}", frame.width, frame.height);
            // The buffered packets are dropped with the old stream anyway.
            let _ = self.encoder.flush();
            self.rebuild_encoder(size)?;
        }
        let texture = self.encoder_input(frame, size)?;
        let packets = match self.encoder.encode(&texture, pts) {
            Ok(packets) => packets,
            Err(e) => {
                // A failed encoder may have lost packets: start a new stream
                // once; a second failure in a row stops the recording.
                tracing::warn!("encoder failed, restarting it: {e}");
                self.rebuild_encoder(size)?;
                self.encoder.encode(&texture, pts)?
            }
        };
        self.push(packets);
        Ok(())
    }

    /// The texture to encode for `frame`: itself, or for an odd size its
    /// top-left `size` region copied (GPU-side) into a texture of ours.
    fn encoder_input(
        &mut self,
        frame: &CapturedFrame,
        size: (u32, u32),
    ) -> Result<ID3D11Texture2D, CoreError> {
        if (frame.width, frame.height) == size {
            return Ok(frame.texture.clone());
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

    /// Replaces the encoder by a new one for frames of `size` and empties
    /// the replay buffer: a clip cannot mix two streams.
    fn rebuild_encoder(&mut self, size: (u32, u32)) -> Result<(), CoreError> {
        let encoder = AmfEncoder::new(&self.device, size.0, size.1, &self.settings)?;
        self.encoder = Box::new(encoder);
        self.cropped = None;
        self.publish_encoder();
        Ok(())
    }

    /// Makes the current encoder's stream the one clips are saved with.
    fn publish_encoder(&self) {
        self.shared
            .buffered()
            .set_video_stream(self.encoder.stream_params());
        let (width, height) = self.encoder.size();
        let mut progress = self.shared.progress();
        progress.width = width;
        progress.height = height;
    }

    fn push(&self, packets: Vec<EncodedPacket>) {
        if packets.is_empty() {
            return;
        }
        let mut buffered = self.shared.buffered();
        for packet in packets {
            buffered.packets.push(packet);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::StreamKind;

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
        };
        buffered.set_video_stream(stream(StreamKind::Video));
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
        buffered.set_video_stream(stream(StreamKind::Video));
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

    #[test]
    fn clip_names_carry_the_local_date_and_time() {
        let t = SYSTEMTIME {
            wYear: 2026,
            wMonth: 3,
            wDay: 7,
            wHour: 9,
            wMinute: 4,
            wSecond: 5,
            ..Default::default()
        };
        assert_eq!(
            clip_file_name("Raidtech", &t),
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

    #[test]
    fn encoder_size_is_rounded_down_to_even() {
        assert_eq!(even_size(3440, 1440), (3440, 1440));
        assert_eq!(even_size(801, 601), (800, 600));
        assert_eq!(even_size(1, 1), (0, 0));
    }
}
