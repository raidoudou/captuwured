//! Precise export (pictures decoded, filtered and re-encoded by AMF) and the
//! preview proxy. Every test here encodes: they need an AMD GPU.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use clipper_edit::{
    Container, EditError, EditState, ExportPlan, Format, FormatKind, FrameKey, PieceSpeed, Preset,
    Quality, Rect, SourceInfo, SourceStamp, analyze, builtin_preset, builtin_presets, export,
    make_proxy, plan_export,
};
use common::{ClipSpec, ffprobe, is_faststart, make_clip, tmp};

/// Name of the test clips: one the app gives.
const STEM: &str = "Jeu 2026-12-12 21-14-03";

/// The 8 s test clip, made once: 1280×720, 30 fps, libx264, one keyframe per
/// second, the five tracks of a recording.
fn master() -> &'static Path {
    static CLIP: OnceLock<PathBuf> = OnceLock::new();
    CLIP.get_or_init(|| {
        let path = tmp("precise-master").join("clip.mp4");
        make_clip(
            &path,
            &ClipSpec {
                width: 1280,
                height: 720,
                ..ClipSpec::default()
            },
        );
        path
    })
}

/// The ultrawide HEVC test clip, made once: 3440×1440, 30 fps, 2 s, libx265,
/// a Mix alone.
fn wide_master() -> &'static Path {
    static CLIP: OnceLock<PathBuf> = OnceLock::new();
    CLIP.get_or_init(|| {
        let path = tmp("precise-wide-master").join("clip.mp4");
        make_clip(
            &path,
            &ClipSpec {
                width: 3440,
                height: 1440,
                seconds: 2,
                codec: "libx265",
                tracks: vec![("Mix", 440.0)],
                ..ClipSpec::default()
            },
        );
        path
    })
}

/// A copy of `master`, alone in a new folder.
fn clip_of(master: &Path, name: &str) -> PathBuf {
    let path = tmp(name).join(format!("{STEM}.mp4"));
    std::fs::copy(master, &path).unwrap();
    path
}

fn clip(name: &str) -> PathBuf {
    clip_of(master(), name)
}

/// The raw edit of the clip described by `info`.
fn raw(info: &SourceInfo) -> EditState {
    EditState::new(
        SourceStamp {
            bytes: 0,
            mtime_ms: 0,
            duration_ms: (info.duration_us / 1000) as u64,
        },
        !info.tracks.is_empty(),
    )
}

/// The edit of the tests: starts at 1 400 ms, the piece from 3 000 to
/// 5 200 ms removed, ends at 8 000 ms: 4.4 s, 132 pictures at 30 fps.
fn cuts(info: &SourceInfo) -> EditState {
    let mut state = raw(info);
    state.start_ms = 1_400;
    state.end_ms = state.end_ms.min(8_000);
    state.splits_ms = vec![3_000, 5_200];
    state.removed_ms = vec![3_000];
    state.quality = Quality::Precise;
    state
}

fn plan(state: &EditState, info: &SourceInfo, source: &Path) -> ExportPlan {
    let stem = source.file_stem().unwrap().to_str().unwrap();
    let plan = plan_export(
        state,
        info,
        &builtin_preset(state.format.kind()),
        stem,
        "edited",
    )
    .unwrap();
    assert_eq!(plan.quality, Quality::Precise);
    plan
}

