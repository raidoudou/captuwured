//! Fast export: the video packets copied from keyframe to cut, the audio
//! mixed and re-encoded, the copy written beside its source.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use clipper_core::audio::AacEncoder;
use clipper_edit::{
    AudioMode, Container, EditError, EditState, ExportPlan, FormatKind, PieceSpeed, Quality,
    SourceInfo, SourceStamp, Writer, analyze, builtin_preset, export, plan_export,
};
use common::{ClipSpec, ffprobe, is_faststart, make_clip, tmp};
use ffmpeg_next::{Packet, Rational, codec};

/// Name of the test clips: one the app gives.
const STEM: &str = "Jeu 2026-12-12 21-14-03";

/// The 8 s test clip of the analysis tests, made once: 640×360, 30 fps,
/// libx264, one keyframe per second, tracks `Mix` 440 Hz, `Jeu` 220 Hz,
/// `Voix` silent, `Micro` 660 Hz, `Jeu + Voix + Micro` 330 Hz.
fn master() -> &'static Path {
    static CLIP: OnceLock<PathBuf> = OnceLock::new();
    CLIP.get_or_init(|| {
        let path = tmp("export-master").join("clip.mp4");
        make_clip(&path, &ClipSpec::default());
        path
    })
}

/// A copy of the test clip, alone in a new folder.
fn clip(name: &str) -> PathBuf {
    let path = tmp(name).join(format!("{STEM}.mp4"));
    std::fs::copy(master(), &path).unwrap();
    path
}

/// The raw edit of the clip described by `info`.
fn raw(info: &SourceInfo) -> EditState {
    let has_mix = !info.tracks.is_empty();
    EditState::new(
        SourceStamp {
            bytes: 0,
            mtime_ms: 0,
            duration_ms: (info.duration_us / 1000) as u64,
        },
        has_mix,
    )
}

/// The edit of the tests: starts at 1 400 ms, the piece from 3 000 to
/// 5 200 ms removed, ends at 8 000 ms. In fast mode: 1 000 to 3 000 ms then
/// 5 000 to 8 000 ms of the source, 5 s.
fn cuts(info: &SourceInfo) -> EditState {
    let mut state = raw(info);
    state.start_ms = 1_400;
    state.end_ms = state.end_ms.min(8_000);
    state.splits_ms = vec![3_000, 5_200];
    state.removed_ms = vec![3_000];
    state
}

fn plan(state: &EditState, info: &SourceInfo, source: &Path) -> ExportPlan {
    let stem = source.file_stem().unwrap().to_str().unwrap();
    let plan = plan_export(
        state,
        info,
        &builtin_preset(FormatKind::Original),
        stem,
        "edited",
    )
    .unwrap();
    assert_eq!(plan.quality, Quality::Fast);
    plan
}

