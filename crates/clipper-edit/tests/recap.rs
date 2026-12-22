//! The evening to share: the sound of several clips one after the other, and
//! drawn frames made a GIF or a video.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use clipper_edit::{
    EditError, RecapJob, RecapKind, SoundPart, Voices, encode_recap, has_game_sound, recap_sound,
    sound_file,
};
use common::{ClipSpec, ffprobe, make_clip};

static GO: AtomicBool = AtomicBool::new(false);
const RATE: usize = 48_000;

/// A clip of 3 s with `tracks`, their tones peaking at `peak`.
fn clip(dir: &Path, name: &str, tracks: &[(&str, f32)], peak: f32) -> PathBuf {
    let path = dir.join(name);
    make_clip(
        &path,
        &ClipSpec {
            width: 160,
            height: 90,
            seconds: 3,
            tracks: tracks.to_vec(),
            peak,
            ..ClipSpec::default()
        },
    );
    path
}

fn part(clip: &Path, at_ms: i64) -> SoundPart {
    SoundPart {
        clip: clip.to_owned(),
        start_us: 1_000_000,
        length_us: 1_000_000,
        at_us: at_ms * 1_000,
    }
}

/// The left channel from `from_s` for `seconds`.
fn left(sound: &[f32], from_s: f64, seconds: f64) -> Vec<f32> {
    let from = (from_s * RATE as f64) as usize;
    let count = (seconds * RATE as f64) as usize;
    sound
        .iter()
        .step_by(2)
        .skip(from)
        .take(count)
        .copied()
        .collect()
}

/// How much of `hz` is in `samples`: the peak of that tone.
fn tone(samples: &[f32], hz: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &sample) in samples.iter().enumerate() {
        let angle = 2.0 * std::f64::consts::PI * hz * i as f64 / RATE as f64;
        re += f64::from(sample) * angle.cos();
        im += f64::from(sample) * angle.sin();
    }
    2.0 * (re * re + im * im).sqrt() / samples.len() as f64
}

const TRACKS: [(&str, f32); 3] = [("Mix", 300.0), ("Game", 440.0), ("Voice", 200.0)];

#[test]
fn each_clip_sounds_in_its_turn_without_the_voices() {
    let dir = tempfile::tempdir().unwrap();
    let a = clip(dir.path(), "a.mp4", &TRACKS, 0.2);
    let b = clip(dir.path(), "b.mp4", &[("Mix", 300.0), ("Game", 880.0)], 0.2);
    let parts = [part(&a, 500), part(&b, 1_500)];
    let sound = recap_sound(&parts, Voices::Without, 3_000_000, &GO).unwrap();
    assert_eq!(sound.len(), 3 * RATE * 2);

    let (first, second) = (left(&sound, 0.6, 0.8), left(&sound, 1.6, 0.8));
    assert!(tone(&first, 440.0) > 0.1, "{}", tone(&first, 440.0));
    assert!(tone(&first, 880.0) < 0.005);
    assert!(tone(&second, 880.0) > 0.1);
    assert!(tone(&second, 440.0) < 0.005);
    for hz in [200.0, 300.0] {
        assert!(tone(&first, hz) < 0.005, "{hz} Hz is a voice");
    }
    // Nothing before, nothing after.
    assert!(left(&sound, 0.0, 0.499).iter().all(|&s| s == 0.0));
    assert!(left(&sound, 2.501, 0.49).iter().all(|&s| s == 0.0));
    // Both ends of a part come from and go to silence.
    let ends = [left(&sound, 0.5, 0.002), left(&sound, 1.498, 0.002)];
    for end in ends {
        assert!(end.iter().all(|s| s.abs() < 0.03), "{end:?}");
    }
}

#[test]
fn with_the_voices_it_is_the_mix() {
    let dir = tempfile::tempdir().unwrap();
    let a = clip(dir.path(), "a.mp4", &TRACKS, 0.2);
    let sound = recap_sound(&[part(&a, 0)], Voices::With, 1_000_000, &GO).unwrap();
    let heard = left(&sound, 0.1, 0.8);
    assert!(tone(&heard, 300.0) > 0.1);
    assert!(tone(&heard, 440.0) < 0.005);
}

