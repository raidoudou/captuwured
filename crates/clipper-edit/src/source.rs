//! Analysis of the clip being edited: what the export plan needs to know of
//! it ([`analyze`]), and what the editor shows and plays of it: one audio
//! track alone ([`extract_track`]), the waveform of a track ([`waveform`]),
//! a strip of pictures ([`filmstrip`]).
//!
//! Times are those of the clip's own clock, in microseconds: 0 is the
//! timestamp 0 of the file, where its first picture is in a clip of the app.
//!
//! Nothing here writes to the clip. The caller chooses the thread (and its
//! priority); the video decoder of the filmstrip uses that thread alone.

use std::ffi::c_int;
use std::path::Path;

use clipper_core::settings::{Codec, Track};
use ffmpeg_next::format::context::Input;
use ffmpeg_next::format::{Pixel, Sample, sample};
use ffmpeg_next::{
    self as ff, Dictionary, Packet, Rational, Rescale, codec, ffi, format, frame, media, threading,
};

use crate::filters::even;
use crate::{EditError, SourceInfo, SourceTrack};

pub(crate) const MICROS: Rational = Rational(1, 1_000_000);

/// Largest width or height of a JPEG.
const JPEG_MAX_SIDE: u64 = 65_500;

/// Threads of the video decoder of the filmstrip. One: the pictures are
/// decoded on the caller's thread, at its priority, and libavcodec starts no
/// thread of its own that would compete with a running game.
const DECODER_THREADS: usize = 1;

pub(crate) fn invalid(msg: impl Into<String>) -> EditError {
    EditError::Invalid(msg.into())
}

/// An [`EditError::Ffmpeg`] saying that `what` failed.
pub(crate) fn failed(what: &str) -> impl Fn(ff::Error) -> EditError + '_ {
    move |e| EditError::Ffmpeg(format!("{what}: {e}"))
}

pub(crate) fn open(path: &Path) -> Result<Input, EditError> {
    clipper_core::init()?;
    format::input(path)
        .map_err(|e| EditError::Ffmpeg(format!("cannot open {}: {e}", path.display())))
}

/// End of the clip on its own clock, in µs; 0 when the file does not say.
fn end_us(input: &Input) -> i64 {
    let duration = input.duration();
    if duration <= 0 {
        return 0;
    }
    // SAFETY: the context is valid while `input` lives.
    let start = match unsafe { (*input.as_ptr()).start_time } {
        ffi::AV_NOPTS_VALUE => 0,
        start => start,
    };
    duration.saturating_add(start).max(0)
}

/// Makes the demuxer skip every stream but `keep`, of which it gives the
/// keyframes only when `keyframes_only`: what is skipped is not read from
/// the disk.
pub(crate) fn keep_only(input: &mut Input, keep: usize, keyframes_only: bool) {
    // SAFETY: `streams` holds `nb_streams` valid streams while `input` lives,
    // and `discard` is a field the caller of libavformat may set at any time.
    unsafe {
        let context = input.as_mut_ptr();
        for index in 0..(*context).nb_streams as usize {
            let stream = *(*context).streams.add(index);
            (*stream).discard = if index != keep {
                ffi::AVDiscard::AVDISCARD_ALL
            } else if keyframes_only {
                ffi::AVDiscard::AVDISCARD_NONKEY
            } else {
                ffi::AVDiscard::AVDISCARD_DEFAULT
            };
        }
    }
}

/// The video stream of a clip.
pub(crate) struct VideoStream {
    pub(crate) index: usize,
    pub(crate) time_base: Rational,
    pub(crate) parameters: codec::Parameters,
}

pub(crate) fn video_stream(input: &Input) -> Result<VideoStream, EditError> {
    let stream = input
        .streams()
        .best(media::Type::Video)
        .ok_or_else(|| invalid("the clip has no video stream"))?;
    let time_base = stream.time_base();
    if time_base.numerator() <= 0 || time_base.denominator() <= 0 {
        return Err(invalid("the video stream has no time base"));
    }
    Ok(VideoStream {
        index: stream.index(),
        time_base,
        parameters: stream.parameters(),
    })
}

