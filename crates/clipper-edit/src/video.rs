//! Re-encoded pictures: the precise export and the preview proxy.
//!
//! The pictures of the kept parts are decoded in software, on a thread of
//! their own at the lowest priority (the decoder starts none), go through
//! an FFmpeg filter graph that ends in NV12, BT.709, limited range
//! (what [`MemoryEncoder`] says its pictures are), and are encoded by the graphics card.
//! An animated GIF is the exception: the clip is read twice, once for the
//! palette of all its pictures ([`gif_palette`]), once for the pictures, which
//! its graph ends in `pal8` with that palette ([`gif_filter_at`]), encoded in
//! software ([`GifEncoder`]). Neither pass keeps the pictures.
//! Each kept part is read from the keyframe before its start; the pictures
//! outside the part are decoded and thrown away. In the copy the pictures
//! follow each other on a grid of `1/fps`.
//!
//! The caller chooses the thread (and its priority) of the filters, the
//! encoder and the writing; FFmpeg starts no thread of its own.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use clipper_core::mux::StreamParams;
use clipper_core::replay::StreamKind;
use clipper_core::settings::Codec;
use ffmpeg_next::format::Pixel;
use ffmpeg_next::format::context::Input;
use ffmpeg_next::{
    self as ff, Packet, Rational, Rescale, codec, ffi, filter, frame, picture, threading,
};

use crate::audio::{AudioPacket, audio_streams, render_audio_with};
use crate::encode::{MemoryEncoder, GifEncoder};
use crate::export::{Sound, cancelled, out_path};
use crate::filters::{
    GIF_PALETTE_INPUT, OVERLAY_INPUT, gif_filter_over, gif_palette_filter_over, overlaid,
    proxy_filter, vertical_frame,
};
#[cfg(test)]
use crate::filters::{gif_filter_at, gif_palette_filter_at};
use crate::model::{Container, Rect};
use crate::moves::{FrameKey, center_at};
use crate::mux::Writer;
use crate::source::{
    MICROS, VideoStream, failed, invalid, keep_only, next_packet, open, video_stream,
};
use crate::{EditError, ExportPlan, SourceInfo};

/// Threads of the video decoder. One: libavcodec starts no thread of its
/// own (they would run at the normal priority, against a running game); the
/// pictures are decoded on the thread that asks for them, which is one of
/// ours, at the lowest priority (`decode_parts`).
const DECODER_THREADS: usize = 1;

/// Threads of the filter graph. One: the filters run on the caller's thread,
/// at its priority.
const FILTER_THREADS: c_int = 1;

/// Video bitrate of the preview proxy.
const PROXY_BITRATE_BPS: u64 = 8_000_000;

/// Share of the progress of a precise export that is the rendering of the
/// sound, when there is some: the pictures are what takes time.
const PRECISE_AUDIO_SHARE: f32 = 0.1;

/// Share of the progress of the pictures of a GIF that is its first pass,
/// the palette: the clip is decoded and filtered twice, once in each pass.
const GIF_PALETTE_SHARE: f32 = 0.5;

/// Share of the progress of an export without video that is the rendering
/// of the sound: the rest is only writing.
const SOUND_RENDER_SHARE: f32 = 0.9;

/// How every graph ends: the format of the pictures of [`MemoryEncoder`],
/// and the colours it says they have. The conversion (matrix and range
/// included) is done by the scaler FFmpeg inserts where the graph needs it,
/// in the same pass as the change of pixel format.
const OUTPUT: &str = "format=pix_fmts=nv12:color_spaces=bt709:color_ranges=tv";

/// The filter graph `filter` (a filter of [`crate::video_filter`] or
/// [`crate::proxy_filter`]) with its end replaced by [`OUTPUT`].
fn graph_spec(filter: &str) -> String {
    match filter.strip_suffix("format=nv12") {
        Some(head) => format!("{head}{OUTPUT}"),
        None if filter.is_empty() => OUTPUT.to_string(),
        None => format!("{filter},{OUTPUT}"),
    }
}

/// The pictures of a clip, decoded in display order.
pub(crate) struct Reader {
    input: Input,
    video: VideoStream,
    decoder: ff::decoder::Video,
    packet: Packet,
    /// The end of the file was reached: the decoder gives what it holds.
    drained: bool,
}

impl Reader {
    pub(crate) fn open(path: &Path) -> Result<Reader, EditError> {
        let mut input = open(path)?;
        let video = video_stream(&input)?;
        let mut context = codec::Context::from_parameters(video.parameters.clone())
            .map_err(failed("cannot read the video format"))?;
        context.set_threading(threading::Config {
            kind: threading::Type::Frame,
            count: DECODER_THREADS,
        });
        let decoder = context
            .decoder()
            .video()
            .map_err(failed("cannot open the video decoder"))?;
        keep_only(&mut input, video.index, false);
        Ok(Reader {
            input,
            video,
            decoder,
            packet: Packet::empty(),
            drained: false,
        })
    }

    /// Moves the reading to the keyframe at `at_us`, or the one before.
    pub(crate) fn seek(&mut self, at_us: i64) -> Result<(), EditError> {
        let stream =
            c_int::try_from(self.video.index).map_err(|_| invalid("stream index out of range"))?;
        let timestamp = seek_timestamp(at_us, self.video.time_base);
        // SAFETY: the context is valid while `input` lives.
        let sought = unsafe {
            ffi::av_seek_frame(
                self.input.as_mut_ptr(),
                stream,
                timestamp,
                ffi::AVSEEK_FLAG_BACKWARD,
            )
        };
        if sought < 0 {
            return Err(failed("cannot seek in the clip")(ff::Error::from(sought)));
        }
        self.decoder.flush();
        self.drained = false;
        Ok(())
    }

    /// Decodes the next picture into `picture` and returns its time on the
    /// clock of the clip, in µs; `None` at the end of the clip. A packet the
    /// decoder refuses (damaged) is skipped, and so is a picture without a
    /// timestamp. Once the file is read to its end, an error of the decoder
    /// is returned: the pictures it still held are not silently left out.
    pub(crate) fn read(&mut self, picture: &mut frame::Video) -> Result<Option<i64>, EditError> {
        loop {
            match self.decoder.receive_frame(picture) {
                Ok(()) => {
                    if let Some(pts) = picture.timestamp().or(picture.pts()) {
                        return Ok(Some(pts.rescale(self.video.time_base, MICROS).max(0)));
                    }
                    continue;
                }
                // Everything was given.
                Err(ff::Error::Eof) => return Ok(None),
                // The decoder wants more.
                Err(ff::Error::Other { errno }) if errno == ff::util::error::EAGAIN => {
                    if self.drained {
                        return Ok(None);
                    }
                }
                Err(e) if self.drained => {
                    return Err(failed("cannot decode the end of the clip")(e));
                }
                // A damaged picture in the middle of the clip: skipped.
                Err(_) => {}
            }
            // The decoder has just said it takes a packet: none is lost.
            match next_packet(&mut self.input, self.video.index, &mut self.packet)? {
                Some(()) => {
                    let _ = self.decoder.send_packet(&self.packet);
                }
                None => {
                    match self.decoder.send_eof() {
                        Ok(()) | Err(ff::Error::Eof) => {}
                        Err(e) => return Err(failed("cannot decode the end of the clip")(e)),
                    }
                    self.drained = true;
                }
            }
        }
    }
}

/// The timestamp to seek, in `time_base`, to land on the keyframe the
/// analysis saw at `at_us`. In a time base finer than the µs, that time is
/// the timestamp of the keyframe rounded: half a µs of ticks is added, so
/// that the seek (to the keyframe at or before) does not stop one keyframe
/// early. No other keyframe is that near.
fn seek_timestamp(at_us: i64, time_base: Rational) -> i64 {
    let timestamp = at_us.rescale(MICROS, time_base);
    let ticks_per_s = i64::from(time_base.denominator());
    let us_per_s = i64::from(time_base.numerator()).saturating_mul(1_000_000);
    if us_per_s <= 0 || ticks_per_s <= us_per_s {
        return timestamp;
    }
    // Half a µs, in ticks, rounded up.
    timestamp.saturating_add((ticks_per_s + 2 * us_per_s - 1) / (2 * us_per_s))
}

/// Pictures decoded ahead of the filters: enough for the two threads never
/// to wait for each other for long, few enough to hold little memory (a
/// 3440 × 1440 picture is 7 MB).
const QUEUE: usize = 4;

/// Where the pictures of a copy come from.
enum Pictures<'a> {
    /// The parts of a clip its job keeps.
    Clip(Reader),
    /// Frames drawn by the page: JPEG files, one per slot.
    Drawn(&'a [PathBuf]),
}

/// What the decoding thread gives: a picture and its slot in the copy.
type Decoded = Result<(frame::Video, i64), EditError>;

/// The decoding must not take CPU time from a game, on whatever thread the
/// export was asked.
fn lower_thread_priority() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
    };
    // SAFETY: the pseudo-handle of the current thread is always valid. A
    // refusal leaves the thread as it is: the export still works.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
}

