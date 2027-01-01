//! Recorder tests: the whole pipeline on the real GPU and desktop. Run with
//! `-- --ignored --test-threads=1`.

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use clipper_core::CoreError;
use clipper_core::audio::devices::Endpoint;
use clipper_core::audio::recorder::{AudioBackend, AudioInput};
use clipper_core::audio::wasapi::{AudioChunk, AudioSource};
use clipper_core::audio::{CHANNELS, SAMPLE_RATE};
use clipper_core::capture::{CaptureTarget, list_monitors};
use clipper_core::clock::Clock;
use clipper_core::recorder::{CaptureSize, Recorder};
use clipper_core::scale::output_size;
use clipper_core::screenshot::FrameGrabber;
use clipper_core::settings::{AudioSettings, Track, VideoSettings, default_bitrate_bps};
use windows::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
};

mod common;
use common::{TestWindow, create_test_window, ffprobe_json, pump_until, tmp};

/// Starts recording a new test window of `width`x`height` and waits until
/// something is buffered.
fn record_test_window(width: i32, height: i32) -> (windows::Win32::Foundation::HWND, Recorder) {
    let hwnd = create_test_window(width, height);
    let settings = VideoSettings::default_for(width as u32, height as u32);
    let rec = Recorder::start(
        CaptureTarget::Window(hwnd.0 as isize),
        settings,
        AudioSettings::disabled(),
    )
    .unwrap();
    assert!(
        pump_until(Duration::from_secs(3), || rec.status().buffered_us > 0),
        "nothing buffered: {:?}",
        rec.status()
    );
    (hwnd, rec)
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn saves_last_n_seconds_fast() {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let mut s = VideoSettings::default_for(primary.width, primary.height);
    s.buffer_seconds = 5;
    let rec = Recorder::start(
        CaptureTarget::Monitor(primary.index),
        s,
        AudioSettings::disabled(),
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(10));

    let status = rec.status();
    println!("status after 10 s: {status:?}");
    assert!(status.running, "{status:?}");
    assert_eq!(status.last_error, None);
    assert_eq!(
        (status.width, status.height),
        (primary.width & !1, primary.height & !1)
    );
    // The buffer holds 5 s, plus at most the GOP being evicted.
    assert!(
        (5_000_000..=6_100_000).contains(&status.buffered_us),
        "{status:?}"
    );
    assert!(status.buffered_bytes > 0);

    let dir = tmp("recorder-fast");
    let t = Instant::now();
    let info = rec.save_clip(&dir, "Test").unwrap();
    let elapsed = t.elapsed();
    println!("save_clip took {elapsed:?} for {} bytes", info.bytes);
    assert!(elapsed < Duration::from_secs(1), "save took {elapsed:?}");

    let name = info.path.file_name().unwrap().to_str().unwrap();
    // `Test AAAA-MM-JJ HH-MM-SS.mp4`
    assert!(
        name.starts_with("Test 20") && name.ends_with(".mp4"),
        "{name}"
    );
    assert_eq!(name.len(), "Test 2026-12-12 21-04-05.mp4".len(), "{name}");

    let p = ffprobe_json(&info.path);
    println!(
        "ffprobe: duration {} s, avg_fps {}, {}x{} {}",
        p.duration_s,
        p.streams[0].avg_fps,
        p.streams[0].width,
        p.streams[0].height,
        p.streams[0].codec_name
    );
    assert!((5.0..=6.2).contains(&p.duration_s), "{p:?}");
    assert!((59.0..=61.0).contains(&p.streams[0].avg_fps), "{p:?}");
    assert_eq!(p.streams[0].codec_name, "hevc");
    assert_eq!(
        (p.streams[0].width, p.streams[0].height),
        (status.width, status.height)
    );

    println!("status before stop: {:?}", rec.status());
    rec.stop().unwrap();
    // No `.part` file left behind.
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p != &info.path)
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn twenty_consecutive_saves_are_all_valid() {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let mut s = VideoSettings::default_for(primary.width, primary.height);
    s.buffer_seconds = 2;
    let rec = Recorder::start(
        CaptureTarget::Monitor(primary.index),
        s,
        AudioSettings::disabled(),
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(3));

    let dir = tmp("recorder-twenty");
    let clips: Vec<_> = (0..20)
        .map(|i| {
            rec.save_clip(&dir, "Burst")
                .unwrap_or_else(|e| panic!("save {i}: {e}"))
        })
        .collect();
    // Still recording after the burst.
    let status = rec.status();
    assert!(status.running, "{status:?}");
    rec.stop().unwrap();

    let paths: HashSet<_> = clips.iter().map(|c| c.path.clone()).collect();
    assert_eq!(paths.len(), 20, "clips overwrote each other");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 20);
    for clip in &clips {
        let p = ffprobe_json(&clip.path);
        assert!(
            (2.0..=3.2).contains(&p.duration_s),
            "{}: {p:?}",
            clip.path.display()
        );
        assert_eq!(p.streams[0].width, primary.width & !1);
    }
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn window_resize_reinitializes_encoder() {
    // Review Focus: the resolution changes while recording.
    let (hwnd, rec) = record_test_window(800, 600);
    let status = rec.status();
    assert_eq!((status.width, status.height), (800, 600));

    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { SetWindowPos(hwnd, None, 0, 0, 1024, 768, SWP_NOMOVE | SWP_NOZORDER).unwrap() };
    pump_until(Duration::from_secs(1), || false);

    let status = rec.status();
    assert_eq!((status.width, status.height), (1024, 768), "{status:?}");
    assert!(status.running, "{status:?}");
    assert_eq!(status.last_error, None);

    let info = rec.save_clip(&tmp("recorder-resize"), "Resize").unwrap();
    let p = ffprobe_json(&info.path);
    assert_eq!((p.streams[0].width, p.streams[0].height), (1024, 768));
    // Only what was encoded since the resize, which is longer.
    assert!(p.duration_s < 1.5, "{p:?}");

    rec.stop().unwrap();
    // SAFETY: as above.
    unsafe { DestroyWindow(hwnd).unwrap() };
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn a_clip_right_after_a_resize_is_of_what_was_before() {
    let (hwnd, rec) = record_test_window(800, 600);
    pump_until(Duration::from_secs(3), || false);
    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { SetWindowPos(hwnd, None, 0, 0, 1024, 768, SWP_NOMOVE | SWP_NOZORDER).unwrap() };
    pump_until(Duration::from_millis(700), || false);
    assert_eq!((rec.status().width, rec.status().height), (1024, 768));

    let info = rec.save_clip(&tmp("recorder-before-resize"), "Before").unwrap();
    let p = ffprobe_json(&info.path);
    assert_eq!((p.streams[0].width, p.streams[0].height), (800, 600));
    assert!(p.duration_s > 2.5, "{p:?}");

    rec.stop().unwrap();
    // SAFETY: as above.
    unsafe { DestroyWindow(hwnd).unwrap() };
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn odd_window_size_is_cropped_to_even() {
    // The encoder only takes even sizes; a window can have any.
    let (hwnd, rec) = record_test_window(801, 601);
    let status = rec.status();
    assert_eq!((status.width, status.height), (800, 600), "{status:?}");
    assert!(status.running, "{status:?}");

    let info = rec.save_clip(&tmp("recorder-odd"), "Odd").unwrap();
    let p = ffprobe_json(&info.path);
    assert_eq!((p.streams[0].width, p.streams[0].height), (800, 600));

    rec.stop().unwrap();
    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { DestroyWindow(hwnd).unwrap() };
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn closed_window_stops_the_recorder_cleanly() {
    // Review Focus: the game quits.
    let (hwnd, rec) = record_test_window(800, 600);
    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { DestroyWindow(hwnd).unwrap() };
    assert!(
        pump_until(Duration::from_secs(2), || !rec.status().running),
        "still running: {:?}",
        rec.status()
    );
    assert_eq!(rec.status().last_error.as_deref(), Some("target closed"));

    // What was recorded can still be saved.
    let info = rec.save_clip(&tmp("recorder-closed"), "Closed").unwrap();
    assert_eq!(ffprobe_json(&info.path).streams[0].width, 800);
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn save_errors_are_clear_and_leave_nothing_behind() {
    // Review Focus: save right after start, missing output directory.
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let s = VideoSettings::default_for(primary.width, primary.height);
    let rec = Recorder::start(
        CaptureTarget::Monitor(primary.index),
        s,
        AudioSettings::disabled(),
    )
    .unwrap();

    // Nothing encoded yet, or a very short clip: never a panic.
    let dir = tmp("recorder-errors");
    match rec.save_clip(&dir, "Early") {
        Ok(info) => assert!(info.path.exists()),
        Err(e) => assert!(matches!(e, CoreError::NothingToSave), "{e:?}"),
    }

    std::thread::sleep(Duration::from_millis(500));
    let missing = dir.join("missing");
    let err = rec.save_clip(&missing, "Nowhere").unwrap_err();
    assert!(matches!(err, CoreError::Io(_)), "{err:?}");
    assert!(!missing.exists());
    assert!(rec.status().running);
    rec.stop().unwrap();

    let err = Recorder::start(
        CaptureTarget::Monitor(999),
        VideoSettings::default_for(64, 64),
        AudioSettings::disabled(),
    )
    .err()
    .expect("monitor 999 accepted");
    assert!(matches!(err, CoreError::Capture(_)), "{err:?}");
}

/// Starts recording `window` (no audio) and waits until something is
/// buffered.
fn record_pumped_window(window: &TestWindow, settings: VideoSettings) -> Recorder {
    let rec = Recorder::start(
        CaptureTarget::Window(window.handle()),
        settings,
        AudioSettings::disabled(),
    )
    .unwrap();
    assert!(
        pump_until(Duration::from_secs(3), || rec.status().buffered_us > 0),
        "nothing buffered: {:?}",
        rec.status()
    );
    rec
}

/// Handles this process has open: an encoder that is not given back keeps
/// hundreds of them, along with its memory on the graphics card.
fn open_handles() -> u32 {
    let mut count = 0;
    // SAFETY: a pseudo handle that needs no closing and a valid out pointer.
    unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count).unwrap() };
    count
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn a_stopped_recorder_gives_everything_back() {
    let window = TestWindow::open(640, 360);
    let cycle = || {
        let rec = record_pumped_window(&window, VideoSettings::default_for(640, 360));
        rec.stop().unwrap();
    };
    cycle(); // what Windows and the driver load only once
    let before = open_handles();
    for _ in 0..3 {
        cycle();
    }
    let after = open_handles();
    println!("handles: {before} before, {after} after 3 recordings");
    assert!(
        after < before + 100,
        "{before} handles before, {after} after 3 recordings"
    );
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn scaled_recording_has_the_output_size() {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    assert!(primary.height > 720, "this test needs a screen above 720p");
    let mut s = VideoSettings::default_for(primary.width, primary.height);
    s.output_height = Some(720);
    s.buffer_seconds = 5;
    let rec = Recorder::start(
        CaptureTarget::Monitor(primary.index),
        s,
        AudioSettings::disabled(),
    )
    .unwrap();
    thread::sleep(Duration::from_secs(3));

    let status = rec.status();
    println!("status: {status:?}");
    assert!(status.running, "{status:?}");
    assert_eq!(
        (status.width, status.height),
        output_size((primary.width, primary.height), Some(720))
    );
    // The bitrate is the one of the encoded size, not of the screen.
    assert_eq!(
        status.bitrate_bps,
        default_bitrate_bps(status.width, 720, 60),
        "{status:?}"
    );

    let info = rec.save_clip(&tmp("recorder-scaled"), "Scaled").unwrap();
    rec.stop().unwrap();
    let p = ffprobe_json(&info.path);
    let video = &p.streams[0];
    println!(
        "ffprobe: {}x{}, {} s",
        video.width, video.height, p.duration_s
    );
    assert_eq!(video.height, 720);
    assert_eq!(video.width % 2, 0, "{p:?}");
    let screen_ratio = f64::from(primary.width) / f64::from(primary.height);
    let ratio = f64::from(video.width) / f64::from(video.height);
    assert!(
        (ratio / screen_ratio - 1.0).abs() <= 0.01,
        "{}x{} for a {}x{} screen",
        video.width,
        video.height,
        primary.width,
        primary.height
    );
    assert!(p.duration_s >= 2.0, "{p:?}");
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn auto_bitrate_follows_a_resize() {
    let window = TestWindow::open(640, 360);
    let rec = record_pumped_window(&window, VideoSettings::default_for(640, 360));
    let status = rec.status();
    assert_eq!((status.width, status.height), (640, 360), "{status:?}");
    assert_eq!(status.bitrate_bps, 8_000_000, "{status:?}");

    window.resize(1920, 1080);
    assert!(
        pump_until(Duration::from_secs(3), || {
            window.repaint();
            let status = rec.status();
            (status.width, status.height) == (1920, 1080)
        }),
        "not resized: {:?}",
        rec.status()
    );
    let status = rec.status();
    assert!(status.running, "{status:?}");
    assert_eq!(
        status.bitrate_bps,
        default_bitrate_bps(1920, 1080, 60),
        "{status:?}"
    );
    rec.stop().unwrap();
}

/// Waits until `grabber` gets a whole frame of `window` at `size`. The
/// window is repainted meanwhile: after a resize Windows delivers a whole
/// frame only for an image presented once the capture has seen the new
/// size.
fn wait_for_whole_frame(grabber: &FrameGrabber, window: &TestWindow, size: (u32, u32)) {
    let whole = pump_until(Duration::from_secs(3), || {
        window.repaint();
        grabber
            .grab(Duration::from_millis(50), |f| (f.width, f.height) == size)
            .is_ok()
    });
    assert!(whole, "no whole {}x{} frame", size.0, size.1);
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn a_frozen_recorder_ignores_a_resize() {
    // Review Focus: hotsampling must not empty the replay buffer.
    let window = TestWindow::open(640, 360);
    let target = CaptureTarget::Window(window.handle());
    let grabber = FrameGrabber::start(target).unwrap();
    let rec = record_pumped_window(&window, VideoSettings::default_for(640, 360));
    thread::sleep(Duration::from_secs(3));

    let frozen = rec.freeze();
    let before = rec.status();
    assert!(before.buffered_us >= 2_900_000, "{before:?}");

    window.resize(1280, 720);
    // The capture does see the larger window…
    wait_for_whole_frame(&grabber, &window, (1280, 720));
    thread::sleep(Duration::from_millis(500));
    window.repaint();
    // … and the recorder goes on encoding its frozen image.
    let during = rec.status();
    assert!(during.running, "{during:?}");
    assert_eq!((during.width, during.height), (640, 360), "{during:?}");
    assert!(
        during.buffered_us >= before.buffered_us + 400_000,
        "before {before:?}, during {during:?}"
    );

    window.resize(640, 360);
    wait_for_whole_frame(&grabber, &window, (640, 360));
    // The recorder's own capture is back to the small size too.
    assert!(
        pump_until(Duration::from_secs(2), || {
            window.repaint();
            rec.screenshot()
                .is_ok_and(|image| (image.width, image.height) == (640, 360))
        }),
        "the recorder still sees another size"
    );
    drop(frozen);

    thread::sleep(Duration::from_secs(1));
    let status = rec.status();
    assert!(status.running, "{status:?}");
    assert_eq!((status.width, status.height), (640, 360), "{status:?}");
    let info = rec.save_clip(&tmp("recorder-frozen"), "Frozen").unwrap();
    rec.stop().unwrap();

    let p = ffprobe_json(&info.path);
    let videos: Vec<_> = p
        .streams
        .iter()
        .filter(|s| s.codec_type == "video")
        .collect();
    assert_eq!(videos.len(), 1, "{p:?}");
    assert_eq!((videos[0].width, videos[0].height), (640, 360), "{p:?}");
    // Everything since the start: the buffer was never emptied.
    assert!(p.duration_s >= 4.0, "{p:?}");
}

/// Whether the recorder's own capture shows a whole `width`x`height` frame.
fn captures(rec: &Recorder, width: u32, height: u32) -> bool {
    rec.capture_size()
        == Some(CaptureSize {
            width,
            height,
            complete: true,
        })
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn a_recorder_unfreezes_when_the_last_guard_drops() {
    let window = TestWindow::open(640, 360);
    let rec = record_pumped_window(&window, VideoSettings::default_for(640, 360));
    assert!(captures(&rec, 640, 360), "{:?}", rec.capture_size());
    assert!(!rec.status().frozen);

    let first = rec.freeze();
    let second = rec.freeze();
    assert!(rec.status().frozen);
    drop(first);
    // One guard left: still frozen, whatever the capture shows.
    window.resize(1280, 720);
    assert!(
        pump_until(Duration::from_secs(3), || {
            window.repaint();
            captures(&rec, 1280, 720)
        }),
        "the capture did not follow: {:?}",
        rec.capture_size()
    );
    thread::sleep(Duration::from_millis(300));
    let status = rec.status();
    assert!(status.frozen && status.running, "{status:?}");
    assert_eq!((status.width, status.height), (640, 360), "{status:?}");

    drop(second);
    assert!(!rec.status().frozen);
    // Live again: the encoder follows the size of the window.
    assert!(
        pump_until(Duration::from_secs(3), || {
            window.repaint();
            let status = rec.status();
            (status.width, status.height) == (1280, 720)
        }),
        "still frozen: {:?}",
        rec.status()
    );
    window.resize(800, 600);
    assert!(
        pump_until(Duration::from_secs(3), || {
            window.repaint();
            let status = rec.status();
            (status.width, status.height) == (800, 600)
        }),
        "not following: {:?}",
        rec.status()
    );
    assert!(rec.status().running);
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn a_freeze_left_too_long_ends_by_itself() {
    let window = TestWindow::open(640, 360);
    let rec = record_pumped_window(&window, VideoSettings::default_for(640, 360));
    rec.set_freeze_limit(Duration::from_secs(1));

    // A guard that is never dropped.
    let leaked = rec.freeze();
    let frozen_at = Instant::now();
    assert!(rec.status().frozen);
    window.resize(1280, 720);
    assert!(
        pump_until(Duration::from_secs(4), || {
            window.repaint();
            let status = rec.status();
            (status.width, status.height) == (1280, 720)
        }),
        "frozen for good: {:?}",
        rec.status()
    );
    let frozen_for = frozen_at.elapsed();
    assert!(
        frozen_for >= Duration::from_millis(900),
        "unfrozen after {frozen_for:?} only"
    );
    let status = rec.status();
    assert!(status.running && !status.frozen, "{status:?}");

    // Nothing freezes while that guard lives…
    let other = rec.freeze();
    assert!(!rec.status().frozen);
    drop(other);
    drop(leaked);
    // … and freezing works again afterwards.
    thread::sleep(Duration::from_millis(100));
    let again = rec.freeze();
    assert!(rec.status().frozen);
    window.resize(640, 360);
    assert!(
        pump_until(Duration::from_secs(3), || {
            window.repaint();
            captures(&rec, 640, 360)
        }),
        "the capture did not follow: {:?}",
        rec.capture_size()
    );
    thread::sleep(Duration::from_millis(300));
    let status = rec.status();
    assert_eq!((status.width, status.height), (1280, 720), "{status:?}");
    drop(again);
    rec.stop().unwrap();
}

const TONE_HZ: f32 = 1_000.0;
/// -20 dBFS peak.
const TONE_AMPLITUDE: f32 = 0.1;

/// Plays a 1 kHz sine on the default output from this process, on its own
/// thread, for `duration`. Sends the instant playback started.
/// (Same renderer as `tests/audio_capture.rs`.)
fn play_tone(duration: Duration) -> (JoinHandle<()>, mpsc::Receiver<Instant>) {
    let (started_tx, started_rx) = mpsc::channel();
    let thread = thread::spawn(move || {
        clipper_core::init_com();
        let block_align = (CHANNELS * size_of::<f32>()) as u16;
        let format = WAVEFORMATEX {
            wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
            nChannels: CHANNELS as u16,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * u32::from(block_align),
            nBlockAlign: block_align,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let total = (duration.as_secs_f64() * f64::from(SAMPLE_RATE)) as u32;
        // SAFETY: plain WASAPI rendering on live objects; `format` outlives
        // Initialize; each GetBuffer(n) gives room for n stereo f32 frames
        // until the matching ReleaseBuffer.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .expect("default audio output");
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            client
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                    1_000_000,
                    0,
                    &format,
                    None,
                )
                .unwrap();
            let render: IAudioRenderClient = client.GetService().unwrap();
            let capacity = client.GetBufferSize().unwrap();
            let mut written = 0u32;
            let mut started = false;
            while written < total {
                let free = capacity - client.GetCurrentPadding().unwrap();
                let n = free.min(total - written);
                if n > 0 {
                    let data = render.GetBuffer(n).unwrap().cast::<f32>();
                    for i in 0..n {
                        let t = (written + i) as f32 / SAMPLE_RATE as f32;
                        let v = TONE_AMPLITUDE * (std::f32::consts::TAU * TONE_HZ * t).sin();
                        for c in 0..CHANNELS {
                            data.add(i as usize * CHANNELS + c).write_unaligned(v);
                        }
                    }
                    render.ReleaseBuffer(n, 0).unwrap();
                    written += n;
                }
                if !started {
                    client.Start().unwrap();
                    let _ = started_tx.send(Instant::now());
                    started = true;
                }
                thread::sleep(Duration::from_millis(5));
            }
            while client.GetCurrentPadding().unwrap() > 0 {
                thread::sleep(Duration::from_millis(5));
            }
            client.Stop().unwrap();
        }
    });
    (thread, started_rx)
}

/// Left channel of audio stream `audio_index` (0 = first audio track) of
/// the clip, decoded by the `ffmpeg` CLI as 48 kHz f32.
fn decode_left_channel(path: &Path, audio_index: usize) -> Vec<f32> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", &format!("0:a:{audio_index}")])
        .args(["-f", "f32le", "-c:a", "pcm_f32le", "-ar", "48000", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "ffmpeg failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .step_by(CHANNELS)
        .collect()
}

#[test]
#[ignore = "needs AMD GPU + desktop with audio output and a microphone"]
fn clip_has_synced_audio_tracks() {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let mut video = VideoSettings::default_for(primary.width, primary.height);
    video.buffer_seconds = 30;
    // The "game" is this test: it plays the tone. The mix leaves our own
    // process out, so the tone is measured on the Jeu track.
    let audio = AudioSettings {
        tracks: vec![Track::Mix, Track::Game, Track::Mic],
        game_pid: Some(std::process::id()),
        ..AudioSettings::default()
    };
    let started = Instant::now();
    let rec = Recorder::start(CaptureTarget::Monitor(primary.index), video, audio).unwrap();
    let status = rec.status();
    assert_eq!(status.audio_tracks, ["Mix", "Game", "Mic"], "{status:?}");

    thread::sleep(Duration::from_millis(2_500));
    let (tone, tone_started) = play_tone(Duration::from_secs(1));
    let t0 = tone_started.recv().unwrap();
    tone.join().unwrap();
    thread::sleep(Duration::from_secs(6).saturating_sub(started.elapsed()));

    let clip = rec.save_clip(&tmp("recorder-audio"), "Audio").unwrap();
    let status = rec.status();
    println!("status: {status:?}");
    assert!(status.running, "{status:?}");
    let tone_at_us = rec.clock().instant_to_us(t0) - clip.start_us;
    rec.stop().unwrap();

    let p = ffprobe_json(&clip.path);
    println!("{p:#?}");
    let summary: Vec<_> = p
        .streams
        .iter()
        .map(|s| (s.codec_type.as_str(), s.title.as_str(), s.default))
        .collect();
    assert_eq!(
        summary,
        [
            ("video", "", true),
            ("audio", "Mix", true),
            ("audio", "Game", false),
            ("audio", "Mic", false),
        ]
    );
    let video_s = p.streams[0].duration_s;
    for s in &p.streams[1..] {
        assert_eq!(s.codec_name, "aac");
        assert!(
            (s.duration_s - video_s).abs() <= 0.1,
            "{}: {} s of audio for {video_s} s of video",
            s.title,
            s.duration_s
        );
    }

    // Where the tone starts in the Jeu track, in clip time.
    let jeu = decode_left_channel(&clip.path, 1);
    let peak = jeu.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak > TONE_AMPLITUDE / 2.0, "Jeu peak {peak}");
    let onset = jeu
        .iter()
        .position(|s| s.abs() > peak / 4.0)
        .expect("tone onset");
    let onset_us =
        (p.streams[2].start_time_s * 1e6) as i64 + onset as i64 * 1_000_000 / SAMPLE_RATE as i64;
    println!("tone played at {tone_at_us} µs, heard at {onset_us} µs in the clip");
    assert!(
        (onset_us - tone_at_us).abs() <= 60_000,
        "tone played at {tone_at_us} µs, heard at {onset_us} µs"
    );
}

/// A source that always fails.
struct Broken;

impl AudioInput for Broken {
    fn read(&mut self, _clock: &Clock) -> Result<Vec<AudioChunk>, CoreError> {
        Err(CoreError::Audio("simulated failure".into()))
    }
}

/// Opens only [`Broken`] sources; there is a microphone and no Discord.
#[derive(Default)]
struct BrokenBackend {
    opens: AtomicUsize,
}

impl AudioBackend for BrokenBackend {
    fn open(&self, _source: AudioSource) -> Result<Box<dyn AudioInput>, CoreError> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Broken))
    }

    fn microphone(&self) -> Endpoint {
        Endpoint {
            id: Some("simulated microphone".into()),
            missing: None,
        }
    }

    fn loopback_supported(&self) -> bool {
        true
    }

    fn voice_process(&self) -> Option<u32> {
        None
    }
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn audio_failure_never_stops_video() {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let video = VideoSettings::default_for(primary.width, primary.height);
    let audio = AudioSettings {
        tracks: vec![Track::Mix, Track::Mic],
        ..AudioSettings::default()
    };
    let backend = Arc::new(BrokenBackend::default());
    let rec = Recorder::start_with_audio_backend(
        CaptureTarget::Monitor(primary.index),
        video,
        audio,
        Arc::clone(&backend) as Arc<dyn AudioBackend>,
    )
    .unwrap();
    thread::sleep(Duration::from_secs(3));

    let status = rec.status();
    println!("status: {status:?}");
    assert!(status.running, "{status:?}");
    assert_eq!(status.last_error, None);
    assert_eq!(status.audio_tracks, ["Mix", "Mic"]);
    assert!(!status.audio_warnings.is_empty(), "{status:?}");
    // Two sources, each reopened at most once per second.
    let opens = backend.opens.load(Ordering::SeqCst);
    assert!((2..=8).contains(&opens), "{opens} opens in 3 s");

    let clip = rec
        .save_clip(&tmp("recorder-audio-failure"), "Broken")
        .unwrap();
    rec.stop().unwrap();
    let p = ffprobe_json(&clip.path);
    let types: Vec<_> = p.streams.iter().map(|s| s.codec_type.as_str()).collect();
    assert_eq!(types, ["video", "audio", "audio"]);
    // The tracks are silence, but whole.
    for s in &p.streams[1..] {
        assert!(
            (s.duration_s - p.streams[0].duration_s).abs() <= 0.1,
            "{p:?}"
        );
    }
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn a_halted_recorder_keeps_its_buffer() {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let rec = Recorder::start(
        CaptureTarget::Monitor(primary.index),
        VideoSettings::default_for(primary.width, primary.height),
        AudioSettings::disabled(),
    )
    .unwrap();
    thread::sleep(Duration::from_secs(2));

    rec.halt();
    let t = Instant::now();
    while rec.status().running && t.elapsed() < Duration::from_secs(1) {
        thread::sleep(Duration::from_millis(10));
    }
    let status = rec.status();
    println!("status after halt: {status:?}");
    assert!(!status.running, "still running 1 s after halt: {status:?}");
    assert_eq!(status.last_error, None);

    // Nothing more is encoded.
    thread::sleep(Duration::from_millis(500));
    assert_eq!(rec.status().buffered_us, status.buffered_us);

    let clip = rec.save_clip(&tmp("recorder-halted"), "Halted").unwrap();
    let p = ffprobe_json(&clip.path);
    println!("halted clip: {} s", p.duration_s);
    assert!(p.duration_s >= 1.0, "{p:?}");
}
