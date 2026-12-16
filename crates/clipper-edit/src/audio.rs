//! Sound of a copy: the audio tracks of the source decoded, cut to the kept
//! parts, mixed with their volumes and re-encoded (AAC, or Opus in a WebM),
//! one list of packets per track of the copy.
//!
//! The sound is always re-encoded, in fast mode too: volumes and cuts apply
//! to the samples. Everything is 48 kHz stereo, like the tracks of the app;
//! a foreign track is converted.

use std::ffi::c_int;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use clipper_core::audio::{AacEncoder, CHANNELS, SAMPLE_RATE};
use clipper_core::mux::StreamParams;
use clipper_core::replay::EncodedPacket;
use ffmpeg_next::format::context::Input;
use ffmpeg_next::format::{Sample, sample};
use ffmpeg_next::software::resampling;
use ffmpeg_next::{self as ff, ChannelLayout, Packet, Rational, Rescale, codec, ffi, frame, media};

use crate::opus::OpusEncoder;
use crate::source::{MICROS, failed, invalid, open};
use crate::{AudioCodec, EditError, ExportPlan, OutTrack};

/// Samples (per channel) mixed and sent to the encoders at a time: 100 ms.
const CHUNK: usize = 4_800;

/// One tick per sample.
const SAMPLES: Rational = Rational(1, SAMPLE_RATE as i32);

/// How long before a kept part the decoding starts: an AAC frame needs the
/// one before it to be decoded right.
const PREROLL_US: i64 = 100_000;

/// A jump forward of the timestamps of a track larger than this is a hole
/// in the track (silence); smaller, it is rounding (10 ms).
const HOLE: i64 = 480;

/// Fills `out` with the sum of `inputs` (`(samples, gain)`), each multiplied
/// by its gain, clipped to ±1. An input shorter than `out` is silent past
/// its end; without input, `out` is silence.
pub fn mix_into(out: &mut [f32], inputs: &[(&[f32], f32)]) {
    for (i, out) in out.iter_mut().enumerate() {
        let sum: f32 = inputs
            .iter()
            .map(|(samples, gain)| samples.get(i).copied().unwrap_or(0.0) * gain)
            .sum();
        *out = sum.clamp(-1.0, 1.0);
    }
}

/// One packet of the sound of a copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioPacket {
    /// The packet, in µs; its duration is that of the sound it holds.
    pub packet: EncodedPacket,
    /// Samples (per channel, at 48 kHz) the decoder gives at the end of the
    /// packet that are not sound of the copy: the silence an encoder that
    /// only codes whole frames (Opus) fills its last frame with. Non-zero at
    /// most on the last packet of an Opus track (0 there too when its sound
    /// fills whole frames). The file says so (`DiscardPadding` in a
    /// WebM) and players drop them.
    pub end_padding: u32,
}

/// The encoder of one track of the copy: both take interleaved stereo
/// samples at 48 kHz and give packets in µs.
enum Encoder {
    Aac(AacEncoder),
    Opus(OpusEncoder),
}

impl Encoder {
    fn push(&mut self, interleaved: &[f32]) -> Result<Vec<AudioPacket>, EditError> {
        match self {
            Encoder::Aac(encoder) => Ok(whole(encoder.push(interleaved)?)),
            Encoder::Opus(encoder) => encoder.push(interleaved),
        }
    }

    fn flush(&mut self) -> Result<Vec<AudioPacket>, EditError> {
        match self {
            Encoder::Aac(encoder) => Ok(whole(encoder.flush()?)),
            Encoder::Opus(encoder) => encoder.flush(),
        }
    }

    fn stream_params(&self, title: &str, default: bool) -> StreamParams {
        match self {
            Encoder::Aac(encoder) => encoder.stream_params(title, default),
            Encoder::Opus(encoder) => encoder.stream_params(title, default),
        }
    }
}