/// Exports `state` of the clip at `source` into its folder, and says how
/// long it took as `what`.
fn run(source: &Path, state: &EditState, what: &str) -> PathBuf {
    let info = analyze(source).unwrap();
    let plan = plan(state, &info, source);
    let cancel = AtomicBool::new(false);
    let mut steps: Vec<f32> = Vec::new();
    let started = Instant::now();
    let copy = export(
        source,
        &info,
        &plan,
        source.parent().unwrap(),
        &cancel,
        &mut |p| steps.push(p),
    )
    .unwrap();
    eprintln!("{what}: {:?}", started.elapsed());
    // Progress goes from 0 to 1 and never back.
    assert!(steps.len() > 10, "{} steps", steps.len());
    assert_eq!(steps.first(), Some(&0.0));
    assert_eq!(steps.last(), Some(&1.0));
    assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");
    copy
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

/// Number of pictures of the video of the file at `path`, decoded.
fn count_frames(path: &Path) -> u32 {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-count_frames"])
        .args(["-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .expect("failed to run ffprobe (is it on PATH?)");
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .trim_end_matches(',')
        .parse()
        .expect("a number of pictures")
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

/// The colour tags of the video of the file at `path`: range, matrix.
fn colours(path: &Path) -> String {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=pix_fmt,color_range,color_space"])
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()
        .expect("failed to run ffprobe (is it on PATH?)");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Checks the shape of a vertical copy of the 8 s clip.
fn assert_vertical(source: &Path, copy: &Path) {
    assert_eq!(
        copy,
        source.with_file_name(format!("{STEM} (vertical).mp4"))
    );
    assert_eq!(
        files(source.parent().unwrap()),
        vec![format!("{STEM} (vertical).mp4"), format!("{STEM}.mp4")]
    );
    let probe = ffprobe(copy);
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
        [("video", "h264", "", true), ("audio", "aac", "Mix", true)]
    );
    let video = &probe.streams[0];
    assert_eq!((video.width, video.height), (1080, 1920));
    assert!((video.avg_fps - 30.0).abs() <= 0.2, "fps {}", video.avg_fps);
    assert!(is_faststart(copy), "moov is not before mdat");
    assert!(
        (probe.duration_s - 8.0).abs() <= 0.05,
        "duration {}",
        probe.duration_s
    );
    for stream in &probe.streams {
        assert!(stream.start_time_s.abs() <= 0.03, "{stream:?}");
        assert!((stream.duration_s - 8.0).abs() <= 0.05, "{stream:?}");
    }
    assert_eq!(count_frames(copy), 240);
    assert_eq!(colours(copy), "yuv420p,tv,bt709");
    assert_eq!(decode_errors(copy), "");
    // 10 Mbit/s asked at 30 fps: the copy is in that order of size.
    assert!(
        (2_000_000..=16_000_000).contains(&video.bit_rate),
        "video bitrate {}",
        video.bit_rate
    );
}

#[test]
#[ignore = "needs AMD GPU"]
fn vertical_crop_is_1080x1920_h264_one_track_faststart() {
    let source = clip("vertical-crop");
    let info = analyze(&source).unwrap();
    assert_eq!(info.tracks.len(), 4);
    let mut state = raw(&info);
    state.format = Format::VerticalCrop { center_x: 0.5 };
    let copy = run(&source, &state, "vertical crop of the 8 s 1280x720 clip");
    assert_vertical(&source, &copy);
}

/// The mean brightness of each picture of the file at `path`.
fn brightness(path: &Path) -> Vec<f64> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-vf",
            "signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-",
        ])
        .args(["-an", "-f", "null", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix("lavfi.signalstats.YAVG="))
        .map(|value| value.parse().unwrap())
        .collect()
}

#[test]
#[ignore = "needs AMD GPU"]
fn a_moving_frame_slides_then_jumps_with_the_cut() {
    // Black on the left half, white on the right one, 4 s.
    let source = tmp("moving-frame").join(format!("{STEM}.mp4"));
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("color=black:s=1280x720:r=30:d=4,drawbox=x=640:w=640:h=720:c=white:t=fill")
        .args([
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "30", "-bf", "0",
        ])
        .arg(&source)
        .status()
        .unwrap();
    assert!(made.success());
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);
    state.format = Format::VerticalCrop { center_x: 0.5 };
    // Slides to the right during the first second; the cut takes out its way
    // back, which must not be seen.
    state.frame_keys = [(0, 0.0), (1_000, 1.0), (2_010, 1.0), (2_990, 0.0)]
        .into_iter()
        .map(|(at_ms, center_x)| FrameKey { at_ms, center_x })
        .collect();
    state.splits_ms = vec![2_005, 3_000];
    state.removed_ms = vec![2_005];
    let copy = run(&source, &state, "a moving frame");
    let seen = brightness(&copy);
    assert!((90..=92).contains(&seen.len()), "{}", seen.len());
    assert!(seen[0] < 25.0 && seen[30] > 225.0, "{seen:?}");
    // In between: gently, one way.
    assert!((100.0..160.0).contains(&seen[15]), "{}", seen[15]);
    assert!(
        seen[..31].windows(2).all(|w| w[1] >= w[0] - 1.0),
        "{seen:?}"
    );
    // Then white up to the cut, black from it: no picture in between.
    let jump = seen.iter().rposition(|&y| y > 225.0).unwrap();
    assert!((59..=61).contains(&jump), "{jump}");
    assert!(seen[31..=jump].iter().all(|&y| y > 225.0), "{seen:?}");
    assert!(seen[jump + 1..].iter().all(|&y| y < 25.0), "{seen:?}");
}

#[test]
#[ignore = "needs AMD GPU"]
fn vertical_blur_has_the_same_shape() {
    let source = clip("vertical-blur");
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);
    state.format = Format::VerticalBlur;
    let copy = run(&source, &state, "vertical blur of the 8 s 1280x720 clip");
    assert_vertical(&source, &copy);
}