/// Time base and parameters of the audio stream `stream_index`.
fn audio_stream(
    input: &Input,
    stream_index: usize,
) -> Result<(Rational, codec::Parameters), EditError> {
    let stream = input
        .stream(stream_index)
        .ok_or_else(|| invalid(format!("the clip has no stream {stream_index}")))?;
    let parameters = stream.parameters();
    if parameters.medium() != media::Type::Audio {
        return Err(invalid(format!(
            "stream {stream_index} is not an audio track"
        )));
    }
    let time_base = stream.time_base();
    if time_base.numerator() <= 0 || time_base.denominator() <= 0 {
        return Err(invalid(format!("stream {stream_index} has no time base")));
    }
    Ok((time_base, parameters))
}

/// Reads the next packet of the stream `index` into `packet`, in place of
/// the one it held; `None` at the end of the file.
pub(crate) fn next_packet(
    input: &mut Input,
    index: usize,
    packet: &mut Packet,
) -> Result<Option<()>, EditError> {
    use ffmpeg_next::packet::Mut as _;
    loop {
        // `av_read_frame` writes over the packet without freeing what it
        // holds: read into the same packet again and again, every packet of
        // the clip would stay in memory.
        // SAFETY: `packet` is a valid packet; unreferenced, it is blank.
        unsafe { ffi::av_packet_unref(packet.as_mut_ptr()) };
        match packet.read(input) {
            Ok(()) if packet.stream() == index => return Ok(Some(())),
            Ok(()) => {}
            Err(ff::Error::Eof) => return Ok(None),
            Err(e) => return Err(failed("cannot read the clip")(e)),
        }
    }
}

/// Timestamps of the keyframes of the video stream `index`, in its time
/// base, sorted: read on the packets, nothing is decoded. Leaves the reading
/// at the end of the file, and the demuxer giving keyframes only.
fn keyframes(input: &mut Input, index: usize) -> Result<Vec<i64>, EditError> {
    keep_only(input, index, true);
    let mut keyframes = Vec::new();
    let mut packet = Packet::empty();
    while next_packet(input, index, &mut packet)?.is_some() {
        if packet.is_key()
            && let Some(pts) = packet.pts().or(packet.dts())
        {
            keyframes.push(pts);
        }
    }
    keyframes.sort_unstable();
    keyframes.dedup();
    Ok(keyframes)
}

/// What the editor and the export need to know of the clip at `path`.
///
/// - the frame rate is the stream's `r_frame_rate`;
/// - the codec is `None` when the app does not encode it;
/// - the video bitrate is the stream's, else that of the whole file;
/// - the keyframes are read on the video packets, without decoding;
/// - the audio tracks are recognized by their title (`Mix`, `Game`,
///   `Voice`, `Mic`, or the French titles of the clips recorded before:
///   [`Track::from_title`]; `Game + Voice + Mic` and any other are left out,
///   and so is a second track of the same kind). When none is recognized (a
///   clip that does not come from the app: no title), the first audio track
///   counts as the Mix, alone. The first `Game + Voice + Mic` track is given
///   apart (`gvm_stream`), for the share copies.
pub fn analyze(path: &Path) -> Result<SourceInfo, EditError> {
    let mut input = open(path)?;
    let duration_us = end_us(&input);
    let video = video_stream(&input)?;
    let stream = input
        .stream(video.index)
        .ok_or_else(|| invalid("the clip has no video stream"))?;
    let rate = frame_rate(stream.rate(), stream.avg_frame_rate());
    let codec = match video.parameters.id() {
        codec::Id::H264 => Some(Codec::H264),
        codec::Id::HEVC => Some(Codec::Hevc),
        codec::Id::AV1 => Some(Codec::Av1),
        _ => None,
    };
    // SAFETY: the parameters are valid while `video` lives.
    let stream_bitrate = unsafe { (*video.parameters.as_ptr()).bit_rate };
    let video_bitrate_bps = match u64::try_from(stream_bitrate) {
        Ok(bitrate) if bitrate > 0 => bitrate,
        _ => file_bitrate(path, duration_us)?,
    };
    let decoder = codec::Context::from_parameters(video.parameters.clone())
        .map_err(failed("cannot read the video format"))?
        .decoder()
        .video()
        .map_err(failed("cannot open the video decoder"))?;
    let (width, height) = (decoder.width(), decoder.height());
    if width == 0 || height == 0 {
        return Err(invalid("the video stream has no size"));
    }
    let has_b_frames = decoder.has_b_frames();
    drop(decoder);
    let (tracks, gvm_stream) = tracks(&input);
    let audio_streams = input
        .streams()
        .filter(|stream| stream.parameters().medium() == media::Type::Audio)
        .count();

    let keyframes_us = {
        let mut times: Vec<i64> = keyframes(&mut input, video.index)?
            .into_iter()
            .map(|pts| pts.rescale(video.time_base, MICROS).max(0))
            .collect();
        times.dedup();
        times
    };
    Ok(SourceInfo {
        duration_us,
        width,
        height,
        fps: (rate.numerator(), rate.denominator()),
        codec,
        video_bitrate_bps,
        has_b_frames,
        keyframes_us,
        tracks,
        gvm_stream,
        audio_streams,
    })
}

