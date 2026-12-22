//! The evening to share: the frames of an extract of a clip, given to the
//! page that draws the story, then the frames it drew (and the sound of the
//! clips, [`crate::recap_audio`]) made a video or a GIF.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use clipper_core::settings::Codec;
use ffmpeg_next::format::Pixel;
use ffmpeg_next::util::color;
use ffmpeg_next::{Rational, frame, picture};

use crate::EditError;
use crate::audio::aac_track;
use crate::encode::AmfSoftEncoder;
use crate::export::cancelled;
use crate::filters::even;
use crate::image::{Encoded, ImageFormat, encode_yuv};
use crate::recap_audio::Voices;
use crate::source::invalid;
use crate::video::{DrawnAs, Filter, Reader, encode_drawn};

/// What an extract leaves after it by default: a clip is saved just after
/// what it is about.
const AFTER_MS: u64 = 2_000;

/// Bitrate of the sound of a video.
const SOUND_BPS: u64 = 192_000;

/// The tries of a file that is to fit in a size: how far the progress is
/// after each.
const TRIES: [f32; 3] = [0.9, 0.97, 1.0];

/// A part of a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extract {
    pub start_ms: u64,
    pub length_ms: u64,
}

/// How late a picture may be of its time and still count: the times of a
/// clip are rounded.
const LATE_US: i64 = 1_000;

/// Where the extract of a clip of `duration_ms` starts by default.
pub fn default_start_ms(duration_ms: u64, length_ms: u64) -> u64 {
    duration_ms.saturating_sub(AFTER_MS + length_ms)
}

/// The frames of `extract` of the clip, as JPEG files, at `fps` (`(numerator,
/// denominator)`), `width` pixels wide at most: never enlarged, even sides.
/// Always as many as its length asks: past the end of the clip, its last
/// picture is given again.
pub fn extract_frames(
    clip: &Path,
    extract: Extract,
    fps: (i32, i32),
    width: u32,
    cancel: &AtomicBool,
) -> Result<Vec<Vec<u8>>, EditError> {
    let (num, den) = (i64::from(fps.0), i64::from(fps.1));
    let ms = |n: u64| i64::try_from(n).ok().and_then(|n| n.checked_mul(1_000));
    let (Some(start_us), Some(length_us)) = (ms(extract.start_ms), ms(extract.length_ms)) else {
        return Err(invalid("the extract is too long"));
    };
    if num <= 0 || den <= 0 || width < 2 {
        return Err(invalid("invalid frame rate or size of an extract"));
    }
    let slot_us = 1_000_000 * den;
    let count = ((length_us * num + slot_us / 2) / slot_us).max(1);

    cancelled(cancel)?;
    let mut reader = Reader::open(clip)?;
    reader.seek(start_us)?;
    let mut read = |cancel: &AtomicBool| -> Result<Option<(frame::Video, i64)>, EditError> {
        cancelled(cancel)?;
        let mut picture = frame::Video::empty();
        Ok(reader.read(&mut picture)?.map(|at_us| (picture, at_us)))
    };
    let mut next = read(cancel)?;
    let mut shown = None;
    let mut jpegs = JpegOf {
        width,
        filter: None,
    };
    let mut frames: Vec<Vec<u8>> = Vec::with_capacity(count as usize);
    for slot in 0..count {
        let wanted_us = start_us + slot * slot_us / num;
        // The last picture at or before the time of the frame; the first
        // one when the clip starts later.
        while let Some((_, at_us)) = &next
            && (*at_us <= wanted_us + LATE_US || (shown.is_none() && frames.is_empty()))
        {
            shown = next.take().map(|(picture, _)| picture);
            next = read(cancel)?;
        }
        match shown.take() {
            Some(mut picture) => frames.push(jpegs.of(&mut picture, slot)?),
            // The same picture as the frame before.
            None => frames.push(
                frames
                    .last()
                    .cloned()
                    .ok_or_else(|| invalid("no picture in the clip"))?,
            ),
        }
    }
    Ok(frames)
}