/// Exports `state` of the clip at `source` into its folder.
fn run(source: &Path, state: &EditState) -> Result<PathBuf, EditError> {
    let info = analyze(source)?;
    let plan = plan(state, &info, source);
    let cancel = AtomicBool::new(false);
    export(
        source,
        &info,
        &plan,
        source.parent().unwrap(),
        &cancel,
        &mut |_| {},
    )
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

/// The audio track `track` (0: the first) of the file at `path`, decoded by
/// the `ffmpeg` of the `PATH`: mono (mean of the channels), 48 kHz.
fn decode_track(path: &Path, track: usize) -> Vec<f32> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", &format!("0:a:{track}")])
        // Not `-ac 1`: between float formats, it sums the channels at 0.707.
        .args(["-af", "pan=mono|c0=0.5*c0+0.5*c1"])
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

/// What `ffmpeg` says when it decodes the whole file at `path`: empty when
/// every stream decodes without an error.
fn decode_errors(path: &Path) -> String {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", "0", "-f", "null", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Amplitude of the tone of `hz` in `samples` (48 kHz).
fn tone(samples: &[f32], hz: f64) -> f64 {
    let step = 2.0 * std::f64::consts::PI * hz / 48_000.0;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (n, &sample) in samples.iter().enumerate() {
        let angle = step * n as f64;
        re += f64::from(sample) * angle.cos();
        im += f64::from(sample) * angle.sin();
    }
    2.0 * (re * re + im * im).sqrt() / samples.len() as f64
}

/// Phase, in degrees, of the tone of `hz` in `samples` (48 kHz): 0 for a
/// sine that starts with the first sample.
fn phase(samples: &[f32], hz: f64) -> f64 {
    let step = 2.0 * std::f64::consts::PI * hz / 48_000.0;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (n, &sample) in samples.iter().enumerate() {
        let angle = step * n as f64;
        re += f64::from(sample) * angle.cos();
        im += f64::from(sample) * angle.sin();
    }
    re.atan2(im).to_degrees()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, s| peak.max(s.abs()))
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.log10()
}

#[test]
fn fast_export_cuts_on_keyframes() {
    let source = clip("fast");
    let info = analyze(&source).unwrap();
    let plan = plan(&cuts(&info), &info, &source);
    assert_eq!(
        plan.segments_us,
        vec![(1_000_000, 3_000_000), (5_000_000, 8_000_000)]
    );

    let cancel = AtomicBool::new(false);
    let mut steps: Vec<f32> = Vec::new();
    let started = Instant::now();
    let copy = export(
        &source,
        &info,
        &plan,
        source.parent().unwrap(),
        &cancel,
        &mut |p| steps.push(p),
    )
    .unwrap();
    eprintln!("fast export of the 8 s clip: {:?}", started.elapsed());

    // Beside the source, named after it; nothing else is left.
    assert_eq!(copy, source.with_file_name(format!("{STEM} (edited).mp4")));
    assert_eq!(
        files(source.parent().unwrap()),
        vec![format!("{STEM} (edited).mp4"), format!("{STEM}.mp4")]
    );

    let probe = ffprobe(&copy);
    assert!(
        (probe.duration_s - 5.0).abs() <= 0.05,
        "duration {}",
        probe.duration_s
    );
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
        rows[1..],
        [
            ("audio", "aac", "Mix", true),
            ("audio", "aac", "Game", false),
            ("audio", "aac", "Voice", false),
            ("audio", "aac", "Mic", false),
        ]
    );
    // The video is the source's: same codec, same size, same rate.
    let (video, original) = (&probe.streams[0], &ffprobe(&source).streams[0]);
    assert_eq!(
        (video.codec_type.as_str(), video.codec_name.as_str()),
        ("video", "h264")
    );
    assert_eq!(
        (video.width, video.height),
        (original.width, original.height)
    );
    assert_eq!((video.width, video.height), (640, 360));
    assert!((video.avg_fps - 30.0).abs() <= 0.2, "fps {}", video.avg_fps);
    // Every track covers the copy, from its start.
    for stream in &probe.streams {
        assert!(
            stream.start_time_s.abs() <= 0.03,
            "{} starts at {}",
            stream.title,
            stream.start_time_s
        );
        assert!(
            (stream.duration_s - 5.0).abs() <= 0.05,
            "{} lasts {}",
            stream.title,
            stream.duration_s
        );
    }
    // The video packets are copied: the keyframes of the kept parts, one per
    // second, the second part starting on its own.
    let copied = analyze(&copy).unwrap();
    assert_eq!(
        copied.keyframes_us,
        vec![0, 1_000_000, 2_000_000, 3_000_000, 4_000_000]
    );
    assert!(!copied.has_b_frames);
    assert!(!is_faststart(&copy));
    assert_eq!(decode_errors(&copy), "");

    // The sound follows the cuts: each track holds its tone on both sides
    // of the cut (2 s into the copy).
    let game = decode_track(&copy, 1);
    assert!(
        (game.len() as i64 - 240_000).abs() <= 2_400,
        "{}",
        game.len()
    );
    for (from, to) in [(24_000, 86_400), (105_600, 216_000)] {
        let level = tone(&game[from..to], 220.0);
        assert!((0.4..=0.6).contains(&level), "220 Hz at {level}");
    }

    // And it stays in time with the pictures: the tones of the source are
    // sines that start at 0 and the parts start on whole seconds, so each
    // part of the copy holds a sine that starts with it. A millisecond off
    // would turn 220 Hz by 79 degrees, 660 Hz by 238.
    let mic = decode_track(&copy, 3);
    for (from, to) in [(0, 96_000), (96_000, 240_000)] {
        for (track, hz) in [(&game, 220.0), (&mic, 660.0)] {
            let turned = phase(&track[from..to.min(track.len())], hz);
            assert!(turned.abs() <= 10.0, "{hz} Hz turned by {turned} degrees");
        }
    }

    // Progress goes from 0 to 1 and never back.
    assert!(steps.len() > 10, "{} steps", steps.len());
    assert_eq!(steps.first(), Some(&0.0));
    assert_eq!(steps.last(), Some(&1.0));
    assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");
}

#[test]
fn a_muted_track_is_silent_and_gains_apply() {
    let source = clip("gains");
    let info = analyze(&source).unwrap();
    let mut state = cuts(&info);
    state.audio.mode = AudioMode::Separate;
    state.audio.mic.muted = true;
    state.audio.game.gain = 0.5;
    let copy = run(&source, &state).unwrap();

    // Micro, muted: silence (-60 dBFS at most).
    let mic = decode_track(&copy, 3);
    assert!(mic.len() > 200_000);
    assert!(peak(&mic) <= 0.001, "Micro peaks at {}", peak(&mic));

    // Mix: Jeu (220 Hz) at half its level, without Micro (660 Hz) nor the
    // Mix of the source (440 Hz).
    let mix = decode_track(&copy, 0);
    let (game, mic, original) = (tone(&mix, 220.0), tone(&mix, 660.0), tone(&mix, 440.0));
    assert!((0.22..=0.28).contains(&game), "220 Hz at {game}");
    assert!(db(game / mic) >= 30.0, "220 Hz {game}, 660 Hz {mic}");
    assert!(
        db(game / original) >= 30.0,
        "220 Hz {game}, 440 Hz {original}"
    );

    // Jeu alone: the same, at half the level of the source (0.5).
    let game = tone(&decode_track(&copy, 1), 220.0);
    assert!((0.22..=0.28).contains(&game), "220 Hz at {game}");

    // « Son d'origine »: the Mix of the source, at 150 %; Micro is back.
    let mut state = cuts(&info);
    state.audio.mix.gain = 1.5;
    let copy = run(&source, &state).unwrap();
    let mix = decode_track(&copy, 0);
    let (original, game) = (tone(&mix, 440.0), tone(&mix, 220.0));
    assert!((0.7..=0.8).contains(&original), "440 Hz at {original}");
    assert!(db(original / game) >= 30.0);
    let mic = tone(&decode_track(&copy, 3), 660.0);
    assert!((0.45..=0.55).contains(&mic), "660 Hz at {mic}");

    // At 200 %, the sum is clipped to the full scale.
    state.audio.mix.gain = 2.0;
    state.audio.mode = AudioMode::Separate;
    state.audio.game.gain = 2.0;
    state.audio.mic.gain = 2.0;
    let copy = run(&source, &state).unwrap();
    let mix = decode_track(&copy, 0);
    let high = peak(&mix[48_000..96_000]);
    assert!((0.9..=1.3).contains(&high), "the Mix peaks at {high}");
}