/// Packets without padding at their end: those of the AAC encoder, whose
/// last frame the MP4 muxer cuts by the duration of its packet.
fn whole(packets: Vec<EncodedPacket>) -> Vec<AudioPacket> {
    packets
        .into_iter()
        .map(|packet| AudioPacket {
            packet,
            end_padding: 0,
        })
        .collect()
}

/// The encoder, in `codec`, of the track `index` of the copy. An Opus track
/// has the bitrate of the AAC one, within what [`OpusEncoder`] allows.
fn encoder(codec: AudioCodec, index: usize, track: &OutTrack) -> Result<Encoder, EditError> {
    let index = u8::try_from(index).map_err(|_| invalid("too many audio tracks"))?;
    Ok(match codec {
        AudioCodec::Aac => Encoder::Aac(AacEncoder::new(index, track.bitrate_bps, 0)?),
        AudioCodec::Opus => Encoder::Opus(OpusEncoder::new(index, track.bitrate_bps, 0)?),
    })
}

/// The audio streams of the copy `plan` writes, in the order of the lists
/// of [`render_audio`]: in `plan.audio_codec`, titled, the Mix alone being
/// « default ».
pub(crate) fn audio_streams(plan: &ExportPlan) -> Result<Vec<StreamParams>, EditError> {
    plan.audio
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let encoder = encoder(plan.audio_codec, index, track)?;
            Ok(encoder.stream_params(&track.title, track.default))
        })
        .collect()
}

/// The sound of the copy `plan` makes of the clip at `path`: for each track
/// of `plan.audio`, its packets in `plan.audio_codec` (µs, at
/// [`OutTrack::bitrate_bps`], with the padding at the end of an Opus track:
/// [`AudioPacket::end_padding`]). The kept parts (`plan.segments_us`) follow
/// each other without a gap, the first sample at time 0; where a track of
/// the source has no sound, the copy is silent. `cancel` is checked at every
/// packet read.
pub fn render_audio(
    path: &Path,
    plan: &ExportPlan,
    cancel: &AtomicBool,
) -> Result<Vec<Vec<AudioPacket>>, EditError> {
    render_audio_with(path, plan, cancel, &mut |_| {})
}

/// [`render_audio`], telling `progress` how far it is, from 0 to 1.
pub(crate) fn render_audio_with(
    path: &Path,
    plan: &ExportPlan,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<Vec<Vec<AudioPacket>>, EditError> {
    if plan.audio.is_empty() {
        return Ok(Vec::new());
    }
    let mut input = open(path)?;

    // The tracks of the source the copy uses, each decoded once.
    let mut indexes: Vec<usize> = plan
        .audio
        .iter()
        .flat_map(|track| track.sources.iter().map(|&(index, _)| index))
        .collect();
    indexes.sort_unstable();
    indexes.dedup();
    let mut sources = indexes
        .iter()
        .map(|&index| Source::open(&input, index))
        .collect::<Result<Vec<Source>, EditError>>()?;
    keep_only(&mut input, &indexes);

    let mut outs = plan
        .audio
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let inputs = track
                .sources
                .iter()
                .filter_map(|&(stream, gain)| {
                    let source = indexes.iter().position(|&i| i == stream)?;
                    Some((source, gain))
                })
                .collect();
            Ok(Out {
                encoder: encoder(plan.audio_codec, index, track)?,
                inputs,
                packets: Vec::new(),
            })
        })
        .collect::<Result<Vec<Out>, EditError>>()?;

    let segments: Vec<(i64, i64)> = plan
        .segments_us
        .iter()
        .map(|&(from, to)| (from.rescale(MICROS, SAMPLES), to.rescale(MICROS, SAMPLES)))
        .filter(|(from, to)| from < to)
        .collect();
    let mut render = Render {
        total: segments.iter().map(|(from, to)| to - from).sum(),
        done: 0,
        mix: Vec::with_capacity(CHUNK * CHANNELS),
        progress,
    };
    for (from, to) in segments {
        render.segment(&mut input, &mut sources, &mut outs, from, to, cancel)?;
    }
    outs.into_iter()
        .map(|mut out| {
            out.packets.extend(out.encoder.flush()?);
            Ok(out.packets)
        })
        .collect()
}