/// The decoding thread: decodes the pictures of the parts `job` keeps of the
/// clip of `reader` and sends each with its slot to `pictures`, then an
/// error if there is one. Ends when the clip does, at the cancellation, or
/// when nobody listens any more.
fn decode_parts(
    mut reader: Reader,
    job: &Job,
    fps: Rational,
    cancel: &AtomicBool,
    pictures: &SyncSender<Decoded>,
) -> Result<(), EditError> {
    let info = job.info;
    // The last keyframe the reading is known to have reached: a part is
    // sought only when a later keyframe starts it.
    let mut reached_us = info.keyframes_us.first().copied().unwrap_or(0);
    let keyframe_to_seek = |reached_us: i64, from_us: i64| {
        info.keyframes_us
            .iter()
            .rev()
            .copied()
            .find(|&keyframe| keyframe <= from_us)
            .filter(|&keyframe| keyframe > reached_us)
    };
    let speed_of = |part: usize| job.speeds.get(part).copied().unwrap_or(1.0);
    let mut pacer = Pacer::new(fps, info.fps, job_slots_us(job));
    pacer.set_speed(speed_of(0));
    // The last picture sent, when it is of a slowed part (it is shown again
    // until the next one), and where its part ends in the copy.
    let mut held: Option<(frame::Video, i64)> = None;
    let mut picture = frame::Video::empty();
    // The part being read, and where it starts in the copy.
    let mut part = 0;
    let mut offset_us = 0i64;
    if let Some(&(from_us, _)) = job.segments.first()
        && let Some(keyframe) = keyframe_to_seek(reached_us, from_us)
    {
        reader.seek(keyframe)?;
        reached_us = keyframe;
    }
    loop {
        cancelled(cancel)?;
        let Some(pts_us) = reader.read(&mut picture)? else {
            break;
        };
        reached_us = reached_us.max(pts_us);
        let mut moved = false;
        while let Some(&(from_us, to_us)) = job.segments.get(part)
            && pts_us >= to_us
        {
            offset_us = offset_us.saturating_add(copy_length(to_us - from_us, speed_of(part)));
            part += 1;
            moved = true;
        }
        let Some(&(from_us, to_us)) = job.segments.get(part) else {
            break;
        };
        let speed = speed_of(part);
        if moved {
            pacer.set_speed(speed);
            if let Some(keyframe) = keyframe_to_seek(reached_us, from_us) {
                reader.seek(keyframe)?;
                reached_us = keyframe;
                continue;
            }
        }
        if pts_us < from_us {
            continue;
        }
        // In the copy, a part lasts its length divided by its speed, and
        // so does the time of a picture into it.
        let placed = pacer.place(offset_us.saturating_add(copy_length(pts_us - from_us, speed)));
        if let Some((last, _)) = &held {
            for slot in placed.repeat {
                if pictures.send(Ok((same_picture(last)?, slot))).is_err() {
                    return Ok(());
                }
            }
        }
        if let Some(slot) = placed.slot {
            // At the time of the picture itself, not of its slot: a frame
            // that jumps with a cut jumps on the right picture.
            if let Some(center) = center_at(job.moves, pts_us as f64 / 1000.0) {
                let area = vertical_frame(center, picture.width(), picture.height());
                cut_to(&mut picture, area)?;
            }
            held = if speed < 1.0 {
                let end_us = offset_us.saturating_add(copy_length(to_us - from_us, speed));
                Some((same_picture(&picture)?, end_us))
            } else {
                None
            };
            // A new picture each time: this one leaves for the other thread.
            let decoded = std::mem::replace(&mut picture, frame::Video::empty());
            if pictures.send(Ok((decoded, slot))).is_err() {
                // The other thread has stopped (an error of its own).
                return Ok(());
            }
        }
    }
    // The last picture of a slowed part is shown to the end of its part.
    if let Some((last, end_us)) = held {
        for slot in pacer.end(end_us) {
            if pictures.send(Ok((same_picture(&last)?, slot))).is_err() {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// How long `length_us` of a part played at `speed` lasts in the copy, in
/// µs; at the speed of the clip, exactly `length_us`.
fn copy_length(length_us: i64, speed: f64) -> i64 {
    if speed == 1.0 {
        length_us
    } else {
        // `as` stops at the largest number.
        (length_us as f64 / speed).round() as i64
    }
}

/// Leaves only `area` of `picture`, inside it and on even coordinates: no
/// sample is copied.
fn cut_to(picture: &mut frame::Video, area: Rect) -> Result<(), EditError> {
    let (width, height) = (picture.width(), picture.height());
    if area.x + area.w > width || area.y + area.h > height {
        return Err(EditError::Invalid(format!(
            "cannot cut {area:?} out of a {width}x{height} picture"
        )));
    }
    // SAFETY: `picture` holds a valid frame, and the area is inside it.
    let done = unsafe {
        let raw = picture.as_mut_ptr();
        (*raw).crop_left = area.x as usize;
        (*raw).crop_right = (width - area.x - area.w) as usize;
        (*raw).crop_top = area.y as usize;
        (*raw).crop_bottom = (height - area.y - area.h) as usize;
        ffi::av_frame_apply_cropping(raw, ffi::AV_FRAME_CROP_UNALIGNED as c_int)
    };
    if done < 0 {
        return Err(failed("cannot cut a picture")(ff::Error::from(done)));
    }
    Ok(())
}

/// `picture` once more: another frame for the same samples (none is
/// copied), to be given its own slot.
fn same_picture(picture: &frame::Video) -> Result<frame::Video, EditError> {
    // SAFETY: `picture` holds a valid frame; `av_frame_clone` gives a new
    // frame that references its data, or null when memory runs out. The
    // new frame is owned by the `frame::Video` that wraps it.
    unsafe {
        let copy = ffi::av_frame_clone(picture.as_ptr());
        if copy.is_null() {
            return Err(EditError::Ffmpeg(
                "cannot repeat a picture: out of memory".into(),
            ));
        }
        Ok(frame::Video::wrap(copy))
    }
}

/// What [`Pacer::place`] says of a picture.
struct Placed {
    /// The slots left free before it, in which the picture before it (of a
    /// slowed part) is shown again; empty otherwise.
    repeat: std::ops::Range<i64>,
    /// Its own slot; `None`: there is no slot for it.
    slot: Option<i64>,
}

/// Places the pictures of the copy on its grid of `1/fps`.
///
/// The pictures of a clip of the rate of the copy get the slots 0, 1, 2…,
/// across the cuts too: one is dropped only when it is a whole slot or more
/// early. Of a clip of a higher rate, the slot `n` is the first picture that
/// is not before `n/fps` by half a picture of the clip (a quarter of a slot
/// at least) or more: of twice the
/// rate, every other picture is kept, from the first. A picture that would be
/// a whole slot or more late (a hole in the source, pictures lost by the
/// cuts) jumps to its slot: the pictures never drift from the sound by more
/// than one of them.
///
/// The copy has as many slots as its length says, rounded, and one at least:
/// a picture past the last one is dropped.
///
/// A part may be played at another speed ([`Pacer::set_speed`]); the times
/// given are those of the copy (the time into the part divided by its
/// speed). A faster part is a clip of a higher rate: its pictures are
/// dropped as said above. The pictures of a slower part are more than a slot
/// apart: each takes the slot nearest to its time, and is shown again in
/// the slots left free until the next one ([`Pacer::place`]) or the end of
/// its part ([`Pacer::end`]), so that the copy has a picture in every slot.
struct Pacer {
    /// Pictures per µs.
    rate: f64,
    /// Pictures per second of the copy, and of the clip.
    fps: f64,
    source_fps: f64,
    /// Whether the part being placed is slowed.
    slow: bool,
    /// Whether the last picture given a slot was of a slowed part: it
    /// fills the slots left free after it.
    held: bool,
    /// How early, in slots, a picture has no slot: a whole one, or half a
    /// picture of the clip when it has more pictures than the copy (a
    /// quarter of a slot at least).
    early: f64,
    /// The slots of the copy.
    slots: i64,
    /// The next free slot.
    next: i64,
}

impl Pacer {
    /// For a copy of `length_us` at `fps`, of a clip of `source_fps`
    /// (`(numerator, denominator)`).
    fn new(fps: Rational, source_fps: (i32, i32), length_us: i64) -> Pacer {
        let fps = f64::from(fps.numerator()) / f64::from(fps.denominator());
        let source_fps = f64::from(source_fps.0) / f64::from(source_fps.1);
        let rate = fps / 1e6;
        Pacer {
            rate,
            fps,
            source_fps,
            slow: false,
            held: false,
            early: Pacer::early(fps, source_fps, 1.0),
            // `as` stops at the largest number: a copy without an end has
            // every slot.
            slots: ((length_us as f64 * rate).round() as i64).max(1),
            next: 0,
        }
    }

    /// How early, in slots, a picture of a clip of `source_fps` played at
    /// `speed` has no slot in a copy at `fps`: half a picture of the clip
    /// as it is played when that gives more pictures than slots, a whole
    /// slot otherwise. The least it can be (a quarter of a slot, for the
    /// rate a clip says) is as much shorter as the part is faster: there,
    /// the pictures really come that often.
    fn early(fps: f64, source_fps: f64, speed: f64) -> f64 {
        // More pictures than slots: half a picture of the clip, in slots.
        // A clip of the rate of the copy, slower, or of an unknown rate: its
        // pictures are a slot apart, and only a whole slot is too early (a
        // picture that comes a little early is not dropped).
        // A quarter of a slot at least: a clip of changing rate may say a
        // rate far above the one its pictures come at, and one of them a
        // little early must keep its slot.
        let played_fps = source_fps * speed;
        if played_fps.is_finite() && played_fps > fps {
            (fps / played_fps / 2.0).max(0.25 / speed.max(1.0))
        } else {
            1.0
        }
    }

    /// The pictures placed from now on are of a part played at `speed`:
    /// they come `speed` times as often as the clip says.
    fn set_speed(&mut self, speed: f64) {
        self.early = Pacer::early(self.fps, self.source_fps, speed);
        self.slow = speed < 1.0;
    }

    /// The slot of the picture shown `at_us` into the copy, and the slots
    /// before it in which the picture before it is to be shown again.
    fn place(&mut self, at_us: i64) -> Placed {
        let free = self.next;
        let slot = self.slot(at_us);
        let repeat = match slot {
            Some(slot) if self.held => free..slot,
            _ => free..free,
        };
        if slot.is_some() {
            self.held = self.slow;
        }
        Placed { repeat, slot }
    }

    /// The slots in which the last picture is to be shown again, when it
    /// is of a slowed part that ends `end_us` into the copy: those left to
    /// the end of its part (and of the copy).
    fn end(&mut self, end_us: i64) -> std::ops::Range<i64> {
        if !self.held {
            return self.next..self.next;
        }
        self.held = false;
        let end = ((end_us as f64 * self.rate).round() as i64).min(self.slots);
        let free = self.next;
        self.next = end.max(free);
        free..self.next
    }

    /// The slot of the picture shown `at_us` into the copy; `None`: there is
    /// no slot for it.
    fn slot(&mut self, at_us: i64) -> Option<i64> {
        let wanted = at_us as f64 * self.rate;
        let early = self.next as f64 - wanted;
        if early >= self.early {
            return None;
        }
        let slot = if self.slow {
            // More than a slot apart: each at the slot nearest to its time.
            (wanted.round() as i64).max(self.next)
        } else if early <= -1.0 {
            wanted.round() as i64
        } else {
            self.next
        };
        if slot >= self.slots {
            return None;
        }
        self.next = slot + 1;
        Some(slot)
    }
}

/// Whether `format` (the format string of a log message of FFmpeg) is the
/// one `palettegen` warns with each time two colours of its palette are the
/// same (« Duped color: … »): a line per colour, of no use to anyone, at
/// every GIF of a picture with few colours.
fn is_duped_colour(format: &CStr) -> bool {
    format.to_bytes().starts_with(b"Duped color")
}

/// The log callback of FFmpeg once a GIF was made: the default one (the
/// level `clipper_core::init` set still applies), without the duped colours
/// of `palettegen`. Every other message is logged as before.
///
/// # Safety
///
/// Called by FFmpeg only, with the arguments of a log callback.
unsafe extern "C" fn log_but_duped_colours(
    class: *mut c_void,
    level: c_int,
    format: *const c_char,
    args: ffi::va_list,
) {
    // SAFETY: FFmpeg gives the format string of the message, a C string
    // that lives for the call; the arguments are passed on untouched.
    unsafe {
        if !format.is_null() && is_duped_colour(CStr::from_ptr(format)) {
            return;
        }
        ffi::av_log_default_callback(class, level, format, args);
    }
}

/// Has FFmpeg leave out the duped colours of `palettegen` from its log (see
/// [`log_but_duped_colours`]); done once, before the first filter graph.
fn silence_duped_colours() {
    static ONCE: Once = Once::new();
    // SAFETY: the callback is a function of this crate, never unloaded, and
    // FFmpeg lets the callback be set at any time.
    ONCE.call_once(|| unsafe { ffi::av_log_set_callback(Some(log_but_duped_colours)) });
}

/// What a filter graph was built for: the pictures it accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape {
    format: Pixel,
    width: u32,
    height: u32,
}

/// The colours of a picture: its matrix and range, guessed when the clip
/// does not say them. `None`: not a YUV picture (the scaler knows).
fn colours(picture: &frame::Video) -> Option<(ffi::AVColorSpace, ffi::AVColorRange)> {
    use ffi::AVColorRange::*;
    use ffi::AVColorSpace::*;
    let format: ffi::AVPixelFormat = picture.format().into();
    // SAFETY: the descriptor of a pixel format is static; null when unknown.
    let rgb = unsafe {
        let descriptor = ffi::av_pix_fmt_desc_get(format);
        descriptor.is_null() || (*descriptor).flags & ffi::AV_PIX_FMT_FLAG_RGB as u64 != 0
    };
    if rgb {
        return None;
    }
    // SAFETY: `picture` holds a valid frame.
    let (space, range) = unsafe {
        let raw = picture.as_ptr();
        ((*raw).colorspace, (*raw).color_range)
    };
    let space = match space {
        // What players assume of a clip that does not say: BT.709 from HD
        // up (every clip of the app says BT.709), BT.601 below.
        AVCOL_SPC_UNSPECIFIED | AVCOL_SPC_RESERVED | AVCOL_SPC_RGB => {
            if picture.width() >= 1280 || picture.height() > 576 {
                AVCOL_SPC_BT709
            } else {
                AVCOL_SPC_SMPTE170M
            }
        }
        space => space,
    };
    let range = match range {
        AVCOL_RANGE_JPEG => AVCOL_RANGE_JPEG,
        AVCOL_RANGE_MPEG => AVCOL_RANGE_MPEG,
        _ => match picture.format() {
            Pixel::YUVJ420P
            | Pixel::YUVJ422P
            | Pixel::YUVJ444P
            | Pixel::YUVJ440P
            | Pixel::YUVJ411P => AVCOL_RANGE_JPEG,
            _ => AVCOL_RANGE_MPEG,
        },
    };
    Some((space, range))
}

/// A filter graph from the pictures of the clip to those of the encoder:
/// NV12, BT.709, limited range (`pal8` for a GIF). Timestamps count pictures
/// (`1/fps`), in as out. The graph of a screenshot ([`crate::image_edit`])
/// ends in what its own `spec` says.
pub(crate) struct Filter {
    graph: filter::Graph,
    shape: Shape,
    colours: Option<(ffi::AVColorSpace, ffi::AVColorRange)>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// One picture: the time base of the pictures given, and of those
    /// taken.
    slot: Rational,
    /// The time base the graph gives its pictures: `slot`, unless one of
    /// its filters chose another.
    out_time_base: Rational,
}

impl Filter {
    /// The graph `spec` (see [`graph_spec`]) for pictures like `first`.
    #[cfg(test)]
    fn new(first: &frame::Video, fps: Rational, spec: &str) -> Result<Filter, EditError> {
        Filter::build(first, fps, spec, &[])
    }

    /// The graph `spec` of the second pass of a GIF ([`gif_filter_at`]) for
    /// pictures like `first`, drawn with `palette` (what the first pass
    /// gave, left to the caller): the palette is given to the graph here,
    /// once and for all its pictures.
    #[cfg(test)]
    fn with_palette(
        first: &frame::Video,
        fps: Rational,
        spec: &str,
        palette: &frame::Video,
    ) -> Result<Filter, EditError> {
        Filter::build(first, fps, spec, &[(GIF_PALETTE_INPUT, palette)])
    }

    /// The graph `spec` for pictures like `first`, with a still picture
    /// given to each of its other inputs (`(name, picture)`: the palette of
    /// a GIF, [`GIF_PALETTE_INPUT`]; the overlay layer, [`OVERLAY_INPUT`]):
    /// each is given here, once and for all the pictures, and left to the
    /// caller.
    pub(crate) fn build(
        first: &frame::Video,
        fps: Rational,
        spec: &str,
        stills: &[(&str, &frame::Video)],
    ) -> Result<Filter, EditError> {
        clipper_core::init()?;
        // This sets the log callback of FFmpeg for the whole process: any
        // other callback set later must leave out the duped colours too
        // (through `is_duped_colour`), or they come back.
        silence_duped_colours();
        let shape = Shape {
            format: first.format(),
            width: first.width(),
            height: first.height(),
        };
        let colours = colours(first);
        let format: ffi::AVPixelFormat = shape.format.into();
        let mut args = format!(
            "video_size={}x{}:pix_fmt={}:time_base={}/{}:pixel_aspect=1/1",
            shape.width,
            shape.height,
            format as c_int,
            fps.denominator(),
            fps.numerator(),
        );
        if let Some((space, range)) = colours {
            // SAFETY: `first` holds a valid frame.
            let chroma = unsafe { (*first.as_ptr()).chroma_location };
            args.push_str(&format!(
                ":colorspace={}:range={}:chroma_location={}",
                space as c_int, range as c_int, chroma as c_int
            ));
        }
        let find = |name: &str| {
            filter::find(name)
                .ok_or_else(|| EditError::Ffmpeg(format!("filter {name} not found in this FFmpeg")))
        };
        let mut graph = filter::Graph::new();
        // SAFETY: the graph is valid; its number of threads may be set until
        // it is configured.
        unsafe { (*graph.as_mut_ptr()).nb_threads = FILTER_THREADS };
        let built = |e| EditError::Ffmpeg(format!("cannot build the filters {spec:?}: {e}"));
        graph.add(&find("buffer")?, "in", &args).map_err(built)?;
        graph.add(&find("buffersink")?, "out", "").map_err(built)?;
        for &(name, still) in stills {
            let format: ffi::AVPixelFormat = still.format().into();
            // SAFETY: `still` holds a valid frame.
            let (space, range) = unsafe {
                let raw = still.as_ptr();
                ((*raw).colorspace, (*raw).color_range)
            };
            // As it is tagged (the palette as the first pass tagged it): the
            // graph is told what it gets.
            let args = format!(
                "video_size={}x{}:pix_fmt={}:time_base={}/{}:pixel_aspect=1/1:colorspace={}:range={}",
                still.width(),
                still.height(),
                format as c_int,
                fps.denominator(),
                fps.numerator(),
                space as c_int,
                range as c_int,
            );
            graph.add(&find("buffer")?, name, &args).map_err(built)?;
        }
        let mut parser = graph.output("in", 0).map_err(built)?;
        for &(name, _) in stills {
            parser = parser.output(name, 0).map_err(built)?;
        }
        parser
            .input("out", 0)
            .and_then(|parser| parser.parse(spec))
            .map_err(built)?;
        graph.validate().map_err(built)?;
        for &(name, still) in stills {
            let what = format!("cannot give the still picture {name} to the filters");
            let cannot = || failed(&what);
            let mut input = graph
                .get(name)
                .ok_or_else(|| invalid(format!("the filters have no input {name}")))?;
            // SAFETY: `input` is a configured `buffer` of the graph and
            // `still` holds a valid frame, of which the graph takes a
            // reference of its own: the caller's is left as it is.
            let given =
                unsafe { ffi::av_buffersrc_write_frame(input.as_mut_ptr(), still.as_ptr()) };
            if given < 0 {
                return Err(cannot()(ff::Error::from(given)));
            }
            // No other picture follows: `paletteuse` and `overlay` do not
            // wait for one before they draw a picture.
            input.source().flush().map_err(cannot())?;
        }
        let sink = graph
            .get("out")
            .ok_or_else(|| invalid("the filters have no output"))?;
        // SAFETY: the sink is a configured `buffersink` of the graph.
        let (width, height, out_time_base) = unsafe {
            (
                ffi::av_buffersink_get_w(sink.as_ptr()),
                ffi::av_buffersink_get_h(sink.as_ptr()),
                Rational::from(ffi::av_buffersink_get_time_base(sink.as_ptr())),
            )
        };
        let size = |n: c_int| u32::try_from(n).map_err(|_| invalid("the filters give no size"));
        Ok(Filter {
            graph,
            shape,
            colours,
            width: size(width)?,
            height: size(height)?,
            slot: fps.invert(),
            out_time_base,
        })
    }

    /// Gives `picture` (pts: its slot) to the graph.
    pub(crate) fn push(&mut self, picture: &mut frame::Video) -> Result<(), EditError> {
        let shape = Shape {
            format: picture.format(),
            width: picture.width(),
            height: picture.height(),
        };
        if shape != self.shape {
            return Err(invalid(format!(
                "the pictures of the clip change: {:?} then {shape:?}",
                self.shape
            )));
        }
        if let Some((space, range)) = self.colours {
            // SAFETY: `picture` holds a valid frame; these fields only say
            // how its samples are to be read.
            unsafe {
                let raw = picture.as_mut_ptr();
                (*raw).colorspace = space;
                (*raw).color_range = range;
            }
        }
        // A picture lasts one slot. The decoder counted in the time base of
        // the clip: read as slots, that length would have the `fps` filter
        // of a GIF repeat the last picture for minutes.
        // SAFETY: `picture` holds a valid frame.
        unsafe { (*picture.as_mut_ptr()).duration = 1 };
        self.graph
            .get("in")
            .ok_or_else(|| invalid("the filters have no input"))?
            .source()
            .add(picture)
            .map_err(failed("cannot filter a picture"))
    }

    /// Tells the graph that no picture follows.
    pub(crate) fn finish(&mut self) -> Result<(), EditError> {
        self.graph
            .get("in")
            .ok_or_else(|| invalid("the filters have no input"))?
            .source()
            .flush()
            .map_err(failed("cannot end the filters"))
    }

    /// Takes the next filtered picture into `out`; `false`: none is ready.
    pub(crate) fn pull(&mut self, out: &mut frame::Video) -> Result<bool, EditError> {
        let mut sink = self
            .graph
            .get("out")
            .ok_or_else(|| invalid("the filters have no output"))?;
        match sink.sink().frame(out) {
            Ok(()) => {
                if self.out_time_base != self.slot
                    && let Some(pts) = out.pts()
                {
                    out.set_pts(Some(pts.rescale(self.out_time_base, self.slot)));
                }
                Ok(true)
            }
            Err(ff::Error::Eof) => Ok(false),
            Err(ff::Error::Other { errno }) if errno == ff::util::error::EAGAIN => Ok(false),
            Err(e) => Err(failed("cannot filter a picture")(e)),
        }
    }
}

/// What to make of the pictures of a clip.
struct Job<'a> {
    info: &'a SourceInfo,
    /// Frame rate of the copy, `(numerator, denominator)`: the clip's, or
    /// lower (pictures dropped).
    fps: (i32, i32),
    /// The parts of the clip to keep, in µs, in order.
    segments: &'a [(i64, i64)],
    /// The speed of each part; 1 for a part that has none here.
    speeds: &'a [f64],
    /// The positions of a vertical frame that moves, at moments of the clip:
    /// each picture is cut there before the graph. Empty: none is.
    moves: &'a [FrameKey],
    /// See [`graph_spec`]; of a GIF, [`gif_palette_filter_at`] then
    /// [`gif_filter_at`].
    spec: String,
    coding: Coding,
    /// The size the pictures must have once filtered, when it is known.
    size: Option<(u32, u32)>,
    /// The overlay layer, given to the graph by [`OVERLAY_INPUT`] (its
    /// `spec` is then [`overlaid`] or one of the `gif_*_over` filters).
    overlay: Option<&'a frame::Video>,
}

impl Job<'_> {
    /// The still pictures of the graph of the job: the palette of a GIF
    /// (its second pass), then the overlay layer.
    fn stills<'s>(
        &'s self,
        palette: Option<&'s frame::Video>,
    ) -> Vec<(&'static str, &'s frame::Video)> {
        let palette = palette.map(|palette| (GIF_PALETTE_INPUT, palette));
        let overlay = self.overlay.map(|layer| (OVERLAY_INPUT, layer));
        palette.into_iter().chain(overlay).collect()
    }
}

