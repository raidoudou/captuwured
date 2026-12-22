//! Thumbnails of the library: one JPEG per media file, made on demand by
//! FFmpeg and kept in a cache folder.
//!
//! - cache file: `<dir>\<id>-<mtime_ms>.jpg`. The key follows the row and the
//!   modification time of the file, not its path: a rename or a move that
//!   keeps the modification time keeps the thumbnail;
//! - clip: the first keyframe at or after [`frame_time_us`] (the first
//!   seconds are often a black or a loading screen), so that one frame is
//!   decoded; without such a keyframe, the frame at that time; screenshot:
//!   the picture itself;
//! - at most [`MAX_GENERATIONS`] generations at a time, each on its own
//!   low-priority thread and limited in time: a broken file gives an error,
//!   never a hang;
//! - a failure is remembered for `(id, mtime_ms)` until
//!   [`Thumbnailer::clear_failures`]: the file is not opened again.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use clipper_core::ffmpeg_next::{
    self as ff, Rational, Rescale, codec, color, ffi, format::Pixel, frame, media,
    software::scaling, threading,
};

use crate::LibraryError;
use crate::cleaning::{LOOK_HEIGHT, LOOK_WIDTH, Look};
use crate::model::{MediaItem, MediaKind};

/// Width of a thumbnail, in pixels; the height keeps the aspect ratio.
pub const THUMB_WIDTH: u32 = 480;

/// Generations running at the same time, at most; the others wait.
const MAX_GENERATIONS: usize = 2;
/// Threads of the software decoder of one generation. One: the decoding then
/// runs on the generation thread itself, which is at low priority. With more,
/// libavcodec starts worker threads of its own, at normal priority, that
/// would compete with a running game.
const DECODER_THREADS: usize = 1;
/// JPEG quantiser scale (`qscale`): 2 is the best, 31 the worst.
const JPEG_QSCALE: i32 = 4;
/// Tallest thumbnail (a picture much taller than wide).
const MAX_HEIGHT: u64 = 4320;
/// Time one generation may take. Past it, the generation fails (and may be
/// tried again: a timeout is not remembered as a failure of the file).
const TIME_LIMIT: Duration = Duration::from_secs(10);

/// Position of the thumbnail frame in a clip, in microseconds: a quarter of
/// the duration, 5 s at most; 0 without a duration.
pub fn frame_time_us(duration_us: Option<i64>) -> i64 {
    duration_us.map_or(0, |d| (d / 4).clamp(0, 5_000_000))
}

/// Counters for the tests.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThumbStats {
    /// Media files opened to make a thumbnail.
    pub opens: u64,
    /// Most generations that ran at the same time.
    pub peak_generations: usize,
}

/// Makes the thumbnails and keeps them in a folder.
pub struct Thumbnailer {
    dir: PathBuf,
    time_limit: Duration,
    state: Mutex<State>,
    /// Signalled when a generation ends.
    generation_ended: Condvar,
    opens: AtomicU64,
}

#[derive(Default)]
struct State {
    running: usize,
    peak: usize,
    /// Ids being generated: two requests for one item make one thumbnail.
    in_flight: HashSet<i64>,
    /// `(id, mtime_ms)` → message of the failed generation. Only what the
    /// file itself causes: see [`Failure::transient`].
    failures: HashMap<(i64, i64), String>,
}

/// Why a generation failed.
struct Failure {
    message: String,
    /// Not caused by the media file (cache folder, thread, time limit): the
    /// next request tries again, without waiting for `clear_failures`.
    transient: bool,
}

impl Failure {
    fn of_the_file(message: String) -> Self {
        Failure {
            message,
            transient: false,
        }
    }

    fn transient(message: String) -> Self {
        Failure {
            message,
            transient: true,
        }
    }
}

/// Width of the JPEG to make.
#[derive(Clone, Copy)]
enum Width {
    Exactly(u32),
    /// That of the picture when it is narrower.
    AtMost(u32),
}