#[test]
#[ignore = "needs AMD GPU"]
fn precise_cuts_are_frame_accurate() {
    let source = clip("precise-cuts");
    let info = analyze(&source).unwrap();
    let state = cuts(&info);
    let plan = plan(&state, &info, &source);
    assert_eq!(
        plan.segments_us,
        vec![(1_400_000, 3_000_000), (5_200_000, 8_000_000)]
    );
    let copy = run(&source, &state, "precise export of the 8 s 1280x720 clip");
    assert_eq!(copy, source.with_file_name(format!("{STEM} (edited).mp4")));
    assert_eq!(
        files(source.parent().unwrap()),
        vec![format!("{STEM} (edited).mp4"), format!("{STEM}.mp4")]
    );

    let frame = 1.0 / 30.0;
    let probe = ffprobe(&copy);
    assert!(
        (probe.duration_s - 4.4).abs() <= frame + 0.001,
        "duration {}",
        probe.duration_s
    );
    assert_eq!(count_frames(&copy), 132);
    let video = &probe.streams[0];
    assert_eq!(video.codec_name, "h264");
    assert_eq!((video.width, video.height), (1280, 720));
    assert!((video.avg_fps - 30.0).abs() <= 0.2, "fps {}", video.avg_fps);
    assert!(
        (video.duration_s - 4.4).abs() <= frame + 0.001,
        "video lasts {}",
        video.duration_s
    );
    // The same tracks as the fast export, each as long as the pictures.
    let titles: Vec<&str> = probe.streams[1..]
        .iter()
        .map(|s| s.title.as_str())
        .collect();
    assert_eq!(titles, ["Mix", "Game", "Voice", "Mic"]);
    for stream in &probe.streams {
        assert!(stream.start_time_s.abs() <= 0.03, "{stream:?}");
        assert!((stream.duration_s - 4.4).abs() <= 0.05, "{stream:?}");
    }
    // Re-encoded: one keyframe per second of the copy, whatever the source
    // had there, and no B-frames.
    let copied = analyze(&copy).unwrap();
    assert_eq!(
        copied.keyframes_us,
        vec![0, 1_000_000, 2_000_000, 3_000_000, 4_000_000]
    );
    assert!(!copied.has_b_frames);
    assert!(!is_faststart(&copy));
    assert_eq!(colours(&copy), "yuv420p,tv,bt709");
    assert_eq!(decode_errors(&copy), "");
}

/// The pictures of a copy follow the speed of each piece: dropped in a
/// faster one, repeated in a slower one, one in every slot of the copy.
/// (The pitch of the sound is checked without pictures, in `export_fast.rs`.)
#[test]
#[ignore = "needs AMD GPU"]
fn precise_speed_is_frame_accurate() {
    let frame = 1.0 / 30.0;
    // A piece of 4 s at twice the speed: 2 s, 60 pictures.
    let source = clip("precise-speed");
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);
    state.start_ms = 1_000;
    state.end_ms = 5_000;
    state.quality = Quality::Precise;
    state.speeds = vec![PieceSpeed {
        start_ms: 1_000,
        speed: 2.0,
    }];
    let plan1 = plan(&state, &info, &source);
    assert_eq!(plan1.segments_us, vec![(1_000_000, 5_000_000)]);
    assert_eq!(plan1.speeds, [2.0]);
    assert_eq!(plan1.duration_ms, 2_000);
    let copy = run(&source, &state, "4 s of the 8 s clip at twice the speed");
    let probe = ffprobe(&copy);
    let video = &probe.streams[0];
    assert_eq!(video.codec_type, "video");
    assert!(video.start_time_s.abs() <= 0.03, "{video:?}");
    assert!(
        (video.duration_s - 2.0).abs() <= frame + 0.001,
        "video lasts {}",
        video.duration_s
    );
    assert!((video.avg_fps - 30.0).abs() <= 0.2, "fps {}", video.avg_fps);
    let pictures = count_frames(&copy);
    assert!((59..=61).contains(&pictures), "{pictures} pictures");
    assert_eq!(decode_errors(&copy), "");

    // 2 s at twice the speed, 1 s at a quarter of it, 1 s removed, 1 s as
    // it is: 1 s + 4 s + 1 s, a picture in every slot.
    let source = clip("precise-speeds");
    let mut state = raw(&info);
    state.start_ms = 1_000;
    state.end_ms = 6_000;
    state.splits_ms = vec![3_000, 4_000, 5_000];
    state.removed_ms = vec![4_000];
    state.quality = Quality::Precise;
    state.speeds = vec![
        PieceSpeed {
            start_ms: 1_000,
            speed: 2.0,
        },
        PieceSpeed {
            start_ms: 3_000,
            speed: 0.25,
        },
    ];
    let plan2 = plan(&state, &info, &source);
    assert_eq!(plan2.speeds, [2.0, 0.25, 1.0]);
    assert_eq!(plan2.duration_ms, 6_000);
    let copy = run(&source, &state, "pieces of the 8 s clip at three speeds");
    let probe = ffprobe(&copy);
    let video = &probe.streams[0];
    assert!(
        (video.duration_s - 6.0).abs() <= frame + 0.001,
        "video lasts {}",
        video.duration_s
    );
    assert!((video.avg_fps - 30.0).abs() <= 0.2, "fps {}", video.avg_fps);
    let pictures = count_frames(&copy);
    assert!((179..=181).contains(&pictures), "{pictures} pictures");
    assert_eq!(decode_errors(&copy), "");
    // The sound of each piece has its speed too: every track lasts as long
    // as the pictures.
    assert!(probe.streams.len() > 1);
    for stream in &probe.streams[1..] {
        assert!(
            (stream.duration_s - 6.0).abs() <= 0.05,
            "{} lasts {}",
            stream.title,
            stream.duration_s
        );
    }
}