/// The overlay layer of a copy of `width` × `height`: the PNG at `path`
/// (drawn by the page), of exactly that size, as a BGRA picture shown from
/// the start. A layer of another size is refused
/// ([`EditError::OverlaySize`]), on what its header says first: a stale
/// layer is not decoded.
pub(crate) fn overlay_layer(
    path: &Path,
    width: u32,
    height: u32,
) -> Result<frame::Video, EditError> {
    let stale = |layer_width: u32, layer_height: u32| EditError::OverlaySize {
        layer_width,
        layer_height,
        width,
        height,
    };
    let png = std::fs::read(path)?;
    if let Some((layer_width, layer_height)) = clipper_core::screenshot::png_size(&png)
        && (layer_width, layer_height) != (width, height)
    {
        return Err(stale(layer_width, layer_height));
    }
    let image = clipper_core::screenshot::decode_png(&png)?;
    drop(png);
    if (image.width, image.height) != (width, height) {
        return Err(stale(image.width, image.height));
    }
    let mut layer = frame::Video::new(Pixel::BGRA, width, height);
    let stride = layer.stride(0);
    let row = width as usize * 4;
    let data = layer.data_mut(0);
    for (y, line) in image.data.chunks_exact(row).enumerate() {
        data[y * stride..][..row].copy_from_slice(line);
    }
    layer.set_pts(Some(0));
    Ok(layer)
}

/// How the pictures of a copy are encoded.
#[derive(Debug, Clone, Copy)]
enum Coding {
    /// By the graphics card, from NV12 pictures.
    Card { codec: Codec, bitrate_bps: u64 },
    /// By the `gif` encoder of FFmpeg, from `pal8` pictures.
    Gif,
}

/// The encoder of a [`Coding`].
enum Encoder {
    Card(MemoryEncoder),
    Gif(GifEncoder),
}

impl Encoder {
    /// Opens the encoder of `coding` for pictures of `width` × `height` at
    /// `fps`.
    fn new(coding: Coding, width: u32, height: u32, fps: Rational) -> Result<Encoder, EditError> {
        Ok(match coding {
            Coding::Card { codec, bitrate_bps } => {
                Encoder::Card(MemoryEncoder::new(codec, width, height, fps, bitrate_bps)?)
            }
            Coding::Gif => Encoder::Gif(GifEncoder::new(width, height, fps)?),
        })
    }

    fn encode(&mut self, picture: &frame::Video) -> Result<Vec<Packet>, EditError> {
        match self {
            Encoder::Card(encoder) => encoder.encode(picture),
            Encoder::Gif(encoder) => encoder.encode(picture),
        }
    }

    fn flush(&mut self) -> Result<Vec<Packet>, EditError> {
        match self {
            Encoder::Card(encoder) => encoder.flush(),
            Encoder::Gif(encoder) => encoder.flush(),
        }
    }

    fn parameters(&self) -> codec::Parameters {
        match self {
            Encoder::Card(encoder) => encoder.parameters(),
            Encoder::Gif(encoder) => encoder.parameters(),
        }
    }

    fn time_base(&self) -> Rational {
        match self {
            Encoder::Card(encoder) => encoder.time_base(),
            Encoder::Gif(encoder) => encoder.time_base(),
        }
    }
}

/// The filters, the encoder and the file of a [`Job`], each opened when the
/// first picture reaches it.
struct Pipeline<'a> {
    job: &'a Job<'a>,
    cancel: &'a AtomicBool,
    fps: Rational,
    /// Length of the copy, in µs.
    total_us: i64,
    /// Of a GIF: the palette of its pictures ([`gif_palette`]).
    palette: Option<frame::Video>,
    filter: Option<Filter>,
    filtered: frame::Video,
    output: Option<(Encoder, Writer)>,
    /// Starts the file, given its video stream.
    create: &'a mut dyn FnMut(StreamParams) -> Result<Writer, EditError>,
    /// Called before each video packet is written, with its dts in µs and
    /// how much of the copy is done (0 to 1, never going back).
    before: &'a mut dyn FnMut(&mut Writer, i64, f32) -> Result<(), EditError>,
    done: f32,
}

impl Pipeline<'_> {
    /// Filters, encodes and writes `picture`, at `slot` of the copy.
    fn picture(&mut self, picture: &mut frame::Video, slot: i64) -> Result<(), EditError> {
        picture.set_pts(Some(slot));
        let filter = match &mut self.filter {
            Some(filter) => filter,
            none => none.insert(Filter::build(
                picture,
                self.fps,
                &self.job.spec,
                &self.job.stills(self.palette.as_ref()),
            )?),
        };
        filter.push(picture)?;
        self.drain()
    }

    /// Encodes and writes the pictures the filters have ready.
    fn drain(&mut self) -> Result<(), EditError> {
        loop {
            let Some(filter) = &mut self.filter else {
                return Ok(());
            };
            if !filter.pull(&mut self.filtered)? {
                return Ok(());
            }
            // The encoder chooses its keyframes: not those of the source.
            self.filtered.set_kind(picture::Type::None);
            let (encoder, _) = match &mut self.output {
                Some(output) => output,
                none => {
                    let size = (filter.width, filter.height);
                    if self.job.size.is_some_and(|wanted| wanted != size) {
                        return Err(invalid(format!(
                            "the filters give {size:?} pictures, not {:?}",
                            self.job.size
                        )));
                    }
                    let encoder = Encoder::new(self.job.coding, size.0, size.1, self.fps)?;
                    let writer = (self.create)(StreamParams {
                        kind: StreamKind::Video,
                        parameters: encoder.parameters(),
                        title: None,
                        default: true,
                    })?;
                    none.insert((encoder, writer))
                }
            };
            let packets = encoder.encode(&self.filtered)?;
            self.write(packets)?;
        }
    }

    fn write(&mut self, packets: Vec<Packet>) -> Result<(), EditError> {
        let Some((encoder, writer)) = &mut self.output else {
            return Ok(());
        };
        let slots = encoder.time_base();
        for packet in packets {
            cancelled(self.cancel)?;
            let pts = packet.pts().unwrap_or(0);
            let dts_us = packet.dts().unwrap_or(pts).rescale(slots, MICROS);
            if self.total_us > 0 {
                let end_us = (pts + 1).rescale(slots, MICROS);
                let done = (end_us as f64 / self.total_us as f64).clamp(0.0, 1.0) as f32;
                self.done = self.done.max(done);
            }
            (self.before)(writer, dts_us, self.done)?;
            writer.write(0, packet, slots)?;
        }
        Ok(())
    }

    /// Ends the filters and the encoder; returns the file, every picture
    /// written, not yet finished.
    fn finish(mut self) -> Result<Writer, EditError> {
        let nothing = || invalid("no picture in the kept parts of the clip");
        self.filter.as_mut().ok_or_else(nothing)?.finish()?;
        self.drain()?;
        let packets = match &mut self.output {
            Some((encoder, _)) => encoder.flush()?,
            None => return Err(nothing()),
        };
        self.write(packets)?;
        self.output.map(|(_, writer)| writer).ok_or_else(nothing)
    }
}

/// The frame rate of the copy `job` makes.
fn job_fps(job: &Job) -> Result<Rational, EditError> {
    let (num, den) = job.fps;
    if num <= 0 || den <= 0 {
        return Err(invalid(format!("invalid frame rate {num}/{den}")));
    }
    Ok(Rational(num, den))
}

/// The length of the copy `job` makes, in µs.
fn job_length_us(job: &Job) -> i64 {
    let duration_us = job.info.duration_us;
    job.segments
        .iter()
        .zip(job_speeds(job))
        .map(|(&(from, to), speed)| {
            copy_length((to.min(duration_us.max(from)) - from).max(0), speed)
        })
        .sum()
}

/// The speed of each part `job` keeps.
fn job_speeds<'a>(job: &'a Job) -> impl Iterator<Item = f64> + 'a {
    job.speeds.iter().copied().chain(std::iter::repeat(1.0))
}

/// The length of the parts `job` keeps, in µs, as the cuts give it: what its
/// pictures are counted against (`Pacer`). Not clipped to the length of the
/// clip, unlike [`job_length_us`]: of a part that ends after the clip, the
/// pictures run out before the slots do, and a job that keeps all of the
/// clip, to whatever end, has no count.
fn job_slots_us(job: &Job) -> i64 {
    job.segments
        .iter()
        .zip(job_speeds(job))
        .fold(0i64, |sum, (&(from, to), speed)| {
            sum.saturating_add(copy_length((to - from).max(0), speed))
        })
}

/// Decodes the pictures of `from` (of a clip, those of the parts `job` keeps) on
/// a thread of ours, at the lowest priority (the decoder starts none of its
/// own), and has `consume` take them, with their slots, on this one. At most
/// [`QUEUE`] pictures wait between the two.
fn with_pictures<T>(
    from: Pictures,
    job: &Job,
    fps: Rational,
    cancel: &AtomicBool,
    consume: impl FnOnce(Receiver<Decoded>) -> Result<T, EditError>,
) -> Result<T, EditError> {
    std::thread::scope(|scope| {
        let (sender, pictures) = sync_channel::<Decoded>(QUEUE);
        std::thread::Builder::new()
            .name("clipper-edit-decode".into())
            .spawn_scoped(scope, move || {
                lower_thread_priority();
                let decoded = match from {
                    Pictures::Clip(reader) => decode_parts(reader, job, fps, cancel, &sender),
                    Pictures::Drawn(frames) => decode_drawn(frames, cancel, &sender),
                };
                if let Err(e) = decoded {
                    let _ = sender.send(Err(e));
                }
            })?;
        // `pictures` is dropped when this returns, whatever it returns: the
        // decoding thread, if it still runs, then stops at its next picture.
        consume(pictures)
    })
}