#[test]
fn the_source_is_untouched() {
    let source = clip("untouched");
    // Every byte, which says more than their SHA-256.
    let before = std::fs::read(&source).unwrap();
    let modified = std::fs::metadata(&source).unwrap().modified().unwrap();
    let info = analyze(&source).unwrap();
    let copy = run(&source, &cuts(&info)).unwrap();
    assert!(copy.exists());
    assert_ne!(copy, source);
    assert!(
        std::fs::read(&source).unwrap() == before,
        "the source changed"
    );
    assert_eq!(
        std::fs::metadata(&source).unwrap().modified().unwrap(),
        modified
    );
}

#[test]
fn a_second_export_gets_a_number() {
    let source = clip("second");
    let info = analyze(&source).unwrap();
    let state = cuts(&info);
    let first = run(&source, &state).unwrap();
    let second = run(&source, &state).unwrap();
    assert_eq!(first, source.with_file_name(format!("{STEM} (edited).mp4")));
    assert_eq!(
        second,
        source.with_file_name(format!("{STEM} (edited) (2).mp4"))
    );
    assert!(first.exists() && second.exists());
    // A copy of a copy is named after the original.
    let info = analyze(&first).unwrap();
    let third = run(&first, &raw(&info)).unwrap();
    assert_eq!(
        third,
        source.with_file_name(format!("{STEM} (edited) (3).mp4"))
    );
}

#[test]
fn a_clip_without_audio_exports_video_only() {
    let source = tmp("silent").join(format!("{STEM}.mp4"));
    make_clip(
        &source,
        &ClipSpec {
            seconds: 4,
            tracks: vec![],
            ..ClipSpec::default()
        },
    );
    let info = analyze(&source).unwrap();
    assert!(info.tracks.is_empty());
    let mut state = raw(&info);
    state.start_ms = 1_500;
    let copy = run(&source, &state).unwrap();
    let probe = ffprobe(&copy);
    assert_eq!(probe.streams.len(), 1, "{probe:?}");
    assert_eq!(probe.streams[0].codec_type, "video");
    assert!(
        (probe.duration_s - 3.0).abs() <= 0.05,
        "duration {}",
        probe.duration_s
    );
    assert_eq!(decode_errors(&copy), "");
}

#[test]
fn unusual_tracks_export_what_is_there() {
    let dir = tmp("unusual");
    let short = |tracks| ClipSpec {
        seconds: 2,
        tracks,
        ..ClipSpec::default()
    };
    let titles = |path: &Path| -> Vec<(String, bool)> {
        ffprobe(path)
            .streams
            .iter()
            .filter(|s| s.codec_type == "audio")
            .map(|s| (s.title.clone(), s.default))
            .collect()
    };
    // A foreign clip, one track without title: the Mix.
    let foreign = dir.join("foreign.mp4");
    make_clip(&foreign, &short(vec![("", 440.0), ("", 220.0)]));
    let info = analyze(&foreign).unwrap();
    let copy = run(&foreign, &raw(&info)).unwrap();
    assert_eq!(copy, dir.join("foreign (edited).mp4"));
    assert_eq!(titles(&copy), [("Mix".to_string(), true)]);
    let level = tone(&decode_track(&copy, 0), 440.0);
    assert!((0.4..=0.6).contains(&level), "440 Hz at {level}");

    // No Mix: it is the sum of the tracks present, and the only default.
    let partial = dir.join("partial.mp4");
    make_clip(
        &partial,
        &short(vec![
            ("Jeu", 220.0),
            ("Jeu + Voix + Micro", 330.0),
            ("Micro", 660.0),
        ]),
    );
    let info = analyze(&partial).unwrap();
    let copy = run(&partial, &raw(&info)).unwrap();
    assert_eq!(
        titles(&copy),
        [
            ("Mix".to_string(), true),
            ("Game".to_string(), false),
            ("Mic".to_string(), false)
        ]
    );
    let mix = decode_track(&copy, 0);
    let (game, mic, sum) = (tone(&mix, 220.0), tone(&mix, 660.0), tone(&mix, 330.0));
    assert!((0.4..=0.6).contains(&game), "220 Hz at {game}");
    assert!((0.4..=0.6).contains(&mic), "660 Hz at {mic}");
    assert!(db(game / sum) >= 30.0, "330 Hz at {sum}");
}

