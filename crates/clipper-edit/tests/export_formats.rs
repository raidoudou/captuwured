//! Exports in the other containers: the sound alone (M4A), the animated GIF
//! (encoded in software), and WebM (AMF: ignored without an AMD GPU).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use clipper_edit::{
    Container, EditError, EditState, ExportPlan, FormatKind, Quality, SourceInfo, SourceStamp,
    analyze, builtin_preset, export, plan_export,
};
use common::{ClipSpec, ffprobe, is_faststart, make_clip, tmp};

/// Name of the test clips: one the app gives.
const STEM: &str = "Jeu 2026-12-12 21-14-03";

/// The default test clip (8 s, tracks `Mix` 440 Hz, `Jeu` 220 Hz, `Voix`
/// silent, `Micro` 660 Hz), alone in a new folder.
fn clip(name: &str) -> PathBuf {
    let path = tmp(name).join(format!("{STEM}.mp4"));
    make_clip(&path, &ClipSpec::default());
    path
}

/// The edit of the tests in `container`: starts at 1 400 ms, the piece from
/// 3 000 to 5 200 ms removed, ends at 8 000 ms: 4.4 s kept.
fn cuts(info: &SourceInfo, container: Container) -> EditState {
    let mut state = EditState::new(
        SourceStamp {
            bytes: 0,
            mtime_ms: 0,
            duration_ms: (info.duration_us / 1000) as u64,
        },
        !info.tracks.is_empty(),
    );
    state.start_ms = 1_400;
    state.end_ms = state.end_ms.min(8_000);
    state.splits_ms = vec![3_000, 5_200];
    state.removed_ms = vec![3_000];
    state.container = container;
    state
}

fn plan(state: &EditState, info: &SourceInfo, source: &Path) -> ExportPlan {
    let stem = source.file_stem().unwrap().to_str().unwrap();
    plan_export(state, info, &builtin_preset(FormatKind::Original), stem).unwrap()
}