/// Makes JPEG files of the pictures of a clip.
struct JpegOf {
    /// Of the JPEG, at most.
    width: u32,
    /// Opened with the first picture.
    filter: Option<Filter>,
}

impl JpegOf {
    fn of(&mut self, picture: &mut frame::Video, slot: i64) -> Result<Vec<u8>, EditError> {
        picture.set_pts(Some(slot));
        let filter = match &mut self.filter {
            Some(filter) => filter,
            none => {
                let (from_w, from_h) = (picture.width(), picture.height());
                let width = even(self.width.min(from_w));
                let height =
                    even((u64::from(from_h) * u64::from(width) / u64::from(from_w.max(1))) as u32);
                // The colours of a JPEG: BT.601, full range.
                let spec = format!(
                    "scale={width}:{height}:flags=bicubic:out_color_matrix=bt601:out_range=pc,format=yuv420p"
                );
                none.insert(Filter::build(picture, Rational(1, 1), &spec, &[])?)
            }
        };
        filter.push(picture)?;
        let mut scaled = frame::Video::empty();
        if !filter.pull(&mut scaled)? {
            return Err(invalid("the filters gave no picture"));
        }
        // Same layout, full range: the name the MJPEG encoder expects.
        scaled.set_format(Pixel::YUVJ420P);
        scaled.set_color_range(color::Range::JPEG);
        scaled.set_kind(picture::Type::None);
        match encode_yuv(scaled, ImageFormat::Jpeg)? {
            Encoded::Jpeg(jpeg) => Ok(jpeg),
            Encoded::Webp(..) => Err(invalid("not a JPEG")),
        }
    }
}
/// What the drawn frames become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecapKind {
    /// An MP4: H.264 by AMF, AAC.
    Video { bitrate_bps: u64 },
    /// An animated GIF that loops, without sound.
    Gif,
}

/// The frames the page drew, and what to make of them.
#[derive(Debug, Clone)]
pub struct RecapJob {
    /// JPEG files of one size, in order.
    pub frames: Vec<PathBuf>,
    /// Frames a second, `(numerator, denominator)`.
    pub fps: (i32, i32),
    pub kind: RecapKind,
    /// [`crate::recap_sound`]; not in a GIF.
    pub sound: Option<Vec<f32>>,
    /// Those of `sound`.
    pub voices: Voices,
    /// The file is made again lighter while it is larger; the last try is
    /// kept.
    pub max_bytes: u64,
    pub out: PathBuf,
}

/// The file made of a [`RecapJob`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecapDone {
    pub path: PathBuf,
    pub bytes: u64,
    /// Whether it is no larger than asked.
    pub fits: bool,
}

/// Opens the encoder of the video of an evening, for its error: whether this
/// machine can make one.
pub fn try_video_encoder() -> Result<(), EditError> {
    let fps = Rational(30, 1);
    AmfSoftEncoder::new(Codec::H264, 1280, 720, fps, 8_000_000).map(drop)
}

