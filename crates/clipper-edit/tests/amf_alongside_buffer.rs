//! Do two AMF sessions live together? The replay buffer (HEVC, D3D11
//! textures) records the desktop while an export encoder (H.264, frames in
//! system memory) runs flat out on another thread. Run with
//! `-- --ignored --test-threads=1`.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use clipper_core::capture::{CaptureTarget, list_monitors};
use clipper_core::recorder::Recorder;
use clipper_core::settings::{AudioSettings, Codec, VideoSettings};
use clipper_edit::AmfSoftEncoder;
use ffmpeg_next::format::Pixel;
use ffmpeg_next::{Rational, frame};

const EXPORT_FRAMES: usize = 600;
const WIDTH: u32 = 1080;
const HEIGHT: u32 = 1920;
/// The recorder runs alone that long before anything is measured.
const WARM_UP: Duration = Duration::from_secs(3);
/// Measured window of the pass without export.
const BASELINE_WINDOW: Duration = Duration::from_secs(8);

/// What the export thread did.
#[derive(Debug)]
struct Export {
    packets: usize,
    key_frames: usize,
    elapsed: Duration,
}

/// One recording of the desktop, measured after the warm-up.
#[derive(Debug)]
struct Pass {
    /// Ticks the recorder skipped during the measured window.
    dropped: u64,
    /// Ticks skipped during the warm-up (not compared).
    dropped_warm_up: u64,
    window: Duration,
    fps: u32,
    clip_duration_s: f64,
    export: Option<Export>,
}

impl Pass {
    /// Share of the ticks of the window that were skipped.
    fn dropped_share(&self) -> f64 {
        self.dropped as f64 / (self.window.as_secs_f64() * f64::from(self.fps))
    }
}

/// Noisy NV12 frames (uniform ones would cost the encoder next to nothing).
fn noise_frames(count: usize) -> Vec<frame::Video> {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    (0..count)
        .map(|_| {
            let mut f = frame::Video::new(Pixel::NV12, WIDTH, HEIGHT);
            for plane in 0..2 {
                for chunk in f.data_mut(plane).chunks_mut(8) {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    chunk.copy_from_slice(&seed.to_le_bytes()[..chunk.len()]);
                }
            }
            f
        })
        .collect()
}

/// Encodes [`EXPORT_FRAMES`] frames as fast as the encoder takes them.
fn export(done: &AtomicUsize) -> Result<Export, String> {
    let mut frames = noise_frames(8);
    let start = Instant::now();
    let mut enc = AmfSoftEncoder::new(Codec::H264, WIDTH, HEIGHT, Rational(60, 1), 10_000_000)
        .map_err(|e| format!("opening the export encoder: {e}"))?;
    let mut packets = Vec::new();
    for i in 0..EXPORT_FRAMES {
        let frame = &mut frames[i % 8];
        frame.set_pts(Some(i as i64));
        packets.extend(
            enc.encode(frame)
                .map_err(|e| format!("export frame {i}: {e}"))?,
        );
        done.store(i + 1, Ordering::SeqCst);
    }
    packets.extend(enc.flush().map_err(|e| format!("export flush: {e}"))?);
    Ok(Export {
        packets: packets.len(),
        key_frames: packets.iter().filter(|p| p.is_key()).count(),
        elapsed: start.elapsed(),
    })
}

fn clip_duration_s(path: &Path) -> f64 {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration"])
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()
        .expect("failed to run ffprobe (is it on PATH?)");
    assert!(
        out.status.success(),
        "ffprobe failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim()
        .parse()
        .unwrap_or_else(|_| panic!("ffprobe duration {text:?}"))
}

/// Records the primary monitor with the default settings (HEVC), saves a
/// clip, and with `with_export` runs the export encoder meanwhile.
fn record(with_export: bool) -> Pass {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let settings = VideoSettings::default_for(primary.width, primary.height);
    assert_eq!(settings.codec, Codec::Hevc);
    let fps = settings.fps;
    let rec = Recorder::start(
        CaptureTarget::Monitor(primary.index),
        settings,
        AudioSettings::disabled(),
    )
    .unwrap();
    thread::sleep(WARM_UP);
    let dropped_warm_up = rec.status().dropped_frames;
    let dir = tempfile::tempdir().unwrap();
    let window_start = Instant::now();

    let (clip, export) = if with_export {
        let done = Arc::new(AtomicUsize::new(0));
        let worker = thread::spawn({
            let done = Arc::clone(&done);
            move || export(&done)
        });
        // Save once the export is well under way.
        while done.load(Ordering::SeqCst) < 100 && !worker.is_finished() {
            thread::sleep(Duration::from_millis(5));
        }
        let before = done.load(Ordering::SeqCst);
        let clip = rec.save_clip(dir.path(), "Alongside").unwrap();
        let after = done.load(Ordering::SeqCst);
        println!("clip saved while the export was at frame {before} to {after}");
        let export = worker
            .join()
            .unwrap()
            .unwrap_or_else(|e| panic!("the two AMF sessions do not coexist: {e}"));
        assert!(
            before < EXPORT_FRAMES,
            "the export ended before the clip was saved"
        );
        (clip, Some(export))
    } else {
        thread::sleep(BASELINE_WINDOW / 2);
        let clip = rec.save_clip(dir.path(), "Alone").unwrap();
        thread::sleep(BASELINE_WINDOW / 2);
        (clip, None)
    };

    let window = window_start.elapsed();
    let status = rec.status();
    assert!(status.running, "{status:?}");
    assert_eq!(status.last_error, None, "{status:?}");
    rec.stop().unwrap();

    Pass {
        dropped: status.dropped_frames - dropped_warm_up,
        dropped_warm_up,
        window,
        fps,
        clip_duration_s: clip_duration_s(&clip.path),
        export,
    }
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn an_export_encoder_runs_alongside_the_buffer() {
    let alone = record(false);
    let shared = record(true);
    for (name, pass) in [("without export", &alone), ("with export", &shared)] {
        println!(
            "{name}: {} ticks dropped in {:?} ({:.2} %), {} during the warm-up, clip of {} s",
            pass.dropped,
            pass.window,
            pass.dropped_share() * 100.0,
            pass.dropped_warm_up,
            pass.clip_duration_s
        );
    }

    let export = shared.export.as_ref().unwrap();
    println!(
        "export: {} packets in {:?} ({:.0} fps)",
        export.packets,
        export.elapsed,
        export.packets as f64 / export.elapsed.as_secs_f64()
    );
    assert_eq!(export.packets, EXPORT_FRAMES, "{export:?}");
    // One key frame per second of video, at 60 fps.
    assert_eq!(export.key_frames, EXPORT_FRAMES / 60, "{export:?}");

    for pass in [&alone, &shared] {
        assert!(pass.clip_duration_s >= 3.0, "{pass:?}");
    }
    // The recorder loses no more ticks than alone, within 2 % of the ticks.
    assert!(
        shared.dropped_share() <= alone.dropped_share() + 0.02,
        "without export {alone:?}, with export {shared:?}"
    );
}
