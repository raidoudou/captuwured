//! Hardware encoding tests, by AMF and by the encoder of Windows (Media
//! Foundation, that of the Intel cards). They need an AMD GPU: run with
//! `-- --ignored`. NVENC needs an NVIDIA one, and is not tested here.

mod common;

use std::path::PathBuf;

use clipper_core::CoreError;
use clipper_core::d3d;
use clipper_core::encode::hw::HwEncoder;
use clipper_core::encode::{self, Backend, Feed, VideoEncoder, Way};
use clipper_core::mux::{StreamParams, write_clip};
use clipper_core::replay::{EncodedPacket, StreamKind};
use clipper_core::settings::{Codec, VideoSettings};
use windows::Win32::Graphics::Direct3D11::ID3D11Multithread;
use windows::core::Interface;

use common::{Probe, color_for, decoded_frame_color, ffprobe_json, tmp};

const FRAME_US: i64 = 16_667;

const AMF: Way = (Backend::Amf, Feed::Bgra);
const WAYS: [(Way, &str); 3] = [
    (AMF, "amf"),
    ((Backend::MediaFoundation, Feed::Nv12), "mf"),
    ((Backend::MediaFoundation, Feed::Memory), "mf-memory"),
];

/// The kinds of NAL units in the parameter sets of an HEVC stream, sorted.
fn nal_types(params: &StreamParams) -> Vec<u8> {
    // SAFETY: `parameters` owns a valid `AVCodecParameters`.
    let sets = unsafe {
        let p = &*params.parameters.as_ptr();
        std::slice::from_raw_parts(p.extradata, p.extradata_size as usize)
    };
    let mut types: Vec<u8> = sets
        .windows(4)
        .filter(|w| w[..3] == [0, 0, 1])
        .map(|w| (w[3] >> 1) & 0x3f)
        .filter(|kind| (32..=34).contains(kind))
        .collect();
    types.sort_unstable();
    types
}

/// Encodes `frames` solid-colour frames (60 fps timestamps), flushes, and
/// muxes the result. Returns the packets, the ffprobe report and the clip path.
fn encode_clip(
    way: Way,
    width: u32,
    height: u32,
    settings: &VideoSettings,
    frames: usize,
    name: &str,
) -> (Vec<EncodedPacket>, Probe, PathBuf) {
    clipper_core::init().unwrap();
    let (dev, ctx) = d3d::create_device().unwrap();
    let mut enc = HwEncoder::open_tried(way, &dev, width, height, settings).unwrap();
    assert_eq!(enc.size(), (width, height));
    let mut packets = vec![];
    for i in 0..frames {
        let tex = d3d::solid_bgra_texture(&dev, &ctx, width, height, color_for(i)).unwrap();
        packets.extend(enc.encode(&tex, i as i64 * FRAME_US).unwrap());
    }
    packets.extend(enc.flush().unwrap());

    assert_eq!(packets.len(), frames, "one packet per frame");
    if settings.codec == Codec::Hevc {
        // VPS, SPS and PPS: some players open nothing without one of them.
        let params = enc.stream_params();
        assert_eq!(nal_types(&params), [32, 33, 34], "{name}");
    }
    assert!(packets.iter().all(|p| p.stream == StreamKind::Video));
    // Timestamps are the microsecond pts given to `encode`, in order (no B-frames).
    for (i, p) in packets.iter().enumerate() {
        assert_eq!(p.pts, i as i64 * FRAME_US, "packet {i}");
        assert_eq!(p.dts, p.pts, "packet {i}");
        assert!((16_000..=17_000).contains(&p.duration), "packet {i}: {p:?}");
    }

    let info = write_clip(
        &tmp(name).join("clip.mp4"),
        &[enc.stream_params()],
        &packets,
    )
    .unwrap();
    (packets, ffprobe_json(&info.path), info.path)
}

#[test]
#[ignore = "needs AMD GPU"]
fn encodes_two_seconds_of_hevc_from_d3d11_textures() {
    for (way, name) in WAYS {
        two_seconds_of_hevc(way, name);
    }
}