/// Makes the demuxer skip every stream but those of `keep`.
fn keep_only(input: &mut Input, keep: &[usize]) {
    // SAFETY: `streams` holds `nb_streams` valid streams while `input` lives,
    // and `discard` is a field the caller of libavformat may set at any time.
    unsafe {
        let context = input.as_mut_ptr();
        for index in 0..(*context).nb_streams as usize {
            let stream = *(*context).streams.add(index);
            (*stream).discard = if keep.contains(&index) {
                ffi::AVDiscard::AVDISCARD_DEFAULT
            } else {
                ffi::AVDiscard::AVDISCARD_ALL
            };
        }
    }
}

/// One track of the copy being rendered.
struct Out {
    encoder: Encoder,
    /// `(position in the sources, gain)` of what the track sums.
    inputs: Vec<(usize, f32)>,
    packets: Vec<AudioPacket>,
}

/// The rendering of the kept parts, one after the other.
struct Render<'a> {
    /// Samples of the whole copy.
    total: i64,
    /// Samples sent to the encoders.
    done: i64,
    mix: Vec<f32>,
    progress: &'a mut dyn FnMut(f32),
}

impl Render<'_> {
    /// Renders the samples `from..to` (on the clip's clock) of the sources.
    fn segment(
        &mut self,
        input: &mut Input,
        sources: &mut [Source],
        outs: &mut [Out],
        from: i64,
        to: i64,
        cancel: &AtomicBool,
    ) -> Result<(), EditError> {
        if sources.is_empty() {
            // Tracks that sum nothing: silence.
            let mut left = (to - from) as usize;
            while left > 0 {
                let samples = left.min(CHUNK);
                self.emit(sources, outs, samples)?;
                left -= samples;
            }
            return Ok(());
        }
        for source in sources.iter_mut() {
            source.start(from, to);
        }
        if let Some(first) = sources.first() {
            let start_us = (from.rescale(SAMPLES, MICROS) - PREROLL_US).max(0);
            let timestamp = start_us.rescale(MICROS, first.time_base);
            let stream =
                c_int::try_from(first.index).map_err(|_| invalid("stream index out of range"))?;
            // SAFETY: the context is valid while `input` lives.
            let sought = unsafe {
                ffi::av_seek_frame(
                    input.as_mut_ptr(),
                    stream,
                    timestamp,
                    ffi::AVSEEK_FLAG_BACKWARD,
                )
            };
            if sought < 0 {
                return Err(failed("cannot seek in the clip")(ff::Error::from(sought)));
            }
        }

        let mut decoded = frame::Audio::empty();
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(EditError::Cancelled);
            }
            while sources.iter().all(|s| s.pending.len() >= CHUNK) {
                self.emit(sources, outs, CHUNK)?;
            }
            if sources.iter().all(Source::is_complete) {
                break;
            }
            // A new packet each time: the demuxer does not free the old one
            // on every path.
            let mut packet = Packet::empty();
            match packet.read(input) {
                Ok(()) => {}
                Err(ff::Error::Eof) => {
                    for source in sources.iter_mut() {
                        if source.decoder.send_eof().is_ok() {
                            source.receive(&mut decoded)?;
                        }
                    }
                    break;
                }
                Err(e) => return Err(failed("cannot read the clip")(e)),
            }
            let Some(source) = sources.iter_mut().find(|s| s.index == packet.stream()) else {
                continue;
            };
            // A packet the decoder refuses (damaged) is skipped: silence.
            if source.decoder.send_packet(&packet).is_ok() {
                source.receive(&mut decoded)?;
            }
        }

        // What the tracks do not have of this part is silence.
        for source in sources.iter_mut() {
            source.pending.fill_to_end();
        }
        while let Some(left) = sources.iter().map(|s| s.pending.len()).min() {
            if left == 0 {
                break;
            }
            self.emit(sources, outs, left.min(CHUNK))?;
        }
        Ok(())
    }

    /// Mixes the next `samples` samples of the sources into each track of
    /// the copy, and encodes them.
    fn emit(
        &mut self,
        sources: &mut [Source],
        outs: &mut [Out],
        samples: usize,
    ) -> Result<(), EditError> {
        let len = samples * CHANNELS;
        self.mix.resize(len, 0.0);
        for out in outs.iter_mut() {
            let inputs: Vec<(&[f32], f32)> = out
                .inputs
                .iter()
                .map(|&(source, gain)| (&sources[source].pending.samples[..len], gain))
                .collect();
            mix_into(&mut self.mix, &inputs);
            out.packets.extend(out.encoder.push(&self.mix)?);
        }
        for source in sources.iter_mut() {
            source.pending.consume(samples);
        }
        self.done += samples as i64;
        if self.total > 0 {
            (self.progress)((self.done as f64 / self.total as f64).min(1.0) as f32);
        }
        Ok(())
    }
}

