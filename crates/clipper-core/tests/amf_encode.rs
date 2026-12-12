//! Hardware encoding tests. They need an AMD GPU: run with `-- --ignored`.

mod common;

use std::path::PathBuf;

use clipper_core::CoreError;
use clipper_core::d3d;
use clipper_core::encode::VideoEncoder;
use clipper_core::encode::amf::AmfEncoder;
use clipper_core::mux::write_clip;
use clipper_core::replay::{EncodedPacket, StreamKind};
use clipper_core::settings::{Codec, VideoSettings};
use windows::Win32::Graphics::Direct3D11::ID3D11Multithread;
use windows::core::Interface;

use common::{Probe, color_for, decoded_frame_color, ffprobe_json, tmp};

const FRAME_US: i64 = 16_667;

/// Encodes `frames` solid-colour frames (60 fps timestamps), flushes, and
/// muxes the result. Returns the packets, the ffprobe report and the clip path.
fn encode_clip(
    width: u32,
    height: u32,
    settings: &VideoSettings,
    frames: usize,
    name: &str,
) -> (Vec<EncodedPacket>, Probe, PathBuf) {
    clipper_core::init().unwrap();
    let (dev, ctx) = d3d::create_device().unwrap();
    let mut enc = AmfEncoder::new(&dev, width, height, settings).unwrap();
    assert_eq!(enc.size(), (width, height));
    let mut packets = vec![];
    for i in 0..frames {
        let tex = d3d::solid_bgra_texture(&dev, &ctx, width, height, color_for(i)).unwrap();
        packets.extend(enc.encode(&tex, i as i64 * FRAME_US).unwrap());
    }
    packets.extend(enc.flush().unwrap());

    assert_eq!(packets.len(), frames, "one packet per frame");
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
    let s = VideoSettings::default_for(1920, 1080);
    let (packets, probe, path) = encode_clip(1920, 1080, &s, 120, "amf-hevc");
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
        assert!(close, "frame {i}: decoded {got:?}, expected {want:?}");
    }
}

#[test]
#[ignore = "needs AMD GPU"]
fn h264_and_av1_also_encode() {
    for (codec, name) in [(Codec::H264, "h264"), (Codec::Av1, "av1")] {
        let s = VideoSettings {
            codec,
            ..VideoSettings::default_for(1920, 1080)
        };
        let (packets, probe, _) = encode_clip(1920, 1080, &s, 30, &format!("amf-{name}"));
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
    let s = VideoSettings::default_for(3440, 1440);
    let (packets, probe, _) = encode_clip(3440, 1440, &s, 60, "amf-ultrawide");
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
        match AmfEncoder::new(&dev, w, h, s) {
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
    let mut enc = AmfEncoder::new(&dev, 1920, 1080, &s).unwrap();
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
    let mut enc = AmfEncoder::new(&dev, 1920, 1080, &s).unwrap();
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
    let _enc = AmfEncoder::new(&dev, 1920, 1080, &s).unwrap();
    // SAFETY: as above.
    assert!(unsafe { multithread.GetMultithreadProtected().as_bool() });
}