#[test]
fn a_hevc_clip_is_copied_with_its_tag() {
    let source = tmp("hevc").join(format!("{STEM}.mp4"));
    make_clip(
        &source,
        &ClipSpec {
            codec: "libx265",
            seconds: 3,
            tracks: vec![("Mix", 440.0)],
            ..ClipSpec::default()
        },
    );
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);
    state.start_ms = 1_200;
    let copy = run(&source, &state).unwrap();
    let probe = ffprobe(&copy);
    assert_eq!(probe.streams[0].codec_name, "hevc");
    assert_eq!(probe.streams[0].codec_tag_string, "hvc1");
    assert!(
        (probe.duration_s - 2.0).abs() <= 0.05,
        "duration {}",
        probe.duration_s
    );
    assert_eq!(decode_errors(&copy), "");
}

/// Exports `state` of the clip at `source` as its sound alone (an M4A):
/// what a precise export makes of the sound (fades, speeds), without the
/// pictures and so without a GPU.
fn run_sound(source: &Path, state: &EditState) -> (ExportPlan, PathBuf) {
    let info = analyze(source).unwrap();
    let mut state = state.clone();
    state.container = Container::M4a;
    let stem = source.file_stem().unwrap().to_str().unwrap();
    let plan = plan_export(
        &state,
        &info,
        &builtin_preset(FormatKind::Original),
        stem,
        "edited",
    )
    .unwrap();
    assert!(!plan.has_video);
    let cancel = AtomicBool::new(false);
    let mut steps: Vec<f32> = Vec::new();
    let copy = export(
        source,
        &info,
        &plan,
        source.parent().unwrap(),
        &cancel,
        &mut |p| steps.push(p),
    )
    .unwrap();
    assert_eq!(steps.first(), Some(&0.0));
    assert_eq!(steps.last(), Some(&1.0));
    assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");
    (plan, copy)
}