/// Names of the files of `dir`, sorted.
fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The left channel of the audio track `track` of the file at `path`,
/// decoded by the `ffmpeg` of the `PATH`, 48 kHz.
fn decode_track(path: &Path, track: usize) -> Vec<f32> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", &format!("0:a:{track}")])
        .args(["-af", "pan=mono|c0=c0"])
        .args(["-f", "f32le", "-ar", "48000", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "ffmpeg could not decode track {track} of {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, s| peak.max(s.abs()))
}

#[test]
fn m4a_holds_the_sound_only() {
    let source = clip("m4a");
    let dir = source.parent().unwrap();
    let info = analyze(&source).unwrap();
    let plan = plan(&cuts(&info, Container::M4a), &info, &source);
    assert_eq!(plan.quality, Quality::Precise);
    assert!(!plan.has_video);
    assert_eq!(plan.duration_ms, 4_400);

    let cancel = AtomicBool::new(false);
    let mut steps: Vec<f32> = Vec::new();
    let copy = export(&source, &info, &plan, dir, &cancel, &mut |p| steps.push(p)).unwrap();

    assert_eq!(copy, source.with_file_name(format!("{STEM} (édité).m4a")));
    assert_eq!(
        files(dir),
        vec![format!("{STEM} (édité).m4a"), format!("{STEM}.mp4")]
    );
    let probe = ffprobe(&copy);
    assert!(probe.format_name.contains("m4a"), "{probe:?}");
    assert!(is_faststart(&copy));
    // One AAC stream per track of the plan, and no picture.
    let rows: Vec<(&str, &str, &str, bool)> = probe
        .streams
        .iter()
        .map(|s| {
            (
                s.codec_type.as_str(),
                s.codec_name.as_str(),
                s.title.as_str(),
                s.default,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("audio", "aac", "Mix", true),
            ("audio", "aac", "Jeu", false),
            ("audio", "aac", "Voix", false),
            ("audio", "aac", "Micro", false),
        ]
    );
    assert_eq!(rows.len(), plan.audio.len());
    let wanted = plan.duration_ms as f64 / 1000.0;
    assert!(
        (probe.duration_s - wanted).abs() <= 0.05,
        "duration {}",
        probe.duration_s
    );
    for stream in &probe.streams {
        assert!(stream.start_time_s.abs() <= 0.03, "{stream:?}");
        assert!(
            (stream.duration_s - wanted).abs() <= 0.05,
            "{} lasts {}",
            stream.title,
            stream.duration_s
        );
    }
    // The tracks hold their sound: the tones of the clip, and the silence.
    for (track, wanted) in [(0, 0.5), (1, 0.5), (2, 0.0), (3, 0.5)] {
        let samples = decode_track(&copy, track);
        assert!(
            (samples.len() as i64 - 211_200).abs() <= 2_400,
            "{}",
            samples.len()
        );
        let high = peak(&samples[4_800..samples.len() - 4_800]);
        assert!(
            (high - wanted).abs() <= 0.1,
            "track {track} peaks at {high}"
        );
    }

    // Progress goes from 0 to 1 and never back.
    assert_eq!(steps.first(), Some(&0.0));
    assert_eq!(steps.last(), Some(&1.0));
    assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");

    // A second copy gets the number free with this extension.
    let second = export(&source, &info, &plan, dir, &cancel, &mut |_| {}).unwrap();
    assert_eq!(
        second,
        source.with_file_name(format!("{STEM} (édité) (2).m4a"))
    );
}

#[test]
#[ignore = "needs AMD GPU"]
fn webm_is_av1_and_opus() {
    let source = clip("webm");
    let dir = source.parent().unwrap();
    let info = analyze(&source).unwrap();
    let plan = plan(&cuts(&info, Container::Webm), &info, &source);
    assert_eq!(plan.quality, Quality::Precise);
    assert!(!plan.fast_allowed);
    assert_eq!(plan.duration_ms, 4_400);

    let cancel = AtomicBool::new(false);
    let copy = export(&source, &info, &plan, dir, &cancel, &mut |_| {}).unwrap();

    assert_eq!(copy, source.with_file_name(format!("{STEM} (édité).webm")));
    assert_eq!(
        files(dir),
        vec![format!("{STEM} (édité).webm"), format!("{STEM}.mp4")]
    );
    let probe = ffprobe(&copy);
    assert!(probe.format_name.contains("webm"), "{probe:?}");
    // The picture in AV1, then one Opus stream per track of the plan.
    let rows: Vec<(&str, &str, &str, bool)> = probe
        .streams
        .iter()
        .map(|s| {
            (
                s.codec_type.as_str(),
                s.codec_name.as_str(),
                s.title.as_str(),
                s.default,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("video", "av1", "", true),
            ("audio", "opus", "Mix", true),
            ("audio", "opus", "Jeu", false),
            ("audio", "opus", "Voix", false),
            ("audio", "opus", "Micro", false),
        ]
    );
    let video = &probe.streams[0];
    // AMF's AV1 encoder pads a width that is not a multiple of 64 or a height
    // that is not a multiple of 16 with black; the plan asks for 640 × 352,
    // which it codes as it is.
    assert_eq!((plan.width, plan.height), (640, 352));
    assert_eq!((video.width, video.height), (640, 352), "{video:?}");
    assert!((video.avg_fps - 30.0).abs() <= 0.01, "{video:?}");
    let wanted = plan.duration_ms as f64 / 1000.0;
    assert!(
        (probe.duration_s - wanted).abs() <= 0.1,
        "duration {}",
        probe.duration_s
    );
    for stream in &probe.streams {
        assert!(stream.start_time_s.abs() <= 0.03, "{stream:?}");
    }
    // The tracks hold their sound, at their length: the tones of the clip,
    // and the silence.
    for (track, wanted) in [(0, 0.5), (1, 0.5), (2, 0.0), (3, 0.5)] {
        let samples = decode_track(&copy, track);
        assert!(
            (samples.len() as i64 - 211_200).abs() <= 2_400,
            "track {track}: {} samples",
            samples.len()
        );
        let high = peak(&samples[4_800..samples.len() - 4_800]);
        assert!(
            (high - wanted).abs() <= 0.1,
            "track {track} peaks at {high}"
        );
    }
}

/// The pictures of the GIF at `path`, counted by the `ffprobe` of the
/// `PATH` (the whole file is read).
fn count_pictures(path: &Path) -> u64 {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .expect("failed to run ffprobe (is it on PATH?)");
    assert!(out.status.success(), "ffprobe failed on {}", path.display());
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim()
        .trim_end_matches(',')
        .parse()
        .unwrap_or_else(|_| panic!("ffprobe counted {text:?} pictures"))
}

#[test]
fn a_gif_is_15_fps_480p_without_sound() {
    // Taller than a GIF may be: 1280 × 720 is brought to 852 × 480.
    let source = tmp("gif").join(format!("{STEM}.mp4"));
    let spec = ClipSpec {
        width: 1280,
        height: 720,
        ..ClipSpec::default()
    };
    make_clip(&source, &spec);
    let dir = source.parent().unwrap();
    let info = analyze(&source).unwrap();
    let plan = plan(&cuts(&info, Container::Gif), &info, &source);
    assert_eq!(plan.quality, Quality::Precise);
    assert!(plan.has_video);
    assert!(plan.audio.is_empty());
    assert_eq!((plan.width, plan.height), (852, 480));
    assert_eq!(plan.duration_ms, 4_400);

    let cancel = AtomicBool::new(false);
    let mut steps: Vec<f32> = Vec::new();
    let copy = export(&source, &info, &plan, dir, &cancel, &mut |p| steps.push(p)).unwrap();

    assert_eq!(copy, source.with_file_name(format!("{STEM} (édité).gif")));
    assert_eq!(
        files(dir),
        vec![format!("{STEM} (édité).gif"), format!("{STEM}.mp4")]
    );
    let probe = ffprobe(&copy);
    assert_eq!(probe.format_name, "gif", "{probe:?}");
    // One stream, of pictures: no sound.
    assert_eq!(probe.streams.len(), 1, "{probe:?}");
    let video = &probe.streams[0];
    assert_eq!(video.codec_type, "video");
    assert_eq!(video.codec_name, "gif");
    assert_eq!((video.width, video.height), (852, 480));
    assert!(video.height <= clipper_edit::GIF_MAX_HEIGHT);
    assert_eq!(video.r_fps, 15.0, "{video:?}");
    assert!(
        probe.streams.iter().all(|s| s.codec_type != "audio"),
        "{probe:?}"
    );
    // 4.4 s at 15 pictures per second: 66 pictures, each written once (67:
    // the second picture of the clip takes the slot the third one leaves,
    // see `Pacer`).
    let wanted = plan.duration_ms as f64 / 1000.0;
    assert!(
        (probe.duration_s - wanted).abs() <= 0.1,
        "duration {}",
        probe.duration_s
    );
    let pictures = count_pictures(&copy);
    assert!((66..=67).contains(&pictures), "{pictures} pictures");
    // It plays again and again: the Netscape extension, 0 for ever.
    let bytes = std::fs::read(&copy).unwrap();
    assert!(bytes.starts_with(b"GIF89a"));
    let looping = b"NETSCAPE2.0\x03\x01\x00\x00\x00";
    assert!(
        bytes.windows(looping.len()).any(|w| w == looping),
        "the GIF does not loop for ever"
    );

    // Progress goes from 0 to 1 and never back.
    assert_eq!(steps.first(), Some(&0.0));
    assert_eq!(steps.last(), Some(&1.0));
    assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");
}

#[test]
fn a_cancelled_gif_leaves_nothing() {
    let source = clip("gif-cancel");
    let dir = source.parent().unwrap();
    let before = files(dir);
    let info = analyze(&source).unwrap();
    let plan = plan(&cuts(&info, Container::Gif), &info, &source);
    // At the first step, then while the pictures are written.
    for limit in [0.0, 0.5] {
        let cancel = AtomicBool::new(false);
        let result = export(&source, &info, &plan, dir, &cancel, &mut |p| {
            if p >= limit {
                cancel.store(true, Ordering::SeqCst);
            }
        });
        assert!(matches!(result, Err(EditError::Cancelled)), "{result:?}");
        assert_eq!(files(dir), before);
    }
}

#[test]
fn a_cancelled_m4a_leaves_nothing() {
    let source = clip("m4a-cancel");
    let dir = source.parent().unwrap();
    let before = files(dir);
    let info = analyze(&source).unwrap();
    let plan = plan(&cuts(&info, Container::M4a), &info, &source);
    // At the first step, then once the sound is rendered.
    for limit in [0.0, 0.95] {
        let cancel = AtomicBool::new(false);
        let result = export(&source, &info, &plan, dir, &cancel, &mut |p| {
            if p >= limit {
                cancel.store(true, Ordering::SeqCst);
            }
        });
        assert!(matches!(result, Err(EditError::Cancelled)), "{result:?}");
        assert_eq!(files(dir), before);
    }
}
