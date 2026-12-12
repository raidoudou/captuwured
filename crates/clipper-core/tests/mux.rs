mod common;

use std::path::Path;

use clipper_core::CoreError;
use clipper_core::mux::write_clip;
use common::{encode_mpeg4_test_pattern, ffprobe_json};

fn part_files(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".part"))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn writes_playable_mp4_with_expected_duration() {
    let (params, packets) = encode_mpeg4_test_pattern(320, 240, 30, 90); // 3 s
    let dir = tempfile::tempdir().unwrap();
    let info = write_clip(&dir.path().join("a.mp4"), &[params], &packets).unwrap();
    assert_eq!(info.path, dir.path().join("a.mp4"));
    assert_eq!(info.bytes, std::fs::metadata(&info.path).unwrap().len());
    assert!(
        (info.duration_us - 3_000_000).abs() < 100_000,
        "{}",
        info.duration_us
    );
    let probe = ffprobe_json(&info.path);
    assert_eq!(probe.streams.len(), 1);
    assert_eq!(probe.streams[0].codec_name, "mpeg4");
    assert_eq!(
        (probe.streams[0].width, probe.streams[0].height),
        (320, 240)
    );
    assert!((probe.streams[0].avg_fps - 30.0).abs() < 0.5, "{probe:?}");
    assert!((probe.duration_s - 3.0).abs() < 0.1, "{probe:?}");
    assert!(!dir.path().join("a.mp4.part").exists());
}

#[test]
fn never_overwrites_existing_file() {
    let (params, packets) = encode_mpeg4_test_pattern(320, 240, 30, 30);
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("a.mp4");
    let first = write_clip(&target, std::slice::from_ref(&params), &packets).unwrap();
    let first_len = std::fs::metadata(&first.path).unwrap().len();
    let second = write_clip(&target, std::slice::from_ref(&params), &packets).unwrap();
    let third = write_clip(&target, &[params], &packets).unwrap();
    assert_eq!(first.path, target);
    assert_eq!(second.path, dir.path().join("a (2).mp4"));
    assert_eq!(third.path, dir.path().join("a (3).mp4"));
    assert_eq!(std::fs::metadata(&first.path).unwrap().len(), first_len);
    for info in [&first, &second, &third] {
        assert_eq!(ffprobe_json(&info.path).streams.len(), 1);
    }
    assert!(part_files(dir.path()).is_empty());
}

#[test]
fn concurrent_saves_to_same_path_get_distinct_names() {
    let (params, packets) = encode_mpeg4_test_pattern(320, 240, 30, 30);
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("a.mp4");
    let mut paths: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let params = params.clone();
                let (target, packets) = (&target, &packets);
                s.spawn(move || write_clip(target, &[params], packets).unwrap().path)
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), 4, "{paths:?}");
    for p in &paths {
        assert_eq!(ffprobe_json(p).streams.len(), 1);
    }
    assert!(part_files(dir.path()).is_empty());
}

#[test]
fn missing_directory_errors_and_leaves_no_part_file() {
    let (params, packets) = encode_mpeg4_test_pattern(320, 240, 30, 30);
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let err = write_clip(&missing.join("a.mp4"), &[params], &packets).unwrap_err();
    assert!(matches!(err, CoreError::Io(_)), "{err:?}");
    assert!(!missing.exists());
    assert!(part_files(dir.path()).is_empty());
}

#[test]
fn mux_failure_errors_and_leaves_no_part_file() {
    let (params, mut packets) = encode_mpeg4_test_pattern(320, 240, 30, 30);
    packets[10].stream = clipper_core::replay::StreamKind::Audio(0); // no such stream
    let dir = tempfile::tempdir().unwrap();
    let err = write_clip(&dir.path().join("a.mp4"), &[params], &packets).unwrap_err();
    assert!(matches!(err, CoreError::Ffmpeg(_)), "{err:?}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn empty_packets_returns_nothing_to_save() {
    let (params, _) = encode_mpeg4_test_pattern(320, 240, 30, 1);
    let dir = tempfile::tempdir().unwrap();
    let err = write_clip(&dir.path().join("a.mp4"), &[params], &[]).unwrap_err();
    assert!(matches!(err, CoreError::NothingToSave), "{err:?}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// ~200 MB / 120 s clip built from one encoded GOP repeated with padded
/// payloads (the container stays valid). Prints the save time; no timing
/// assertion, to stay non-flaky.
#[test]
#[ignore = "writes ~200 MB to the temp dir"]
fn large_clip_writes_fast() {
    const GOPS: i64 = 120;
    const PAYLOAD: usize = 55_000;
    let (params, gop) = encode_mpeg4_test_pattern(320, 240, 30, 30);
    let padded: Vec<bytes::Bytes> = gop
        .iter()
        .map(|p| {
            let mut v = p.data.to_vec();
            v.resize(v.len().max(PAYLOAD), 0);
            bytes::Bytes::from(v)
        })
        .collect();
    let packets: Vec<_> = (0..GOPS)
        .flat_map(|g| {
            gop.iter().zip(&padded).map(move |(p, data)| {
                let mut p = p.clone();
                p.data = data.clone();
                p.pts += g * 1_000_000;
                p.dts += g * 1_000_000;
                p
            })
        })
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let start = std::time::Instant::now();
    let info = write_clip(&dir.path().join("big.mp4"), &[params], &packets).unwrap();
    let elapsed = start.elapsed();
    eprintln!(
        "large_clip_writes_fast: {} MB in {elapsed:?}",
        info.bytes / 1_000_000
    );
    assert!(info.bytes > 190_000_000);
    let probe = ffprobe_json(&info.path);
    assert!((probe.duration_s - 120.0).abs() < 0.5, "{probe:?}");
}

#[test]
fn timestamps_start_at_zero() {
    let (params, mut packets) = encode_mpeg4_test_pattern(320, 240, 30, 60);
    for p in &mut packets {
        p.pts += 50_000_000;
        p.dts += 50_000_000;
    }
    let dir = tempfile::tempdir().unwrap();
    let info = write_clip(&dir.path().join("a.mp4"), &[params], &packets).unwrap();
    let probe = ffprobe_json(&info.path);
    assert!(probe.start_time_s.abs() < 0.05, "{probe:?}");
    assert!((probe.duration_s - 2.0).abs() < 0.1, "{probe:?}");
}