/// Highest frame rate taken from `r_frame_rate`: past it, it is the grid of
/// the timestamps of a clip of variable rate (1000, 90 000…), not a rate.
const MAX_FRAME_RATE: i32 = 240;

/// The frame rate of a video stream: its `r_frame_rate` (`rate`), or its
/// average rate when it has none, or one that is not a rate (more than
/// [`MAX_FRAME_RATE`]) while the average is known.
fn frame_rate(rate: Rational, average: Rational) -> Rational {
    let known = |r: Rational| r.numerator() > 0 && r.denominator() > 0;
    let too_high = |r: Rational| {
        i64::from(r.numerator()) > i64::from(MAX_FRAME_RATE) * i64::from(r.denominator())
    };
    if known(rate) && !(too_high(rate) && known(average)) {
        rate
    } else {
        average
    }
}

/// Bitrate of the whole file: `size × 8 / duration`; 0 without a duration.
fn file_bitrate(path: &Path, duration_us: i64) -> Result<u64, EditError> {
    let Ok(duration_us) = u128::try_from(duration_us) else {
        return Ok(0);
    };
    let bits = u128::from(std::fs::metadata(path)?.len()) * 8;
    let bitrate = (bits * 1_000_000).checked_div(duration_us).unwrap_or(0);
    Ok(u64::try_from(bitrate).unwrap_or(u64::MAX))
}

/// The audio tracks of the clip the editor knows: see [`analyze`]. A track
/// FFmpeg has no decoder for is left out. Also the stream of the first
/// `Jeu + Voix + Micro` track.
pub(crate) fn tracks(input: &Input) -> (Vec<SourceTrack>, Option<usize>) {
    const KNOWN: [Track; 4] = [Track::Mix, Track::Game, Track::Voice, Track::Mic];
    let mut first_audio = None;
    let mut gvm = None;
    let mut tracks: Vec<SourceTrack> = Vec::new();
    for stream in input.streams() {
        let parameters = stream.parameters();
        if parameters.medium() != media::Type::Audio || ff::decoder::find(parameters.id()).is_none()
        {
            continue;
        }
        first_audio.get_or_insert(stream.index());
        let metadata = stream.metadata();
        // `name`: how older MP4 demuxers report the title of a track.
        let title = metadata.get("title").or_else(|| metadata.get("name"));
        let named = title.and_then(Track::from_title);
        if named == Some(Track::GameVoiceMic) {
            gvm.get_or_insert(stream.index());
        }
        let known = named.filter(|track| KNOWN.contains(track));
        if let Some(track) = known
            && tracks.iter().all(|t| t.track != track)
        {
            tracks.push(SourceTrack {
                stream_index: stream.index(),
                track,
            });
        }
    }
    if tracks.is_empty()
        && let Some(stream_index) = first_audio
    {
        tracks.push(SourceTrack {
            stream_index,
            track: Track::Mix,
        });
    }
    (tracks, gvm)
}

/// Copies the audio stream `stream_index` of the clip at `path`, alone and
/// without re-encoding, into the MP4 (`.m4a`) `out`, `moov` first
/// (faststart). An existing `out` is replaced; a failure leaves no file.
pub fn extract_track(path: &Path, stream_index: usize, out: &Path) -> Result<(), EditError> {
    let mut input = open(path)?;
    let (time_base, parameters) = audio_stream(&input, stream_index)?;
    keep_only(&mut input, stream_index, false);
    let copied = copy_stream(&mut input, stream_index, time_base, parameters, out);
    if copied.is_err() {
        // The output is closed: `copy_stream` has returned.
        let _ = std::fs::remove_file(out);
    }
    copied
}