/// The samples of one track of the source, for the part being rendered,
/// that are not mixed yet: interleaved stereo, 48 kHz.
#[derive(Debug, Default)]
struct Pending {
    /// Position (in samples, on the clip's clock) of the first sample held.
    base: i64,
    /// Position of the end of the part: nothing is kept from there.
    end: i64,
    samples: Vec<f32>,
}

impl Pending {
    fn start(&mut self, from: i64, to: i64) {
        self.base = from;
        self.end = to;
        self.samples.clear();
    }

    /// Samples (per channel) held.
    fn len(&self) -> usize {
        self.samples.len() / CHANNELS
    }

    /// Position after the last sample held.
    fn filled(&self) -> i64 {
        self.base + self.len() as i64
    }

    /// Adds `samples` (interleaved), the first one at position `at`. What
    /// lies before the samples already held or after the end of the part is
    /// dropped; a gap before `at` is silence.
    fn place(&mut self, at: i64, samples: &[f32]) {
        let count = (samples.len() / CHANNELS) as i64;
        let filled = self.filled();
        let first = (filled - at).max(0);
        let last = count.min(self.end - at);
        if first >= last {
            return;
        }
        let gap = (at + first - filled) as usize;
        self.samples
            .resize(self.samples.len() + gap * CHANNELS, 0.0);
        self.samples
            .extend_from_slice(&samples[first as usize * CHANNELS..last as usize * CHANNELS]);
    }

    /// Silence up to the end of the part.
    fn fill_to_end(&mut self) {
        let missing = (self.end - self.filled()).max(0) as usize;
        self.samples
            .resize(self.samples.len() + missing * CHANNELS, 0.0);
    }

    /// Forgets the first `samples` samples held.
    fn consume(&mut self, samples: usize) {
        self.samples.drain(..samples * CHANNELS);
        self.base += samples as i64;
    }
}

/// The format of the frames a resampler was made for.
type FrameFormat = (Sample, u32, u16);

/// One audio track of the source being decoded.
struct Source {
    index: usize,
    time_base: Rational,
    decoder: ff::decoder::Audio,
    /// Converts the frames to 48 kHz stereo `f32`, with the format of the
    /// frames it was made for.
    resampler: Option<(resampling::Context, FrameFormat)>,
    /// Position of the sample after the last one decoded; `None` after a
    /// seek, until a frame says where the decoding is.
    cursor: Option<i64>,
    pending: Pending,
    /// The last frame, converted.
    converted: Vec<f32>,
}

