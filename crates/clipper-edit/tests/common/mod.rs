//! Test clips and checks shared by the integration tests of the editor
//! engine. The clips are made by the full `ffmpeg` of the `PATH` (libx264 /
//! libx265: for the test sources only, never for the app) and checked with
//! `ffprobe`.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// Peak of the tones of the test clips, full scale being 1.
pub const TONE_PEAK: f32 = 0.5;

/// A test clip: `testsrc2` video without B-frames, one keyframe every
/// `keyint` frames, and one AAC track (48 kHz, stereo) per entry of `tracks`.
#[derive(Debug, Clone)]
pub struct ClipSpec<'a> {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub seconds: u32,
    /// `"libx264"` or `"libx265"`.
    pub codec: &'a str,
    /// Frames between two keyframes; `fps`: one per second.
    pub keyint: u32,
    /// `(title, frequency in Hz)` of each audio track, in order. An empty
    /// title: a track without title; 0 Hz: silence. The tones peak at
    /// `peak`.
    pub tracks: Vec<(&'a str, f32)>,
    /// Peak of the tones, full scale being 1: [`TONE_PEAK`] by default.
    pub peak: f32,
}

impl Default for ClipSpec<'_> {
    /// 640×360, 30 fps, 8 s, libx264, one keyframe per second, the five
    /// tracks of a recording.
    fn default() -> Self {
        ClipSpec {
            width: 640,
            height: 360,
            fps: 30,
            seconds: 8,
            codec: "libx264",
            keyint: 30,
            tracks: vec![
                ("Mix", 440.0),
                ("Jeu", 220.0),
                ("Voix", 0.0),
                ("Micro", 660.0),
                ("Jeu + Voix + Micro", 330.0),
            ],
            peak: TONE_PEAK,
        }
    }
}

/// Writes the clip `spec` at `path` (an `.mp4`; folders created, an existing
/// file replaced).
pub fn make_clip(path: &Path, spec: &ClipSpec) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("create the folder of the test clip");
    }
    let seconds = spec.seconds.to_string();
    let keyint = spec.keyint.to_string();
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error", "-y", "-f", "lavfi", "-t", &seconds, "-i"]);
    command.arg(format!(
        "testsrc2=size={}x{}:rate={}",
        spec.width, spec.height, spec.fps
    ));
    for &(_, hz) in &spec.tracks {
        let source = if hz > 0.0 {
            let tone = format!("{}*sin(2*PI*{hz}*t)", spec.peak);
            format!("aevalsrc=exprs={tone}|{tone}:sample_rate=48000")
        } else {
            "anullsrc=sample_rate=48000:channel_layout=stereo".to_string()
        };
        command.args(["-f", "lavfi", "-t", &seconds, "-i", &source]);
    }
    command.args(["-map", "0:v"]);
    for input in 1..=spec.tracks.len() {
        command.args(["-map", &format!("{input}:a")]);
    }
    command.args(["-c:v", spec.codec, "-preset", "ultrafast"]);
    command.args(["-pix_fmt", "yuv420p", "-bf", "0", "-g", &keyint]);
    match spec.codec {
        "libx264" => {
            command.args(["-keyint_min", &keyint, "-sc_threshold", "0"]);
        }
        "libx265" => {
            command.args(["-tag:v", "hvc1", "-x265-params"]);
            command.arg(format!(
                "keyint={keyint}:min-keyint={keyint}:scenecut=0:bframes=0:log-level=error"
            ));
        }
        other => panic!("unknown codec of a test clip: {other}"),
    }
    command.args(["-c:a", "aac", "-b:a", "128k", "-ar", "48000", "-ac", "2"]);
    for (index, (title, _)) in spec.tracks.iter().enumerate() {
        if !title.is_empty() {
            command.arg(format!("-metadata:s:a:{index}"));
            command.arg(format!("title={title}"));
        }
    }
    let out = command
        .arg(path)
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "ffmpeg could not write {}: {}",
        path.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Creates a fresh, unique temporary directory for a test (kept on disk).
pub fn tmp(name: &str) -> PathBuf {
    tempfile::Builder::new()
        .prefix(&format!("clipper-edit-{name}-"))
        .tempdir()
        .expect("temp dir")
        .keep()
}

/// Container and stream facts reported by ffprobe.
#[derive(Debug, Clone)]
pub struct Probe {
    /// Names of the container, e.g. `matroska,webm` or
    /// `mov,mp4,m4a,3gp,3g2,mj2`.
    pub format_name: String,
    pub duration_s: f64,
    pub streams: Vec<ProbeStream>,
}

/// One stream as reported by ffprobe. `width`/`height` are 0 for non-video
/// streams.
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
    /// The lowest frame rate that shows every picture at its time
    /// (`r_frame_rate`).
    pub r_fps: f64,
    /// Track title, empty if absent.
    pub title: String,
    /// Whether the stream carries the "default" disposition.
    pub default: bool,
    pub start_time_s: f64,
    pub duration_s: f64,
    pub bit_rate: u64,
}

/// Runs `ffprobe -v error -show_format -show_streams -of json` on `path`.
pub fn ffprobe(path: &Path) -> Probe {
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
                r_fps: parse_ratio(s["r_frame_rate"].as_str().unwrap_or("0/0")),
                title: s["tags"]["title"]
                    .as_str()
                    .or(s["tags"]["name"].as_str())
                    .unwrap_or_default()
                    .to_owned(),
                default: s["disposition"]["default"].as_u64() == Some(1),
                start_time_s: num(&s["start_time"]),
                duration_s: num(&s["duration"]),
                bit_rate: num(&s["bit_rate"]) as u64,
            }
        })
        .collect();
    Probe {
        format_name: json["format"]["format_name"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        duration_s: num(&json["format"]["duration"]),
        streams,
    }
}

fn parse_ratio(s: &str) -> f64 {
    let (n, d) = s.split_once('/').unwrap_or((s, "1"));
    let (n, d): (f64, f64) = (n.parse().unwrap_or(0.0), d.parse().unwrap_or(0.0));
    if d == 0.0 { 0.0 } else { n / d }
}

/// The types of the top-level boxes of the MP4 at `path`, in file order
/// (`ftyp`, `moov`, `mdat`…). `moov` before `mdat`: a faststart file.
pub fn mp4_boxes(path: &Path) -> Vec<String> {
    let data = std::fs::read(path).expect("read the MP4");
    let mut boxes = Vec::new();
    let mut at = 0usize;
    while at + 8 <= data.len() {
        let size = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        boxes.push(String::from_utf8_lossy(&data[at + 4..at + 8]).into_owned());
        let size = match size {
            // To the end of the file.
            0 => break,
            // 64-bit size after the type.
            1 if at + 16 <= data.len() => {
                u64::from_be_bytes(data[at + 8..at + 16].try_into().unwrap()) as usize
            }
            size if size >= 8 => size,
            _ => break,
        };
        at = at.saturating_add(size);
    }
    boxes
}

/// Whether the MP4 at `path` has its `moov` box before its `mdat` box.
pub fn is_faststart(path: &Path) -> bool {
    let boxes = mp4_boxes(path);
    let position = |name: &str| boxes.iter().position(|b| b == name);
    match (position("moov"), position("mdat")) {
        (Some(moov), Some(mdat)) => moov < mdat,
        _ => false,
    }
}