fn copy_stream(
    input: &mut Input,
    stream_index: usize,
    time_base: Rational,
    parameters: codec::Parameters,
    out: &Path,
) -> Result<(), EditError> {
    let mut output = format::output_as(out, "mp4")
        .map_err(|e| EditError::Ffmpeg(format!("cannot create {}: {e}", out.display())))?;
    {
        let mut stream = output
            .add_stream(codec::Id::None)
            .map_err(failed("cannot add the audio track"))?;
        stream.set_parameters(parameters);
        stream.set_time_base(time_base);
        // SAFETY: the stream and its parameters are valid while `output`
        // lives. The tag of the source may not suit MP4: the muxer chooses.
        unsafe { (*(*stream.as_mut_ptr()).codecpar).codec_tag = 0 };
    }
    let mut options = Dictionary::new();
    options.set("movflags", "+faststart");
    output
        .write_header_with(options)
        .map_err(failed("cannot write the audio track"))?;
    let out_time_base = output
        .stream(0)
        .map(|stream| stream.time_base())
        .ok_or_else(|| invalid("the audio track was not created"))?;

    let mut packet = Packet::empty();
    while next_packet(input, stream_index, &mut packet)?.is_some() {
        packet.set_stream(0);
        packet.rescale_ts(time_base, out_time_base);
        packet.set_position(-1);
        packet
            .write_interleaved(&mut output)
            .map_err(failed("cannot write the audio track"))?;
    }
    output
        .write_trailer()
        .map_err(failed("cannot finish the audio track"))
}

/// The waveform of the audio stream `stream_index` of the clip at `path`:
/// the clip cut into `buckets` equal slices, and for each the highest
/// absolute level of the track (the mean of its channels), from 0 (silence)
/// to 255 (full scale). A slice the track does not cover is 0.
pub fn waveform(path: &Path, stream_index: usize, buckets: usize) -> Result<Vec<u8>, EditError> {
    if buckets == 0 {
        return Err(invalid("a waveform needs at least one slice"));
    }
    let mut input = open(path)?;
    let end_us = end_us(&input);
    if end_us <= 0 {
        return Err(invalid("the clip has no duration"));
    }
    let (time_base, parameters) = audio_stream(&input, stream_index)?;
    let mut decoder = codec::Context::from_parameters(parameters)
        .map_err(failed("cannot read the audio format"))?
        .decoder()
        .audio()
        .map_err(failed("cannot open the audio decoder"))?;
    keep_only(&mut input, stream_index, false);

    let mut peaks = Peaks {
        peaks: vec![0.0; buckets],
        end_s: end_us as f64 / 1e6,
        time_base,
        next: 0,
        mono: Vec::new(),
    };
    let mut decoded = frame::Audio::empty();
    let mut packet = Packet::empty();
    while next_packet(&mut input, stream_index, &mut packet)?.is_some() {
        // A packet the decoder refuses (damaged) is skipped.
        if decoder.send_packet(&packet).is_err() {
            continue;
        }
        while decoder.receive_frame(&mut decoded).is_ok() {
            peaks.add(&decoded)?;
        }
    }
    if decoder.send_eof().is_ok() {
        while decoder.receive_frame(&mut decoded).is_ok() {
            peaks.add(&decoded)?;
        }
    }
    Ok(peaks
        .peaks
        .iter()
        .map(|peak| (peak.min(1.0) * 255.0).round() as u8)
        .collect())
}

/// The peaks of a track, slice by slice.
struct Peaks {
    /// Highest absolute level of each slice, full scale being 1.
    peaks: Vec<f32>,
    /// End of the clip, in seconds.
    end_s: f64,
    /// Time base of the timestamps of the frames.
    time_base: Rational,
    /// Position, in samples, of the frame after the last one: that of a
    /// frame without timestamp.
    next: i64,
    /// The last frame, its channels averaged.
    mono: Vec<f32>,
}

