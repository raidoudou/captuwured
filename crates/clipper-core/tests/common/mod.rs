//! Helpers shared by the integration tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use clipper_core::ffmpeg_next::{self as ff, Rational, codec, format, frame};
use clipper_core::mux::StreamParams;
use clipper_core::replay::{EncodedPacket, StreamKind};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, HBRUSH, WHITE_BRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WNDCLASSW, WS_POPUP, WS_VISIBLE,
};
use windows::core::w;

/// Container and stream facts reported by ffprobe.
#[derive(Debug, Clone)]
pub struct Probe {
    pub duration_s: f64,
    pub start_time_s: f64,
    pub streams: Vec<ProbeStream>,
}

/// One stream as reported by ffprobe. `width`/`height` are 0 for non-video streams.
#[derive(Debug, Clone)]
pub struct ProbeStream {
    pub codec_name: String,
    /// `video` or `audio`.
    pub codec_type: String,
    /// Container codec tag (FourCC), e.g. `hvc1`.
    pub codec_tag_string: String,
    pub width: u32,
    pub height: u32,
    pub avg_fps: f64,
    /// Track title (`title` or, for MP4, `name` tag), empty if absent.
    pub title: String,
    /// `handler_name` tag, empty if absent.
    pub handler_name: String,
    /// Whether the stream carries the "default" disposition.
    pub default: bool,
    pub start_time_s: f64,
    pub duration_s: f64,
}

/// Runs `ffprobe -v error -show_format -show_streams -of json` on `path`.
pub fn ffprobe_json(path: &Path) -> Probe {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_format",
            "-show_streams",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .expect("failed to run ffprobe (is it on PATH?)");
    assert!(
        out.status.success(),
        "ffprobe failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("ffprobe JSON");
    let num = |v: &serde_json::Value| -> f64 {
        v.as_str()
            .and_then(|s| s.parse().ok())
            .or_else(|| v.as_f64())
            .unwrap_or(0.0)
    };
    let streams = json["streams"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|s| {
            let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
            ProbeStream {
                codec_name: text(&s["codec_name"]),
                codec_type: text(&s["codec_type"]),
                codec_tag_string: text(&s["codec_tag_string"]),
                width: s["width"].as_u64().unwrap_or(0) as u32,
                height: s["height"].as_u64().unwrap_or(0) as u32,
                avg_fps: parse_ratio(s["avg_frame_rate"].as_str().unwrap_or("0/0")),
                // The MP4 muxer stores a track's `title` in its `udta/name`
                // box, which the demuxer reports back as `name`.
                title: s["tags"]["title"]
                    .as_str()
                    .or(s["tags"]["name"].as_str())
                    .unwrap_or_default()
                    .to_owned(),
                handler_name: text(&s["tags"]["handler_name"]),
                default: s["disposition"]["default"].as_u64() == Some(1),
                start_time_s: num(&s["start_time"]),
                duration_s: num(&s["duration"]),
            }
        })
        .collect();
    Probe {
        duration_s: num(&json["format"]["duration"]),
        start_time_s: num(&json["format"]["start_time"]),
        streams,
    }
}

fn parse_ratio(s: &str) -> f64 {
    let (n, d) = s.split_once('/').unwrap_or((s, "1"));
    let (n, d): (f64, f64) = (n.parse().unwrap_or(0.0), d.parse().unwrap_or(0.0));
    if d == 0.0 { 0.0 } else { n / d }
}

/// Creates a fresh, unique temporary directory for a test (kept on disk).
pub fn tmp(name: &str) -> PathBuf {
    tempfile::Builder::new()
        .prefix(&format!("clipper-{name}-"))
        .tempdir()
        .expect("temp dir")
        .keep()
}

/// Distinct, easily recognisable colour for frame `i`, as BGRA.
pub fn color_for(i: usize) -> [u8; 4] {
    const PALETTE: [[u8; 4]; 6] = [
        [0, 0, 255, 255],   // red
        [0, 255, 0, 255],   // green
        [255, 0, 0, 255],   // blue
        [0, 255, 255, 255], // yellow
        [255, 0, 255, 255], // magenta
        [255, 255, 0, 255], // cyan
    ];
    PALETTE[i % PALETTE.len()]
}

/// Decodes frame `n` of the clip with the `ffmpeg` CLI and returns its
/// average colour as BGRA.
pub fn decoded_frame_color(path: &Path, n: usize) -> [u8; 4] {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vf", &format!("select=eq(n\\,{n}),scale=1:1:flags=area")])
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "bgra", "-"])
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "ffmpeg failed on {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
        .as_slice()
        .try_into()
        .unwrap_or_else(|_| panic!("expected one BGRA pixel, got {} bytes", out.stdout.len()))
}