/// A generation slot taken for an item. Dropped (panic included): the slot
/// and the item are free again, and the waiting requests are woken up.
struct Slot<'a> {
    thumbs: &'a Thumbnailer,
    id: i64,
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        let mut state = self.thumbs.lock();
        state.running -= 1;
        state.in_flight.remove(&self.id);
        drop(state);
        self.thumbs.generation_ended.notify_all();
    }
}

impl Thumbnailer {
    /// Thumbnails kept in `dir` (created when the first one is made).
    pub fn new(dir: PathBuf) -> Self {
        Self::with_time_limit(dir, TIME_LIMIT)
    }

    /// [`Thumbnailer::new`] with another time limit per generation.
    #[doc(hidden)]
    pub fn with_time_limit(dir: PathBuf, time_limit: Duration) -> Self {
        Thumbnailer {
            dir,
            time_limit,
            state: Mutex::default(),
            generation_ended: Condvar::new(),
            opens: AtomicU64::new(0),
        }
    }

    /// Path of the thumbnail of `item`: the cached file if there is one,
    /// otherwise generated now (waiting for a free slot). Older thumbnails of
    /// the same item are deleted. A failure is [`LibraryError::Thumbnail`];
    /// when the file itself is the cause, it is returned again without
    /// opening the file until [`Thumbnailer::clear_failures`].
    pub fn get(&self, item: &MediaItem) -> Result<PathBuf, LibraryError> {
        let key = (item.id, item.mtime_ms);
        let target = self.dir.join(file_name(key));
        let mut state = self.lock();
        loop {
            if let Some(message) = state.failures.get(&key) {
                return Err(LibraryError::Thumbnail(message.clone()));
            }
            if target.is_file() {
                return Ok(target);
            }
            if state.running < MAX_GENERATIONS && !state.in_flight.contains(&item.id) {
                break;
            }
            state = self
                .generation_ended
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        let slot = self.take_slot(state, item.id);

        let result = self.generate(item, &target);

        if let Err(failure) = &result {
            tracing::debug!(
                "no thumbnail for {}: {}",
                item.path.display(),
                failure.message
            );
            if !failure.transient {
                // Before the slot is released: the requests waiting for this
                // item then find the failure instead of trying again.
                self.lock().failures.insert(key, failure.message.clone());
            }
        }
        drop(slot);
        result
            .map(|()| target)
            .map_err(|failure| LibraryError::Thumbnail(failure.message))
    }

    /// The picture of `item` as a JPEG `width` pixels wide at most (never
    /// enlarged), made now and not kept: it waits for a free slot, as the
    /// thumbnails do. A failure is not remembered.
    pub fn picture(&self, item: &MediaItem, width: u32) -> Result<Vec<u8>, LibraryError> {
        let _slot = self.wait_slot(item.id);
        self.jpeg(item, Width::AtMost(width))
            .map_err(|failure| LibraryError::Thumbnail(failure.message))
    }

    /// `item` seen from afar, for the cleaning assistant: read on its
    /// thumbnail, made if needed (it is about to be shown).
    pub fn look(&self, item: &MediaItem) -> Result<Look, LibraryError> {
        let thumb = self.get(item)?;
        let _slot = self.wait_slot(item.id);
        self.work(item, move |_, _, deadline| {
            clipper_core::init().map_err(|e| e.to_string())?;
            let picture = decode_frame(&thumb, MediaKind::Screenshot, deadline)?;
            let small = scale(&picture, LOOK_WIDTH as u32, LOOK_HEIGHT as u32)?;
            let rows = small.data(0).chunks(small.stride(0)).take(LOOK_HEIGHT);
            Ok(rows.flat_map(|row| &row[..LOOK_WIDTH]).copied().collect())
        })
        .map_err(|failure| LibraryError::Thumbnail(failure.message))
    }

    /// Waits for a free slot for the item `id`.
    fn wait_slot(&self, id: i64) -> Slot<'_> {
        let mut state = self.lock();
        while state.running >= MAX_GENERATIONS || state.in_flight.contains(&id) {
            state = self
                .generation_ended
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        self.take_slot(state, id)
    }

    /// Takes a free slot for the item `id`, until it is dropped.
    fn take_slot(&self, mut state: MutexGuard<'_, State>, id: i64) -> Slot<'_> {
        state.running += 1;
        state.peak = state.peak.max(state.running);
        state.in_flight.insert(id);
        Slot { thumbs: self, id }
    }

    /// Deletes the thumbnails of the item `id` (its file is gone). Waits for
    /// a generation of that item to end, so that its thumbnail goes too.
    pub fn forget(&self, id: i64) {
        let mut state = self.lock();
        while state.in_flight.contains(&id) {
            state = self
                .generation_ended
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.failures.retain(|key, _| key.0 != id);
        // Under the lock: no generation of this item starts meanwhile.
        remove_versions(&self.dir, id, None);
    }

    /// Forgets the failures: the next [`Thumbnailer::get`] tries again.
    /// Called after a rescan.
    pub fn clear_failures(&self) {
        self.lock().failures.clear();
    }

    #[doc(hidden)]
    pub fn stats(&self) -> ThumbStats {
        ThumbStats {
            opens: self.opens.load(Ordering::SeqCst),
            peak_generations: self.lock().peak,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // The state stays coherent whatever a panicking holder was doing.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The JPEG of `item`.
    fn jpeg(&self, item: &MediaItem, width: Width) -> Result<Vec<u8>, Failure> {
        self.work(item, move |path, kind, deadline| {
            render(path, kind, width, deadline)
        })
    }

    /// What `make` gives of the file of `item`, on a low-priority thread of
    /// its own: a panic in there is an error here.
    fn work<T: Send + 'static>(
        &self,
        item: &MediaItem,
        make: impl FnOnce(&Path, MediaKind, Instant) -> Result<T, String> + Send + 'static,
    ) -> Result<T, Failure> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        let (path, kind) = (item.path.clone(), item.kind);
        let (time_limit, deadline) = (self.time_limit, Instant::now() + self.time_limit);
        let worker = std::thread::Builder::new()
            .name("clipper-thumb".into())
            .spawn(move || {
                lower_thread_priority();
                make(&path, kind, deadline).map_err(|e| {
                    if Instant::now() >= deadline {
                        Failure::transient(format!("timed out after {time_limit:?} ({e})"))
                    } else {
                        Failure::of_the_file(e)
                    }
                })
            })
            .map_err(|e| Failure::transient(format!("cannot start the thumbnail thread: {e}")))?;
        worker
            .join()
            .map_err(|_| Failure::of_the_file("the thumbnail thread panicked".to_string()))?
    }

    /// Makes the thumbnail of `item` at `target`.
    fn generate(&self, item: &MediaItem, target: &Path) -> Result<(), Failure> {
        std::fs::create_dir_all(&self.dir).map_err(|e| {
            Failure::transient(format!("cannot create {}: {e}", self.dir.display()))
        })?;
        let jpeg = self.jpeg(item, Width::Exactly(THUMB_WIDTH))?;

        let part = target.with_extension("jpg.part");
        let written = std::fs::write(&part, &jpeg).and_then(|()| std::fs::rename(&part, target));
        if let Err(e) = written {
            let _ = std::fs::remove_file(&part);
            return Err(Failure::transient(format!(
                "cannot write {}: {e}",
                target.display()
            )));
        }
        remove_versions(&self.dir, item.id, target.file_name());
        Ok(())
    }
}

fn file_name((id, mtime_ms): (i64, i64)) -> String {
    format!("{id}-{mtime_ms}.jpg")
}

/// Deletes `<id>-*.jpg` (and a leftover `.part`) in `dir`, except `keep`.
/// Best effort: a file that stays is only a few wasted kilobytes.
fn remove_versions(dir: &Path, id: i64, keep: Option<&std::ffi::OsStr>) {
    let prefix = format!("{id}-");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let ours = name.to_str().is_some_and(|n| {
            n.starts_with(&prefix) && (n.ends_with(".jpg") || n.ends_with(".jpg.part"))
        });
        if ours
            && Some(name.as_os_str()) != keep
            && let Err(e) = std::fs::remove_file(entry.path())
        {
            tracing::debug!("cannot delete {}: {e}", entry.path().display());
        }
    }
}

/// Thumbnails must not take CPU time from a game.
fn lower_thread_priority() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
    };
    // SAFETY: the pseudo-handle of the current thread is always valid.
    if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) } {
        tracing::debug!("cannot lower the priority of the thumbnail thread: {e}");
    }
}