impl Source {
    fn open(input: &Input, index: usize) -> Result<Source, EditError> {
        let stream = input
            .stream(index)
            .ok_or_else(|| invalid(format!("the clip has no stream {index}")))?;
        let parameters = stream.parameters();
        if parameters.medium() != media::Type::Audio {
            return Err(invalid(format!("stream {index} is not an audio track")));
        }
        let time_base = stream.time_base();
        if time_base.numerator() <= 0 || time_base.denominator() <= 0 {
            return Err(invalid(format!("stream {index} has no time base")));
        }
        let mut decoder = codec::Context::from_parameters(parameters)
            .map_err(failed("cannot read the audio format"))?
            .decoder()
            .audio()
            .map_err(failed("cannot open the audio decoder"))?;
        // SAFETY: the context is valid while `decoder` lives. With the time
        // base of its packets, the decoder dates right the frames it trims
        // (encoder delay at the start of a track).
        unsafe { (*decoder.as_mut_ptr()).pkt_timebase = time_base.into() };
        Ok(Source {
            index,
            time_base,
            decoder,
            resampler: None,
            cursor: None,
            pending: Pending::default(),
            converted: Vec::new(),
        })
    }

    /// Gets ready to decode the samples `from..to`, after a seek.
    fn start(&mut self, from: i64, to: i64) {
        self.decoder.flush();
        self.resampler = None;
        self.cursor = None;
        self.pending.start(from, to);
    }

    /// Whether the track is decoded up to the end of the part.
    fn is_complete(&self) -> bool {
        self.cursor.is_some_and(|cursor| cursor >= self.pending.end)
    }

    /// Takes every frame the decoder has ready.
    fn receive(&mut self, decoded: &mut frame::Audio) -> Result<(), EditError> {
        while self.decoder.receive_frame(decoded).is_ok() {
            self.add(decoded)?;
        }
        Ok(())
    }

    /// Adds a decoded frame to the samples held, where its timestamp says.
    fn add(&mut self, decoded: &frame::Audio) -> Result<(), EditError> {
        self.convert(decoded)?;
        let count = (self.converted.len() / CHANNELS) as i64;
        if count == 0 {
            return Ok(());
        }
        let dated = decoded
            .pts()
            .or(decoded.timestamp())
            .map(|pts| pts.rescale(self.time_base, SAMPLES));
        let at = match (self.cursor, dated) {
            (None, Some(dated)) => dated,
            // Not dated: taken as the start of the part.
            (None, None) => self.pending.base,
            (Some(cursor), Some(dated)) if dated - cursor > HOLE => dated,
            (Some(cursor), _) => cursor,
        };
        self.cursor = Some(at + count);
        self.pending.place(at, &self.converted);
        Ok(())
    }

