//! Test media shared by the integration tests of the library (index, thumbnails).
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use clipper_core::ffmpeg_next::{self as ff, Rational, codec, format, frame};
use clipper_core::mux::{StreamParams, write_clip};
use clipper_core::replay::{EncodedPacket, StreamKind};

/// Frame rate of the test clips.
pub const FPS: i32 = 30;

/// Writes an MP4 clip at `path` (folders created): `seconds` of video at
/// `width`×`height`, software `mpeg4` encoder, one solid RGB colour per
/// segment of `colors` (equal lengths; one grey segment if empty). Returns
/// the path written (the clip writer adds ` (2)` if `path` is taken).
pub fn write_mp4(
    path: &Path,
    seconds: f64,
    width: u32,
    height: u32,
    colors: &[[u8; 3]],
) -> PathBuf {
    clipper_core::init().unwrap();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    let codec = ff::encoder::find(codec::Id::MPEG4).expect("mpeg4 encoder");
    let mut enc = codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .unwrap();
    enc.set_width(width);
    enc.set_height(height);
    enc.set_format(format::Pixel::YUV420P);
    enc.set_time_base(Rational(1, FPS));
    enc.set_frame_rate(Some(Rational(FPS, 1)));
    enc.set_gop(FPS as u32);
    enc.set_max_b_frames(0);
    enc.set_bit_rate(500_000);
    enc.set_flags(codec::Flags::GLOBAL_HEADER);
    let mut enc = enc.open().expect("open mpeg4 encoder");

    let encoder_tb = Rational(1, FPS);
    let us = Rational(1, 1_000_000);
    let mut packets = Vec::new();
    let drain = |enc: &mut ff::encoder::Video, packets: &mut Vec<EncodedPacket>| {
        let mut pkt = ff::Packet::empty();
        while enc.receive_packet(&mut pkt).is_ok() {
            pkt.rescale_ts(encoder_tb, us);
            packets.push(EncodedPacket {
                stream: StreamKind::Video,
                data: bytes::Bytes::copy_from_slice(pkt.data().unwrap_or_default()),
                pts: pkt.pts().expect("pts"),
                dts: pkt.dts().expect("dts"),
                duration: 1_000_000 / i64::from(FPS),
                keyframe: pkt.is_key(),
            });
        }
    };

    let colors: &[[u8; 3]] = if colors.is_empty() {
        &[[128, 128, 128]]
    } else {
        colors
    };
    let frames = (seconds * f64::from(FPS)).round() as usize;
    let mut picture = frame::Video::new(format::Pixel::YUV420P, width, height);
    for i in 0..frames {
        let (y, u, v) = rgb_to_yuv(colors[i * colors.len() / frames]);
        picture.data_mut(0).fill(y);
        picture.data_mut(1).fill(u);
        picture.data_mut(2).fill(v);
        picture.set_pts(Some(i as i64));
        enc.send_frame(&picture).unwrap();
        drain(&mut enc, &mut packets);
    }
    enc.send_eof().unwrap();
    drain(&mut enc, &mut packets);

    let params = StreamParams {
        kind: StreamKind::Video,
        parameters: codec::Parameters::from(&enc),
        title: None,
        default: true,
    };
    write_clip(path, &[params], &packets)
        .expect("write test clip")
        .path
}

/// Writes a solid-colour RGB PNG at `path` (folders created).
pub fn write_png(path: &Path, width: u32, height: u32, rgb: [u8; 3]) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = (0..width * height).flat_map(|_| rgb).collect();
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&data)
        .unwrap();
}

/// BT.601 limited-range conversion of an RGB colour to (Y, U, V).
fn rgb_to_yuv([r, g, b]: [u8; 3]) -> (u8, u8, u8) {
    let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
    let y = 16.0 + 0.257 * r + 0.504 * g + 0.098 * b;
    let u = 128.0 - 0.148 * r - 0.291 * g + 0.439 * b;
    let v = 128.0 + 0.439 * r - 0.368 * g - 0.071 * b;
    (y.round() as u8, u.round() as u8, v.round() as u8)
}