/// The JPEG of the media at `path`, as wide as `to` says. Stops reading at
/// `deadline`.
fn render(path: &Path, kind: MediaKind, to: Width, deadline: Instant) -> Result<Vec<u8>, String> {
    clipper_core::init().map_err(|e| e.to_string())?;
    let picture = decode_frame(path, kind, deadline)?;
    let (width, height) = (picture.width(), picture.height());
    let to_width = match to {
        Width::Exactly(to) => to,
        // Even, as the height.
        Width::AtMost(to) => (width.min(to) & !1).max(2),
    };
    jpeg_of(scale(
        &picture,
        to_width,
        height_for(to_width, width, height),
    )?)
}

/// `picture` scaled to `width`×`height` in the pixel format [`encode_jpeg`]
/// takes (full-range 4:2:0), its colours converted to those of a JPEG.
pub fn scale_for_jpeg(
    picture: &frame::Video,
    width: u32,
    height: u32,
) -> Result<frame::Video, LibraryError> {
    scale(picture, width, height).map_err(LibraryError::Thumbnail)
}

/// The JPEG file of `picture`, which must be in a pixel format of FFmpeg's
/// MJPEG encoder (`YUVJ420P`, as [`scale_for_jpeg`] gives): the encoder of
/// the thumbnails, with their quality.
pub fn encode_jpeg(picture: frame::Video) -> Result<Vec<u8>, LibraryError> {
    jpeg_of(picture).map_err(LibraryError::Thumbnail)
}