/// The first pass of a GIF: decodes the pictures of `from` (of a clip, those
/// of the parts `job` keeps) and has the graph of `job` ([`gif_palette_filter_at`])
/// count their colours. Returns the palette of the whole GIF.
///
/// No picture is kept: each one is filtered as soon as it is decoded, and
/// `palettegen` only counts its colours. Nothing is written. `progress` is
/// told how much of the pass is done (0 to 1, never going back); `cancel` is
/// checked at every picture.
fn gif_palette(
    from: Pictures,
    job: &Job,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<frame::Video, EditError> {
    let fps = job_fps(job)?;
    let total_us = job_length_us(job);
    with_pictures(from, job, fps, cancel, |pictures| {
        let nothing = || invalid("no picture in the kept parts of the clip");
        let mut filter: Option<Filter> = None;
        let mut palette = frame::Video::empty();
        let mut done = 0f32;
        for decoded in pictures {
            cancelled(cancel)?;
            let (mut picture, slot) = decoded?;
            picture.set_pts(Some(slot));
            let filter = match &mut filter {
                Some(filter) => filter,
                none => none.insert(Filter::build(&picture, fps, &job.spec, &job.stills(None))?),
            };
            filter.push(&mut picture)?;
            // The graph works when a picture is asked of it: without this,
            // the pictures given would wait at its door, all of them.
            if filter.pull(&mut palette)? {
                return Err(invalid("the palette of the GIF came before its end"));
            }
            if total_us > 0 {
                let end_us = (slot + 1).rescale(fps.invert(), MICROS);
                done = done.max((end_us as f64 / total_us as f64).clamp(0.0, 1.0) as f32);
            }
            progress(done);
        }
        cancelled(cancel)?;
        let filter = filter.as_mut().ok_or_else(nothing)?;
        filter.finish()?;
        if !filter.pull(&mut palette)? {
            return Err(nothing());
        }
        // Given to the second pass at its very start, whatever time the
        // first pass ended at.
        palette.set_pts(Some(0));
        Ok(palette)
    })
}

/// Decodes the pictures of `from` (of a clip, those of the parts `job` keeps),
/// filters them (of a GIF: with `palette`, see [`gif_palette`]), encodes
/// them and writes them to the stream 0 of the file `create` starts. Returns
/// the file, to be finished.
fn encode_video(
    from: Pictures,
    job: &Job,
    palette: Option<frame::Video>,
    cancel: &AtomicBool,
    create: &mut dyn FnMut(StreamParams) -> Result<Writer, EditError>,
    before: &mut dyn FnMut(&mut Writer, i64, f32) -> Result<(), EditError>,
) -> Result<Writer, EditError> {
    let fps = job_fps(job)?;
    let total_us = job_length_us(job);
    let pipeline = Pipeline {
        job,
        cancel,
        fps,
        total_us,
        palette,
        filter: None,
        filtered: frame::Video::empty(),
        output: None,
        create,
        before,
        done: 0.0,
    };

    // Two threads: one decodes; this one filters, encodes and writes.
    with_pictures(from, job, fps, cancel, |pictures| {
        encode_pictures(pictures, pipeline, cancel)
    })
}

/// Filters, encodes and writes the pictures the decoding thread gives, to
/// its last one or its error. Returns the file, to be finished.
fn encode_pictures(
    pictures: Receiver<Decoded>,
    mut pipeline: Pipeline,
    cancel: &AtomicBool,
) -> Result<Writer, EditError> {
    for decoded in pictures {
        cancelled(cancel)?;
        let (mut picture, slot) = decoded?;
        pipeline.picture(&mut picture, slot)?;
    }
    cancelled(cancel)?;
    pipeline.finish()
}

/// The decoding thread of drawn frames: sends each with its slot, then an
/// error if there is one.
fn decode_drawn(
    frames: &[PathBuf],
    cancel: &AtomicBool,
    pictures: &SyncSender<Decoded>,
) -> Result<(), EditError> {
    let codec = ff::decoder::find(codec::Id::MJPEG)
        .ok_or_else(|| EditError::Ffmpeg("no JPEG decoder in FFmpeg".into()))?;
    let mut decoder = codec::Context::new_with_codec(codec)
        .decoder()
        .video()
        .map_err(failed("cannot open the JPEG decoder"))?;
    for (slot, path) in frames.iter().enumerate() {
        cancelled(cancel)?;
        let mut picture = frame::Video::empty();
        decoder
            .send_packet(&Packet::copy(&std::fs::read(path)?))
            .and_then(|()| decoder.receive_frame(&mut picture))
            .map_err(failed("cannot read a drawn frame"))?;
        if pictures.send(Ok((picture, slot as i64))).is_err() {
            break;
        }
    }
    Ok(())
}

/// How drawn frames are encoded.
#[derive(Debug, Clone, Copy)]
pub(crate) enum DrawnAs {
    /// An MP4 of the size of the frames.
    Video { bitrate_bps: u64 },
    /// A GIF of `size` at `fps`.
    Gif { size: (u32, u32), fps: (i32, i32) },
}

/// Makes the file `out` of `frames` (JPEG files of one size, `fps` of them a
/// second) and, in a video, of `sound` (its stream and its packets).
pub(crate) fn encode_drawn(
    frames: &[PathBuf],
    fps: (i32, i32),
    sound: Option<&(StreamParams, Vec<AudioPacket>)>,
    kind: DrawnAs,
    out: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<PathBuf, EditError> {
    clipper_core::init()?;
    let rate = Rational(fps.0, fps.1);
    if frames.is_empty() || rate.numerator() <= 0 || rate.denominator() <= 0 {
        return Err(invalid("no drawn frame, or an invalid frame rate"));
    }
    let total_us = (frames.len() as i64).rescale(rate.invert(), MICROS);
    // What the pictures are counted against; nothing of a clip is read.
    let info = SourceInfo {
        duration_us: total_us,
        width: 0,
        height: 0,
        fps,
        codec: None,
        video_bitrate_bps: 0,
        has_b_frames: false,
        keyframes_us: Vec::new(),
        tracks: Vec::new(),
        gvm_stream: None,
        audio_streams: 0,
    };
    let segments = [(0, total_us)];
    let job = Job {
        info: &info,
        fps,
        segments: &segments,
        speeds: &[],
        moves: &[],
        spec: String::new(),
        coding: Coding::Gif,
        size: None,
        overlay: None,
    };
    let done = match kind {
        DrawnAs::Video { bitrate_bps } => {
            let job = Job {
                spec: graph_spec(""),
                coding: Coding::Card {
                    codec: Codec::H264,
                    bitrate_bps,
                },
                ..job
            };
            let tracks = sound.map(|(_, packets)| std::slice::from_ref(packets));
            let mut sound_of = Sound::new(tracks.unwrap_or_default(), 1);
            let mut writer = encode_video(
                Pictures::Drawn(frames),
                &job,
                None,
                cancel,
                &mut |video| {
                    let mut streams = vec![video];
                    streams.extend(sound.map(|(stream, _)| stream.clone()));
                    Writer::create(out, &streams, Container::Mp4, true)
                },
                &mut |writer, dts_us, done| {
                    sound_of.write_until(writer, dts_us)?;
                    progress(done);
                    Ok(())
                },
            )?;
            sound_of.write_until(&mut writer, i64::MAX)?;
            writer
        }
        DrawnAs::Gif { size, fps: rate } => {
            let colours = Job {
                spec: gif_palette_filter_over("", size.0, size.1, rate, false),
                ..job
            };
            let palette = gif_palette(Pictures::Drawn(frames), &colours, cancel, &mut |done| {
                progress(GIF_PALETTE_SHARE * done)
            })?;
            let pictures = Job {
                spec: gif_filter_over("", size.0, size.1, rate, false),
                size: Some(size),
                ..job
            };
            encode_video(
                Pictures::Drawn(frames),
                &pictures,
                Some(palette),
                cancel,
                &mut |video| Writer::create(out, &[video], Container::Gif, false),
                &mut |_, _, done| {
                    progress(GIF_PALETTE_SHARE + (1.0 - GIF_PALETTE_SHARE) * done);
                    Ok(())
                },
            )?
        }
    };
    cancelled(cancel)?;
    done.finish()
}

/// The precise export: see [`crate::export`].
pub(crate) fn export_precise(
    source: &Path,
    info: &SourceInfo,
    plan: &ExportPlan,
    out_dir: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<PathBuf, EditError> {
    if !plan.has_video {
        return export_sound(source, plan, out_dir, cancel, progress);
    }
    cancelled(cancel)?;
    let reader = Reader::open(source)?;
    progress(0.0);
    cancelled(cancel)?;

    // The sound first, as in the fast export: nothing is written yet.
    let audio_share = if plan.audio.is_empty() {
        0.0
    } else {
        PRECISE_AUDIO_SHARE
    };
    let audio = render_audio_with(source, plan, cancel, &mut |done| {
        progress(done * audio_share)
    })?;
    let audio_streams = audio_streams(plan)?;
    let mut sound = Sound::new(&audio, 1);

    let gif = plan.container == Container::Gif;
    // The layer the page drew, over the pictures once they have their look
    // and fades.
    let layer = match &plan.overlay {
        Some(path) => Some(overlay_layer(path, plan.width, plan.height)?),
        None => None,
    };
    let over = layer.is_some();
    let job = Job {
        info,
        fps: plan.fps,
        segments: &plan.segments_us,
        speeds: &plan.speeds,
        moves: &plan.moves,
        spec: if gif {
            gif_filter_over(&plan.video_filter, plan.width, plan.height, plan.fps, over)
        } else if over {
            graph_spec(&overlaid(&plan.video_filter))
        } else {
            graph_spec(&plan.video_filter)
        },
        coding: if gif {
            Coding::Gif
        } else {
            Coding::Card {
                codec: plan.codec,
                bitrate_bps: plan.video_bitrate_bps,
            }
        },
        size: Some((plan.width, plan.height)),
        overlay: layer.as_ref(),
    };
    // A GIF is made in two passes over the clip: the palette of all its
    // pictures, then the pictures drawn with it. Each pass is half of the
    // progress of the pictures.
    let video_share = 1.0 - audio_share;
    let (reader, palette, pass_from, pass_share) = if gif {
        let colours = Job {
            spec: gif_palette_filter_over(
                &plan.video_filter,
                plan.width,
                plan.height,
                plan.fps,
                over,
            ),
            ..job
        };
        let palette = gif_palette(Pictures::Clip(reader), &colours, cancel, &mut |done| {
            progress(audio_share + video_share * GIF_PALETTE_SHARE * done)
        })?;
        cancelled(cancel)?;
        let reader = Reader::open(source)?;
        let share = 1.0 - GIF_PALETTE_SHARE;
        (reader, Some(palette), GIF_PALETTE_SHARE, share)
    } else {
        (reader, None, 0.0, 1.0)
    };
    let path = out_path(out_dir, plan);
    let mut writer = encode_video(
        Pictures::Clip(reader),
        &job,
        palette,
        cancel,
        &mut |video| {
            let mut streams = vec![video];
            streams.extend(audio_streams.iter().cloned());
            Writer::create(&path, &streams, plan.container, plan.faststart)
        },
        &mut |writer, dts_us, done| {
            sound.write_until(writer, dts_us)?;
            progress(audio_share + video_share * (pass_from + pass_share * done));
            Ok(())
        },
    )?;
    sound.write_until(&mut writer, i64::MAX)?;
    cancelled(cancel)?;
    let path = writer.finish()?;
    progress(1.0);
    Ok(path)
}

/// The export of a copy without video (an M4A): the sound of the kept
/// parts, rendered then written, the pictures of the clip never read and no
/// video encoder opened.
fn export_sound(
    source: &Path,
    plan: &ExportPlan,
    out_dir: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<PathBuf, EditError> {
    cancelled(cancel)?;
    progress(0.0);
    cancelled(cancel)?;
    let streams = audio_streams(plan)?;
    if streams.is_empty() {
        return Err(invalid("a copy without video nor sound holds nothing"));
    }
    let audio = render_audio_with(source, plan, cancel, &mut |done| {
        progress(done * SOUND_RENDER_SHARE)
    })?;
    let mut sound = Sound::new(&audio, 0);
    let path = out_path(out_dir, plan);
    let mut writer = Writer::create(&path, &streams, plan.container, plan.faststart)?;
    sound.write_all(&mut writer, cancel, &mut |done| {
        progress(SOUND_RENDER_SHARE + (1.0 - SOUND_RENDER_SHARE) * done)
    })?;
    cancelled(cancel)?;
    let path = writer.finish()?;
    progress(1.0);
    Ok(path)
}

/// Makes the preview proxy of the clip at `source` (analysed as `info`): a
/// copy the editor window can play when it cannot play the clip itself.
/// H.264, at most 1280 pixels wide, 8 Mbit/s, the frame rate and the times
/// of the clip, without sound, `moov` first (faststart).
///
/// The proxy is written beside `out` as `.part`, then takes its name; an
/// `out` that exists is replaced. A proxy that fails or is cancelled leaves
/// no file. `progress` is told how far it is, from 0 to 1, never going back;
/// `cancel` is checked at every picture, and ends the work with
/// [`EditError::Cancelled`].
pub fn make_proxy(
    source: &Path,
    info: &SourceInfo,
    out: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<(), EditError> {
    cancelled(cancel)?;
    let reader = Reader::open(source)?;
    progress(0.0);
    cancelled(cancel)?;
    // A file of the editor, of an earlier request: the new one replaces it.
    match std::fs::remove_file(out) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let job = Job {
        info,
        fps: info.fps,
        // All of it, on its own clock.
        segments: &[(0, i64::MAX)],
        speeds: &[],
        moves: &[],
        spec: graph_spec(&proxy_filter(info.width)),
        coding: Coding::Card {
            codec: Codec::H264,
            bitrate_bps: PROXY_BITRATE_BPS,
        },
        size: None,
        overlay: None,
    };
    let writer = encode_video(
        Pictures::Clip(reader),
        &job,
        None,
        cancel,
        &mut |video| Writer::create(out, &[video], Container::Mp4, true),
        &mut |_, _, done| {
            progress(done);
            Ok(())
        },
    )?;
    cancelled(cancel)?;
    let written = writer.finish()?;
    if written != out {
        // The name was taken while the proxy was made: not the file asked.
        let _ = std::fs::remove_file(&written);
        return Err(invalid(format!(
            "{} appeared while the proxy was made",
            out.display()
        )));
    }
    progress(1.0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Format;
    use crate::video_filter;

    /// A picture of one colour, in a planar 4:2:0 format.
    fn flat(format: Pixel, width: u32, height: u32, yuv: [u8; 3], pts: i64) -> frame::Video {
        let mut picture = frame::Video::new(format, width, height);
        for (plane, value) in yuv.into_iter().enumerate() {
            picture.data_mut(plane).fill(value);
        }
        picture.set_pts(Some(pts));
        picture
    }

    /// Sample `(y, u, v)` of the NV12 `picture` at `(x, y)`.
    fn nv12_at(picture: &frame::Video, x: usize, y: usize) -> [u8; 3] {
        assert_eq!(picture.format(), Pixel::NV12);
        let luma = picture.data(0)[y * picture.stride(0) + x];
        let chroma = &picture.data(1)[(y / 2) * picture.stride(1) + (x / 2) * 2..];
        [luma, chroma[0], chroma[1]]
    }

    /// Runs `pictures` through the graph of `filter`; returns its size and
    /// what comes out.
    fn run(filter: &str, pictures: Vec<frame::Video>) -> ((u32, u32), Vec<frame::Video>) {
        let spec = graph_spec(filter);
        let mut graph = Filter::new(&pictures[0], Rational(30, 1), &spec).unwrap();
        let mut out = Vec::new();
        let mut take = |graph: &mut Filter| {
            let mut filtered = frame::Video::empty();
            while graph.pull(&mut filtered).unwrap() {
                out.push(std::mem::replace(&mut filtered, frame::Video::empty()));
            }
        };
        for mut picture in pictures {
            graph.push(&mut picture).unwrap();
            take(&mut graph);
        }
        graph.finish().unwrap();
        take(&mut graph);
        ((graph.width, graph.height), out)
    }

    fn near(got: [u8; 3], wanted: [u8; 3]) -> bool {
        got.iter().zip(wanted).all(|(&g, w)| g.abs_diff(w) <= 2)
    }

    #[test]
    fn the_end_of_a_graph_is_replaced() {
        assert_eq!(
            graph_spec("crop=2:2:0:0,setsar=1,format=nv12"),
            format!("crop=2:2:0:0,setsar=1,{OUTPUT}")
        );
        assert_eq!(graph_spec(""), OUTPUT);
        assert_eq!(graph_spec("null"), format!("null,{OUTPUT}"));
        let blur = graph_spec(&video_filter(&Format::VerticalBlur, 1920, 1080));
        assert!(
            blur.ends_with(&format!("overlay=0:(H-h)/2,{OUTPUT}")),
            "{blur}"
        );
    }

    /// The blurred vertical layout, really run: the options of `avgblur`,
    /// `overlay` and the others are read by FFmpeg, not only compared.
    #[test]
    fn a_picture_is_cut_without_moving_its_colours() {
        for format in [Pixel::NV12, Pixel::YUV420P, Pixel::P010LE] {
            let mut picture = frame::Video::new(format, 640, 360);
            let wide = if format == Pixel::P010LE { 2 } else { 1 };
            for plane in 0..picture.planes() {
                let stride = picture.stride(plane);
                for (i, byte) in picture.data_mut(plane).iter_mut().enumerate() {
                    *byte = ((i % stride) / wide / 4) as u8;
                }
            }
            let area = vertical_frame(0.7, 640, 360);
            cut_to(&mut picture, area).unwrap();
            assert_eq!((picture.width(), picture.height()), (area.w, area.h));
            assert_eq!(picture.data(0)[0], (area.x / 4) as u8, "{format:?}");
            let chroma = if picture.planes() == 3 {
                area.x / 2
            } else {
                area.x
            };
            assert_eq!(picture.data(1)[0], (chroma / 4) as u8, "{format:?}");
        }
        let mut small = frame::Video::new(Pixel::NV12, 64, 64);
        let area = Rect {
            x: 40,
            y: 0,
            w: 36,
            h: 64,
        };
        assert!(cut_to(&mut small, area).is_err());
    }

    #[test]
    fn the_vertical_blur_graph_runs() {
        // Wide, ultrawide, and taller than 9:16 (the image over the blur is
        // then cut at the top and the bottom).
        for (width, height) in [(1280, 720), (3440, 1440), (720, 1600)] {
            let filter = video_filter(&Format::VerticalBlur, width, height);
            let pictures = (0..3)
                .map(|pts| flat(Pixel::YUV420P, width, height, [120, 90, 160], pts))
                .collect();
            let (size, out) = run(&filter, pictures);
            assert_eq!(size, (1080, 1920), "{width}x{height}");
            assert_eq!(out.len(), 3, "{width}x{height}");
            for (slot, picture) in out.iter().enumerate() {
                assert_eq!(picture.format(), Pixel::NV12);
                assert_eq!((picture.width(), picture.height()), (1080, 1920));
                assert_eq!(picture.pts(), Some(slot as i64));
                // One colour in: the same colour out, in the image (the
                // centre) as in the blur (a corner).
                for (x, y) in [(540, 960), (10, 10), (1070, 1910)] {
                    let got = nv12_at(picture, x, y);
                    assert!(near(got, [120, 90, 160]), "{width}x{height}: {got:?}");
                }
            }
        }
    }

    #[test]
    fn every_graph_gives_its_size() {
        let crop = Format::Original {
            crop: Some(Rect {
                x: 101,
                y: 51,
                w: 641,
                h: 361,
            }),
        };
        for (filter, source, wanted) in [
            (
                video_filter(&Format::Original { crop: None }, 1280, 720),
                (1280, 720),
                (1280, 720),
            ),
            (video_filter(&crop, 1280, 720), (1280, 720), (640, 360)),
            (
                video_filter(&Format::VerticalCrop { center_x: 0.5 }, 3440, 1440),
                (3440, 1440),
                (1080, 1920),
            ),
            (proxy_filter(3440), (3440, 1440), (1280, 536)),
            (proxy_filter(1920), (1920, 1080), (1280, 720)),
            (proxy_filter(640), (640, 360), (640, 360)),
        ] {
            let picture = flat(Pixel::YUV420P, source.0, source.1, [100, 128, 128], 0);
            let (size, out) = run(&filter, vec![picture]);
            assert_eq!(size, wanted, "{filter}");
            assert_eq!(out.len(), 1, "{filter}");
            assert_eq!((out[0].width(), out[0].height()), wanted, "{filter}");
            assert_eq!(out[0].format(), Pixel::NV12, "{filter}");
        }
    }

    /// The encoder says its pictures are BT.709, limited range: whatever
    /// the source is, the graph must make them so.
    #[test]
    fn every_graph_gives_bt709_limited_pictures() {
        // Pure red: (81, 90, 240) in BT.601, (63, 102, 240) in BT.709, both
        // limited; (76, 85, 255) in full-range BT.601.
        let (red_601, red_709, red_601_full) = ([81, 90, 240], [63, 102, 240], [76, 85, 255]);
        let tagged = |mut picture: frame::Video, space, range| {
            picture.set_color_space(space);
            picture.set_color_range(range);
            picture
        };
        use ff::color::{Range, Space};
        let formats = [
            Format::Original { crop: None },
            Format::VerticalCrop { center_x: 0.5 },
            Format::VerticalBlur,
        ];
        for format in formats {
            // (what, picture, wanted)
            let cases = [
                (
                    "BT.709 limited goes through",
                    tagged(
                        flat(Pixel::YUV420P, 1280, 720, red_709, 0),
                        Space::BT709,
                        Range::MPEG,
                    ),
                    red_709,
                ),
                (
                    "HD without tags is BT.709 limited",
                    flat(Pixel::YUV420P, 1280, 720, red_709, 0),
                    red_709,
                ),
                (
                    "BT.601 is converted",
                    tagged(
                        flat(Pixel::YUV420P, 1280, 720, red_601, 0),
                        Space::SMPTE170M,
                        Range::MPEG,
                    ),
                    red_709,
                ),
                (
                    "SD without tags is BT.601",
                    flat(Pixel::YUV420P, 640, 360, red_601, 0),
                    red_709,
                ),
                (
                    "full range is converted",
                    tagged(
                        flat(Pixel::YUV420P, 1280, 720, [255, 128, 128], 0),
                        Space::BT709,
                        Range::JPEG,
                    ),
                    [235, 128, 128],
                ),
                (
                    "full-range black is 16",
                    flat(Pixel::YUVJ420P, 1280, 720, [0, 128, 128], 0),
                    [16, 128, 128],
                ),
                (
                    "full-range BT.601 is converted",
                    tagged(
                        flat(Pixel::YUVJ420P, 1280, 720, red_601_full, 0),
                        Space::BT470BG,
                        Range::JPEG,
                    ),
                    red_709,
                ),
            ];
            for (what, picture, wanted) in cases {
                let filter = video_filter(&format, picture.width(), picture.height());
                let (_, out) = run(&filter, vec![picture]);
                assert_eq!(out.len(), 1, "{format:?}, {what}");
                let (x, y) = (out[0].width() as usize / 2, out[0].height() as usize / 2);
                let got = nv12_at(&out[0], x, y);
                assert!(
                    near(got, wanted),
                    "{format:?}, {what}: {got:?}, not {wanted:?}"
                );
            }
        }
    }

    /// `filter` (one of [`video_filter`]'s) with the look `values` before
    /// it, as an export puts it: converted once into RGB for the chain.
    fn with_look(values: &crate::LookValues, filter: &str) -> String {
        let look = crate::look_filter(values).expect("a look that is not neutral");
        format!("{},{look},{filter}", crate::LOOK_INPUT)
    }

    /// A look with every slider moved, really run: FFmpeg reads the options
    /// of each filter, the pictures keep their size and come out BT.709,
    /// limited range, whatever the source.
    #[test]
    fn the_look_graph_runs() {
        use ff::color::{Range, Space};
        let look = crate::LookValues {
            exposure: 0.25,
            contrast: 0.2,
            saturation: -0.1,
            vibrance: 0.3,
            temperature: 5500.0,
            sharpness: 0.3,
            vignette: 0.35,
            grain: 0.15,
        };
        for (width, height, format, space, range) in [
            (1280, 720, Pixel::YUV420P, Space::BT709, Range::MPEG),
            (640, 360, Pixel::YUV420P, Space::SMPTE170M, Range::MPEG),
            (1280, 720, Pixel::YUVJ420P, Space::BT709, Range::JPEG),
        ] {
            let filter = with_look(
                &look,
                &video_filter(&Format::Original { crop: None }, width, height),
            );
            let pictures = (0..3)
                .map(|pts| {
                    let mut picture = flat(format, width, height, [120, 110, 150], pts);
                    picture.set_color_space(space);
                    picture.set_color_range(range);
                    picture
                })
                .collect();
            let (size, out) = run(&filter, pictures);
            assert_eq!(size, (width, height), "{filter}");
            assert_eq!(out.len(), 3, "{filter}");
            for picture in &out {
                assert_eq!(picture.format(), Pixel::NV12);
                assert_eq!((picture.width(), picture.height()), (width, height));
                assert_eq!(picture.color_space(), Space::BT709, "{format:?}");
                assert_eq!(picture.color_range(), Range::MPEG, "{format:?}");
                // Limited range: no sample out of 16..=235 (luma).
                let luma = nv12_at(picture, width as usize / 2, height as usize / 2)[0];
                assert!((16..=235).contains(&luma), "{luma}");
            }
        }
        // Behind a vertical layout as well.
        let filter = with_look(&look, &video_filter(&Format::VerticalBlur, 1280, 720));
        let picture = flat(Pixel::YUV420P, 1280, 720, [120, 110, 150], 0);
        let (size, out) = run(&filter, vec![picture]);
        assert_eq!(size, (1080, 1920));
        assert_eq!(out.len(), 1);
    }

    /// Each slider that moves the light moves the luma of a grey picture by
    /// what it says: one stop of exposure doubles or halves it, the contrast
    /// pulls it away from the middle, the vignette darkens the corners and
    /// leaves the centre; what only touches the colours leaves it alone.
    #[test]
    fn a_look_moves_the_luma_as_its_sliders_say() {
        let neutral = crate::LookValues::default();
        // The luma, at (`x`, `y`), of a 1280×720 picture of the luma `grey`
        // through `look`.
        let luma_at = |look: &crate::LookValues, grey: u8, x: usize, y: usize| {
            let filter = with_look(
                look,
                &video_filter(&Format::Original { crop: None }, 1280, 720),
            );
            let picture = flat(Pixel::YUV420P, 1280, 720, [grey, 128, 128], 0);
            let (_, out) = run(&filter, vec![picture]);
            assert_eq!(out.len(), 1, "{filter}");
            f64::from(nv12_at(&out[0], x, y)[0])
        };
        let luma = |look: &crate::LookValues, grey: u8| luma_at(look, grey, 640, 360);
        // 0 for black, 1 for white (limited range).
        let level = |luma: f64| (luma - 16.0) / 219.0;
        let near = |got: f64, wanted: f64, what: &str| {
            assert!((got - wanted).abs() <= 0.015, "{what}: {got}, not {wanted}");
        };

        for (stops, grey) in [(1.0, 80u8), (0.5, 100), (-1.0, 160), (-2.0, 200)] {
            let look = crate::LookValues {
                exposure: stops,
                ..neutral
            };
            near(
                level(luma(&look, grey)),
                level(f64::from(grey)) * f64::powf(2.0, stops),
                &format!("{stops} stops on {grey}"),
            );
        }
        // More than white is white.
        let look = crate::LookValues {
            exposure: 2.0,
            ..neutral
        };
        near(level(luma(&look, 160)), 1.0, "2 stops on 160");

        // The contrast: the levels k and 1 − k become black and white
        // (k = c / 4), or black and white become them.
        for (contrast, grey) in [(0.4, 60u8), (0.4, 126), (0.4, 200), (1.0, 100)] {
            let look = crate::LookValues {
                contrast,
                ..neutral
            };
            let k = contrast / 4.0;
            near(
                level(luma(&look, grey)),
                (level(f64::from(grey)) - k) / (1.0 - 2.0 * k),
                &format!("contrast {contrast} on {grey}"),
            );
        }
        for (contrast, grey) in [(-0.4, 16u8), (-0.4, 60), (-0.4, 235), (-1.0, 200)] {
            let look = crate::LookValues {
                contrast,
                ..neutral
            };
            let k = -contrast / 4.0;
            near(
                level(luma(&look, grey)),
                k + level(f64::from(grey)) * (1.0 - 2.0 * k),
                &format!("contrast {contrast} on {grey}"),
            );
        }

        // The vignette: the centre as it was, a corner at cos⁴ of the angle.
        let look = crate::LookValues {
            vignette: 0.5,
            ..neutral
        };
        near(level(luma(&look, 180)), level(180.0), "the centre");
        let corner = level(luma_at(&look, 180, 2, 2));
        let wanted = level(180.0) * (0.5 * std::f64::consts::FRAC_PI_2).cos().powi(4);
        assert!(
            (corner - wanted).abs() <= 0.03,
            "a corner: {corner}, not {wanted}"
        );
        let side = level(luma_at(&look, 180, 2, 360));
        assert!(corner < side && side < level(180.0), "{corner}, {side}");

        // The colours alone: the luma of a grey stays.
        for look in [
            crate::LookValues {
                saturation: -1.0,
                ..neutral
            },
            crate::LookValues {
                saturation: 0.5,
                ..neutral
            },
            crate::LookValues {
                vibrance: 0.6,
                ..neutral
            },
        ] {
            near(level(luma(&look, 120)), level(120.0), &format!("{look:?}"));
        }
    }

    /// `filter` as an export finishes it: the look and the fades after what
    /// gives the pictures their size.
    fn finished_with(
        filter: &str,
        look: Option<&crate::LookValues>,
        fades_ms: (u32, u32),
        duration_ms: u64,
        fps: (i32, i32),
    ) -> String {
        let look = look.and_then(crate::look_filter);
        crate::filters::finished(
            filter,
            &crate::filters::Finish {
                look: look.as_deref(),
                fade_in_ms: fades_ms.0,
                fade_out_ms: fades_ms.1,
                duration_ms,
                fps,
            },
        )
    }

    /// The fades, really run, alone and after a look, in every layout: the
    /// copy starts in black, shows its pictures, and ends in black, at the
    /// times of the copy.
    #[test]
    fn a_fade_starts_and_ends_in_black() {
        use ff::color::{Range, Space};
        // Looks whose last filter works on RGB pictures, and on YUV ones.
        let neutral = crate::LookValues::default();
        let brighter = crate::LookValues {
            exposure: 0.0001,
            ..neutral
        };
        let sharper = crate::LookValues {
            saturation: 0.2,
            sharpness: 0.3,
            ..neutral
        };
        let black = [16, 128, 128];
        // (what, format, matrix, range, the grey of the source, as it comes out)
        let sources = [
            (
                "limited",
                Pixel::YUV420P,
                Space::BT709,
                Range::MPEG,
                126,
                126,
            ),
            ("full", Pixel::YUV420P, Space::BT709, Range::JPEG, 128, 126),
            ("yuvj", Pixel::YUVJ420P, Space::BT709, Range::JPEG, 128, 126),
        ];
        let formats = [
            Format::Original { crop: None },
            Format::VerticalCrop { center_x: 0.5 },
            Format::VerticalBlur,
        ];
        for (what, pixel, space, range, grey, grey_out) in sources {
            for format in formats {
                for look in [None, Some(&brighter), Some(&sharper)] {
                    // 1 s at 30 pictures per second, fades of 250 ms.
                    let filter = finished_with(
                        &video_filter(&format, 640, 360),
                        look,
                        (250, 250),
                        1000,
                        (30, 1),
                    );
                    let pictures = (0..30)
                        .map(|pts| {
                            let mut picture = flat(pixel, 640, 360, [grey, 128, 128], pts);
                            picture.set_color_space(space);
                            picture.set_color_range(range);
                            picture
                        })
                        .collect();
                    let (_, out) = run(&filter, pictures);
                    let case = format!("{what}, {format:?}, {look:?}");
                    assert_eq!(out.len(), 30, "{case}");
                    let middle = |picture: &frame::Video| {
                        let (x, y) = (picture.width() as usize / 2, picture.height() as usize / 2);
                        nv12_at(picture, x, y)
                    };
                    // Black at the very start, the picture from 250 ms to
                    // 700 ms, black at the last picture.
                    assert!(
                        near(middle(&out[0]), black),
                        "{case}: {:?}",
                        middle(&out[0])
                    );
                    let half = middle(&out[4])[0];
                    assert!((60..=90).contains(&half), "{case}: {half} at 133 ms");
                    for slot in [8, 15, 21] {
                        let got = middle(&out[slot]);
                        assert!(
                            near(got, [grey_out, 128, 128]),
                            "{case}: {got:?} at slot {slot}"
                        );
                    }
                    let fading = middle(&out[25])[0];
                    assert!((60..=90).contains(&fading), "{case}: {fading} at 833 ms");
                    let last = middle(&out[29]);
                    assert!(near(last, black), "{case}: {last:?} at the end");
                    for picture in &out {
                        assert_eq!(picture.format(), Pixel::NV12, "{case}");
                        assert_eq!(picture.color_range(), Range::MPEG, "{case}");
                    }
                }
            }
        }
    }

    /// The fades reach black: the first picture of a fade from black and the
    /// last one of a fade to black are black, whatever the rate and the
    /// length of the fade, and when the copy is shorter than its fades.
    #[test]
    fn a_fade_out_ends_black() {
        let black = [16, 128, 128];
        // (pictures per second, pictures of the copy, fade in ms)
        for (fps, count, fade_ms) in [
            ((30, 1), 30, 250),
            ((30, 1), 45, 500),
            ((60, 1), 60, 250),
            ((60, 1), 90, 1000),
            ((15, 1), 40, 2000),
            ((30, 1), 91, 1000),
            // Rates that are not a whole number of pictures a second.
            ((30_000, 1_001), 30, 250),
            ((30_000, 1_001), 90, 1000),
            ((30_000, 1_001), 300, 2000),
            ((60_000, 1_001), 120, 250),
            ((60_000, 1_001), 121, 500),
            ((24_000, 1_001), 48, 1000),
            // Shorter than its fades.
            ((30, 1), 12, 1000),
            ((30_000, 1_001), 12, 1000),
            ((30, 1), 2, 250),
        ] {
            let duration_ms =
                (i64::from(count) * 1000 * i64::from(fps.1) / i64::from(fps.0)) as u64;
            let filter = finished_with(
                &video_filter(&Format::Original { crop: None }, 640, 360),
                None,
                (fade_ms, fade_ms),
                duration_ms,
                fps,
            );
            let pictures: Vec<frame::Video> = (0..i64::from(count))
                .map(|pts| flat(Pixel::YUV420P, 640, 360, [126, 128, 128], pts))
                .collect();
            let spec = graph_spec(&filter);
            let mut graph = Filter::new(&pictures[0], Rational(fps.0, fps.1), &spec).unwrap();
            let mut out = Vec::new();
            let mut filtered = frame::Video::empty();
            for mut picture in pictures {
                graph.push(&mut picture).unwrap();
                while graph.pull(&mut filtered).unwrap() {
                    out.push(nv12_at(&filtered, 320, 180));
                }
            }
            graph.finish().unwrap();
            while graph.pull(&mut filtered).unwrap() {
                out.push(nv12_at(&filtered, 320, 180));
            }
            let case = format!("{count} pictures at {fps:?}, {fade_ms} ms: {filter}");
            assert_eq!(out.len(), count as usize, "{case}");
            assert!(near(out[0], black), "{case}: starts with {:?}", out[0]);
            let last = out[out.len() - 1];
            assert!(near(last, black), "{case}: ends with {last:?}");
            // The picture before the last is not black yet, unless the
            // copy has two pictures only: the fade ends on the last one.
            if count > 2 {
                let before = out[out.len() - 2][0];
                assert!(before > 16, "{case}: {before} before the end");
            }
            // Never brighter than the source.
            assert!(out.iter().all(|sample| sample[0] <= 128), "{case}");
        }
    }

    /// An overlay layer of `width` × `height` (BGRA): its top-left quarter
    /// opaque red, its bottom-right quarter half transparent red, the rest
    /// transparent.
    fn red_layer(width: u32, height: u32) -> frame::Video {
        let mut layer = frame::Video::new(Pixel::BGRA, width, height);
        let stride = layer.stride(0);
        let (w, h) = (width as usize, height as usize);
        let data = layer.data_mut(0);
        for y in 0..h {
            for x in 0..w {
                let alpha = match (x < w / 2, y < h / 2) {
                    (true, true) => 255,
                    (false, false) => 128,
                    _ => 0,
                };
                data[y * stride + x * 4..][..4].copy_from_slice(&[0, 0, 255, alpha]);
            }
        }
        layer.set_pts(Some(0));
        layer
    }

    /// The overlay layer is drawn over every picture, at its place, after
    /// the look (a black and white look leaves it red), the copy keeping
    /// its size and its BT.709 limited pictures.
    #[test]
    fn an_overlay_is_drawn_over_the_pictures() {
        let grey = [120, 128, 128];
        let look = crate::LookValues {
            saturation: -1.0,
            ..crate::LookValues::default()
        };
        let (width, height) = (320, 180);
        let base = video_filter(&Format::Original { crop: None }, width, height);
        for (what, filter) in [
            ("no look", base.clone()),
            (
                "a black and white look",
                finished_with(&base, Some(&look), (0, 0), 1000, (30, 1)),
            ),
        ] {
            let spec = graph_spec(&crate::filters::overlaid(&filter));
            let layer = red_layer(width, height);
            let first = flat(Pixel::YUV420P, width, height, grey, 0);
            let mut graph = Filter::build(
                &first,
                Rational(30, 1),
                &spec,
                &[(crate::filters::OVERLAY_INPUT, &layer)],
            )
            .unwrap();
            assert_eq!((graph.width, graph.height), (width, height), "{what}");
            let mut out = Vec::new();
            for pts in 0..3 {
                let mut picture = flat(Pixel::YUV420P, width, height, grey, pts);
                graph.push(&mut picture).unwrap();
                let mut filtered = frame::Video::empty();
                while graph.pull(&mut filtered).unwrap() {
                    out.push(std::mem::replace(&mut filtered, frame::Video::empty()));
                }
            }
            graph.finish().unwrap();
            let mut filtered = frame::Video::empty();
            while graph.pull(&mut filtered).unwrap() {
                out.push(std::mem::replace(&mut filtered, frame::Video::empty()));
            }
            assert_eq!(out.len(), 3, "{what}");
            for picture in &out {
                // Red (BT.709, limited) where the layer is opaque; the
                // picture where it is transparent; between where it is
                // half transparent.
                let red = nv12_at(picture, 40, 30);
                assert!(
                    red.iter()
                        .zip([63u8, 102, 240])
                        .all(|(&g, w)| g.abs_diff(w) <= 4),
                    "{what}: {red:?}"
                );
                for (x, y) in [(280, 30), (40, 150)] {
                    let got = nv12_at(picture, x, y);
                    assert!(near(got, grey), "{what}: {got:?} at {x},{y}");
                }
                let half = nv12_at(picture, 280, 150);
                assert!(
                    (85..=97).contains(&half[0]) && half[2] > 160 && half[2] < 210,
                    "{what}: {half:?}"
                );
            }
        }
    }

    /// The overlay layer fades to and from black with the picture: where it
    /// is opaque, the first and the last pictures of a copy with fades are
    /// black, in every layout and after a look.
    #[test]
    fn the_overlay_fades_with_the_picture() {
        let black = [16, 128, 128];
        let look = crate::LookValues {
            saturation: -1.0,
            ..crate::LookValues::default()
        };
        let source = (640, 360);
        for format in [Format::Original { crop: None }, Format::VerticalBlur] {
            for look in [None, Some(&look)] {
                let base = video_filter(&format, source.0, source.1);
                let filter = finished_with(&base, look, (250, 250), 1000, (30, 1));
                let spec = graph_spec(&crate::filters::overlaid(&filter));
                let first = flat(Pixel::YUV420P, source.0, source.1, [120, 128, 128], 0);
                // The layer at the size of the copy.
                let size = match format {
                    Format::VerticalBlur => (1080, 1920),
                    _ => source,
                };
                let layer = red_layer(size.0, size.1);
                let mut graph = Filter::build(
                    &first,
                    Rational(30, 1),
                    &spec,
                    &[(crate::filters::OVERLAY_INPUT, &layer)],
                )
                .unwrap();
                let mut out = Vec::new();
                let mut take = |graph: &mut Filter| {
                    let mut filtered = frame::Video::empty();
                    while graph.pull(&mut filtered).unwrap() {
                        out.push(nv12_at(&filtered, 40, 30));
                    }
                };
                for pts in 0..30 {
                    let mut picture =
                        flat(Pixel::YUV420P, source.0, source.1, [120, 128, 128], pts);
                    graph.push(&mut picture).unwrap();
                    take(&mut graph);
                }
                graph.finish().unwrap();
                take(&mut graph);
                let case = format!("{format:?}, {look:?}: {spec}");
                assert_eq!(out.len(), 30, "{case}");
                assert!(near(out[0], black), "{case}: starts with {:?}", out[0]);
                assert!(near(out[29], black), "{case}: ends with {:?}", out[29]);
                // Red in the middle of the copy.
                let red = out[15];
                assert!(
                    red.iter()
                        .zip([63u8, 102, 240])
                        .all(|(&g, w)| g.abs_diff(w) <= 4),
                    "{case}: {red:?}"
                );
            }
        }
    }

    /// A GIF with an overlay and a fade to black, really run through both
    /// passes: the last picture is black where the layer is opaque.
    #[test]
    fn a_gif_overlay_fades_with_the_picture() {
        let look = crate::LookValues {
            saturation: -1.0,
            ..crate::LookValues::default()
        };
        for look in [None, Some(&look)] {
            a_gif_overlay_fades_with(look);
        }
    }

    fn a_gif_overlay_fades_with(look: Option<&crate::LookValues>) {
        let (source, size) = ((1280, 720), (852, 480));
        let base = crate::filters::lanczos_scaled_to(
            &video_filter(&Format::Original { crop: None }, source.0, source.1),
            source,
            size.0,
            size.1,
        );
        // 10 pictures at 15 a second, the last 250 ms fading to black.
        let base = finished_with(&base, look, (0, 250), 667, (15, 1));
        let layer = red_layer(size.0, size.1);
        let green = |slot| {
            let mut picture = flat(Pixel::YUV420P, source.0, source.1, GREEN, slot);
            // SAFETY: `picture` holds a valid frame.
            unsafe { (*picture.as_mut_ptr()).duration = 512 };
            picture
        };
        let spec = crate::filters::gif_palette_filter_over(&base, size.0, size.1, (15, 1), true);
        let first = green(0);
        let inputs = [(crate::filters::OVERLAY_INPUT, &layer)];
        let mut graph = Filter::build(&first, Rational(15, 1), &spec, &inputs).unwrap();
        let mut palette = frame::Video::empty();
        for slot in 0..10 {
            graph.push(&mut green(slot)).unwrap();
            assert!(!graph.pull(&mut palette).unwrap(), "a palette at {slot}");
        }
        graph.finish().unwrap();
        assert!(graph.pull(&mut palette).unwrap(), "no palette");
        palette.set_pts(Some(0));

        let spec = crate::filters::gif_filter_over(&base, size.0, size.1, (15, 1), true);
        let inputs = [
            (GIF_PALETTE_INPUT, &palette),
            (crate::filters::OVERLAY_INPUT, &layer),
        ];
        let mut graph = Filter::build(&first, Rational(15, 1), &spec, &inputs).unwrap();
        let mut out = frame::Video::empty();
        let mut seen = Vec::new();
        let mut take = |graph: &mut Filter| {
            while graph.pull(&mut out).unwrap() {
                let colours = palette_of(&out);
                let index = usize::from(out.data(0)[100 * out.stride(0) + 100]);
                let [b, g, r, alpha] = colours[index * 4..][..4] else {
                    unreachable!()
                };
                seen.push((r, g, b, alpha));
            }
        };
        for slot in 0..10 {
            graph.push(&mut green(slot)).unwrap();
            take(&mut graph);
        }
        graph.finish().unwrap();
        take(&mut graph);
        assert_eq!(seen.len(), 10, "{spec}");
        let (r, g, b, alpha) = seen[0];
        assert!(
            r > 200 && g < 60 && b < 60 && alpha == 255,
            "not red first: {seen:?} ({spec})"
        );
        // Black, not transparent.
        let (r, g, b, alpha) = seen[9];
        assert!(
            r < 24 && g < 24 && b < 24 && alpha == 255,
            "not black last: {seen:?} ({spec})"
        );
    }

    /// A GIF with an overlay, really run through both passes: the palette
    /// has the colours of the layer, and the layer is drawn.
    #[test]
    fn a_gif_with_an_overlay_runs_through_both_passes() {
        let (source, size) = ((1280, 720), (852, 480));
        let base = video_filter(&Format::Original { crop: None }, source.0, source.1);
        let layer = red_layer(size.0, size.1);
        let inputs = [(crate::filters::OVERLAY_INPUT, &layer)];
        let green = |slot| {
            let mut picture = flat(Pixel::YUV420P, source.0, source.1, GREEN, slot);
            // SAFETY: `picture` holds a valid frame.
            unsafe { (*picture.as_mut_ptr()).duration = 512 };
            picture
        };
        let spec = crate::filters::gif_palette_filter_over(&base, size.0, size.1, (15, 1), true);
        let first = green(0);
        let mut graph = Filter::build(&first, Rational(15, 1), &spec, &inputs).unwrap();
        let mut palette = frame::Video::empty();
        for slot in 0..10 {
            graph.push(&mut green(slot)).unwrap();
            assert!(!graph.pull(&mut palette).unwrap(), "a palette at {slot}");
        }
        graph.finish().unwrap();
        assert!(graph.pull(&mut palette).unwrap(), "no palette");
        palette.set_pts(Some(0));

        let spec = crate::filters::gif_filter_over(&base, size.0, size.1, (15, 1), true);
        let inputs = [
            (GIF_PALETTE_INPUT, &palette),
            (crate::filters::OVERLAY_INPUT, &layer),
        ];
        let mut graph = Filter::build(&first, Rational(15, 1), &spec, &inputs).unwrap();
        assert_eq!((graph.width, graph.height), size);
        let mut out = frame::Video::empty();
        let mut seen = 0;
        let mut take = |graph: &mut Filter| {
            while graph.pull(&mut out).unwrap() {
                let colours = palette_of(&out);
                let colour = |x: usize, y: usize| {
                    let index = usize::from(out.data(0)[y * out.stride(0) + x]);
                    let [b, g, r, _] = colours[index * 4..][..4] else {
                        unreachable!()
                    };
                    (r, g, b)
                };
                let (r, g, b) = colour(100, 100);
                assert!(r > 200 && g < 60 && b < 60, "not red: {:?}", (r, g, b));
                let (r, g, b) = colour(700, 100);
                assert!(g > 100 && r < 80 && b < 80, "not green: {:?}", (r, g, b));
                seen += 1;
            }
        };
        for slot in 0..10 {
            graph.push(&mut green(slot)).unwrap();
            take(&mut graph);
        }
        graph.finish().unwrap();
        take(&mut graph);
        assert_eq!(seen, 10);
    }

    /// A GIF with a look and a fade, really run through both passes: the
    /// palette is the one of the pictures with their look.
    #[test]
    fn a_gif_with_a_look_runs_through_both_passes() {
        let look = crate::LookValues {
            saturation: -1.0,
            ..crate::LookValues::default()
        };
        let (source, size) = ((1280, 720), (852, 480));
        let base = crate::filters::lanczos_scaled_to(
            &video_filter(&Format::Original { crop: None }, source.0, source.1),
            source,
            size.0,
            size.1,
        );
        // 40 pictures at 15 a second, the last 500 ms fading to black.
        let base = finished_with(&base, Some(&look), (0, 500), 2667, (15, 1));
        let palette = gif_palette_of(&base, source, size);
        // Black and white: no red nor green in the palette, but greys.
        let line = palette.stride(0);
        let colours: Vec<[u8; 4]> = (0..16)
            .flat_map(|y| {
                palette.data(0)[y * line..][..64]
                    .as_chunks::<4>()
                    .0
                    .to_vec()
            })
            .collect();
        for colour in &colours {
            let [b, g, r, alpha] = *colour;
            // (The colour kept for what is transparent is none of them.)
            assert!(
                alpha == 0 || (b.abs_diff(g) <= 12 && g.abs_diff(r) <= 12),
                "a colour in a black and white GIF: {colour:?}"
            );
        }
        let spec = gif_filter_at(&base, size.0, size.1, (15, 1));
        let mut first = gif_source(source, 0);
        let mut graph = Filter::with_palette(&first, Rational(15, 1), &spec, &palette).unwrap();
        assert_eq!((graph.width, graph.height), size);
        let mut out = frame::Video::empty();
        let mut lights = Vec::new();
        let mut take = |graph: &mut Filter| {
            while graph.pull(&mut out).unwrap() {
                assert_eq!(out.format(), Pixel::PAL8);
                let colours = palette_of(&out);
                let index = out.data(0)[240 * out.stride(0) + size.0 as usize / 2];
                lights.push(colours[usize::from(index) * 4 + 1]);
            }
        };
        for slot in 0..40 {
            let mut picture = gif_source(source, slot);
            let picture = if slot == 0 { &mut first } else { &mut picture };
            graph.push(picture).unwrap();
            take(&mut graph);
        }
        graph.finish().unwrap();
        take(&mut graph);
        assert_eq!(lights.len(), 40);
        // Red then green, in greys; black at the end.
        assert!(lights[10] > 50 && lights[25] > 50, "{lights:?}");
        assert!(lights[39] < 8, "{lights:?}");
    }

    /// The trip into float RGB and back keeps the colours: a look that
    /// changes next to nothing gives the colour of the source, whatever its
    /// matrix, range, depth, or an RGB picture.
    #[test]
    fn a_look_keeps_the_colours_it_does_not_change() {
        use ff::color::{Range, Space};
        let almost = crate::LookValues {
            exposure: 0.0001,
            ..crate::LookValues::default()
        };
        let tagged = |mut picture: frame::Video, space, range| {
            picture.set_color_space(space);
            picture.set_color_range(range);
            picture
        };
        // A 10-bit 4:2:0 picture of the 8-bit `yuv`.
        let deep = |yuv: [u8; 3]| {
            let mut picture = frame::Video::new(Pixel::YUV420P10LE, 1280, 720);
            for (plane, value) in yuv.into_iter().enumerate() {
                let word = (u16::from(value) << 2).to_le_bytes();
                for pair in picture.data_mut(plane).as_chunks_mut::<2>().0 {
                    pair.copy_from_slice(&word);
                }
            }
            picture.set_pts(Some(0));
            tagged(picture, Space::BT709, Range::MPEG)
        };
        let red_rgb = {
            let mut picture = frame::Video::new(Pixel::RGB24, 1280, 720);
            for pixel in picture.data_mut(0).as_chunks_mut::<3>().0 {
                pixel.copy_from_slice(&[255, 0, 0]);
            }
            picture.set_pts(Some(0));
            picture
        };
        let (red_601, red_709) = ([81, 90, 240], [63, 102, 240]);
        let cases = [
            (
                "BT.709 limited",
                tagged(
                    flat(Pixel::YUV420P, 1280, 720, red_709, 0),
                    Space::BT709,
                    Range::MPEG,
                ),
            ),
            (
                "BT.601",
                tagged(
                    flat(Pixel::YUV420P, 640, 360, red_601, 0),
                    Space::SMPTE170M,
                    Range::MPEG,
                ),
            ),
            (
                "full range",
                tagged(
                    flat(Pixel::YUVJ420P, 1280, 720, [54, 99, 255], 0),
                    Space::BT709,
                    Range::JPEG,
                ),
            ),
            ("10 bits", deep(red_709)),
            ("RGB", red_rgb),
        ];
        for (what, picture) in cases {
            let (width, height) = (picture.width(), picture.height());
            let filter = with_look(
                &almost,
                &video_filter(&Format::Original { crop: None }, width, height),
            );
            let (_, out) = run(&filter, vec![picture]);
            let got = nv12_at(&out[0], width as usize / 2, height as usize / 2);
            assert!(near(got, red_709), "{what}: {got:?}, not {red_709:?}");
        }
    }

    /// Pins the direction of the temperature slider: colder is bluer, warmer
    /// is redder.
    #[test]
    fn colder_and_warmer_move_red_and_blue() {
        // R and B of a BT.709 limited sample, from its Y, Cb and Cr.
        let red_and_blue = |[y, u, v]: [u8; 3]| {
            let (y, u, v) = (
                (f64::from(y) - 16.0) * 255.0 / 219.0,
                (f64::from(u) - 128.0) * 255.0 / 224.0,
                (f64::from(v) - 128.0) * 255.0 / 224.0,
            );
            (y + 1.5748 * v, y + 1.8556 * u)
        };
        let grey = [126, 128, 128];
        for (temperature, colder) in [(8500.0, true), (4800.0, false)] {
            let look = crate::LookValues {
                temperature,
                ..crate::LookValues::default()
            };
            let filter = with_look(
                &look,
                &video_filter(&Format::Original { crop: None }, 1280, 720),
            );
            let (_, out) = run(&filter, vec![flat(Pixel::YUV420P, 1280, 720, grey, 0)]);
            let (red, blue) = red_and_blue(nv12_at(&out[0], 640, 360));
            if colder {
                assert!(blue > red + 2.0, "{temperature} K: R {red}, B {blue}");
            } else {
                assert!(red > blue + 2.0, "{temperature} K: R {red}, B {blue}");
            }
        }
    }

    /// Pure red and pure green, BT.709, limited range.
    const RED: [u8; 3] = [63, 102, 240];
    const GREEN: [u8; 3] = [173, 42, 26];

    /// The picture at `slot` of the GIF of the tests: red for 20 pictures,
    /// then green, its length as a decoder leaves it (ticks of the clip).
    fn gif_source(source: (u32, u32), slot: i64) -> frame::Video {
        let colour = if slot < 20 { RED } else { GREEN };
        let mut picture = flat(Pixel::YUV420P, source.0, source.1, colour, slot);
        // SAFETY: `picture` holds a valid frame.
        unsafe { (*picture.as_mut_ptr()).duration = 512 };
        picture
    }

    /// The first pass of the GIF of the tests, really run: its palette.
    /// Nothing comes out before the last picture is in.
    fn gif_palette_of(base: &str, source: (u32, u32), size: (u32, u32)) -> frame::Video {
        let spec = gif_palette_filter_at(base, size.0, size.1, (15, 1));
        let mut first = gif_source(source, 0);
        let mut graph = Filter::new(&first, Rational(15, 1), &spec).unwrap();
        let mut palette = frame::Video::empty();
        for slot in 0..40 {
            let mut picture = gif_source(source, slot);
            let picture = if slot == 0 { &mut first } else { &mut picture };
            graph.push(picture).unwrap();
            assert!(!graph.pull(&mut palette).unwrap(), "a palette at {slot}");
        }
        graph.finish().unwrap();
        assert!(graph.pull(&mut palette).unwrap(), "no palette");
        let mut other = frame::Video::empty();
        assert!(!graph.pull(&mut other).unwrap(), "two palettes");
        palette
    }

    /// The 256 colours (`[b, g, r, a]`) of the `pal8` picture `picture`.
    fn palette_of(picture: &frame::Video) -> Vec<u8> {
        assert_eq!(picture.format(), Pixel::PAL8);
        // SAFETY: the second plane of a `pal8` picture is its palette, 256
        // colours of 4 bytes.
        unsafe { std::slice::from_raw_parts((*picture.as_ptr()).data[1], 1024) }.to_vec()
    }

    /// (format, source, size of the GIF)
    type GifCase = (Format, (u32, u32), (u32, u32));

    fn gif_cases() -> [GifCase; 3] {
        [
            (Format::Original { crop: None }, (1280, 720), (852, 480)),
            (Format::VerticalBlur, (1280, 720), (270, 480)),
            (
                Format::VerticalCrop { center_x: 0.5 },
                (1280, 720),
                (270, 480),
            ),
        ]
    }

    /// The first pass of a GIF, really run: one palette for all the
    /// pictures, given at the end, with the colours of all of them.
    #[test]
    fn the_first_pass_of_a_gif_gives_one_palette() {
        for (format, source, size) in gif_cases() {
            let base = crate::filters::video_filter_to(&format, source.0, source.1, size);
            let palette = gif_palette_of(&base, source, size);
            assert_eq!((palette.width(), palette.height()), (16, 16), "{format:?}");
            // 32 bits a colour, blue first: the red of the first pictures
            // and the green of the last ones are both in.
            let line = palette.stride(0);
            let colours: Vec<[u8; 4]> = (0..16)
                .flat_map(|y| {
                    palette.data(0)[y * line..][..64]
                        .as_chunks::<4>()
                        .0
                        .to_vec()
                })
                .collect();
            let has = |wanted: [u8; 3]| {
                colours
                    .iter()
                    .any(|c| (0..3).all(|i| c[i].abs_diff(wanted[i]) <= 12))
            };
            assert!(has([0, 0, 255]), "{format:?}: no red in {colours:?}");
            assert!(has([0, 255, 0]), "{format:?}: no green in {colours:?}");
        }
    }

    /// The second pass of a GIF, really run: every picture comes out once,
    /// in `pal8` with the palette of the first pass, at its slot, and
    /// without waiting for the pictures after it (a GIF of minutes must not
    /// be held in memory).
    #[test]
    fn the_second_pass_of_a_gif_gives_each_picture_as_it_comes() {
        for (format, source, size) in gif_cases() {
            let base = crate::filters::video_filter_to(&format, source.0, source.1, size);
            let palette = gif_palette_of(&base, source, size);
            let spec = gif_filter_at(&base, size.0, size.1, (15, 1));
            let mut first = gif_source(source, 0);
            let mut graph = Filter::with_palette(&first, Rational(15, 1), &spec, &palette).unwrap();
            assert_eq!((graph.width, graph.height), size, "{format:?}");
            let mut out = frame::Video::empty();
            let mut given = 0;
            let mut colours: Option<Vec<u8>> = None;
            let mut check = |out: &frame::Video, given: i64| {
                assert_eq!(out.format(), Pixel::PAL8, "{format:?}");
                assert_eq!((out.width(), out.height()), size, "{format:?}");
                assert_eq!(out.pts(), Some(given), "{format:?}");
                // One palette for every picture.
                let palette = palette_of(out);
                let colours = colours.get_or_insert_with(|| palette.clone());
                assert_eq!(*colours, palette, "{format:?}: picture {given}");
                // The colour of the middle, through the palette: red, then
                // green.
                let index = out.data(0)[240 * out.stride(0) + size.0 as usize / 2];
                let bgra = &palette[usize::from(index) * 4..][..4];
                let wanted: [u8; 3] = if given < 20 { [0, 0, 255] } else { [0, 255, 0] };
                assert!(
                    (0..3).all(|i| bgra[i].abs_diff(wanted[i]) <= 12),
                    "{format:?}: picture {given} is {bgra:?}"
                );
            };
            for slot in 0..40 {
                let mut picture = gif_source(source, slot);
                let picture = if slot == 0 { &mut first } else { &mut picture };
                graph.push(picture).unwrap();
                while graph.pull(&mut out).unwrap() {
                    check(&out, given);
                    given += 1;
                }
                // At most two pictures are inside the graph.
                assert!(given >= slot - 1, "{format:?}: {given} out of {}", slot + 1);
            }
            graph.finish().unwrap();
            while graph.pull(&mut out).unwrap() {
                check(&out, given);
                given += 1;
            }
            // None is repeated at the end.
            assert_eq!(given, 40, "{format:?}");
            // The palette is still the caller's.
            assert_eq!((palette.width(), palette.height()), (16, 16));
        }
    }

    #[test]
    fn only_the_duped_colours_of_palettegen_are_silenced() {
        assert!(is_duped_colour(c"Duped color: %08X\n"));
        assert!(!is_duped_colour(c"Invalid data found: %08X\n"));
        assert!(!is_duped_colour(c"%s"));
        assert!(!is_duped_colour(c""));
    }

    #[test]
    fn a_picture_of_another_shape_is_refused() {
        let first = flat(Pixel::YUV420P, 640, 360, [100, 128, 128], 0);
        let spec = graph_spec(&video_filter(&Format::Original { crop: None }, 640, 360));
        let mut graph = Filter::new(&first, Rational(30, 1), &spec).unwrap();
        let mut other = flat(Pixel::YUV420P, 1280, 720, [100, 128, 128], 1);
        assert!(matches!(graph.push(&mut other), Err(EditError::Invalid(_))));
        // A graph FFmpeg cannot read is an error, not a panic.
        let bad = Filter::new(&first, Rational(30, 1), "avgblur=sizeX=ten,format=nv12");
        assert!(matches!(bad, Err(EditError::Ffmpeg(_))));
    }

    #[test]
    fn a_seek_in_a_fine_time_base_reaches_its_keyframe() {
        // A keyframe at 2/3 s, 6 666 667 ticks of 100 ns: the analysis says
        // 666 667 µs, which is 6 666 670 ticks, and 333 333 µs for the one
        // at 3 333 333 ticks (3 333 330). Both are reached.
        let fine = Rational(1, 10_000_000);
        assert!(seek_timestamp(666_667, fine) >= 6_666_667);
        assert!(seek_timestamp(333_333, fine) >= 3_333_333);
        // And never a whole µs later.
        assert!(seek_timestamp(333_333, fine) < 3_333_340);
        // A tick of 1 µs or more: the time of the keyframe is its timestamp.
        assert_eq!(seek_timestamp(1_000_000, Rational(1, 90_000)), 90_000);
        assert_eq!(seek_timestamp(666_667, Rational(1, 1_000_000)), 666_667);
        assert_eq!(seek_timestamp(2_000_000, Rational(1001, 30_000)), 60);
    }

    #[test]
    fn pictures_of_a_constant_rate_fill_every_slot() {
        // 30 fps, as the precise test: 48 pictures from 1.4 s, then 84 from
        // 5.2 s, 1.6 s into the copy.
        let mut pacer = Pacer::new(Rational(30, 1), (30, 1), i64::MAX);
        let mut slots = Vec::new();
        for picture in 0..48i64 {
            slots.push(pacer.slot(picture * 1_000_000 / 30).unwrap());
        }
        for picture in 0..84i64 {
            slots.push(pacer.slot(1_600_000 + picture * 1_000_000 / 30).unwrap());
        }
        assert_eq!(slots, (0..132).collect::<Vec<i64>>());

        // 60000/1001 fps, a part that starts almost a picture before its
        // first picture: no slot is skipped.
        let mut pacer = Pacer::new(Rational(60_000, 1001), (60_000, 1001), i64::MAX);
        let slots: Vec<i64> = (0..600i64)
            .map(|picture| pacer.slot(16_000 + picture * 1_001_000 / 60).unwrap())
            .collect();
        assert_eq!(slots, (0..600).collect::<Vec<i64>>());
    }

    #[test]
    fn pictures_never_drift_by_more_than_one() {
        // A hole of half a second in the source: the pictures after it are
        // at their time, not half a second early.
        let mut pacer = Pacer::new(Rational(30, 1), (30, 1), i64::MAX);
        assert_eq!(pacer.slot(0), Some(0));
        assert_eq!(pacer.slot(33_333), Some(1));
        assert_eq!(pacer.slot(533_333), Some(16));
        assert_eq!(pacer.slot(566_667), Some(17));

        // A first picture that is not at 0 (the proxy keeps the times of the
        // clip).
        let mut pacer = Pacer::new(Rational(30, 1), (30, 1), i64::MAX);
        assert_eq!(pacer.slot(1_000_000), Some(30));
        assert_eq!(pacer.slot(1_033_333), Some(31));

        // Twice as many pictures as slots: one in two is dropped.
        let mut pacer = Pacer::new(Rational(30, 1), (60, 1), i64::MAX);
        let slots: Vec<Option<i64>> = (0..60i64)
            .map(|picture| pacer.slot(picture * 1_000_000 / 60))
            .collect();
        let kept: Vec<i64> = slots.iter().flatten().copied().collect();
        assert_eq!(kept, (0..30).collect::<Vec<i64>>(), "{slots:?}");

        // Every cut keeps a little more than a whole number of pictures:
        // the extra pictures are dropped before they add up.
        let mut pacer = Pacer::new(Rational(30, 1), (30, 1), i64::MAX);
        let mut offset_us = 0;
        let mut last = 0;
        for _ in 0..40 {
            // 4 pictures in 0.11 s (3.3 pictures).
            for picture in 0..4i64 {
                let at_us = offset_us + picture * 1_000_000 / 30;
                if let Some(slot) = pacer.slot(at_us) {
                    last = slot;
                    let wanted = at_us as f64 * 30.0 / 1e6;
                    assert!(
                        (slot as f64 - wanted).abs() < 1.0 + 1e-6,
                        "{slot} at {at_us}"
                    );
                }
            }
            offset_us += 110_000;
        }
        // 4.4 s: 132 slots, not 160.
        assert!((130..=133).contains(&last), "{last}");
    }

    /// The pictures (counted from 0) a copy of `length_us` at `fps` keeps of
    /// a clip of `source_fps` whose first picture is `first_us` into it, in
    /// the order of their slots, which must be 0, 1, 2…
    fn kept(source_fps: i32, fps: i32, length_us: i64, first_us: i64) -> Vec<i64> {
        let mut pacer = Pacer::new(Rational(fps, 1), (source_fps, 1), length_us);
        let mut kept = Vec::new();
        for picture in 0.. {
            let at_us = first_us + picture * 1_000_000 / i64::from(source_fps);
            if at_us >= length_us {
                break;
            }
            if let Some(slot) = pacer.slot(at_us) {
                assert_eq!(slot, kept.len() as i64, "slot of picture {picture}");
                kept.push(picture);
            }
        }
        kept
    }

    #[test]
    fn a_copy_has_as_many_pictures_as_its_length_says() {
        // 4.4 s at 15 pictures per second: 66, not 67.
        assert_eq!(kept(30, 15, 4_400_000, 0).len(), 66);
        assert_eq!(kept(60, 15, 4_400_000, 0).len(), 66);
        assert_eq!(kept(15, 15, 4_400_000, 0).len(), 66);
        assert_eq!(kept(30, 15, 1_000_000, 0).len(), 15);
        assert_eq!(kept(60, 15, 1_000_000, 0).len(), 15);
        // The rate of the clip kept: every picture is.
        assert_eq!(kept(10, 10, 4_400_000, 0), (0..44).collect::<Vec<i64>>());
        assert_eq!(kept(30, 30, 4_400_000, 0), (0..132).collect::<Vec<i64>>());

        // Wherever the first picture is in its first slot (up to a picture of
        // the clip late): the first picture is always kept, and every slot
        // has one, no more.
        for first_us in (0..33_333).step_by(1_111) {
            let pictures = kept(30, 15, 4_400_000, first_us);
            assert_eq!(pictures[0], 0, "first picture at {first_us}");
            assert_eq!(pictures.len(), 66, "the first picture at {first_us}");
        }

        // The same across the cuts of the export tests: 48 pictures of 30 a
        // second, then 84, 1.6 s into the copy.
        let mut pacer = Pacer::new(Rational(15, 1), (30, 1), 4_400_000);
        let mut slots = Vec::new();
        for picture in 0..48i64 {
            slots.extend(pacer.slot(picture * 1_000_000 / 30));
        }
        for picture in 0..84i64 {
            slots.extend(pacer.slot(1_600_000 + picture * 1_000_000 / 30));
        }
        assert_eq!(slots, (0..66).collect::<Vec<i64>>());
    }

    #[test]
    fn at_the_rate_of_the_copy_an_early_picture_is_kept() {
        // Pictures of a clip of changing rate, or after a cut that left a
        // part of a slot: one comes 0.6 slot early. It is not dropped (the
        // one before it would be shown twice), and every slot is filled.
        for source_fps in [(30, 1), (30, 0), (0, 1), (10, 1)] {
            let mut pacer = Pacer::new(Rational(30, 1), source_fps, 4_400_000);
            let slots: Vec<Option<i64>> = (0..132i64)
                .map(|picture| {
                    let early_us = if picture == 50 { 20_000 } else { 0 };
                    pacer.slot(picture * 1_000_000 / 30 - early_us)
                })
                .collect();
            let wanted: Vec<Option<i64>> = (0..132).map(Some).collect();
            assert_eq!(slots, wanted, "clip of {source_fps:?}");
        }
        // After a cut that kept 3.4 slots in 4 pictures: the next picture,
        // 0.6 slot early, takes the next slot.
        let mut pacer = Pacer::new(Rational(30, 1), (30, 1), i64::MAX);
        let slots: Vec<Option<i64>> = (0..4i64)
            .map(|picture| picture * 1_000_000 / 30)
            .chain((0..4i64).map(|picture| 113_333 + picture * 1_000_000 / 30))
            .map(|at_us| pacer.slot(at_us))
            .collect();
        assert_eq!(slots, (0..8).map(Some).collect::<Vec<Option<i64>>>());
    }

    #[test]
    fn a_clip_that_claims_too_high_a_rate_keeps_its_early_pictures() {
        // A clip of changing rate that says 240 pictures a second, whose
        // pictures come 30 a second: one 0.2 slot early still has its slot
        // (no less than a quarter of a slot is early enough to drop one).
        let mut pacer = Pacer::new(Rational(30, 1), (240, 1), 4_400_000);
        let slots: Vec<Option<i64>> = (0..132i64)
            .map(|picture| {
                let early_us = if picture == 50 { 6_667 } else { 0 };
                pacer.slot(picture * 1_000_000 / 30 - early_us)
            })
            .collect();
        assert_eq!(slots, (0..132).map(Some).collect::<Vec<Option<i64>>>());
    }

    /// The picture (counted from 0 in its piece, `(piece, picture)`) each
    /// slot of a copy at `fps` shows, of pieces of a clip of `fps` too:
    /// `(length of the piece in µs, speed)`. Does what `decode_parts` does
    /// with a [`Pacer`].
    fn shown(fps: i32, pieces: &[(i64, f64)]) -> Vec<(usize, i64)> {
        let length_us = pieces
            .iter()
            .map(|&(length_us, speed)| copy_length(length_us, speed))
            .sum();
        let mut pacer = Pacer::new(Rational(fps, 1), (fps, 1), length_us);
        let mut slots: Vec<(usize, i64)> = Vec::new();
        let fill = |slots: &mut Vec<(usize, i64)>, range: std::ops::Range<i64>, picture| {
            for slot in range {
                assert_eq!(slot, slots.len() as i64, "a slot skipped or given twice");
                slots.push(picture);
            }
        };
        let mut offset_us = 0;
        let mut held: Option<((usize, i64), i64)> = None;
        for (piece, &(piece_us, speed)) in pieces.iter().enumerate() {
            pacer.set_speed(speed);
            let end_us = offset_us + copy_length(piece_us, speed);
            for picture in 0.. {
                // As a clip gives its times: µs, rounded.
                let pts_us = (picture as f64 * 1e6 / f64::from(fps)).round() as i64;
                if pts_us >= piece_us {
                    break;
                }
                let placed = pacer.place(offset_us + copy_length(pts_us, speed));
                if let Some((last, _)) = held {
                    fill(&mut slots, placed.repeat.clone(), last);
                } else {
                    assert!(placed.repeat.is_empty());
                }
                if let Some(slot) = placed.slot {
                    fill(&mut slots, slot..slot + 1, (piece, picture));
                    held = (speed < 1.0).then_some(((piece, picture), end_us));
                }
            }
            offset_us = end_us;
        }
        if let Some((last, end_us)) = held {
            fill(&mut slots, pacer.end(end_us), last);
        }
        slots
    }

    #[test]
    fn a_faster_piece_drops_pictures_and_a_slower_one_repeats_them() {
        // 4 s at twice the speed: 2 s, every other picture.
        let fast = shown(30, &[(4_000_000, 2.0)]);
        assert_eq!(fast.len(), 60);
        let wanted: Vec<(usize, i64)> = (0..60).map(|slot| (0, slot * 2)).collect();
        assert_eq!(fast, wanted);
        // At four times: one picture in four.
        let faster = shown(60, &[(4_000_000, 4.0)]);
        let wanted: Vec<(usize, i64)> = (0..60).map(|slot| (0, slot * 4)).collect();
        assert_eq!(faster, wanted);
        // 2 s at half the speed: 4 s, each picture twice, the last one too.
        let slow = shown(30, &[(2_000_000, 0.5)]);
        let wanted: Vec<(usize, i64)> = (0..120).map(|slot| (0, slot / 2)).collect();
        assert_eq!(slow, wanted);
        // At a quarter: four times each.
        let slower = shown(60, &[(1_000_000, 0.25)]);
        let wanted: Vec<(usize, i64)> = (0..240).map(|slot| (0, slot / 4)).collect();
        assert_eq!(slower, wanted);
        // A speed of 1 changes nothing.
        let same = shown(30, &[(4_400_000, 1.0)]);
        let wanted: Vec<(usize, i64)> = (0..132).map(|slot| (0, slot)).collect();
        assert_eq!(same, wanted);
    }

    #[test]
    fn every_slot_shows_the_picture_of_its_time() {
        // Speeds that are not a whole number of pictures too: no slot shows
        // a picture a whole slot before its time, nor one that the next
        // picture should have replaced by more than half a slot, and the
        // pictures never go back.
        for speed in [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0] {
            for fps in [30, 60] {
                let slots = shown(fps, &[(3_000_000, speed)]);
                let wanted = (3.0 * f64::from(fps) / speed).round() as usize;
                assert_eq!(slots.len(), wanted, "x{speed} at {fps}");
                for (slot, &(_, picture)) in slots.iter().enumerate() {
                    // The time of the picture in the copy, in slots.
                    let at = picture as f64 / speed;
                    let late = slot as f64 - at;
                    assert!(
                        late > -1.0 && late < (1.0 / speed).max(1.0) + 0.5,
                        "x{speed} at {fps}: slot {slot} shows picture {picture}"
                    );
                }
                assert!(slots.windows(2).all(|pair| pair[0].1 <= pair[1].1));
                if speed <= 1.0 {
                    // Slower: no picture is left out.
                    let last = slots.last().unwrap().1;
                    let all: Vec<i64> = (0..=last).collect();
                    let mut seen: Vec<i64> = slots.iter().map(|&(_, picture)| picture).collect();
                    seen.dedup();
                    assert_eq!(seen, all, "x{speed} at {fps}");
                }
            }
        }
    }

    #[test]
    fn each_piece_starts_where_the_one_before_ends_in_the_copy() {
        // 2 s at twice the speed (1 s), 1 s at half of it (2 s), 1 s as it
        // is: 4 s.
        let slots = shown(30, &[(2_000_000, 2.0), (1_000_000, 0.5), (1_000_000, 1.0)]);
        assert_eq!(slots.len(), 120);
        let mut wanted: Vec<(usize, i64)> = (0..30).map(|slot| (0, slot * 2)).collect();
        wanted.extend((0..60).map(|slot| (1, slot / 2)));
        wanted.extend((0..30).map(|slot| (2, slot)));
        assert_eq!(slots, wanted);
        // A slowed piece at the very end is shown to its end, and no
        // further than the copy.
        let slots = shown(30, &[(1_000_000, 1.0), (500_000, 0.25)]);
        assert_eq!(slots.len(), 90);
        assert_eq!(slots[29], (0, 29));
        assert_eq!(slots[30], (1, 0));
        assert_eq!(slots[89], (1, 14));
        // Nothing is held after a piece that is not slowed.
        let mut pacer = Pacer::new(Rational(30, 1), (30, 1), 2_000_000);
        assert_eq!(pacer.place(0).slot, Some(0));
        assert!(pacer.end(1_000_000).is_empty());
        // A hole in a clip at its own speed is left as before: the next
        // picture jumps to its slot, none is repeated.
        let placed = pacer.place(500_000);
        assert_eq!((placed.repeat.is_empty(), placed.slot), (true, Some(15)));
    }

    #[test]
    fn the_length_of_a_piece_in_the_copy_follows_its_speed() {
        assert_eq!(copy_length(4_000_000, 2.0), 2_000_000);
        assert_eq!(copy_length(4_000_000, 0.25), 16_000_000);
        assert_eq!(copy_length(1_000_000, 3.0), 333_333);
        // At its own speed: as it is, to whatever end.
        assert_eq!(copy_length(i64::MAX, 1.0), i64::MAX);
        assert_eq!(copy_length(123_457, 1.0), 123_457);
    }

    #[test]
    fn a_copy_shorter_than_a_slot_has_one_picture() {
        // 0.03 s at 15 pictures per second: less than half a slot.
        assert_eq!(kept(30, 15, 30_000, 0), [0]);
        assert_eq!(kept(60, 15, 30_000, 0), [0]);
        assert_eq!(kept(240, 15, 30_000, 0), [0]);
        assert_eq!(kept(30, 30, 30_000, 0), [0]);
        // Its only picture is not at the very start.
        assert_eq!(kept(30, 15, 30_000, 20_000), [0]);
    }

    #[test]
    fn half_the_rate_keeps_every_other_picture() {
        assert_eq!(
            kept(60, 30, 1_000_000, 0),
            (0..60).step_by(2).collect::<Vec<i64>>()
        );
        assert_eq!(
            kept(30, 15, 4_400_000, 0),
            (0..132).step_by(2).collect::<Vec<i64>>()
        );
        // Timestamps in ms, as a Matroska file has: the same pictures.
        let mut pacer = Pacer::new(Rational(30, 1), (60, 1), 1_000_000);
        let kept: Vec<i64> = (0..60i64)
            .filter(|picture| pacer.slot((picture * 1000 + 30) / 60 * 1000).is_some())
            .collect();
        assert_eq!(kept, (0..60).step_by(2).collect::<Vec<i64>>());
    }
}