impl Peaks {
    fn add(&mut self, decoded: &frame::Audio) -> Result<(), EditError> {
        let Ok(rate) = i32::try_from(decoded.rate()) else {
            return Ok(());
        };
        if rate == 0 {
            return Ok(());
        }
        mono(decoded, &mut self.mono)?;
        let first = match decoded.pts() {
            Some(pts) => pts.rescale(self.time_base, Rational(1, rate)),
            None => self.next,
        };
        self.next = first.saturating_add(self.mono.len() as i64);
        // Slices per sample.
        let scale = self.peaks.len() as f64 / (self.end_s * f64::from(rate));
        for (position, level) in (first..).zip(&self.mono) {
            if position < 0 {
                continue;
            }
            // Past the last slice: after the end of the clip.
            if let Some(peak) = self.peaks.get_mut((position as f64 * scale) as usize) {
                *peak = peak.max(level.abs());
            }
        }
        Ok(())
    }
}

/// Fills `out` with the samples of `decoded`, its channels averaged, full
/// scale being 1.
fn mono(decoded: &frame::Audio, out: &mut Vec<f32>) -> Result<(), EditError> {
    out.clear();
    let channels = usize::from(decoded.channels());
    if channels == 0 {
        return Ok(());
    }
    out.resize(decoded.samples(), 0.0);
    // SAFETY (all the calls below): the sample type is the one of the
    // format of the frame, `channels` its number of channels.
    unsafe {
        match decoded.format() {
            Sample::U8(layout) => sum_channels(decoded, layout, channels, out, |v: u8| {
                (f32::from(v) - 128.0) / 128.0
            }),
            Sample::I16(layout) => sum_channels(decoded, layout, channels, out, |v: i16| {
                f32::from(v) / 32_768.0
            }),
            Sample::I32(layout) => sum_channels(decoded, layout, channels, out, |v: i32| {
                (f64::from(v) / 2_147_483_648.0) as f32
            }),
            Sample::I64(layout) => sum_channels(decoded, layout, channels, out, |v: i64| {
                (v as f64 / 9_223_372_036_854_775_808.0) as f32
            }),
            Sample::F32(layout) => sum_channels(decoded, layout, channels, out, |v: f32| v),
            Sample::F64(layout) => sum_channels(decoded, layout, channels, out, |v: f64| v as f32),
            other => {
                return Err(invalid(format!(
                    "unsupported audio sample format {other:?}"
                )));
            }
        }
    }
    let channels = channels as f32;
    for level in out.iter_mut() {
        // A decoder may give a NaN for a damaged frame: silence.
        *level = if level.is_finite() {
            *level / channels
        } else {
            0.0
        };
    }
    Ok(())
}

/// Adds to `out[i]` the sample `i` of every channel of `decoded`.
///
/// # Safety
/// `T` must be the sample type of the format of `decoded`, `layout` its
/// layout and `channels` its number of channels; `out` must not be longer
/// than its number of samples.
unsafe fn sum_channels<T: Copy>(
    decoded: &frame::Audio,
    layout: sample::Type,
    channels: usize,
    out: &mut [f32],
    level: impl Fn(T) -> f32,
) {
    // SAFETY: `extended_data` holds one plane per channel of a planar frame,
    // each of `samples` samples, and one plane of `samples × channels`
    // samples for a packed frame.
    unsafe {
        let planes = (*decoded.as_ptr()).extended_data;
        if planes.is_null() {
            return;
        }
        match layout {
            sample::Type::Planar => {
                for channel in 0..channels {
                    let plane = (*planes.add(channel)).cast::<T>();
                    if plane.is_null() {
                        continue;
                    }
                    for (i, sum) in out.iter_mut().enumerate() {
                        *sum += level(plane.add(i).read_unaligned());
                    }
                }
            }
            sample::Type::Packed => {
                let plane = (*planes).cast::<T>();
                if plane.is_null() {
                    return;
                }
                for (i, sum) in out.iter_mut().enumerate() {
                    for channel in 0..channels {
                        *sum += level(plane.add(i * channels + channel).read_unaligned());
                    }
                }
            }
        }
    }
}