fn two_seconds_of_hevc(way: Way, name: &str) {
    let s = VideoSettings::default_for(1920, 1080);
    let (packets, probe, path) = encode_clip(way, 1920, 1080, &s, 120, &format!("{name}-hevc"));
    assert!(packets[0].keyframe);
    assert_eq!(packets.iter().filter(|p| p.keyframe).count(), 2); // g = 60
    assert_eq!(probe.streams[0].codec_name, "hevc");
    assert_eq!(probe.streams[0].codec_tag_string, "hvc1");
    assert_eq!(
        (probe.streams[0].width, probe.streams[0].height),
        (1920, 1080)
    );
    assert!((probe.duration_s - 2.0).abs() < 0.1, "{probe:?}");
    // The pixels really went through the GPU copy, with the right channel order.
    for i in [0, 1, 2, 119] {
        let (got, want) = (decoded_frame_color(&path, i), color_for(i));
        let close = got
            .iter()
            .zip(want)
            .take(3)
            .all(|(g, w)| g.abs_diff(w) <= 16);
        assert!(close, "{name} frame {i}: decoded {got:?}, expected {want:?}");
    }
}

#[test]
#[ignore = "needs AMD GPU"]
fn h264_and_av1_also_encode() {
    for (way, by) in WAYS {
        h264_and_av1(way, by);
    }
}

fn h264_and_av1(way: Way, by: &str) {
    for (codec, name) in [(Codec::H264, "h264"), (Codec::Av1, "av1")] {
        let s = VideoSettings {
            codec,
            ..VideoSettings::default_for(1920, 1080)
        };
        let (packets, probe, _) = encode_clip(way, 1920, 1080, &s, 30, &format!("{by}-{name}"));
        assert!(packets[0].keyframe, "{name}");
        assert_eq!(probe.streams[0].codec_name, name);
        assert_eq!(probe.streams[0].width, 1920, "{name}");
        // AMD's AV1 hardware encoder before RX 9000 codes 1080p as 1082 lines
        // (AMF alignment mode "1080p"); ffprobe reports the coded height.
        let heights = if codec == Codec::Av1 {
            1080..=1082
        } else {
            1080..=1080
        };
        assert!(
            heights.contains(&probe.streams[0].height),
            "{name}: {probe:?}"
        );
        assert!((probe.duration_s - 0.5).abs() < 0.1, "{name}: {probe:?}");
    }
}

#[test]
#[ignore = "needs AMD GPU"]
fn ultrawide_resolution_works() {
    for (way, name) in WAYS {
        ultrawide(way, name);
    }
}

fn ultrawide(way: Way, name: &str) {
    let s = VideoSettings::default_for(3440, 1440);
    let (packets, probe, _) = encode_clip(way, 3440, 1440, &s, 60, &format!("{name}-ultrawide"));
    assert!(packets[0].keyframe);
    assert_eq!(probe.streams[0].codec_name, "hevc");
    assert_eq!(
        (probe.streams[0].width, probe.streams[0].height),
        (3440, 1440)
    );
    assert!((probe.duration_s - 1.0).abs() < 0.1, "{probe:?}");
}

#[test]
#[ignore = "needs AMD GPU"]
fn rejects_invalid_settings() {
    clipper_core::init().unwrap();
    let (dev, _ctx) = d3d::create_device().unwrap();
    let good = VideoSettings::default_for(1920, 1080);
    let no_fps = VideoSettings {
        fps: 0,
        ..good.clone()
    };
    let cases = [
        (1920, 1080, &no_fps),
        (0, 1080, &good),
        (1920, 0, &good),
        (1921, 1080, &good),
        (1920, 1081, &good),
    ];
    for (w, h, s) in cases {
        match HwEncoder::open(AMF, &dev, w, h, s) {
            Err(CoreError::Encoder(_)) => {}
            Err(e) => panic!("{w}x{h} fps {}: unexpected error {e:?}", s.fps),
            Ok(_) => panic!("{w}x{h} fps {}: accepted", s.fps),
        }
    }
}