/// Decodes the thumbnail frame: for a clip, the first frame decoded at or
/// after [`frame_time_us`], starting from the first keyframe after that time
/// or else from the one before (the last frame decoded if the clip ends
/// before); for a screenshot, the picture. An error if the time runs out or
/// the file breaks before that frame: an earlier frame (black or loading
/// screen) must not become the cached thumbnail.
fn decode_frame(path: &Path, kind: MediaKind, deadline: Instant) -> Result<frame::Video, String> {
    let out_of_time = move || Instant::now() >= deadline;
    // FFmpeg calls this between its reads (opening, probing, seeking,
    // reading packets) and gives up when it is true. It cannot interrupt a
    // read already stuck in the system (file on a network share that
    // dropped): that one lasts as long as Windows lets it.
    let mut input = ff::format::input_with_interrupt(path, out_of_time)
        .map_err(|e| format!("cannot open the file: {e}"))?;
    let stream = input
        .streams()
        .best(media::Type::Video)
        .ok_or("no video stream")?;
    let index = stream.index();
    let time_base = stream.time_base();
    let start = match stream.start_time() {
        ffi::AV_NOPTS_VALUE => 0,
        start => start,
    };
    let mut context = codec::Context::from_parameters(stream.parameters())
        .map_err(|e| format!("cannot read the video format: {e}"))?;
    context.set_threading(threading::Config {
        kind: threading::Type::Frame,
        count: DECODER_THREADS,
    });
    let mut decoder = context
        .decoder()
        .video()
        .map_err(|e| format!("cannot open the decoder: {e}"))?;

    // First timestamp accepted, in the time base of the stream.
    let mut wanted = i64::MIN;
    if kind == MediaKind::Clip {
        let microseconds = Rational(1, 1_000_000);
        let duration = input.duration();
        let offset = frame_time_us((duration > 0).then_some(duration));
        if offset > 0 && time_base.numerator() > 0 && time_base.denominator() > 0 {
            wanted = start.saturating_add(offset.rescale(microseconds, time_base));
            let position = start
                .rescale(time_base, microseconds)
                .saturating_add(offset);
            // Forwards first, to the first keyframe at or after the position:
            // one frame to decode instead of up to a whole group of pictures
            // (45 frames, 270 ms and more for a 3440x1440 HEVC clip). No
            // keyframe after it (end of the clip): backwards, and the frames
            // are decoded up to the position. Both seeks refused: the reading
            // stays at the start, and the frames are decoded from there.
            if input.seek(position, position..).is_err()
                && let Err(e) = input.seek(position, ..position)
            {
                tracing::debug!("cannot seek in {}: {e}", path.display());
            }
        }
    }
    let mut decoded = frame::Video::empty();
    let mut last: Option<frame::Video> = None;
    let mut reached = false;
    // Whether the reading stopped at the real end of the file.
    let mut ended = false;
    let mut end = String::from("out of time");
    // Bounded: every turn reads further into the file, until its end or the deadline.
    'read: while !out_of_time() {
        // A packet per turn, freed at its end: `av_read_frame` writes over a
        // packet without freeing what it holds, so one packet read again and
        // again would keep every packet read in memory.
        let mut packet = ff::Packet::empty();
        if let Err(e) = packet.read(&mut input) {
            // End of the file, or a file that breaks here.
            ended = matches!(e, ff::Error::Eof);
            end = e.to_string();
            break;
        }
        // A packet the decoder refuses (damaged) is skipped.
        if packet.stream() != index || decoder.send_packet(&packet).is_err() {
            continue;
        }
        while decoder.receive_frame(&mut decoded).is_ok() {
            reached = decoded.timestamp().is_none_or(|t| t >= wanted);
            last = Some(std::mem::replace(&mut decoded, frame::Video::empty()));
            if reached {
                break 'read;
            }
        }
    }
    if !reached && !ended {
        return Err(format!(
            "the reading stopped before the thumbnail frame ({end})"
        ));
    }
    // End of the file: the frames still in the decoder.
    if !reached && decoder.send_eof().is_ok() {
        while decoder.receive_frame(&mut decoded).is_ok() {
            reached = decoded.timestamp().is_none_or(|t| t >= wanted);
            last = Some(std::mem::replace(&mut decoded, frame::Video::empty()));
            if reached {
                break;
            }
        }
    }
    last.ok_or_else(|| format!("no picture could be decoded ({end})"))
}

