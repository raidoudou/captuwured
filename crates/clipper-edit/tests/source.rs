//! Clip analysis: tracks, keyframes, audio extraction, waveforms, filmstrip.

mod common;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use clipper_core::settings::{Codec, Track};
use clipper_edit::{
    ShareAudio, ShareCopy, SourceTrack, analyze, extract_track, filmstrip, share_plan, waveform,
};
use common::{ClipSpec, ffprobe, is_faststart, make_clip, tmp};
use ffmpeg_next::{Packet, codec, frame};

/// Stream indexes of the audio tracks of the test clip (the video is 0).
const MIX: usize = 1;
const GAME: usize = 2;
const VOICE: usize = 3;
const MIC: usize = 4;

/// The test clip, made once: 640×360, 30 fps, 8 s, libx264, tracks `Mix`
/// 440 Hz, `Jeu` 220 Hz, `Voix` silent, `Micro` 660 Hz, `Jeu + Voix + Micro`
/// 330 Hz.
fn clip() -> &'static Path {
    static CLIP: OnceLock<PathBuf> = OnceLock::new();
    CLIP.get_or_init(|| {
        let path = tmp("source").join("clip.mp4");
        make_clip(&path, &ClipSpec::default());
        path
    })
}

#[test]
fn analyze_reads_size_rate_codec_and_keyframes() {
    let info = analyze(clip()).unwrap();
    assert_eq!((info.width, info.height), (640, 360));
    assert_eq!(info.fps, (30, 1));
    assert_eq!(info.codec, Some(Codec::H264));
    assert!(
        (info.duration_us - 8_000_000).abs() <= 50_000,
        "duration {}",
        info.duration_us
    );
    assert!(!info.has_b_frames);
    assert_eq!(info.keyframes_us.len(), 8, "{:?}", info.keyframes_us);
    let frame_us = 1_000_000 / 30;
    for (second, &keyframe) in info.keyframes_us.iter().enumerate() {
        let expected = second as i64 * 1_000_000;
        assert!(
            (keyframe - expected).abs() <= frame_us,
            "keyframe {second} at {keyframe}"
        );
    }
    assert_eq!(info.keyframes_us[0], 0);
    // The bitrate of the video stream, as ffprobe reads it.
    let probed = ffprobe(clip()).streams[0].bit_rate;
    assert!(probed > 0);
    assert_eq!(info.video_bitrate_bps, probed);
}

#[test]
fn analyze_recognizes_hevc() {
    let path = tmp("hevc").join("clip.mp4");
    make_clip(
        &path,
        &ClipSpec {
            codec: "libx265",
            seconds: 2,
            tracks: vec![],
            ..ClipSpec::default()
        },
    );
    let info = analyze(&path).unwrap();
    assert_eq!(info.codec, Some(Codec::Hevc));
    assert!(!info.has_b_frames);
    assert_eq!(info.keyframes_us, vec![0, 1_000_000]);
    assert!(info.video_bitrate_bps > 0);
}

#[test]
fn tracks_are_recognized_by_title() {
    let track = |stream_index, track| SourceTrack {
        stream_index,
        track,
    };
    // The five tracks of a recording: without « Jeu + Voix + Micro ».
    assert_eq!(
        analyze(clip()).unwrap().tracks,
        vec![
            track(MIX, Track::Mix),
            track(GAME, Track::Game),
            track(VOICE, Track::Voice),
            track(MIC, Track::Mic),
        ]
    );

    let dir = tmp("tracks");
    let short = |tracks| ClipSpec {
        seconds: 1,
        tracks,
        ..ClipSpec::default()
    };
    // One track without title: the Mix.
    let untitled = dir.join("untitled.mp4");
    make_clip(&untitled, &short(vec![("", 440.0)]));
    assert_eq!(
        analyze(&untitled).unwrap().tracks,
        vec![track(1, Track::Mix)]
    );
    // Several tracks without title: the first one is the Mix, alone.
    let foreign = dir.join("foreign.mp4");
    make_clip(&foreign, &short(vec![("", 440.0), ("", 220.0)]));
    assert_eq!(
        analyze(&foreign).unwrap().tracks,
        vec![track(1, Track::Mix)]
    );
    // No Mix, no voice: exactly the tracks present, at their indexes.
    let partial = dir.join("partial.mp4");
    make_clip(
        &partial,
        &short(vec![
            ("Jeu", 220.0),
            ("Jeu + Voix + Micro", 330.0),
            ("Micro", 660.0),
        ]),
    );
    assert_eq!(
        analyze(&partial).unwrap().tracks,
        vec![track(1, Track::Game), track(3, Track::Mic)]
    );
    // No audio.
    let silent = dir.join("silent.mp4");
    make_clip(&silent, &short(vec![]));
    assert_eq!(analyze(&silent).unwrap().tracks, vec![]);
    assert_eq!(analyze(&silent).unwrap().gvm_stream, None);
}