#[test]
#[ignore = "needs AMD GPU"]
fn rejects_texture_of_another_size() {
    // Review Focus: the capture size changed; the caller must rebuild the encoder.
    clipper_core::init().unwrap();
    let (dev, ctx) = d3d::create_device().unwrap();
    let s = VideoSettings::default_for(1920, 1080);
    let mut enc = HwEncoder::open(AMF, &dev, 1920, 1080, &s).unwrap();
    let tex = d3d::solid_bgra_texture(&dev, &ctx, 1280, 720, color_for(0)).unwrap();
    let err = enc.encode(&tex, 0).unwrap_err();
    assert!(matches!(err, CoreError::Encoder(_)), "{err:?}");
}

#[test]
#[ignore = "needs AMD GPU"]
fn rejects_texture_from_other_device() {
    clipper_core::init().unwrap();
    let (dev, _ctx) = d3d::create_device().unwrap();
    let (other_dev, other_ctx) = d3d::create_device().unwrap();
    let s = VideoSettings::default_for(1920, 1080);
    let mut enc = HwEncoder::open(AMF, &dev, 1920, 1080, &s).unwrap();
    let tex = d3d::solid_bgra_texture(&other_dev, &other_ctx, 1920, 1080, color_for(0)).unwrap();
    match enc.encode(&tex, 0) {
        Err(CoreError::Encoder(msg)) => {
            assert_eq!(msg, "texture belongs to a different D3D11 device")
        }
        other => panic!("unexpected result {other:?}"),
    }
}

#[test]
#[ignore = "needs AMD GPU"]
fn new_enables_multithread_protection_on_the_device() {
    // The encoder shares the immediate context with the capture thread.
    clipper_core::init().unwrap();
    let (dev, ctx) = d3d::create_device().unwrap();
    let multithread: ID3D11Multithread = ctx.cast().unwrap();
    // SAFETY: plain COM calls on a live interface.
    unsafe {
        let _ = multithread.SetMultithreadProtected(false);
        assert!(!multithread.GetMultithreadProtected().as_bool());
    }
    let s = VideoSettings::default_for(1920, 1080);
    let _enc = HwEncoder::open(AMF, &dev, 1920, 1080, &s).unwrap();
    // SAFETY: as above.
    assert!(unsafe { multithread.GetMultithreadProtected().as_bool() });
}

/// The parts of a clip are cut from one stream: the colours of the encoder
/// of Windows must be those of AMF, not only near.
#[test]
#[ignore = "needs AMD GPU"]
fn every_encoder_gives_the_same_colours() {
    let s = VideoSettings::default_for(640, 480);
    let clips = WAYS.map(|(way, name)| encode_clip(way, 640, 480, &s, 6, &format!("{name}-colours")).2);
    for frame in 0..6 {
        let colours = clips.each_ref().map(|path| decoded_frame_color(path, frame));
        for (colour, (_, name)) in colours.iter().zip(WAYS) {
            let close = colour.iter().zip(&colours[0]).take(3).all(|(a, b)| a.abs_diff(*b) <= 4);
            assert!(close, "{name} frame {frame}: {colour:?}, AMF {:?}", colours[0]);
        }
    }
}

/// An encoder that is not there says so, and leaves the one of Windows as
/// it was: FFmpeg ends its use of COM once too often when it finds none.
#[test]
#[ignore = "needs AMD GPU"]
fn an_encoder_that_is_missing_disturbs_no_other() {
    clipper_core::init().unwrap();
    let (dev, ctx) = d3d::create_device().unwrap();
    let s = VideoSettings::default_for(1280, 720);
    let mf = (Backend::MediaFoundation, Feed::Nv12);
    let mut going = HwEncoder::open_tried(mf, &dev, 1280, 720, &s).unwrap();
    for _ in 0..3 {
        assert!(HwEncoder::open_tried((Backend::Nvenc, Feed::Nv12), &dev, 1280, 720, &s).is_err());
        encode::hw::mf::failed();
    }
    let mut packets = vec![];
    for i in 0..30 {
        let tex = d3d::solid_bgra_texture(&dev, &ctx, 1280, 720, color_for(i)).unwrap();
        packets.extend(going.encode(&tex, i as i64 * FRAME_US).unwrap());
    }
    packets.extend(going.flush().unwrap());
    assert_eq!(packets.len(), 30);
    // The best encoder of this card opens as before.
    encode::open(&dev, 1280, 720, &s).unwrap();
}
