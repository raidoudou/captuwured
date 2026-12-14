//! The share copies (web and Discord), made by the precise export: they
//! encode, so they need an AMD GPU.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use clipper_edit::{ShareAudio, ShareCopy, analyze, export, share_plan};
use common::{ClipSpec, ffprobe, is_faststart, make_clip, tmp};

/// Name of the test clips: one the app gives.
const STEM: &str = "Jeu 2026-12-13 21-04-00";

const MIB: u64 = 1024 * 1024;

/// Makes the share copy `copy` of the clip at `source` into a new folder.
fn share(source: &Path, copy: ShareCopy, name: &str) -> PathBuf {
    let info = analyze(source).unwrap();
    let plan = share_plan(&info, copy, ShareAudio::Default, STEM, 1.0).unwrap();
    let out_dir = tmp(name);
    let cancel = AtomicBool::new(false);
    let started = Instant::now();
    let path = export(source, &info, &plan, &out_dir, &cancel, &mut |_| {}).unwrap();
    eprintln!("{name}: {:?}", started.elapsed());
    path
}

#[test]
#[ignore = "needs AMD GPU"]
fn a_discord_copy_fits_under_the_limit() {
    // 40 s of 1080p60 HEVC, the five tracks of a recording.
    let source = tmp("share-discord-source").join(format!("{STEM}.mp4"));
    make_clip(
        &source,
        &ClipSpec {
            width: 1920,
            height: 1080,
            fps: 60,
            seconds: 40,
            codec: "libx265",
            keyint: 60,
            ..ClipSpec::default()
        },
    );
    let limit = 8 * MIB;
    let copy = share(
        &source,
        ShareCopy::Discord { limit_bytes: limit },
        "share-discord",
    );
    assert_eq!(
        copy.file_name().unwrap().to_str().unwrap(),
        format!("{STEM} (Discord).mp4")
    );
    let bytes = std::fs::metadata(&copy).unwrap().len();
    assert!(bytes <= limit, "{bytes} bytes over {limit}");
    assert!(is_faststart(&copy), "moov is not before mdat");
    let probe = ffprobe(&copy);
    let video: Vec<_> = probe
        .streams
        .iter()
        .filter(|s| s.codec_type == "video")
        .collect();
    assert_eq!(video.len(), 1);
    assert_eq!(video[0].codec_name, "h264");
    // About 1.47 Mbit/s for the video: the 720p, 30 fps tier.
    assert_eq!((video[0].width, video[0].height), (1280, 720));
    assert!(
        (video[0].avg_fps - 30.0).abs() < 0.5,
        "{}",
        video[0].avg_fps
    );
    let audio: Vec<_> = probe
        .streams
        .iter()
        .filter(|s| s.codec_type == "audio")
        .collect();
    assert_eq!(audio.len(), 1);
    assert_eq!(audio[0].codec_name, "aac");
    assert_eq!(audio[0].title, "Mix");
    assert!(
        (probe.duration_s - 40.0).abs() < 0.5,
        "{}",
        probe.duration_s
    );
}

#[test]
#[ignore = "needs AMD GPU"]
fn a_web_copy_is_not_enlarged() {
    let source = tmp("share-web-source").join(format!("{STEM}.mp4"));
    make_clip(
        &source,
        &ClipSpec {
            width: 2560,
            height: 1080,
            seconds: 2,
            codec: "libx265",
            tracks: vec![("Mix", 440.0)],
            ..ClipSpec::default()
        },
    );
    let copy = share(&source, ShareCopy::Web, "share-web");
    assert_eq!(
        copy.file_name().unwrap().to_str().unwrap(),
        format!("{STEM}.mp4")
    );
    assert!(is_faststart(&copy), "moov is not before mdat");
    let probe = ffprobe(&copy);
    let video = probe
        .streams
        .iter()
        .find(|s| s.codec_type == "video")
        .unwrap();
    assert_eq!(video.codec_name, "h264");
    assert_eq!((video.width, video.height), (2560, 1080));
    let audio = probe.streams.iter().filter(|s| s.codec_type == "audio");
    assert_eq!(audio.count(), 1);
}