/// Integrated loudness, in LUFS, of the audio track `track` of the file at
/// `path`, measured by the `ffmpeg` of the `PATH` (`ebur128`).
fn loudness(path: &Path, track: usize) -> f64 {
    let out = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(path)
        .args(["-map", &format!("0:a:{track}")])
        .args(["-af", "ebur128", "-f", "null", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    let text = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ffmpeg could not measure: {text}");
    // The summary, at the end: `    I:         -14.0 LUFS`.
    let summary = text.rsplit("Integrated loudness:").next().unwrap();
    summary
        .lines()
        .find_map(|line| line.trim().strip_prefix("I:")?.trim().strip_suffix("LUFS"))
        .and_then(|lufs| lufs.trim().parse().ok())
        .unwrap_or_else(|| panic!("no integrated loudness in: {text}"))
}

/// Frequency, in Hz, of the tone in `samples` (48 kHz), from the number of
/// times it crosses zero.
fn pitch(samples: &[f32]) -> f64 {
    let crossings = samples
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    crossings as f64 / 2.0 / (samples.len() as f64 / 48_000.0)
}

/// −60 dBFS.
const SILENT: f32 = 0.001;

/// Fades of 500 ms: every track of the copy is silent in its first and its
/// last 5 ms, and rises and falls between them.
#[test]
fn fades_start_and_end_silent() {
    let source = clip("fades");
    let info = analyze(&source).unwrap();
    let mut state = cuts(&info);
    state.fade_in_ms = 500;
    state.fade_out_ms = 500;
    let (plan, copy) = run_sound(&source, &state);
    assert_eq!((plan.fade_in_ms, plan.fade_out_ms), (500, 500));
    assert_eq!(plan.duration_ms, 4_400);
    assert_eq!(plan.audio.len(), 4);
    for (track, level) in [(0, 0.5f32), (1, 0.5), (2, 0.0), (3, 0.5)] {
        let samples = decode_track(&copy, track);
        let len = samples.len();
        assert!((len as i64 - 211_200).abs() <= 480, "{len} samples");
        let (first, last) = (peak(&samples[..240]), peak(&samples[len - 240..]));
        assert!(first < SILENT, "track {track} starts at {first}");
        assert!(last < SILENT, "track {track} ends at {last}");
        // Half-way through each fade, about half the level; between the
        // fades, all of it.
        let around = |at: usize| peak(&samples[at - 240..at + 240]);
        for (what, high, wanted) in [
            ("in the fade in", around(12_000), level / 2.0),
            ("between the fades", peak(&samples[24_000..len - 24_480]), level),
            ("in the fade out", around(211_200 - 12_000), level / 2.0),
        ] {
            assert!(
                (high - wanted).abs() <= 0.06,
                "track {track} peaks at {high} {what}"
            );
        }
        // The sound only rises in the fade in, and only falls in the fade
        // out: each 50 ms is louder (quieter) than the one before.
        if level > 0.0 {
            let steps: Vec<f32> = samples[..24_000].chunks(2_400).map(peak).collect();
            assert!(steps.windows(2).all(|w| w[0] < w[1]), "{steps:?}");
            let steps: Vec<f32> = samples[211_200 - 24_000..211_200]
                .chunks(2_400)
                .map(peak)
                .collect();
            assert!(steps.windows(2).all(|w| w[0] > w[1]), "{steps:?}");
        }
    }

    // Without fades, the copy starts and ends with its sound.
    let (_, plain) = run_sound(&source, &cuts(&info));
    let samples = decode_track(&plain, 1);
    assert!(peak(&samples[..240]) > 0.3 && peak(&samples[samples.len() - 2_400..]) > 0.3);
}

/// A tone at −30 LUFS, normalised: −14 LUFS, every track with the gain of
/// the Mix.
#[test]
fn normalisation_reaches_minus_14_lufs() {
    let source = tmp("loudness").join(format!("{STEM}.mp4"));
    // 1 kHz at −30 dBFS in both channels is −30 LUFS.
    make_clip(
        &source,
        &ClipSpec {
            seconds: 4,
            tracks: vec![("Mix", 1000.0), ("Jeu", 220.0)],
            peak: 0.0316,
            ..ClipSpec::default()
        },
    );
    let before = loudness(&source, 0);
    assert!((before + 30.0).abs() <= 0.5, "the source is at {before} LUFS");
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);

    // Not asked for: the sound keeps its level.
    let plain = run(&source, &state).unwrap();
    let kept = loudness(&plain, 0);
    assert!((kept + 30.0).abs() <= 0.5, "the copy is at {kept} LUFS");

    state.normalize = true;
    let plan = plan(&state, &info, &source);
    assert!(plan.normalize);
    let cancel = AtomicBool::new(false);
    let mut steps: Vec<f32> = Vec::new();
    let dir = source.parent().unwrap();
    let copy = export(&source, &info, &plan, dir, &cancel, &mut |p| steps.push(p)).unwrap();
    let after = loudness(&copy, 0);
    assert!((after + 14.0).abs() <= 1.0, "the copy is at {after} LUFS");
    // The gain of the Mix (16 dB) on the other track too.
    let game = tone(&decode_track(&copy, 1), 220.0);
    assert!((0.18..=0.22).contains(&game), "220 Hz at {game}");
    assert_eq!(decode_errors(&copy), "");
    // The measure then the rendering: the progress never goes back.
    assert_eq!(steps.first(), Some(&0.0));
    assert_eq!(steps.last(), Some(&1.0));
    assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");

    // A loud clip is turned down, to a true peak of −1 dBTP at most: full
    // scale tones (−0.1 LUFS) end at −14 LUFS.
    let loud = tmp("loud").join(format!("{STEM}.mp4"));
    make_clip(
        &loud,
        &ClipSpec {
            seconds: 4,
            tracks: vec![("Mix", 1000.0)],
            peak: 0.98,
            ..ClipSpec::default()
        },
    );
    let info = analyze(&loud).unwrap();
    let mut state = raw(&info);
    state.normalize = true;
    let copy = run(&loud, &state).unwrap();
    let after = loudness(&copy, 0);
    assert!((after + 14.0).abs() <= 1.0, "the copy is at {after} LUFS");
}

/// Nothing to measure: no gain, and a copy all the same.
#[test]
fn a_silent_clip_normalised_exports_silence() {
    let source = tmp("silence").join(format!("{STEM}.mp4"));
    make_clip(
        &source,
        &ClipSpec {
            seconds: 3,
            tracks: vec![("Mix", 0.0), ("Jeu", 0.0), ("Micro", 0.0)],
            ..ClipSpec::default()
        },
    );
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);
    state.normalize = true;
    let plan = plan(&state, &info, &source);
    assert!(plan.normalize);
    let copy = run(&source, &state).unwrap();
    let probe = ffprobe(&copy);
    assert_eq!(probe.streams.len(), 1 + plan.audio.len());
    assert!((probe.duration_s - 3.0).abs() <= 0.05, "{probe:?}");
    for track in 0..plan.audio.len() {
        let samples = decode_track(&copy, track);
        assert!(samples.len() > 140_000, "{}", samples.len());
        assert!(samples.iter().all(|s| s.is_finite()));
        assert!(peak(&samples) < SILENT, "track {track}: {}", peak(&samples));
    }
    assert_eq!(decode_errors(&copy), "");

    // Nearly silent (−86 dBFS, under the −70 LUFS of the measure): left as
    // it is, not turned up by 20 dB.
    let faint = tmp("faint").join(format!("{STEM}.mp4"));
    make_clip(
        &faint,
        &ClipSpec {
            seconds: 3,
            tracks: vec![("Mix", 1000.0)],
            peak: 0.00005,
            ..ClipSpec::default()
        },
    );
    let info = analyze(&faint).unwrap();
    let mut state = raw(&info);
    state.normalize = true;
    let copy = run(&faint, &state).unwrap();
    let high = peak(&decode_track(&copy, 0));
    assert!(high < 0.0002, "the faint clip peaks at {high}");
}