#[test]
fn the_game_voice_mic_track_is_given_apart() {
    // The recording: « Jeu + Voix + Micro » is the stream 5.
    assert_eq!(analyze(clip()).unwrap().gvm_stream, Some(5));
    let dir = tmp("gvm");
    let path = dir.join("gvm-game.mp4");
    make_clip(
        &path,
        &ClipSpec {
            seconds: 1,
            tracks: vec![("Jeu + Voix + Micro", 330.0), ("Jeu", 220.0)],
            ..ClipSpec::default()
        },
    );
    let info = analyze(&path).unwrap();
    assert_eq!(
        info.tracks,
        vec![SourceTrack {
            stream_index: 2,
            track: Track::Game
        }]
    );
    assert_eq!(info.gvm_stream, Some(1));
    // Without Mix, a share copy takes « Jeu + Voix + Micro », not the Game;
    // without the voice, the Game.
    let plan = share_plan(&info, ShareCopy::Web, ShareAudio::Default, "x", 1.0).unwrap();
    assert_eq!(plan.audio.len(), 1);
    assert_eq!(plan.audio[0].sources, vec![(1, 1.0)]);
    let plan = share_plan(&info, ShareCopy::Web, ShareAudio::StripVoice, "x", 1.0).unwrap();
    assert_eq!(plan.audio[0].sources, vec![(2, 1.0)]);
}

#[test]
fn waveform_is_flat_for_silence() {
    let voice = waveform(clip(), VOICE, 1000).unwrap();
    assert_eq!(voice.len(), 1000);
    assert!(
        voice.iter().all(|&peak| peak <= 2),
        "max {:?}",
        voice.iter().max()
    );

    let mut game = waveform(clip(), GAME, 1000).unwrap();
    assert_eq!(game.len(), 1000);
    game.sort_unstable();
    let median = game[500];
    // A tone peaking at half of the full scale.
    assert!((100..=160).contains(&median), "median {median}");
    // No hole: the tone lasts the whole clip.
    assert!(game[10] >= 100, "low buckets {:?}", &game[..10]);
}

#[test]
fn waveform_refuses_what_is_not_an_audio_track() {
    assert!(waveform(clip(), 0, 1000).is_err());
    assert!(waveform(clip(), 42, 1000).is_err());
    assert!(waveform(clip(), GAME, 0).is_err());
    assert!(waveform(Path::new("no such clip.mp4"), 1, 1000).is_err());
}

#[test]
fn an_extracted_track_is_one_aac_stream() {
    let out = tmp("extract").join("track-2.m4a");
    extract_track(clip(), GAME, &out).unwrap();
    let probe = ffprobe(&out);
    assert_eq!(probe.streams.len(), 1, "{probe:?}");
    assert_eq!(probe.streams[0].codec_name, "aac");
    assert_eq!(probe.streams[0].codec_type, "audio");
    let source = ffprobe(clip()).streams[GAME].duration_s;
    assert!(
        (probe.duration_s - source).abs() <= 0.05 && (probe.duration_s - 8.0).abs() <= 0.05,
        "duration {} (source track: {source})",
        probe.duration_s
    );
    assert!(is_faststart(&out), "{:?}", common::mp4_boxes(&out));
    // The copy is the same sound: no re-encoding.
    let copy = waveform(&out, 0, 200).unwrap();
    let original = waveform(clip(), GAME, 200).unwrap();
    for (slice, (&copied, &source)) in copy.iter().zip(&original).enumerate().take(198) {
        assert!(
            copied.abs_diff(source) <= 2,
            "slice {slice}: {copied} / {source}"
        );
    }
}