/// A strip of `count` pictures of the clip at `path`, side by side in one
/// JPEG `height` pixels high: picture `i` is the keyframe nearest to
/// `(i + 0.5) / count` of the duration, scaled to `even(height × w / h)`
/// pixels wide. Only keyframes are decoded.
pub fn filmstrip(path: &Path, count: usize, height: u32) -> Result<Vec<u8>, EditError> {
    if count == 0 || height == 0 {
        return Err(invalid(format!(
            "invalid filmstrip: {count} pictures, {height} pixels high"
        )));
    }
    let mut input = open(path)?;
    let end_us = end_us(&input);
    let video = video_stream(&input)?;
    let mut context = codec::Context::from_parameters(video.parameters.clone())
        .map_err(failed("cannot read the video format"))?;
    context.set_threading(threading::Config {
        kind: threading::Type::Frame,
        count: DECODER_THREADS,
    });
    let mut decoder = context
        .decoder()
        .video()
        .map_err(failed("cannot open the video decoder"))?;
    let (width, source_height) = (decoder.width(), decoder.height());
    if width == 0 || source_height == 0 {
        return Err(invalid("the video stream has no size"));
    }
    let cell = u64::from(height) * u64::from(width) / u64::from(source_height);
    let cell = even(u32::try_from(cell).unwrap_or(u32::MAX)).max(2);
    let strip_width = u64::from(cell) * count as u64;
    if strip_width > JPEG_MAX_SIDE || u64::from(height) > JPEG_MAX_SIDE {
        return Err(invalid(format!(
            "the filmstrip would be too large: {strip_width}x{height}"
        )));
    }

    let keyframes = keyframes(&mut input, video.index)?;
    if keyframes.is_empty() {
        return Err(invalid("the clip has no keyframe"));
    }
    let mut strip = frame::Video::new(Pixel::YUVJ420P, strip_width as u32, height);
    // The last picture decoded: two neighbours may be the same keyframe.
    let mut last: Option<(i64, frame::Video)> = None;
    for i in 0..count {
        let middle_us = (2 * i as i128 + 1) * i128::from(end_us) / (2 * count as i128);
        let middle = (middle_us as i64).rescale(MICROS, video.time_base);
        let keyframe = nearest(&keyframes, middle);
        if last.as_ref().is_none_or(|(at, _)| *at != keyframe) {
            let picture = decode_keyframe(&mut input, &mut decoder, video.index, keyframe)?;
            let scaled = clipper_library::scale_for_jpeg(&picture, cell, height)
                .map_err(|e| EditError::Ffmpeg(e.to_string()))?;
            last = Some((keyframe, scaled));
        }
        if let Some((_, picture)) = &last {
            paste(picture, &mut strip, i * cell as usize);
        }
    }
    clipper_library::encode_jpeg(strip).map_err(|e| EditError::Ffmpeg(e.to_string()))
}

/// The value of `sorted` (not empty) nearest to `target`; of two as near,
/// the smaller.
fn nearest(sorted: &[i64], target: i64) -> i64 {
    let after = sorted.partition_point(|&value| value < target);
    match (after.checked_sub(1).map(|i| sorted[i]), sorted.get(after)) {
        (Some(before), Some(&after)) => {
            if after.abs_diff(target) < before.abs_diff(target) {
                after
            } else {
                before
            }
        }
        (Some(only), None) | (None, Some(&only)) => only,
        (None, None) => target,
    }
}

/// Decodes the keyframe at `pts` (time base of the stream `index`), or the
/// first one the demuxer gives from there.
fn decode_keyframe(
    input: &mut Input,
    decoder: &mut ff::decoder::Video,
    index: usize,
    pts: i64,
) -> Result<frame::Video, EditError> {
    let stream = c_int::try_from(index).map_err(|_| invalid("stream index out of range"))?;
    // SAFETY: the context is valid while `input` lives.
    let sought =
        unsafe { ffi::av_seek_frame(input.as_mut_ptr(), stream, pts, ffi::AVSEEK_FLAG_BACKWARD) };
    if sought < 0 {
        return Err(failed("cannot seek in the clip")(ff::Error::from(sought)));
    }
    decoder.flush();
    let mut packet = Packet::empty();
    loop {
        if next_packet(input, index, &mut packet)?.is_none() {
            return Err(invalid("no keyframe where the clip said there was one"));
        }
        if packet.is_key() {
            break;
        }
    }
    decoder
        .send_packet(&packet)
        .map_err(failed("cannot decode a picture"))?;
    let mut picture = frame::Video::empty();
    if decoder.receive_frame(&mut picture).is_err() {
        // A decoder that holds its pictures back gives this one at the end
        // of the stream; the next `flush` makes it ready again.
        decoder
            .send_eof()
            .map_err(failed("cannot decode a picture"))?;
        decoder
            .receive_frame(&mut picture)
            .map_err(failed("cannot decode a picture"))?;
    }
    Ok(picture)
}