/// A piece played faster or slower lasts less or more, at the same pitch.
#[test]
fn speed_keeps_the_pitch() {
    let source = tmp("speed").join(format!("{STEM}.mp4"));
    make_clip(
        &source,
        &ClipSpec {
            seconds: 4,
            tracks: vec![("Mix", 1000.0)],
            ..ClipSpec::default()
        },
    );
    let info = analyze(&source).unwrap();
    let speed = |start_ms, speed| PieceSpeed { start_ms, speed };

    // Twice as fast: half as long.
    let mut state = raw(&info);
    state.end_ms = 4_000;
    state.speeds = vec![speed(0, 2.0)];
    let (plan, copy) = run_sound(&source, &state);
    assert_eq!(plan.speeds, [2.0]);
    assert_eq!(plan.duration_ms, 2_000);
    let probe = ffprobe(&copy);
    assert!((probe.duration_s - 2.0).abs() <= 0.03, "{probe:?}");
    let samples = decode_track(&copy, 0);
    assert!(
        (samples.len() as i64 - 96_000).abs() <= 480,
        "{}",
        samples.len()
    );
    let middle = &samples[9_600..86_400];
    assert!((pitch(middle) - 1000.0).abs() <= 20.0, "{} Hz", pitch(middle));
    assert!((peak(middle) - 0.5).abs() <= 0.1, "peaks at {}", peak(middle));
    assert_eq!(decode_errors(&copy), "");

    // 2 s four times as fast, then 2 s four times as slow (both in two
    // steps of `atempo`): 0.5 s then 8 s.
    state.splits_ms = vec![2_000];
    state.speeds = vec![speed(0, 4.0), speed(2_000, 0.25)];
    let (plan, copy) = run_sound(&source, &state);
    assert_eq!(plan.speeds, [4.0, 0.25]);
    assert_eq!(plan.duration_ms, 8_500);
    let samples = decode_track(&copy, 0);
    assert!(
        (samples.len() as i64 - 408_000).abs() <= 480,
        "{}",
        samples.len()
    );
    for (from, to) in [(4_800, 19_200), (33_600, 398_400)] {
        let part = &samples[from..to];
        assert!((pitch(part) - 1000.0).abs() <= 20.0, "{} Hz", pitch(part));
        assert!((peak(part) - 0.5).abs() <= 0.1, "peaks at {}", peak(part));
    }

    // Speeds that are no power of two: 3 s three times as fast, then 1 s
    // at three quarters of its speed: 1 s then 1.333 s.
    state.splits_ms = vec![3_000];
    state.speeds = vec![speed(0, 3.0), speed(3_000, 0.75)];
    let (plan, copy) = run_sound(&source, &state);
    assert_eq!(plan.speeds, [3.0, 0.75]);
    assert_eq!(plan.duration_ms, 2_333);
    let probe = ffprobe(&copy);
    assert!((probe.duration_s - 2.333).abs() <= 0.03, "{probe:?}");
    let samples = decode_track(&copy, 0);
    assert!(
        (samples.len() as i64 - 112_000).abs() <= 480,
        "{}",
        samples.len()
    );
    for (from, to) in [(4_800, 43_200), (52_800, 107_200)] {
        let part = &samples[from..to];
        assert!((pitch(part) - 1000.0).abs() <= 20.0, "{} Hz", pitch(part));
        assert!((peak(part) - 0.5).abs() <= 0.1, "peaks at {}", peak(part));
    }
    assert_eq!(decode_errors(&copy), "");
}

/// `(type, codec, title, default)` of each stream of the file at `path`.
fn stream_rows(path: &Path) -> Vec<(String, String, String, bool)> {
    ffprobe(path)
        .streams
        .into_iter()
        .map(|s| (s.codec_type, s.codec_name, s.title, s.default))
        .collect()
}

#[test]
fn fast_export_to_mkv() {
    let source = clip("mkv");
    let dir = source.parent().unwrap();
    let info = analyze(&source).unwrap();
    let mut state = cuts(&info);
    let mp4 = run(&source, &state).unwrap();
    state.container = Container::Mkv;
    let plan = plan(&state, &info, &source);
    assert_eq!(plan.container, Container::Mkv);
    let copy = run(&source, &state).unwrap();

    assert_eq!(copy, source.with_file_name(format!("{STEM} (edited).mkv")));
    assert_eq!(
        files(dir),
        vec![
            format!("{STEM} (edited).mkv"),
            format!("{STEM} (edited).mp4"),
            format!("{STEM}.mp4")
        ]
    );
    let probe = ffprobe(&copy);
    assert!(probe.format_name.contains("matroska"), "{probe:?}");
    assert!(
        (probe.duration_s - 5.0).abs() <= 0.05,
        "duration {}",
        probe.duration_s
    );
    // The same streams as the MP4: the video of the source, then the tracks.
    let rows = stream_rows(&copy);
    assert_eq!(rows[1..], stream_rows(&mp4)[1..]);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[1], ("audio".into(), "aac".into(), "Mix".into(), true));
    let video = &probe.streams[0];
    assert_eq!(
        (video.codec_type.as_str(), video.codec_name.as_str()),
        ("video", "h264")
    );
    assert_eq!((video.width, video.height), (640, 360));
    assert!((video.avg_fps - 30.0).abs() <= 0.2, "fps {}", video.avg_fps);
    for stream in &probe.streams {
        assert!(stream.start_time_s.abs() <= 0.03, "{stream:?}");
    }
    assert_eq!(decode_errors(&copy), "");
    // The sound follows the cuts, as in the MP4.
    let game = decode_track(&copy, 1);
    assert!(
        (game.len() as i64 - 240_000).abs() <= 2_400,
        "{}",
        game.len()
    );
    let level = tone(&game[105_600..216_000], 220.0);
    assert!((0.4..=0.6).contains(&level), "220 Hz at {level}");

    // The number of a second copy is the one free with this extension.
    let second = run(&source, &state).unwrap();
    assert_eq!(
        second,
        source.with_file_name(format!("{STEM} (edited) (2).mkv"))
    );
    assert!(!dir.join(format!("{STEM} (edited) (2).mp4")).exists());
}