#[test]
#[ignore = "needs AMD GPU"]
fn a_precise_export_to_mkv_is_a_matroska_file() {
    let source = clip("precise-mkv");
    let info = analyze(&source).unwrap();
    let mut state = cuts(&info);
    state.container = Container::Mkv;
    let plan = plan(&state, &info, &source);
    assert_eq!(plan.container, Container::Mkv);
    assert_eq!(plan.duration_ms, 4_400);
    let copy = run(&source, &state, "precise export to MKV of the 8 s clip");
    assert_eq!(copy, source.with_file_name(format!("{STEM} (edited).mkv")));
    assert_eq!(
        files(source.parent().unwrap()),
        vec![format!("{STEM} (edited).mkv"), format!("{STEM}.mp4")]
    );
    // A Matroska file: its EBML header, and what `ffprobe` says of it.
    let bytes = std::fs::read(&copy).unwrap();
    assert!(
        bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]),
        "no EBML header"
    );
    let probe = ffprobe(&copy);
    assert!(probe.format_name.contains("matroska"), "{probe:?}");

    // The pictures re-encoded at the size and the rate of the clip, then
    // its tracks.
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
            ("video", "h264", "", true),
            ("audio", "aac", "Mix", true),
            ("audio", "aac", "Game", false),
            ("audio", "aac", "Voice", false),
            ("audio", "aac", "Mic", false),
        ]
    );
    let video = &probe.streams[0];
    assert_eq!((video.width, video.height), (1280, 720));
    assert!((video.avg_fps - 30.0).abs() <= 0.2, "fps {}", video.avg_fps);

    // 4.4 s, 132 pictures: the cuts are those of the MP4.
    let frame = 1.0 / 30.0;
    assert!(
        (probe.duration_s - 4.4).abs() <= frame + 0.001,
        "duration {}",
        probe.duration_s
    );
    for stream in &probe.streams {
        assert!(stream.start_time_s.abs() <= 0.03, "{stream:?}");
    }
    assert_eq!(count_frames(&copy), 132);
    // One keyframe per second of the copy, as in an MP4.
    assert_eq!(keyframes_ms(&copy), [0, 1_000, 2_000, 3_000, 4_000]);
    // (Not read back by `analyze`: the FFmpeg of the app writes Matroska
    // files, and reads none.)
    assert_eq!(colours(&copy), "yuv420p,tv,bt709");
    assert_eq!(decode_errors(&copy), "");
}

#[test]
#[ignore = "needs AMD GPU"]
fn original_crop_keeps_the_crop_size() {
    let source = clip("crop");
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);
    state.format = Format::Original {
        crop: Some(Rect {
            x: 100,
            y: 50,
            w: 640,
            h: 360,
        }),
    };
    let copy = run(&source, &state, "cropped export of the 8 s 1280x720 clip");
    assert_eq!(copy, source.with_file_name(format!("{STEM} (edited).mp4")));
    let probe = ffprobe(&copy);
    let video = &probe.streams[0];
    assert_eq!(video.codec_name, "h264");
    assert_eq!((video.width, video.height), (640, 360));
    assert_eq!(count_frames(&copy), 240);
    assert_eq!(probe.streams.len(), 5);
    assert_eq!(decode_errors(&copy), "");
}