/// BT.601 limited-range conversion of a BGRA colour to (Y, U, V).
fn bgra_to_yuv([b, g, r, _]: [u8; 4]) -> (u8, u8, u8) {
    let (r, g, b) = (f64::from(r), f64::from(g), f64::from(b));
    let y = 16.0 + 0.257 * r + 0.504 * g + 0.098 * b;
    let u = 128.0 - 0.148 * r - 0.291 * g + 0.439 * b;
    let v = 128.0 + 0.439 * r - 0.368 * g - 0.071 * b;
    (y.round() as u8, u.round() as u8, v.round() as u8)
}

/// Encodes `frames` solid-colour frames with the software `mpeg4` encoder
/// (keyframe every second, no B-frames). Packet timestamps are in
/// microseconds, like the real encoder's output.
pub fn encode_mpeg4_test_pattern(
    w: u32,
    h: u32,
    fps: i32,
    frames: usize,
) -> (StreamParams, Vec<EncodedPacket>) {
    clipper_core::init().unwrap();
    let codec = ff::encoder::find(codec::Id::MPEG4).expect("mpeg4 encoder");
    let mut enc = codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .unwrap();
    enc.set_width(w);
    enc.set_height(h);
    enc.set_format(format::Pixel::YUV420P);
    enc.set_time_base(Rational(1, fps));
    enc.set_frame_rate(Some(Rational(fps, 1)));
    enc.set_gop(fps as u32);
    enc.set_max_b_frames(0);
    enc.set_bit_rate(1_000_000);
    enc.set_flags(codec::Flags::GLOBAL_HEADER);
    let mut enc = enc.open().expect("open mpeg4 encoder");

    let encoder_tb = Rational(1, fps);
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
                duration: if pkt.duration() > 0 {
                    pkt.duration()
                } else {
                    1_000_000 / i64::from(fps)
                },
                keyframe: pkt.is_key(),
            });
        }
    };

    let mut frame = frame::Video::new(format::Pixel::YUV420P, w, h);
    for i in 0..frames {
        let (y, u, v) = bgra_to_yuv(color_for(i / fps as usize));
        frame.data_mut(0).fill(y);
        frame.data_mut(1).fill(u);
        frame.data_mut(2).fill(v);
        frame.set_pts(Some(i as i64));
        enc.send_frame(&frame).unwrap();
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
    (params, packets)
}

/// Encodes `seconds` of a `freq_hz` sine (both channels) as AAC track
/// `track` at 160 kbit/s, sample 0 at `start_us`. Returns the stream
/// parameters (titled `title`) and every packet, priming packet included.
pub fn encode_aac_sine(
    track: u8,
    title: &str,
    default: bool,
    start_us: i64,
    seconds: f64,
    freq_hz: f64,
) -> (StreamParams, Vec<EncodedPacket>) {
    use clipper_core::audio::{AacEncoder, SAMPLE_RATE};
    let rate = f64::from(SAMPLE_RATE);
    let samples: Vec<f32> = (0..(seconds * rate) as usize)
        .flat_map(|i| {
            let v = (0.3 * (2.0 * std::f64::consts::PI * freq_hz * i as f64 / rate).sin()) as f32;
            [v, v]
        })
        .collect();
    let mut enc = AacEncoder::new(track, 160_000, start_us).expect("aac encoder");
    // 10 ms chunks, like the capture thread.
    let mut packets = Vec::new();
    for chunk in samples.chunks(960) {
        packets.extend(enc.push(chunk).unwrap());
    }
    packets.extend(enc.flush().unwrap());
    (enc.stream_params(title, default), packets)
}

/// Merges packet lists by dts (stable: earlier lists first on ties), as
/// [`clipper_core::replay::ReplayBuffer::snapshot`] does.
pub fn merge_by_dts(lists: Vec<Vec<EncodedPacket>>) -> Vec<EncodedPacket> {
    let mut all: Vec<(usize, EncodedPacket)> = lists
        .into_iter()
        .enumerate()
        .flat_map(|(i, l)| l.into_iter().map(move |p| (i, p)))
        .collect();
    all.sort_by_key(|(i, p)| (p.dts, *i));
    all.into_iter().map(|(_, p)| p).collect()
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: forwards the arguments the system gave us.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Creates a visible borderless white window of `width`x`height`.
pub fn create_test_window(width: i32, height: i32) -> HWND {
    // SAFETY: plain Win32 calls with valid arguments; the class name and the
    // window procedure live for the whole process.
    unsafe {
        let instance = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: w!("ClipperTestWindow"),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        // Fails harmlessly when a previous test already registered the class.
        let _ = RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("ClipperTestWindow"),
            w!("clipper test window"),
            WS_POPUP | WS_VISIBLE,
            100,
            100,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .unwrap()
    }
}

/// Pumps this thread's window messages until `done` returns true or
/// `timeout` elapses. Returns whether `done` became true.
pub fn pump_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        let mut msg = MSG::default();
        // SAFETY: `msg` is a valid out pointer.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if done() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