/// HEVC, which carries the `hvc1` tag of the MP4, is copied to Matroska too.
#[test]
fn a_hevc_clip_is_copied_to_mkv() {
    let source = tmp("hevc-mkv").join(format!("{STEM}.mp4"));
    make_clip(
        &source,
        &ClipSpec {
            codec: "libx265",
            seconds: 3,
            tracks: vec![("Mix", 440.0)],
            ..ClipSpec::default()
        },
    );
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);
    state.start_ms = 1_200;
    state.container = Container::Mkv;
    let copy = run(&source, &state).unwrap();
    assert_eq!(copy, source.with_file_name(format!("{STEM} (edited).mkv")));
    let probe = ffprobe(&copy);
    assert!(probe.format_name.contains("matroska"), "{probe:?}");
    assert_eq!(probe.streams[0].codec_name, "hevc");
    assert_eq!(probe.streams[1].codec_name, "aac");
    assert!(
        (probe.duration_s - 2.0).abs() <= 0.05,
        "duration {}",
        probe.duration_s
    );
    assert_eq!(decode_errors(&copy), "");
}

/// The MD5 of the packets of the video stream of `path`.
fn video_packets(path: &Path) -> String {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-c", "copy", "-f", "md5", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn an_original_copy_keeps_the_picture_and_one_track() {
    let source = clip("original-copy");
    let info = analyze(&source).unwrap();
    // The combined track counts, though it is not in `tracks`.
    assert_eq!(info.audio_streams, info.tracks.len() + 1);
    assert!(info.audio_streams > 1);
    let plan = clipper_edit::original_plan(&info, None, "copy")
        .unwrap()
        .unwrap();
    let dir = source.parent().unwrap();
    let copy = export(
        &source,
        &info,
        &plan,
        dir,
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(video_packets(&copy), video_packets(&source));
    assert_eq!(analyze(&copy).unwrap().audio_streams, 1);
    assert!(common::is_faststart(&copy));
}

#[test]
fn cancel_leaves_nothing() {
    let source = clip("cancel");
    let dir = source.parent().unwrap();
    let before = files(dir);
    let info = analyze(&source).unwrap();
    let plan = plan(&cuts(&info), &info, &source);
    let cancel = AtomicBool::new(false);
    let mut calls = 0;
    let result = export(&source, &info, &plan, dir, &cancel, &mut |_| {
        calls += 1;
        cancel.store(true, Ordering::SeqCst);
    });
    assert!(matches!(result, Err(EditError::Cancelled)), "{result:?}");
    assert_eq!(calls, 1, "the export went on after the cancellation");
    assert_eq!(files(dir), before);

    // Cancelled while the copy is being written (the last tenth).
    let cancel = AtomicBool::new(false);
    let result = export(&source, &info, &plan, dir, &cancel, &mut |p| {
        if p > 0.95 {
            cancel.store(true, Ordering::SeqCst);
        }
    });
    assert!(matches!(result, Err(EditError::Cancelled)), "{result:?}");
    assert_eq!(files(dir), before);

    // A source that is gone: an error, and nothing left.
    let cancel = AtomicBool::new(false);
    let gone = dir.join("gone.mp4");
    let result = export(&gone, &info, &plan, dir, &cancel, &mut |_| {});
    assert!(matches!(result, Err(EditError::Ffmpeg(_))), "{result:?}");
    assert_eq!(files(dir), before);
}

/// One second of a 440 Hz tone as AAC packets, with their stream.
fn tone_packets() -> (
    clipper_core::mux::StreamParams,
    Vec<clipper_core::replay::EncodedPacket>,
) {
    let mut encoder = AacEncoder::new(0, 192_000, 0).unwrap();
    let samples: Vec<f32> = (0..48_000)
        .flat_map(|n| {
            let v =
                (0.5 * (2.0 * std::f64::consts::PI * 440.0 * f64::from(n) / 48_000.0).sin()) as f32;
            [v, v]
        })
        .collect();
    let mut packets = encoder.push(&samples).unwrap();
    packets.extend(encoder.flush().unwrap());
    (encoder.stream_params("Mix", true), packets)
}

fn write_all(writer: &mut Writer, packets: &[clipper_core::replay::EncodedPacket]) {
    for p in packets {
        let mut packet = Packet::copy(&p.data);
        packet.set_pts(Some(p.pts));
        packet.set_dts(Some(p.dts));
        packet.set_duration(p.duration);
        packet.set_flags(codec::packet::Flags::KEY);
        writer.write(0, packet, Rational(1, 1_000_000)).unwrap();
    }
}

#[test]
fn a_dropped_writer_removes_its_part() {
    let dir = tmp("dropped");
    let path = dir.join(format!("{STEM} (edited).mp4"));
    let part = dir.join(format!("{STEM} (edited).mp4.part"));
    let (stream, packets) = tone_packets();
    for faststart in [false, true] {
        let mut writer = Writer::create(
            &path,
            std::slice::from_ref(&stream),
            Container::Mp4,
            faststart,
        )
        .unwrap();
        assert!(part.exists());
        write_all(&mut writer, &packets);
        // The name is reserved while the copy is written.
        let other = Writer::create(
            &path,
            std::slice::from_ref(&stream),
            Container::Mp4,
            faststart,
        )
        .unwrap();
        assert!(dir.join(format!("{STEM} (edited) (2).mp4.part")).exists());
        drop(other);
        drop(writer);
        assert_eq!(files(&dir), Vec::<String>::new());
    }
    // A stream the copy does not have.
    let mut writer =
        Writer::create(&path, std::slice::from_ref(&stream), Container::Mp4, false).unwrap();
    assert!(
        writer
            .write(1, Packet::empty(), Rational(1, 48_000))
            .is_err()
    );
    drop(writer);
    assert_eq!(files(&dir), Vec::<String>::new());
}

/// The library rescan deletes the `.part` files of the app that are older
/// than ten minutes: it must not be able to delete the one of an export
/// that is still running, however long it lasts.
#[test]
fn the_part_of_a_running_writer_cannot_be_deleted() {
    let dir = tmp("guarded");
    let path = dir.join(format!("{STEM} (vertical).mp4"));
    let part = dir.join(format!("{STEM} (vertical).mp4.part"));
    let (stream, packets) = tone_packets();
    for faststart in [false, true] {
        let mut writer = Writer::create(
            &path,
            std::slice::from_ref(&stream),
            Container::Mp4,
            faststart,
        )
        .unwrap();
        assert!(std::fs::remove_file(&part).is_err(), "deleted at creation");
        write_all(&mut writer, &packets);
        assert!(
            std::fs::remove_file(&part).is_err(),
            "deleted while written"
        );
        assert!(part.exists());
        let written = writer.finish().unwrap();
        assert_eq!(written, path);
        assert_eq!(files(&dir), vec![format!("{STEM} (vertical).mp4")]);
        assert_eq!(is_faststart(&written), faststart);
        let probe = ffprobe(&written);
        assert_eq!(probe.streams.len(), 1);
        assert_eq!(probe.streams[0].title, "Mix");
        assert!(
            (probe.duration_s - 1.0).abs() <= 0.03,
            "duration {}",
            probe.duration_s
        );
        std::fs::remove_file(&written).unwrap();
    }
}

/// A file that takes the name of the copy while it is written (the name was
/// free when the copy started) is not replaced: the copy takes the next name.
#[test]
fn a_finished_writer_never_replaces_a_file() {
    let dir = tmp("no-replace");
    let path = dir.join(format!("{STEM} (edited).mp4"));
    let (stream, packets) = tone_packets();
    for faststart in [false, true] {
        let mut writer = Writer::create(
            &path,
            std::slice::from_ref(&stream),
            Container::Mp4,
            faststart,
        )
        .unwrap();
        write_all(&mut writer, &packets);
        std::fs::write(&path, b"someone else's file").unwrap();
        let written = writer.finish().unwrap();
        assert_eq!(written, dir.join(format!("{STEM} (edited) (2).mp4")));
        assert_eq!(std::fs::read(&path).unwrap(), b"someone else's file");
        assert_eq!(
            files(&dir),
            vec![
                format!("{STEM} (edited) (2).mp4"),
                format!("{STEM} (edited).mp4")
            ]
        );
        assert_eq!(ffprobe(&written).streams.len(), 1);
        std::fs::remove_file(&written).unwrap();
        std::fs::remove_file(&path).unwrap();
    }
}

/// Timestamps `(pts, dts)` of the first video packet of the file at `path`,
/// in seconds.
fn first_video_packet(path: &Path) -> (f64, f64) {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0"])
        .args(["-read_intervals", "%+#1"])
        .args([
            "-show_entries",
            "packet=pts_time,dts_time",
            "-of",
            "csv=p=0",
        ])
        .arg(path)
        .output()
        .expect("failed to run ffprobe (is it on PATH?)");
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    let mut times = text
        .trim()
        .split(',')
        .map(|t| t.trim().parse::<f64>().unwrap());
    (times.next().unwrap(), times.next().unwrap())
}

/// A video time base finer than the µs: the keyframe at 2/3 s has a
/// timestamp (6 666 667 ticks of 100 ns) that is not the time of the plan
/// (666 667 µs) in that time base (6 666 670). The copy still starts at 0,
/// with its sound.
#[test]
fn a_fine_time_base_starts_the_copy_at_zero() {
    let dir = tmp("fine");
    let coarse = dir.join("coarse.mp4");
    make_clip(
        &coarse,
        &ClipSpec {
            fps: 3,
            keyint: 2,
            seconds: 4,
            tracks: vec![("Mix", 440.0)],
            ..ClipSpec::default()
        },
    );
    let source = dir.join(format!("{STEM}.mp4"));
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(&coarse)
        .args(["-map", "0", "-c", "copy", "-video_track_timescale"])
        .arg("10000000")
        .arg(&source)
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(out.status.success());
    std::fs::remove_file(&coarse).unwrap();

    let info = analyze(&source).unwrap();
    assert!(info.keyframes_us.contains(&666_667), "{info:?}");
    let mut state = raw(&info);
    state.start_ms = 700;
    let plan = plan(&state, &info, &source);
    assert_eq!(plan.segments_us[0].0, 666_667);
    let copy = run(&source, &state).unwrap();
    assert_eq!(first_video_packet(&copy), (0.0, 0.0));
    let probe = ffprobe(&copy);
    for stream in &probe.streams {
        assert!(stream.start_time_s.abs() <= 0.03, "{stream:?}");
    }
    assert_eq!(decode_errors(&copy), "");
}