/// Height of a `width`×`height` picture made `to_width` wide: aspect ratio
/// kept, rounded to the nearest even number.
fn height_for(to_width: u32, width: u32, height: u32) -> u32 {
    let (w, h) = (u64::from(width.max(1)), u64::from(height));
    let half = (u64::from(to_width) * h + w) / (2 * w);
    (half * 2).clamp(2, MAX_HEIGHT) as u32
}

/// Scales a decoded picture to `to_width`×`to_height`, full-range 4:2:0
/// (JPEG).
fn scale(picture: &frame::Video, to_width: u32, to_height: u32) -> Result<frame::Video, String> {
    let (width, height) = (picture.width(), picture.height());
    if width == 0 || height == 0 || picture.format() == Pixel::None {
        return Err("the decoded picture is empty".into());
    }
    if to_width == 0 || to_height == 0 {
        return Err(format!("cannot scale to {to_width}x{to_height}"));
    }
    let mut scaler = scaling::Context::get(
        picture.format(),
        width,
        height,
        // Not YUVJ420P: swscale warns about that deprecated name. The full
        // range is asked for below instead.
        Pixel::YUV420P,
        to_width,
        to_height,
        scaling::Flags::BILINEAR,
    )
    .map_err(|e| format!("cannot scale a {width}x{height} picture: {e}"))?;

    // swscale assumes BT.601 on both sides: tell it what the source is.
    let source = match picture.color_space() {
        color::Space::BT709 => ffi::SWS_CS_ITU709,
        color::Space::BT470BG | color::Space::SMPTE170M => ffi::SWS_CS_ITU601,
        color::Space::BT2020NCL | color::Space::BT2020CL => ffi::SWS_CS_BT2020,
        // Untagged: HD is BT.709 by convention.
        _ if height >= 720 => ffi::SWS_CS_ITU709,
        _ => ffi::SWS_CS_ITU601,
    };
    let source_full = picture.color_range() == color::Range::JPEG;
    // SAFETY: the context is valid, and the tables are static data of swscale.
    let set = unsafe {
        ffi::sws_setColorspaceDetails(
            scaler.as_mut_ptr(),
            ffi::sws_getCoefficients(source),
            i32::from(source_full),
            ffi::sws_getCoefficients(ffi::SWS_CS_ITU601),
            1,
            0,
            1 << 16,
            1 << 16,
        )
    };
    if set < 0 {
        return Err(format!(
            "cannot convert the colours of a {:?} picture",
            picture.format()
        ));
    }
    let mut scaled = frame::Video::empty();
    scaler
        .run(picture, &mut scaled)
        .map_err(|e| format!("cannot scale a {width}x{height} picture: {e}"))?;
    // Same layout, full range: the name the MJPEG encoder expects.
    scaled.set_format(Pixel::YUVJ420P);
    Ok(scaled)
}