#[test]
fn a_clip_without_a_game_track_is_silent_unless_the_voices_are_asked() {
    let dir = tempfile::tempdir().unwrap();
    let only_mix = clip(dir.path(), "a.mp4", &[("Mix", 300.0)], 0.2);
    let foreign = clip(dir.path(), "b.mp4", &[("", 500.0)], 0.2);
    let none = clip(dir.path(), "c.mp4", &[], 0.2);
    let parts = [
        part(&only_mix, 0),
        part(&foreign, 1_000),
        part(&none, 2_000),
    ];
    let without = recap_sound(&parts, Voices::Without, 3_000_000, &GO).unwrap();
    assert!(without.iter().all(|&s| s == 0.0));
    let with = recap_sound(&parts, Voices::With, 3_000_000, &GO).unwrap();
    assert!(tone(&left(&with, 0.1, 0.8), 300.0) > 0.1);
    assert!(tone(&left(&with, 1.1, 0.8), 500.0) > 0.1);
    assert!(left(&with, 2.0, 1.0).iter().all(|&s| s == 0.0));

    assert!(!has_game_sound(&only_mix).unwrap());
    assert!(!has_game_sound(&none).unwrap());
    let game = clip(dir.path(), "d.mp4", &TRACKS, 0.2);
    assert!(has_game_sound(&game).unwrap());
}

#[test]
fn a_quiet_clip_is_brought_to_the_level_of_the_others() {
    let dir = tempfile::tempdir().unwrap();
    let loud = clip(dir.path(), "a.mp4", &[("Game", 1000.0)], 0.4);
    let quiet = clip(dir.path(), "b.mp4", &[("Game", 1000.0)], 0.1);
    let parts = [part(&loud, 0), part(&quiet, 1_000)];
    let sound = recap_sound(&parts, Voices::Without, 2_000_000, &GO).unwrap();
    let a = tone(&left(&sound, 0.1, 0.8), 1000.0);
    let b = tone(&left(&sound, 1.1, 0.8), 1000.0);
    assert!((20.0 * (a / b).log10()).abs() < 1.5, "{a} and {b}");
    assert!(sound.iter().all(|s| s.abs() <= 1.0));
}

#[test]
fn a_part_past_the_end_of_its_clip_is_silent() {
    let dir = tempfile::tempdir().unwrap();
    let a = clip(dir.path(), "a.mp4", &[("Game", 440.0)], 0.2);
    let mut late = part(&a, 0);
    late.start_us = 2_500_000;
    let sound = recap_sound(&[late], Voices::Without, 1_000_000, &GO).unwrap();
    assert_eq!(sound.len(), RATE * 2);
    assert!(tone(&left(&sound, 0.1, 0.3), 440.0) > 0.1);
    assert!(left(&sound, 0.6, 0.4).iter().all(|&s| s == 0.0));
}

#[test]
fn a_sound_with_the_voices_is_not_taken_for_the_game_alone_later() {
    let dir = tempfile::tempdir().unwrap();
    let a = clip(dir.path(), "a.mp4", &TRACKS, 0.2);
    for (voices, game) in [(Voices::With, false), (Voices::Without, true)] {
        let sound = recap_sound(&[part(&a, 0)], voices, 1_000_000, &GO).unwrap();
        let made = sound_file(&sound, voices, &dir.path().join(format!("{game}.m4a"))).unwrap();
        assert_eq!(has_game_sound(&made).unwrap(), game, "{voices:?}");
        let mut again = part(&made, 0);
        again.start_us = 0;
        let heard = recap_sound(&[again], Voices::Without, 1_000_000, &GO).unwrap();
        assert_eq!(heard.iter().any(|&s| s != 0.0), game, "{voices:?}");
    }
}

/// `count` drawn frames of `size`.
fn frames(dir: &Path, count: usize, size: &str) -> Vec<PathBuf> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!("testsrc2=size={size}:rate=30"))
        .args(["-frames:v", &count.to_string(), "-q:v", "3"])
        .arg(dir.join(format!("{size}-%04d.jpg")))
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    (1..=count)
        .map(|n| dir.join(format!("{size}-{n:04}.jpg")))
        .collect()
}

fn pictures(path: &Path) -> usize {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-select_streams", "v:0"])
        .args(["-show_entries", "stream=nb_read_frames", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .trim_end_matches(',')
        .parse()
        .unwrap()
}

fn gif(frames: Vec<PathBuf>, out: &Path, max_bytes: u64) -> RecapJob {
    RecapJob {
        frames,
        fps: (25, 2),
        kind: RecapKind::Gif,
        sound: None,
        voices: Voices::Without,
        max_bytes,
        out: out.to_owned(),
    }
}

#[test]
fn frames_become_a_gif_that_loops() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("evening.gif");
    let job = gif(frames(dir.path(), 20, "64x36"), &out, u64::MAX);
    let mut told = Vec::new();
    let done = encode_recap(&job, &GO, &mut |p| told.push(p)).unwrap();
    assert_eq!(done.path, out);
    assert!(done.fits);
    assert_eq!(done.bytes, std::fs::metadata(&out).unwrap().len());
    assert_eq!(pictures(&out), 20);
    let probe = ffprobe(&out);
    assert_eq!((probe.streams[0].width, probe.streams[0].height), (64, 36));
    assert!(
        (probe.duration_s - 1.6).abs() < 0.05,
        "{}",
        probe.duration_s
    );
    let looping = b"NETSCAPE2.0\x03\x01\x00\x00\x00";
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.windows(looping.len()).any(|w| w == looping));
    assert!(told.is_sorted() && told.last() == Some(&1.0), "{told:?}");
}