#[test]
fn a_failed_extraction_leaves_no_file() {
    let dir = tmp("extract-failed");
    // The video stream is not an audio track.
    let out = dir.join("track-0.m4a");
    assert!(extract_track(clip(), 0, &out).is_err());
    assert!(extract_track(clip(), 42, &out).is_err());
    assert!(!out.exists());
    assert!(extract_track(&dir.join("gone.mp4"), 1, &out).is_err());
    assert!(!out.exists());
}

/// Decodes a JPEG with FFmpeg's decoder.
fn decode_jpeg(jpeg: &[u8]) -> frame::Video {
    clipper_core::init().unwrap();
    let mjpeg = ffmpeg_next::decoder::find(codec::Id::MJPEG).expect("MJPEG decoder");
    let mut decoder = codec::Context::new_with_codec(mjpeg)
        .decoder()
        .video()
        .unwrap();
    decoder.send_packet(&Packet::copy(jpeg)).unwrap();
    decoder.send_eof().unwrap();
    let mut picture = frame::Video::empty();
    decoder.receive_frame(&mut picture).unwrap();
    picture
}

/// Mean luminance of the columns `from..to` of a picture.
fn mean_luma(picture: &frame::Video, from: usize, to: usize) -> f64 {
    let (stride, height) = (picture.stride(0), picture.height() as usize);
    let luma = picture.data(0);
    let sum: u64 = (0..height)
        .flat_map(|y| &luma[y * stride + from..y * stride + to])
        .map(|&v| u64::from(v))
        .sum();
    sum as f64 / ((to - from) * height) as f64
}

#[test]
fn the_filmstrip_is_one_jpeg_strip() {
    let jpeg = filmstrip(clip(), 12, 72).unwrap();
    assert_eq!(&jpeg[..3], [0xFF, 0xD8, 0xFF], "not a JPEG");
    let strip = decode_jpeg(&jpeg);
    assert_eq!((strip.width(), strip.height()), (1536, 72));
    // Every cell holds a picture of the test pattern, not black.
    for cell in 0..12 {
        let mean = mean_luma(&strip, cell * 128, (cell + 1) * 128);
        assert!((40.0..220.0).contains(&mean), "cell {cell}: luma {mean}");
    }

    // Another size, and more pictures than keyframes.
    let strip = decode_jpeg(&filmstrip(clip(), 20, 90).unwrap());
    assert_eq!((strip.width(), strip.height()), (20 * 160, 90));

    assert!(filmstrip(clip(), 0, 72).is_err());
    assert!(filmstrip(clip(), 12, 0).is_err());
    assert!(filmstrip(Path::new("no such clip.mp4"), 12, 72).is_err());
}

/// The pictures are those of the keyframes nearest to the middle of each
/// slice of the clip: `testsrc2` draws a different picture at each time.
#[test]
fn the_filmstrip_pictures_follow_the_clip() {
    // Sixteen pictures of the 8 s clip, taken near 0.25 s, 0.75 s, 1.25 s…:
    // the picture `2 × s` is the keyframe at `s` seconds.
    let sixteen = decode_jpeg(&filmstrip(clip(), 16, 72).unwrap());
    // Two pictures: the keyframes at 2 s and 6 s.
    let two = decode_jpeg(&filmstrip(clip(), 2, 72).unwrap());
    let cell = |strip: &frame::Video, index: usize| -> Vec<u8> {
        let stride = strip.stride(0);
        (0..72)
            .flat_map(|y| &strip.data(0)[y * stride + index * 128..y * stride + (index + 1) * 128])
            .copied()
            .collect()
    };
    let distance = |a: &[u8], b: &[u8]| -> f64 {
        let sum: u64 = a
            .iter()
            .zip(b)
            .map(|(&a, &b)| u64::from(a.abs_diff(b)))
            .sum();
        sum as f64 / a.len() as f64
    };
    for (index, second) in [(0, 2), (1, 6)] {
        let picture = cell(&two, index);
        let nearest = (0..8)
            .min_by(|&a, &b| {
                distance(&picture, &cell(&sixteen, 2 * a))
                    .total_cmp(&distance(&picture, &cell(&sixteen, 2 * b)))
            })
            .unwrap();
        assert_eq!(nearest, second, "picture {index} of 2");
    }
}