/// Encodes a scaled picture as a JPEG file.
fn jpeg_of(mut picture: frame::Video) -> Result<Vec<u8>, String> {
    let failed = |e: ff::Error| format!("cannot encode the JPEG: {e}");
    let mjpeg = ff::encoder::find(codec::Id::MJPEG).ok_or("no MJPEG encoder in FFmpeg")?;
    let mut encoder = codec::Context::new_with_codec(mjpeg)
        .encoder()
        .video()
        .map_err(failed)?;
    encoder.set_width(picture.width());
    encoder.set_height(picture.height());
    encoder.set_format(picture.format());
    encoder.set_color_range(color::Range::JPEG);
    encoder.set_time_base(Rational(1, 25));
    encoder.set_flags(codec::Flags::QSCALE);
    let quality = JPEG_QSCALE * ffi::FF_QP2LAMBDA;
    encoder.set_global_quality(quality);
    let mut encoder = encoder.open().map_err(failed)?;

    picture.set_pts(Some(0));
    picture.set_quality(quality as usize);
    encoder.send_frame(&picture).map_err(failed)?;
    encoder.send_eof().map_err(failed)?;
    let mut packet = ff::Packet::empty();
    encoder.receive_packet(&mut packet).map_err(failed)?;
    match packet.data() {
        Some(jpeg) if !jpeg.is_empty() => Ok(jpeg.to_vec()),
        _ => Err("the JPEG encoder gave nothing".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumbnail_frame_is_at_a_quarter_of_the_clip_5_s_at_most() {
        assert_eq!(frame_time_us(None), 0);
        assert_eq!(frame_time_us(Some(8_000_000)), 2_000_000);
        assert_eq!(frame_time_us(Some(60_000_000)), 5_000_000);
        assert_eq!(frame_time_us(Some(0)), 0);
        assert_eq!(frame_time_us(Some(-1)), 0);
    }

    #[test]
    fn the_height_keeps_the_ratio_and_is_even() {
        assert_eq!(height_for(THUMB_WIDTH, 320, 180), 270);
        assert_eq!(height_for(THUMB_WIDTH, 1000, 500), 240);
        assert_eq!(height_for(THUMB_WIDTH, 3440, 1440), 200);
        assert_eq!(height_for(THUMB_WIDTH, 1000, 333), 160);
        assert_eq!(height_for(THUMB_WIDTH, 4000, 1), 2);
        assert_eq!(height_for(THUMB_WIDTH, 1, 4000), 4320);
        assert_eq!(height_for(THUMB_WIDTH, 0, 0), 2);
    }
}