    /// Fills `converted` with the samples of `decoded` as interleaved 48 kHz
    /// stereo.
    fn convert(&mut self, decoded: &frame::Audio) -> Result<(), EditError> {
        self.converted.clear();
        let format: FrameFormat = (decoded.format(), decoded.rate(), decoded.channels());
        let (_, rate, channels) = format;
        let Ok(samples) = c_int::try_from(decoded.samples()) else {
            return Ok(());
        };
        if rate == 0 || channels == 0 || samples == 0 {
            return Ok(());
        }
        if self
            .resampler
            .as_ref()
            .is_none_or(|(_, made)| *made != format)
        {
            let layout = decoded.channel_layout();
            let layout = if layout.bits() == 0 || layout.channels() != i32::from(channels) {
                ChannelLayout::default(i32::from(channels))
            } else {
                layout
            };
            let context = resampling::Context::get(
                format.0,
                layout,
                rate,
                Sample::F32(sample::Type::Packed),
                ChannelLayout::STEREO,
                SAMPLE_RATE,
            )
            .map_err(failed("cannot convert the sound of the clip"))?;
            self.resampler = Some((context, format));
        }
        let Some((context, _)) = &mut self.resampler else {
            return Ok(());
        };
        // SAFETY: the resampler is initialized for the format of `decoded`,
        // whose `extended_data` holds its planes of `samples` samples; the
        // output is one plane (packed stereo) of `room` samples, and the
        // resampler writes at most `room` of them.
        let written = unsafe {
            let swr = context.as_mut_ptr();
            let room = ffi::swr_get_out_samples(swr, samples);
            if room < 0 {
                return Err(failed("cannot convert the sound of the clip")(
                    ff::Error::from(room),
                ));
            }
            self.converted.resize(room as usize * CHANNELS, 0.0);
            let out = [self.converted.as_mut_ptr().cast::<u8>()];
            ffi::swr_convert(
                swr,
                out.as_ptr(),
                room,
                (*decoded.as_ptr()).extended_data as *const *const u8,
                samples,
            )
        };
        if written < 0 {
            self.converted.clear();
            return Err(failed("cannot convert the sound of the clip")(
                ff::Error::from(written),
            ));
        }
        self.converted.truncate(written as usize * CHANNELS);
        // A decoder may give a NaN for a damaged frame: silence.
        for sample in &mut self.converted {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_into_sums_gains_and_clips() {
        let mut out = [9.0f32];
        mix_into(&mut out, &[(&[0.8], 1.0), (&[0.8], 1.0)]);
        assert_eq!(out, [1.0]);
        mix_into(&mut out, &[(&[0.8], 0.5)]);
        assert_eq!(out, [0.4]);
        mix_into(&mut out, &[(&[0.8], 0.0)]);
        assert_eq!(out, [0.0]);
        mix_into(&mut out, &[(&[-0.9], 1.0), (&[-0.9], 1.0)]);
        assert_eq!(out, [-1.0]);

        // Sample by sample; nothing to sum, or an input too short: silence.
        let mut out = [9.0f32; 4];
        mix_into(
            &mut out,
            &[(&[0.25, -0.25, 0.5, 0.5], 2.0), (&[0.25, 0.25], 1.0)],
        );
        assert_eq!(out, [0.75, -0.25, 1.0, 1.0]);
        mix_into(&mut out, &[]);
        assert_eq!(out, [0.0; 4]);
    }

    /// Stereo samples `from..to`, each worth its position.
    fn ramp(from: i64, to: i64) -> Vec<f32> {
        (from..to).flat_map(|p| [p as f32, p as f32]).collect()
    }

    #[test]
    fn pending_keeps_the_samples_of_the_part_where_they_belong() {
        let mut pending = Pending::default();
        pending.start(100, 110);
        // Before the part: dropped; astride its start: trimmed.
        pending.place(90, &ramp(90, 98));
        assert_eq!(pending.len(), 0);
        pending.place(98, &ramp(98, 103));
        assert_eq!(pending.samples, ramp(100, 103));
        // A hole in the track: silence.
        pending.place(105, &ramp(105, 107));
        let mut expected = ramp(100, 103);
        expected.extend([0.0; 4]);
        expected.extend(ramp(105, 107));
        assert_eq!(pending.samples, expected);
        // What is already held is not replaced; the end of the part cuts.
        pending.place(106, &ramp(106, 120));
        expected.extend(ramp(107, 110));
        assert_eq!(pending.samples, expected);
        assert_eq!(pending.filled(), 110);
        pending.place(110, &ramp(110, 120));
        assert_eq!(pending.len(), 10);

        pending.consume(4);
        assert_eq!((pending.base, pending.len()), (104, 6));
        assert_eq!(pending.samples[..2], [0.0, 0.0]);
        assert_eq!(pending.samples[2..], ramp(105, 110));

        // A track that ends early: silence to the end of the part.
        pending.start(0, 5);
        pending.place(0, &ramp(0, 2));
        pending.fill_to_end();
        assert_eq!(pending.samples[..4], ramp(0, 2));
        assert_eq!(pending.samples[4..], [0.0; 6]);
        pending.fill_to_end();
        assert_eq!(pending.len(), 5);
    }
}