/// Copies the 4:2:0 `picture` into `strip` (same format, same height),
/// `x` (even) pixels from its left edge.
fn paste(picture: &frame::Video, strip: &mut frame::Video, x: usize) {
    for plane in 0..3 {
        let (x, width) = match plane {
            0 => (x, picture.width() as usize),
            _ => (x / 2, picture.width().div_ceil(2) as usize),
        };
        let rows = picture.plane_height(plane).min(strip.plane_height(plane)) as usize;
        let (from_stride, to_stride) = (picture.stride(plane), strip.stride(plane));
        let from = picture.data(plane);
        let to = strip.data_mut(plane);
        for row in 0..rows {
            to[row * to_stride + x..][..width].copy_from_slice(&from[row * from_stride..][..width]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_rate_of_a_variable_clip_is_its_average() {
        let (none, average) = (Rational(0, 0), Rational(359, 6));
        assert_eq!(frame_rate(Rational(60, 1), average), Rational(60, 1));
        assert_eq!(frame_rate(Rational(240, 1), average), Rational(240, 1));
        assert_eq!(
            frame_rate(Rational(30_000, 1001), none),
            Rational(30_000, 1001)
        );
        // The grid of the timestamps, not a rate.
        assert_eq!(frame_rate(Rational(1000, 1), average), average);
        assert_eq!(frame_rate(Rational(90_000, 1), average), average);
        assert_eq!(frame_rate(Rational(241, 1), average), average);
        // Nothing better known.
        assert_eq!(frame_rate(Rational(1000, 1), none), Rational(1000, 1));
        assert_eq!(frame_rate(none, average), average);
        assert_eq!(frame_rate(Rational(0, 1), average), average);
    }

    #[test]
    fn nearest_takes_the_closest_and_the_smaller_of_two() {
        let keys = [0, 100, 200];
        assert_eq!(nearest(&keys, -5), 0);
        assert_eq!(nearest(&keys, 0), 0);
        assert_eq!(nearest(&keys, 49), 0);
        assert_eq!(nearest(&keys, 50), 0);
        assert_eq!(nearest(&keys, 51), 100);
        assert_eq!(nearest(&keys, 100), 100);
        assert_eq!(nearest(&keys, 199), 200);
        assert_eq!(nearest(&keys, 5_000), 200);
        assert_eq!(nearest(&[7], 0), 7);
    }

    #[test]
    fn the_channels_of_a_frame_are_averaged() {
        use ffmpeg_next::ChannelLayout;
        let mut out = Vec::new();

        let mut planar =
            frame::Audio::new(Sample::F32(sample::Type::Planar), 4, ChannelLayout::STEREO);
        planar
            .plane_mut::<f32>(0)
            .copy_from_slice(&[1.0, -1.0, 0.5, 0.0]);
        planar
            .plane_mut::<f32>(1)
            .copy_from_slice(&[1.0, 1.0, 0.0, 0.0]);
        mono(&planar, &mut out).unwrap();
        assert_eq!(out, [1.0, 0.0, 0.25, 0.0]);

        let mut packed =
            frame::Audio::new(Sample::I16(sample::Type::Packed), 2, ChannelLayout::STEREO);
        // SAFETY: a packed stereo frame of 2 samples holds 4 values.
        unsafe {
            let data = (*packed.as_mut_ptr()).data[0].cast::<i16>();
            for (i, value) in [16_384i16, 16_384, -32_768, 0].into_iter().enumerate() {
                data.add(i).write_unaligned(value);
            }
        }
        mono(&packed, &mut out).unwrap();
        assert_eq!(out, [0.5, -0.5]);
    }
}