/// Makes the video or the GIF `job` describes. An error or a cancel leaves
/// no file. `progress` goes from 0 to 1.
pub fn encode_recap(
    job: &RecapJob,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<RecapDone, EditError> {
    cancelled(cancel)?;
    let first = job
        .frames
        .first()
        .ok_or_else(|| invalid("no drawn frame"))?;
    let sound = match (&job.sound, job.kind) {
        (Some(samples), RecapKind::Video { .. }) => {
            Some(aac_track(samples, job.voices.title(), SOUND_BPS)?)
        }
        _ => None,
    };
    let (width, height) =
        jpeg_size(&std::fs::read(first)?).ok_or_else(|| invalid("a drawn frame is not a JPEG"))?;
    let smaller = (even(width * 3 / 4), even(height * 3 / 4));
    let slower = if i64::from(job.fps.0) > 10 * i64::from(job.fps.1) {
        (10, 1)
    } else {
        job.fps
    };
    let mut bitrate_bps = match job.kind {
        RecapKind::Video { bitrate_bps } => bitrate_bps,
        RecapKind::Gif => 0,
    };
    let mut from = 0.0;
    for (index, to) in TRIES.into_iter().enumerate() {
        let kind = match (job.kind, index) {
            (RecapKind::Video { .. }, _) => DrawnAs::Video { bitrate_bps },
            (RecapKind::Gif, 0) => DrawnAs::Gif {
                size: (even(width), even(height)),
                fps: job.fps,
            },
            (RecapKind::Gif, 1) => DrawnAs::Gif {
                size: smaller,
                fps: job.fps,
            },
            (RecapKind::Gif, _) => DrawnAs::Gif {
                size: smaller,
                fps: slower,
            },
        };
        let path = encode_drawn(
            &job.frames,
            job.fps,
            sound.as_ref(),
            kind,
            &job.out,
            cancel,
            &mut |done| progress(from + done * (to - from)),
        )?;
        let bytes = std::fs::metadata(&path)?.len();
        let fits = bytes <= job.max_bytes;
        if fits || index + 1 == TRIES.len() {
            progress(1.0);
            return Ok(RecapDone { path, bytes, fits });
        }
        std::fs::remove_file(&path)?;
        bitrate_bps =
            ((bitrate_bps as f64 * job.max_bytes as f64 / bytes as f64 * 0.95) as u64).max(100_000);
        from = to;
    }
    unreachable!("the last try returns")
}

/// `(width, height)` of the JPEG `bytes`, from its header; `None`: it is not
/// one.
pub fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut rest = bytes.strip_prefix(&[0xFF, 0xD8])?;
    loop {
        let &[0xFF, marker, high, low, ..] = rest else {
            return None;
        };
        let length = usize::from(u16::from_be_bytes([high, low]));
        // The start of a frame, but for the tables that share its numbers.
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            let &[h1, h0, w1, w0] = rest.get(5..9)? else {
                return None;
            };
            let side = |a, b| u32::from(u16::from_be_bytes([a, b]));
            return Some((side(w1, w0), side(h1, h0)));
        }
        rest = rest.get(2 + length..)?;
    }
}
#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::sync::atomic::Ordering;

    use super::*;

    static GO: AtomicBool = AtomicBool::new(false);

    /// A clip whose brightness rises by 60 a second, from 16.
    fn rising(dir: &Path, seconds: &str, size: &str) -> PathBuf {
        let path = dir.join("rising.mp4");
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-t", seconds, "-i"])
            .arg(format!(
                "color=black:size={size}:rate=30,format=yuv420p,geq=lum='16+60*T':cb=128:cr=128"
            ))
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-g",
                "30",
                "-bf",
                "0",
            ])
            .arg(&path)
            .output()
            .expect("failed to run ffmpeg (is it on PATH?)");
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        path
    }

    /// The size and the mean brightness (0 to 255, limited range as the
    /// clip) of a JPEG.
    fn seen(dir: &Path, jpeg: &[u8]) -> (String, f64) {
        let path = dir.join("seen.jpg");
        std::fs::write(&path, jpeg).unwrap();
        let [r, g, b] = crate::image::tests::mean_rgb(&path);
        let grey = (r + g + b) / 3.0;
        (
            crate::image::tests::probe(&path),
            16.0 + grey * 219.0 / 255.0,
        )
    }

    #[test]
    fn an_extract_leaves_two_seconds_after_it() {
        assert_eq!(default_start_ms(30_000, 1_500), 26_500);
        assert_eq!(default_start_ms(3_000, 1_500), 0);
        assert_eq!(default_start_ms(0, 1_500), 0);
    }

    #[test]
    fn frames_are_those_of_the_clip_at_their_time() {
        let dir = tempfile::tempdir().unwrap();
        let clip = rising(dir.path(), "4", "640x360");
        let extract = Extract {
            start_ms: 1_400,
            length_ms: 1_500,
        };
        let frames = extract_frames(&clip, extract, (30, 1), 320, &GO).unwrap();
        assert_eq!(frames.len(), 45);
        for at in [0usize, 15, 44] {
            let (size, light) = seen(dir.path(), &frames[at]);
            assert_eq!(size, "mjpeg,320,180");
            let expected = 16.0 + 60.0 * (1.4 + at as f64 / 30.0);
            assert!(
                (light - expected).abs() < 4.0,
                "{at}: {light} for {expected}"
            );
        }
    }

    #[test]
    fn a_slower_rate_gives_fewer_frames() {
        let dir = tempfile::tempdir().unwrap();
        let clip = rising(dir.path(), "3", "640x360");
        let extract = Extract {
            start_ms: 0,
            length_ms: 800,
        };
        let frames = extract_frames(&clip, extract, (25, 2), 320, &GO).unwrap();
        assert_eq!(frames.len(), 10);
        let (_, light) = seen(dir.path(), &frames[5]);
        assert!((light - (16.0 + 60.0 * 0.4)).abs() < 4.0, "{light}");
    }

    #[test]
    fn past_the_end_the_last_picture_stays() {
        let dir = tempfile::tempdir().unwrap();
        let clip = rising(dir.path(), "1", "640x360");
        let extract = Extract {
            start_ms: 0,
            length_ms: 1_500,
        };
        let frames = extract_frames(&clip, extract, (30, 1), 320, &GO).unwrap();
        assert_eq!(frames.len(), 45);
        assert_ne!(frames[27], frames[29]);
        assert!(frames[29..].iter().all(|frame| *frame == frames[29]));

        let after = Extract {
            start_ms: 60_000,
            length_ms: 100,
        };
        let frames = extract_frames(&clip, after, (30, 1), 320, &GO).unwrap();
        assert_eq!(frames.len(), 3);
        let (_, light) = seen(dir.path(), &frames[0]);
        assert!(light > 65.0, "{light}");
    }

    #[test]
    fn a_small_clip_is_not_enlarged() {
        let dir = tempfile::tempdir().unwrap();
        let clip = rising(dir.path(), "1", "322x182");
        let extract = Extract {
            start_ms: 0,
            length_ms: 100,
        };
        let frames = extract_frames(&clip, extract, (30, 1), 1280, &GO).unwrap();
        assert_eq!(seen(dir.path(), &frames[0]).0, "mjpeg,322,182");
    }

    #[test]
    fn the_size_of_a_jpeg_is_in_its_header() {
        let dir = tempfile::tempdir().unwrap();
        let clip = rising(dir.path(), "1", "322x182");
        let extract = Extract {
            start_ms: 0,
            length_ms: 34,
        };
        let frames = extract_frames(&clip, extract, (30, 1), 1280, &GO).unwrap();
        assert_eq!(jpeg_size(&frames[0]), Some((322, 182)));
        for cut in [0, 2, 4, 20] {
            assert_eq!(jpeg_size(&frames[0][..cut]), None, "{cut}");
        }
        assert_eq!(jpeg_size(b"\x89PNG\r\n\x1a\n"), None);
    }

    #[test]
    fn a_cancelled_reading_gives_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let clip = rising(dir.path(), "1", "640x360");
        let cancel = AtomicBool::new(false);
        cancel.store(true, Ordering::SeqCst);
        let extract = Extract {
            start_ms: 0,
            length_ms: 500,
        };
        let refused = extract_frames(&clip, extract, (30, 1), 320, &cancel);
        assert!(matches!(refused, Err(EditError::Cancelled)));
        let missing = extract_frames(&dir.path().join("no.mp4"), extract, (30, 1), 320, &GO);
        assert!(missing.is_err());
    }
}