#[test]
fn a_gif_too_large_is_made_smaller_then_kept_and_told() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("evening.gif");
    let drawn = frames(dir.path(), 25, "160x90");
    let done = encode_recap(&gif(drawn.clone(), &out, 10), &GO, &mut |_| {}).unwrap();
    assert!(!done.fits);
    let probe = ffprobe(&out);
    assert_eq!((probe.streams[0].width, probe.streams[0].height), (120, 66));
    // 2 s at 10 pictures a second.
    assert_eq!(pictures(&out), 20);
    let gifs = std::fs::read_dir(dir.path()).unwrap().filter(|f| {
        !f.as_ref()
            .unwrap()
            .path()
            .to_string_lossy()
            .ends_with(".jpg")
    });
    assert_eq!(gifs.count(), 1);

    // The second try fits: the rate stays.
    std::fs::remove_file(&out).unwrap();
    let whole = encode_recap(&gif(drawn.clone(), &out, u64::MAX), &GO, &mut |_| {}).unwrap();
    std::fs::remove_file(&out).unwrap();
    let done = encode_recap(&gif(drawn, &out, whole.bytes - 1), &GO, &mut |_| {}).unwrap();
    assert!(done.fits);
    assert_eq!(pictures(&out), 25);
}

#[test]
fn frames_that_change_size_or_a_cancel_leave_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("evening.gif");
    let mut mixed = frames(dir.path(), 3, "64x36");
    mixed.extend(frames(dir.path(), 1, "80x40"));
    let refused = encode_recap(&gif(mixed.clone(), &out, u64::MAX), &GO, &mut |_| {});
    assert!(matches!(refused, Err(EditError::Invalid(_))), "{refused:?}");
    mixed.pop();
    let stopped = encode_recap(
        &gif(mixed, &out, u64::MAX),
        &AtomicBool::new(true),
        &mut |_| {},
    );
    assert!(matches!(stopped, Err(EditError::Cancelled)));
    let none = encode_recap(&gif(Vec::new(), &out, u64::MAX), &GO, &mut |_| {});
    assert!(matches!(none, Err(EditError::Invalid(_))));
    let left: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.ends_with(".jpg"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
#[ignore = "needs AMD GPU"]
fn frames_and_sound_become_a_video() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("evening.mp4");
    let tone: Vec<f32> = (0..2 * RATE)
        .flat_map(|i| [(i as f32 * 0.0576).sin() * 0.3; 2])
        .collect();
    let job = RecapJob {
        frames: frames(dir.path(), 60, "1280x720"),
        fps: (30, 1),
        kind: RecapKind::Video {
            bitrate_bps: 8_000_000,
        },
        sound: Some(tone),
        voices: Voices::With,
        max_bytes: 20 << 20,
        out: out.clone(),
    };
    let done = encode_recap(&job, &GO, &mut |_| {}).unwrap();
    assert!(done.fits);
    let probe = ffprobe(&out);
    let kinds: Vec<_> = probe
        .streams
        .iter()
        .map(|s| s.codec_name.as_str())
        .collect();
    assert_eq!(kinds, ["h264", "aac"]);
    assert_eq!(
        (probe.streams[0].width, probe.streams[0].height),
        (1280, 720)
    );
    assert_eq!(pictures(&out), 60);
    // Its voices are not taken for the sound of a game later.
    assert!(!has_game_sound(&out).unwrap());
    for stream in &probe.streams {
        assert!(
            (stream.duration_s - 2.0).abs() < 0.025,
            "{}",
            stream.duration_s
        );
    }
    assert_eq!(common::mp4_boxes(&out)[..2], ["ftyp", "moov"]);

    // Too large: made again lighter.
    std::fs::remove_file(&out).unwrap();
    let max = done.bytes / 2;
    let smaller = encode_recap(
        &RecapJob {
            max_bytes: max,
            ..job
        },
        &GO,
        &mut |_| {},
    )
    .unwrap();
    assert!(smaller.bytes < done.bytes);
}

#[test]
fn a_sound_becomes_a_file_a_page_can_play() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("sound.m4a");
    assert_eq!(
        sound_file(&vec![0.1; 2 * RATE], Voices::Without, &out).unwrap(),
        out
    );
    let probe = ffprobe(&out);
    assert_eq!(probe.streams.len(), 1);
    assert_eq!(probe.streams[0].codec_name, "aac");
    assert!(
        (probe.duration_s - 1.0).abs() < 0.025,
        "{}",
        probe.duration_s
    );
    assert_eq!(common::mp4_boxes(&out)[..2], ["ftyp", "moov"]);
}