#[test]
#[ignore = "needs AMD GPU"]
fn an_hevc_source_exports_in_hevc() {
    let source = clip_of(wide_master(), "hevc");
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);
    state.format = Format::Original {
        crop: Some(Rect {
            x: 440,
            y: 0,
            w: 2560,
            h: 1440,
        }),
    };
    let copy = run(
        &source,
        &state,
        "cropped export of the 2 s 3440x1440 HEVC clip",
    );
    let probe = ffprobe(&copy);
    let video = &probe.streams[0];
    assert_eq!(video.codec_name, "hevc");
    // The tag Apple players and most browsers require.
    assert_eq!(video.codec_tag_string, "hvc1");
    assert_eq!((video.width, video.height), (2560, 1440));
    assert_eq!(count_frames(&copy), 60);
    assert!(
        (probe.duration_s - 2.0).abs() <= 0.05,
        "duration {}",
        probe.duration_s
    );
    assert_eq!(decode_errors(&copy), "");
}

#[test]
#[ignore = "needs AMD GPU"]
fn the_proxy_is_1280_wide_h264_without_audio() {
    let source = clip_of(wide_master(), "proxy");
    let info = analyze(&source).unwrap();
    let dir = tmp("proxy-out");
    let out = dir.join("proxy.mp4");
    let cancel = AtomicBool::new(false);
    let mut steps: Vec<f32> = Vec::new();
    let started = Instant::now();
    make_proxy(&source, &info, &out, &cancel, &mut |p| steps.push(p)).unwrap();
    eprintln!(
        "proxy of the 2 s 3440x1440 HEVC clip: {:?}",
        started.elapsed()
    );
    assert_eq!(files(&dir), vec!["proxy.mp4".to_string()]);
    assert_eq!(steps.first(), Some(&0.0));
    assert_eq!(steps.last(), Some(&1.0));
    assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");

    let probe = ffprobe(&out);
    assert_eq!(probe.streams.len(), 1, "{probe:?}");
    let video = &probe.streams[0];
    assert_eq!(
        (video.codec_type.as_str(), video.codec_name.as_str()),
        ("video", "h264")
    );
    assert_eq!((video.width, video.height), (1280, 536));
    assert!((video.avg_fps - 30.0).abs() <= 0.2, "fps {}", video.avg_fps);
    assert!(is_faststart(&out), "moov is not before mdat");
    // The times of the proxy are those of the clip.
    assert!(video.start_time_s.abs() <= 0.001, "{video:?}");
    assert!(
        (probe.duration_s - 2.0).abs() <= 0.05,
        "duration {}",
        probe.duration_s
    );
    assert_eq!(count_frames(&out), 60);
    assert_eq!(decode_errors(&out), "");

    // Asked again: the proxy is replaced, nothing else appears.
    make_proxy(&source, &info, &out, &cancel, &mut |_| {}).unwrap();
    assert_eq!(files(&dir), vec!["proxy.mp4".to_string()]);

    // Cancelled while it is written: no file.
    let cancel = AtomicBool::new(false);
    let result = make_proxy(&source, &info, &out, &cancel, &mut |p| {
        if p > 0.5 {
            cancel.store(true, Ordering::SeqCst);
        }
    });
    assert!(matches!(result, Err(EditError::Cancelled)), "{result:?}");
    assert_eq!(files(&dir), Vec::<String>::new());

    // A source that is gone: an error, and nothing left.
    let cancel = AtomicBool::new(false);
    let gone = dir.join("gone.mp4");
    let result = make_proxy(&gone, &info, &out, &cancel, &mut |_| {});
    assert!(matches!(result, Err(EditError::Ffmpeg(_))), "{result:?}");
    assert_eq!(files(&dir), Vec::<String>::new());
}

#[test]
#[ignore = "needs AMD GPU"]
fn cancel_stops_a_precise_export() {
    let source = clip("cancel-precise");
    let dir = source.parent().unwrap();
    let before = files(dir);
    let info = analyze(&source).unwrap();
    let mut state = cuts(&info);
    state.format = Format::VerticalBlur;
    assert_eq!(state.format.kind(), FormatKind::VerticalBlur);
    let plan = plan(&state, &info, &source);

    // Cancelled at once.
    let cancel = AtomicBool::new(false);
    let mut calls = 0;
    let result = export(&source, &info, &plan, dir, &cancel, &mut |_| {
        calls += 1;
        cancel.store(true, Ordering::SeqCst);
    });
    assert!(matches!(result, Err(EditError::Cancelled)), "{result:?}");
    assert_eq!(calls, 1, "the export went on after the cancellation");
    assert_eq!(files(dir), before);

    // Cancelled while the pictures are encoded and the copy written.
    let cancel = AtomicBool::new(false);
    let mut after = 0;
    let result = export(&source, &info, &plan, dir, &cancel, &mut |p| {
        if cancel.load(Ordering::SeqCst) {
            after += 1;
        }
        if p > 0.5 {
            cancel.store(true, Ordering::SeqCst);
        }
    });
    assert!(matches!(result, Err(EditError::Cancelled)), "{result:?}");
    // At most the pictures already inside the encoder are still reported.
    assert!(after <= 1, "{after} steps after the cancellation");
    assert_eq!(files(dir), before);

    // A source that is gone: an error, and nothing left.
    let cancel = AtomicBool::new(false);
    let gone = dir.join("gone.mp4");
    let result = export(&gone, &info, &plan, dir, &cancel, &mut |_| {});
    assert!(matches!(result, Err(EditError::Ffmpeg(_))), "{result:?}");
    assert_eq!(files(dir), before);
}

/// Where the keyframes of the video of the file at `path` are, in ms.
fn keyframes_ms(path: &Path) -> Vec<i64> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-skip_frame",
            "nokey",
        ])
        .args(["-show_entries", "frame=pts_time", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .expect("failed to run ffprobe (is it on PATH?)");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| line.trim().trim_end_matches(',').parse::<f64>().ok())
        .map(|seconds| (seconds * 1000.0).round() as i64)
        .collect()
}

/// The mean of the luma of each picture of the video of the file at `path`,
/// full range (black is 0).
fn picture_lumas(path: &Path) -> Vec<f64> {
    const SIDE: usize = 32;
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args([
            "-vf",
            &format!("scale={SIDE}:{SIDE}:flags=area,format=gray"),
        ])
        .args(["-f", "rawvideo", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
        .as_chunks::<{ SIDE * SIDE }>()
        .0
        .iter()
        .map(|picture| picture.iter().map(|&y| f64::from(y)).sum::<f64>() / (SIDE * SIDE) as f64)
        .collect()
}

/// The first track of the file at `path`, as mono samples at 48 kHz.
fn first_track(path: &Path) -> Vec<f32> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", "0:a:0", "-af", "pan=mono|c0=0.5*c0+0.5*c1"])
        .args(["-f", "f32le", "-ar", "48000", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

/// In an MP4, the pictures and the sound fade together: from black and
/// silence over the first half second, to black and silence over the last
/// second, each at the same share of its level picture after picture.
#[test]
#[ignore = "needs AMD GPU"]
fn the_pictures_and_the_sound_fade_together() {
    let plain_source = clip("precise-fades-plain");
    let info = analyze(&plain_source).unwrap();
    let plain = run(
        &plain_source,
        &cuts(&info),
        "precise export of the 8 s clip",
    );
    let source = clip("precise-fades");
    let mut state = cuts(&info);
    state.fade_in_ms = 500;
    state.fade_out_ms = 1_000;
    let plan = plan(&state, &info, &source);
    assert_eq!((plan.fade_in_ms, plan.fade_out_ms), (500, 1_000));
    let faded = run(&source, &state, "precise export with fades of the 8 s clip");
    assert_eq!(decode_errors(&faded), "");

    // 132 pictures of 1 600 samples each.
    const PICTURE: usize = 1_600;
    let (lumas, plain_lumas) = (picture_lumas(&faded), picture_lumas(&plain));
    assert_eq!((lumas.len(), plain_lumas.len()), (132, 132));
    let (sound, plain_sound) = (first_track(&faded), first_track(&plain));
    assert!(sound.len() >= 131 * PICTURE && plain_sound.len() >= 131 * PICTURE);
    let peak = |samples: &[f32]| samples.iter().fold(0f32, |peak, s| peak.max(s.abs()));
    // What is left of the picture `i`, and of the sound while it is shown
    // (its middle: the level moves within a picture), 0 to 1. (`gray` is
    // full range: black is 0.)
    let picture = |i: usize| lumas[i] / plain_lumas[i];
    let heard = |i: usize| {
        let middle = i * PICTURE + PICTURE / 4..i * PICTURE + 3 * PICTURE / 4;
        f64::from(peak(&sound[middle.clone()])) / f64::from(peak(&plain_sound[middle]))
    };
    for i in [0, 131] {
        assert!(picture(i).abs() <= 0.03, "picture {i} at {}", picture(i));
        assert!(heard(i) <= 0.01, "the sound of picture {i} at {}", heard(i));
    }
    // Whole between the fades: from the picture 15 to the picture 101.
    for i in [15, 16, 60, 100, 101] {
        assert!(
            (picture(i) - 1.0).abs() <= 0.03,
            "picture {i} at {}",
            picture(i)
        );
        assert!(
            (heard(i) - 1.0).abs() <= 0.05,
            "the sound of picture {i} at {}",
            heard(i)
        );
    }
    // Within the fades, the same share of both, and each picture further
    // than the one before.
    let fading: Vec<usize> = (1..15).chain(102..131).collect();
    for &i in &fading {
        let (seen, heard) = (picture(i), heard(i));
        assert!(
            (seen - heard).abs() <= 0.04,
            "picture {i}: {seen} of the picture, {heard} of the sound"
        );
        assert!(seen > 0.0 && seen < 1.0, "picture {i} at {seen}");
    }
    for pair in fading.windows(2).filter(|pair| pair[1] == pair[0] + 1) {
        let (a, b) = (pair[0], pair[1]);
        let rising = a < 15;
        assert_eq!(picture(b) > picture(a), rising, "pictures {a} and {b}");
        assert_eq!(
            heard(b) > heard(a),
            rising,
            "the sound of pictures {a} and {b}"
        );
    }
}

/// A copy with a size limit really is under it, with smaller and slower
/// pictures when the limit leaves little: the built-in preset for Discord,
/// under 1 MiB.
#[test]
#[ignore = "needs AMD GPU"]
fn a_copy_with_a_size_limit_is_under_it() {
    const LIMIT: u64 = 1024 * 1024;
    let discord = |kind| Preset {
        max_size_mb: Some(1),
        ..builtin_presets()
            .into_iter()
            .find(|preset| preset.format == kind && preset.max_size_mb.is_some())
            .unwrap()
    };
    let sized = |source: &Path, state: &EditState| {
        let info = analyze(source).unwrap();
        let stem = source.file_stem().unwrap().to_str().unwrap();
        let preset = discord(state.format.kind());
        let plan = plan_export(state, &info, &preset, stem, "edited").unwrap();
        assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
        let cancel = AtomicBool::new(false);
        let dir = source.parent().unwrap();
        let mut steps: Vec<f32> = Vec::new();
        let copy = export(source, &info, &plan, dir, &cancel, &mut |p| steps.push(p)).unwrap();
        // Made again or not, the progress never goes back, and the copy is
        // alone with its clip.
        assert_eq!(steps.last(), Some(&1.0));
        assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");
        assert_eq!(files(dir).len(), 2, "{:?}", files(dir));
        let bytes = std::fs::metadata(&copy).unwrap().len();
        eprintln!(
            "{}×{} at {} bit/s for {} ms: {bytes} bytes",
            plan.width, plan.height, plan.video_bitrate_bps, plan.duration_ms
        );
        assert!(bytes <= LIMIT, "{bytes} bytes");
        // Not far under either: the room is used.
        assert!(bytes >= LIMIT / 2, "{bytes} bytes");
        assert_eq!(decode_errors(&copy), "");
        (plan, copy)
    };

    // 2 s of 3440 × 1440 in HEVC: 3.86 Mbit/s, 1080 high, in H.264.
    let source = clip_of(wide_master(), "precise-sized-wide");
    let info = analyze(&source).unwrap();
    let (plan, copy) = sized(&source, &raw(&info));
    assert_eq!((plan.width, plan.height), (2580, 1080));
    let probe = ffprobe(&copy);
    let video = &probe.streams[0];
    assert_eq!(video.codec_name, "h264");
    assert_eq!((video.width, video.height), (2580, 1080));
    assert_eq!(count_frames(&copy), 60);
    assert_eq!(probe.streams.len(), 2);

    // 8 s of 1280 × 720 at 60 pictures per second, vertical: 868 kbit/s
    // would be too little; 6 s of it: 1.2 Mbit/s, 720 × 1280 at 30 pictures
    // per second.
    let source = tmp("precise-sized-60").join(format!("{STEM}.mp4"));
    make_clip(
        &source,
        &ClipSpec {
            width: 1280,
            height: 720,
            fps: 60,
            keyint: 60,
            tracks: vec![("Mix", 440.0)],
            ..ClipSpec::default()
        },
    );
    let info = analyze(&source).unwrap();
    let mut state = raw(&info);
    state.end_ms = 6_000;
    state.format = Format::VerticalBlur;
    let (plan, copy) = sized(&source, &state);
    assert_eq!((plan.width, plan.height), (720, 1280));
    let probe = ffprobe(&copy);
    let video = &probe.streams[0];
    assert_eq!((video.width, video.height), (720, 1280));
    assert!((video.avg_fps - 30.0).abs() <= 0.2, "fps {}", video.avg_fps);
    assert_eq!(count_frames(&copy), 180);
    assert!((probe.duration_s - 6.0).abs() <= 0.05, "{probe:?}");
}

/// The first picture of the video of the file at `path`, as RGB samples.
fn first_picture_rgb(path: &Path) -> Vec<u8> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

/// An overlay layer drawn by the page, exported: an opaque red square on the
/// top-left quarter of a 1280×720 copy lands there, and nowhere else. The
/// copy has a black and white look: the red is the layer's, drawn after it.
#[test]
#[ignore = "needs AMD GPU"]
fn an_overlay_lands_where_placed() {
    let source = clip("overlay");
    let dir = source.parent().unwrap();
    let info = analyze(&source).unwrap();
    let mut state = cuts(&info);
    state.look.saturation = -1.0;
    let mut plan = plan(&state, &info, &source);
    assert_eq!((plan.width, plan.height), (1280, 720));
    // The layer: transparent, a red square over its top-left quarter.
    let layer = dir.join("overlay.png");
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("color=c=red:s=640x360,format=rgba,pad=1280:720:0:0:color=0x00000000")
        .args(["-frames:v", "1", "-pix_fmt", "rgba"])
        .arg(&layer)
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    plan.overlay = Some(layer.clone());
    let cancel = AtomicBool::new(false);
    let copy = export(&source, &info, &plan, dir, &cancel, &mut |_| {}).unwrap();
    std::fs::remove_file(&layer).unwrap();
    let probe = ffprobe(&copy);
    assert_eq!(
        (probe.streams[0].width, probe.streams[0].height),
        (1280, 720)
    );
    assert_eq!(count_frames(&copy), 132);
    assert_eq!(decode_errors(&copy), "");

    let rgb = first_picture_rgb(&copy);
    assert_eq!(rgb.len(), 1280 * 720 * 3);
    let red = |x: usize, y: usize| {
        let [r, g, b] = rgb[(y * 1280 + x) * 3..][..3] else {
            unreachable!()
        };
        i32::from(r) - i32::from(g.max(b)) > 120
    };
    let mut misplaced = Vec::new();
    for y in (4..720).step_by(8) {
        for x in (4..1280).step_by(8) {
            // Away from the edge of the square (the chroma is shared by
            // 2×2 pixels, and the encoder blurs it a little).
            let inside = x < 632 && y < 352;
            let outside = x > 648 || y > 368;
            if (inside && !red(x, y)) || (outside && red(x, y)) {
                misplaced.push((x, y));
            }
        }
    }
    assert!(
        misplaced.is_empty(),
        "{} samples misplaced, from {:?}",
        misplaced.len(),
        misplaced.first()
    );
}

/// Not a check: says how long the exports and the proxy of a clip of your
/// own take. `CLIPPER_EDIT_TIMING_CLIP`: the clip (it is only read; the
/// copies go to a temporary folder); `CLIPPER_EDIT_TIMING_WHAT`: `crop`,
/// `blur`, `original` or `proxy` (all of them when not set).
#[test]
#[ignore = "needs AMD GPU"]
fn timing_of_a_clip_of_your_own() {
    let Some(source) = std::env::var_os("CLIPPER_EDIT_TIMING_CLIP").map(PathBuf::from) else {
        return;
    };
    let what = std::env::var("CLIPPER_EDIT_TIMING_WHAT").unwrap_or_default();
    let wanted = |name: &str| what.is_empty() || what == name;
    let info = analyze(&source).unwrap();
    eprintln!(
        "{}x{}, {}/{} fps, {:?}, {:.1} s",
        info.width,
        info.height,
        info.fps.0,
        info.fps.1,
        info.codec,
        info.duration_us as f64 / 1e6
    );
    let dir = tmp("timing");
    let cancel = AtomicBool::new(false);
    let mut precise = raw(&info);
    precise.quality = Quality::Precise;
    for (name, format) in [
        ("crop", Format::VerticalCrop { center_x: 0.5 }),
        ("blur", Format::VerticalBlur),
        ("original", Format::Original { crop: None }),
    ] {
        if !wanted(name) {
            continue;
        }
        let mut state = precise.clone();
        state.format = format;
        let plan = plan(&state, &info, &source);
        let started = Instant::now();
        let copy = export(&source, &info, &plan, &dir, &cancel, &mut |_| {}).unwrap();
        let took = started.elapsed();
        eprintln!(
            "{name}: {took:?} ({:.1} times real time), {} bytes",
            info.duration_us as f64 / 1e6 / took.as_secs_f64(),
            std::fs::metadata(&copy).unwrap().len()
        );
        std::fs::remove_file(&copy).unwrap();
    }
    if wanted("proxy") {
        let out = dir.join("proxy.mp4");
        let started = Instant::now();
        make_proxy(&source, &info, &out, &cancel, &mut |_| {}).unwrap();
        let took = started.elapsed();
        eprintln!(
            "proxy: {took:?} ({:.1} times real time), {} bytes",
            info.duration_us as f64 / 1e6 / took.as_secs_f64(),
            std::fs::metadata(&out).unwrap().len()
        );
        std::fs::remove_file(&out).unwrap();
    }
}
