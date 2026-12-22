//! Sound of a copy: the audio tracks of the source decoded, cut to the kept
//! parts, mixed with their volumes and re-encoded (AAC, or Opus in a WebM),
//! one list of packets per track of the copy.
//!
//! The sound is always re-encoded, in fast mode too: volumes and cuts apply
//! to the samples. Everything is 48 kHz stereo, like the tracks of the app;
//! a foreign track is converted.
//!
//! A part played at another speed keeps its pitch (`atempo`, each track of
//! the source apart, before the mix); the fades are a gain on every track of
//! the copy; the loudness is measured in a first rendering of the Mix
//! (`ebur128`), and its gain applied in the one that is encoded.

use std::ffi::c_int;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use clipper_core::audio::{AacEncoder, CHANNELS, SAMPLE_RATE};
use clipper_core::mux::StreamParams;
use clipper_core::replay::EncodedPacket;
use ffmpeg_next::format::context::Input;
use ffmpeg_next::format::{Sample, sample};
use ffmpeg_next::software::resampling;
use ffmpeg_next::{
    self as ff, ChannelLayout, Packet, Rational, Rescale, codec, ffi, filter, frame, media,
};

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

/// Loudness a normalised copy is brought to, in LUFS (integrated).
const TARGET_LUFS: f64 = -14.0;

/// Highest true peak of a normalised copy, in dBTP.
const MAX_TRUE_PEAK_DBTP: f64 = -1.0;

/// The most a normalisation turns the sound up or down, in dB.
const MAX_GAIN_DB: f64 = 20.0;

/// The loudness under which nothing is measured (the absolute gate of EBU
/// R 128, which `ebur128` gives for silence): such a clip is left as it is.
const SILENCE_LUFS: f64 = -70.0;

/// Share of the progress of the rendering that is the measure of the
/// loudness, when it is normalised: the clip is decoded and mixed twice.
const MEASURE_SHARE: f32 = 0.5;

/// How `ebur128` measures: the true peak too, the measures written on the
/// frames it gives, and nothing logged for each of them.
const METER: &str = "ebur128=peak=true:metadata=1:framelog=quiet";

/// The gain, in dB, that normalises a sound measured at `integrated_lufs`
/// with a true peak of `true_peak_dbtp`: up or down to [`TARGET_LUFS`], no
/// further than a true peak of [`MAX_TRUE_PEAK_DBTP`], and by
/// [`MAX_GAIN_DB`] at most. 0 for silence (nothing above
/// [`SILENCE_LUFS`]) and for a loudness that is not a number; a true peak
/// that is not known bounds nothing.
pub fn loudness_gain_db(integrated_lufs: f64, true_peak_dbtp: f64) -> f64 {
    if !integrated_lufs.is_finite() || integrated_lufs <= SILENCE_LUFS {
        return 0.0;
    }
    let to_target = TARGET_LUFS - integrated_lufs;
    let to_peak = MAX_TRUE_PEAK_DBTP - true_peak_dbtp;
    // `min` leaves a NaN out.
    to_target.min(to_peak).clamp(-MAX_GAIN_DB, MAX_GAIN_DB)
}

/// The FFmpeg filters that play a sound `speed` times as fast at the same
/// pitch: `atempo`, which takes 0.5 to 2 at a time, as many times as needed
/// (4 → `atempo=2,atempo=2`).
pub fn atempo_chain(speed: f64) -> String {
    let mut left = speed;
    let mut steps = Vec::new();
    while left > 2.0 {
        steps.push(2.0);
        left /= 2.0;
    }
    while left < 0.5 && left > 0.0 {
        steps.push(0.5);
        left /= 0.5;
    }
    if left != 1.0 || steps.is_empty() {
        steps.push(left);
    }
    let steps: Vec<String> = steps.iter().map(|step| format!("atempo={step}")).collect();
    steps.join(",")
}

/// Fills `out` with the sum of `inputs` (`(samples, gain)`), each multiplied
/// by its gain, clipped to ±1. An input shorter than `out` is silent past
/// its end; without input, `out` is silence.
pub fn mix_into(out: &mut [f32], inputs: &[(&[f32], f32)]) {
    sum_into(out, inputs);
    for out in out.iter_mut() {
        *out = out.clamp(-1.0, 1.0);
    }
}

/// [`mix_into`] without the clipping: the sum as it is, which may go past
/// ±1. What a measure of loudness takes: the gain it gives is applied to
/// the sources, before the sum is clipped, so a sum clipped first would be
/// measured quieter than it is.
fn sum_into(out: &mut [f32], inputs: &[(&[f32], f32)]) {
    for (i, out) in out.iter_mut().enumerate() {
        *out = inputs
            .iter()
            .map(|(samples, gain)| samples.get(i).copied().unwrap_or(0.0) * gain)
            .sum();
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
/// each other without a gap, each at its speed (`plan.speeds`), the first
/// sample at time 0; where a track of the source has no sound, the copy is
/// silent. Every track fades from and to silence (`plan.fade_in_ms`,
/// `plan.fade_out_ms`) and, when `plan.normalize` is set, has the gain that
/// brings the first one (the Mix) to −14 LUFS ([`loudness_gain_db`]).
/// `cancel` is checked at every packet read.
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
    // The loudness of the copy as it would be, measured on its first track;
    // then the copy itself, every track with the gain that measure asks.
    let (gain, measured) = if plan.normalize {
        let outs = render(path, plan, cancel, Pass::Measure, &mut |done| {
            progress(done * MEASURE_SHARE)
        })?;
        let measure = match outs.into_iter().next().map(|out| out.sink) {
            Some(Sink::Measure(meter)) => meter.finish()?,
            _ => None,
        };
        let db = measure.map_or(0.0, |(integrated, peak)| loudness_gain_db(integrated, peak));
        (10f64.powf(db / 20.0) as f32, MEASURE_SHARE)
    } else {
        (1.0, 0.0)
    };
    let outs = render(path, plan, cancel, Pass::Encode { gain }, &mut |done| {
        progress(measured + (1.0 - measured) * done)
    })?;
    outs.into_iter()
        .map(|mut out| {
            if let Sink::Encode(encoder) = &mut out.sink {
                out.packets.extend(encoder.flush()?);
            }
            Ok(out.packets)
        })
        .collect()
}

/// The sound of the audio stream `stream` of the clip at `path`, `length_us`
/// long from `from_us`: interleaved stereo at 48 kHz, silent where the track
/// has nothing.
pub(crate) fn samples_of(
    path: &Path,
    stream: usize,
    from_us: i64,
    length_us: i64,
    cancel: &AtomicBool,
) -> Result<Vec<f32>, EditError> {
    let from = from_us.rescale(MICROS, SAMPLES);
    let Some(part) = Part::new(from, from + length_us.rescale(MICROS, SAMPLES), 1.0) else {
        return Ok(Vec::new());
    };
    let mut input = open(path)?;
    let mut sources = [Source::open(&input, stream)?];
    keep_only(&mut input, &[stream]);
    let mut outs = [Out {
        sink: Sink::Keep(Vec::with_capacity(part.length * CHANNELS)),
        inputs: vec![(0, 1.0)],
        packets: Vec::new(),
    }];
    let total = part.length as i64;
    let mut render = Render {
        total,
        done: 0,
        fades: Fades::new(0, 0, (0, 0), total),
        mix: Vec::with_capacity(CHUNK * CHANNELS),
        progress: &mut |_| {},
    };
    render.part(&mut input, &mut sources, &mut outs, part, cancel)?;
    let [out] = outs;
    match out.sink {
        Sink::Keep(samples) => Ok(samples),
        _ => Ok(Vec::new()),
    }
}

/// The gain that brings `interleaved` to the loudness of a normalised copy
/// ([`loudness_gain_db`]).
pub(crate) fn loudness_gain(interleaved: &[f32]) -> Result<f32, EditError> {
    let mut meter = Meter::new()?;
    for chunk in interleaved.chunks(CHUNK * CHANNELS) {
        meter.push(chunk)?;
    }
    let db = meter
        .finish()?
        .map_or(0.0, |(integrated, peak)| loudness_gain_db(integrated, peak));
    Ok(10f64.powf(db / 20.0) as f32)
}

/// `interleaved` as the only AAC track of a file, named `title`.
pub(crate) fn aac_track(
    interleaved: &[f32],
    title: &str,
    bitrate_bps: u64,
) -> Result<(StreamParams, Vec<AudioPacket>), EditError> {
    let mut encoder = AacEncoder::new(0, bitrate_bps, 0)?;
    let mut packets = whole(encoder.push(interleaved)?);
    packets.extend(whole(encoder.flush()?));
    Ok((encoder.stream_params(title, true), packets))
}

/// What a rendering of the sound of a copy is for.
#[derive(Debug, Clone, Copy)]
enum Pass {
    /// The first track alone, measured ([`Meter`]) and not encoded.
    Measure,
    /// Every track, encoded, each of its sources with `gain` more.
    Encode { gain: f32 },
}

/// Renders the sound of the copy `plan` makes of the clip at `path`: its
/// tracks, with all their samples given to what `pass` makes of them (the
/// encoders are not flushed, the meter not ended).
fn render(
    path: &Path,
    plan: &ExportPlan,
    cancel: &AtomicBool,
    pass: Pass,
    progress: &mut dyn FnMut(f32),
) -> Result<Vec<Out>, EditError> {
    let tracks = match pass {
        Pass::Measure => &plan.audio[..plan.audio.len().min(1)],
        Pass::Encode { .. } => &plan.audio[..],
    };
    let mut input = open(path)?;

    // The tracks of the source the copy uses, each decoded once.
    let mut indexes: Vec<usize> = tracks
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

    let mut outs = tracks
        .iter()
        .enumerate()
        .map(|(index, track)| {
            let more = match pass {
                Pass::Measure => 1.0,
                Pass::Encode { gain } => gain,
            };
            let inputs = track
                .sources
                .iter()
                .filter_map(|&(stream, gain)| {
                    let source = indexes.iter().position(|&i| i == stream)?;
                    Some((source, gain * more))
                })
                .collect();
            Ok(Out {
                sink: match pass {
                    Pass::Measure => Sink::Measure(Meter::new()?),
                    Pass::Encode { .. } => Sink::Encode(encoder(plan.audio_codec, index, track)?),
                },
                inputs,
                packets: Vec::new(),
            })
        })
        .collect::<Result<Vec<Out>, EditError>>()?;

    let parts: Vec<Part> = plan
        .segments_us
        .iter()
        .enumerate()
        .filter_map(|(index, &(from, to))| {
            let speed = plan.speeds.get(index).copied().unwrap_or(1.0);
            Part::new(
                from.rescale(MICROS, SAMPLES),
                to.rescale(MICROS, SAMPLES),
                speed,
            )
        })
        .collect();
    let total: i64 = parts.iter().map(|part| part.length as i64).sum();
    let mut render = Render {
        total,
        done: 0,
        fades: Fades::new(plan.fade_in_ms, plan.fade_out_ms, plan.fps, total),
        mix: Vec::with_capacity(CHUNK * CHANNELS),
        progress,
    };
    for part in parts {
        render.part(&mut input, &mut sources, &mut outs, part, cancel)?;
    }
    Ok(outs)
}

/// One kept part of the clip.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
    /// The samples `from..to` of the sources, on the clip's clock.
    from: i64,
    to: i64,
    /// How many times faster than the clip the copy plays them.
    speed: f64,
    /// Samples of the copy the part makes: its own, divided by its speed.
    length: usize,
}

impl Part {
    /// `None` for an empty part. A speed that is not one (never planned)
    /// is taken as 1.
    fn new(from: i64, to: i64, speed: f64) -> Option<Part> {
        if from >= to {
            return None;
        }
        let speed = if speed.is_finite() && speed > 0.0 {
            speed
        } else {
            1.0
        };
        let length = if speed == 1.0 {
            (to - from) as usize
        } else {
            (((to - from) as f64 / speed).round() as usize).max(1)
        };
        Some(Part {
            from,
            to,
            speed,
            length,
        })
    }
}

/// The fades of a copy: a gain that goes in a line from silence to the full
/// level at its start, and back at its end. As the pictures do (`fade`
/// counts in whole pictures: the first one of a fade from black and the
/// last one of a fade to black are black), the sound is silent while the
/// first picture is shown, and from where the last one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fades {
    /// Samples of the copy.
    total: i64,
    /// Samples of the fade from silence, and of the fade to silence; 0:
    /// none.
    fade_in: i64,
    fade_out: i64,
    /// Samples, at the start of the fade from silence and at the end of the
    /// fade to silence, that are silent: one picture.
    hold: i64,
}

impl Fades {
    /// Fades of `fade_in_ms` and `fade_out_ms` (neither longer than the
    /// copy) in a copy of `total` samples that shows `fps` pictures a
    /// second (`(numerator, denominator)`; not a rate: nothing is held). A
    /// picture longer than half the shortest fade holds no more than that
    /// half. The fade to silence is one picture longer than asked, as the
    /// pictures' is (`fade` starts one picture early so that the last one
    /// is black): both start together, and end together.
    fn new(fade_in_ms: u32, fade_out_ms: u32, fps: (i32, i32), total: i64) -> Fades {
        let samples = |ms: u32| (i64::from(ms) * i64::from(SAMPLE_RATE) / 1000).min(total.max(0));
        let (fade_in, fade_out) = (samples(fade_in_ms), samples(fade_out_ms));
        let (num, den) = (i64::from(fps.0), i64::from(fps.1));
        let picture = if num > 0 && den > 0 {
            (i64::from(SAMPLE_RATE) * den + num / 2) / num
        } else {
            0
        };
        let shortest = [fade_in, fade_out]
            .into_iter()
            .filter(|&fade| fade > 0)
            .min()
            .unwrap_or(0);
        let hold = picture.min(shortest / 2);
        let fade_out = if fade_out > 0 {
            (fade_out + hold).min(total.max(0))
        } else {
            0
        };
        Fades {
            total,
            fade_in,
            fade_out,
            hold,
        }
    }

    fn is_none(&self) -> bool {
        self.fade_in == 0 && self.fade_out == 0
    }

    /// The gain of a sample `distance` samples from the silent end of a
    /// fade of `length` samples.
    fn ramp(&self, distance: i64, length: i64) -> f32 {
        if distance >= length {
            1.0
        } else if distance <= self.hold {
            0.0
        } else {
            ((distance - self.hold) as f64 / (length - self.hold) as f64) as f32
        }
    }

    /// The gain of the sample `at` of the copy.
    fn gain(&self, at: i64) -> f32 {
        self.ramp(at, self.fade_in) * self.ramp(self.total - 1 - at, self.fade_out)
    }

    /// Fades `interleaved`, whose first sample is the sample `at` of the
    /// copy.
    fn apply(&self, at: i64, interleaved: &mut [f32]) {
        for (index, sample) in interleaved.chunks_mut(CHANNELS).enumerate() {
            let gain = self.gain(at + index as i64);
            if gain != 1.0 {
                for value in sample {
                    *value *= gain;
                }
            }
        }
    }
}

/// An FFmpeg audio filter chain run in the process: interleaved stereo at
/// 48 kHz in and out, `f32` or (for `ebur128`, which takes nothing else)
/// `f64`.
struct Chain {
    graph: filter::Graph,
    /// Whether the samples go through the chain as `f64`.
    double: bool,
    /// Samples given: the timestamp of the next one.
    given: i64,
}

impl Chain {
    /// The chain of the filters `spec`.
    fn new(spec: &str, double: bool) -> Result<Chain, EditError> {
        clipper_core::init()?;
        let find = |name: &str| {
            filter::find(name)
                .ok_or_else(|| EditError::Ffmpeg(format!("filter {name} not found in this FFmpeg")))
        };
        let built = |e| EditError::Ffmpeg(format!("cannot build the filters {spec:?}: {e}"));
        let args = format!(
            "time_base=1/{SAMPLE_RATE}:sample_rate={SAMPLE_RATE}:sample_fmt={}:channel_layout=stereo",
            if double { "dbl" } else { "flt" }
        );
        let mut graph = filter::Graph::new();
        // SAFETY: the graph is valid; its number of threads may be set until
        // it is configured. One: the filters run on the caller's thread, at
        // its priority.
        unsafe { (*graph.as_mut_ptr()).nb_threads = 1 };
        graph.add(&find("abuffer")?, "in", &args).map_err(built)?;
        graph.add(&find("abuffersink")?, "out", "").map_err(built)?;
        graph
            .output("in", 0)
            .and_then(|parser| parser.input("out", 0))
            .and_then(|parser| parser.parse(spec))
            .map_err(built)?;
        graph.validate().map_err(built)?;
        Ok(Chain {
            graph,
            double,
            given: 0,
        })
    }

    fn format(&self) -> Sample {
        if self.double {
            Sample::F64(sample::Type::Packed)
        } else {
            Sample::F32(sample::Type::Packed)
        }
    }

    /// Gives `interleaved` to the chain.
    fn push(&mut self, interleaved: &[f32]) -> Result<(), EditError> {
        let samples = interleaved.len() / CHANNELS;
        if samples == 0 {
            return Ok(());
        }
        let values = samples * CHANNELS;
        let mut given = frame::Audio::new(self.format(), samples, ChannelLayout::STEREO);
        given.set_rate(SAMPLE_RATE);
        given.set_pts(Some(self.given));
        // SAFETY: `given` was allocated for `samples` packed stereo samples
        // of its format: one plane of `values` values, aligned for them,
        // unless the allocation failed (no plane).
        unsafe {
            let plane = (*given.as_ptr()).data[0];
            if plane.is_null() {
                return Err(EditError::Ffmpeg("cannot allocate a sound frame".into()));
            }
            if self.double {
                let plane = std::slice::from_raw_parts_mut(plane.cast::<f64>(), values);
                for (to, from) in plane.iter_mut().zip(interleaved) {
                    *to = f64::from(*from);
                }
            } else {
                std::slice::from_raw_parts_mut(plane.cast::<f32>(), values)
                    .copy_from_slice(&interleaved[..values]);
            }
        }
        self.given += samples as i64;
        self.graph
            .get("in")
            .ok_or_else(|| invalid("the sound filters have no input"))?
            .source()
            .add(&given)
            .map_err(failed("cannot filter the sound"))
    }

    /// Tells the chain that no sound follows.
    fn finish(&mut self) -> Result<(), EditError> {
        self.graph
            .get("in")
            .ok_or_else(|| invalid("the sound filters have no input"))?
            .source()
            .flush()
            .map_err(failed("cannot end the sound filters"))
    }

    /// The next frame the chain has ready; `None`: it has none.
    fn pull(&mut self) -> Result<Option<frame::Audio>, EditError> {
        let mut out = frame::Audio::empty();
        let mut sink = self
            .graph
            .get("out")
            .ok_or_else(|| invalid("the sound filters have no output"))?;
        match sink.sink().frame(&mut out) {
            Ok(()) => Ok(Some(out)),
            Err(ff::Error::Eof) => Ok(None),
            Err(ff::Error::Other { errno }) if errno == ff::util::error::EAGAIN => Ok(None),
            Err(e) => Err(failed("cannot filter the sound")(e)),
        }
    }
}

/// Adds to `into` the samples of `filtered` (a frame of a [`Chain`] of
/// `f32`), `room` of them at most; returns how many.
fn take(filtered: &frame::Audio, into: &mut Vec<f32>, room: usize) -> Result<usize, EditError> {
    if filtered.format() != Sample::F32(sample::Type::Packed)
        || usize::from(filtered.channels()) != CHANNELS
        || filtered.rate() != SAMPLE_RATE
    {
        return Err(invalid("the sound filters changed the format of the sound"));
    }
    let samples = filtered.samples().min(room);
    if samples == 0 {
        return Ok(0);
    }
    // SAFETY: a packed stereo `f32` frame holds one plane of
    // `filtered.samples()` samples of two values each.
    let plane = unsafe {
        std::slice::from_raw_parts(
            (*filtered.as_ptr()).data[0].cast::<f32>(),
            samples * CHANNELS,
        )
    };
    // A filter may give a NaN: silence.
    into.extend(
        plane
            .iter()
            .map(|&value| if value.is_finite() { value } else { 0.0 }),
    );
    Ok(samples)
}

/// The loudness of a sound, measured by `ebur128` as the sound goes.
struct Meter {
    chain: Chain,
    /// The integrated loudness the last measure gave, in LUFS.
    integrated: Option<f64>,
    /// The highest true peak met, full scale being 1.
    peak: f64,
}

impl Meter {
    fn new() -> Result<Meter, EditError> {
        Ok(Meter {
            chain: Chain::new(METER, true)?,
            integrated: None,
            peak: 0.0,
        })
    }

    fn push(&mut self, interleaved: &[f32]) -> Result<(), EditError> {
        // The filter writes its true peaks with three decimals: one under
        // 0.0005 would read 0. The highest sample is never above the true
        // peak, and is exact.
        let highest = interleaved
            .iter()
            .fold(0f32, |highest, sample| highest.max(sample.abs()));
        if highest.is_finite() {
            self.peak = self.peak.max(f64::from(highest));
        }
        self.chain.push(interleaved)?;
        self.read()
    }

    /// Reads the measures of the frames the filter has ready: it writes
    /// them on each 100 ms it gives back.
    fn read(&mut self) -> Result<(), EditError> {
        while let Some(measured) = self.chain.pull()? {
            let measures = measured.metadata();
            let number = |key: &str| {
                measures
                    .get(key)
                    .and_then(|text| text.trim().parse::<f64>().ok())
                    .filter(|value| !value.is_nan())
            };
            if let Some(integrated) = number("lavfi.r128.I") {
                self.integrated = Some(integrated);
            }
            for channel in 0..CHANNELS {
                if let Some(peak) = number(&format!("lavfi.r128.true_peaks_ch{channel}")) {
                    self.peak = self.peak.max(peak);
                }
            }
        }
        Ok(())
    }

    /// `(integrated loudness in LUFS, true peak in dBTP)` of all the sound
    /// given; `None`: too little of it for a measure. The peak of a sound
    /// without any is −∞.
    fn finish(mut self) -> Result<Option<(f64, f64)>, EditError> {
        if self.chain.given == 0 {
            return Ok(None);
        }
        self.chain.finish()?;
        self.read()?;
        Ok(self
            .integrated
            .map(|integrated| (integrated, 20.0 * self.peak.log10())))
    }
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

/// What is made of the samples of a track of the copy.
enum Sink {
    Encode(Encoder),
    Measure(Meter),
    /// Kept as they are ([`samples_of`]).
    Keep(Vec<f32>),
}

/// One track of the copy being rendered.
struct Out {
    sink: Sink,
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
    fades: Fades,
    mix: Vec<f32>,
    progress: &'a mut dyn FnMut(f32),
}

impl Render<'_> {
    /// Renders `part` of the sources.
    fn part(
        &mut self,
        input: &mut Input,
        sources: &mut [Source],
        outs: &mut [Out],
        part: Part,
        cancel: &AtomicBool,
    ) -> Result<(), EditError> {
        let from = part.from;
        if sources.is_empty() {
            // Tracks that sum nothing: silence.
            let mut left = part.length;
            while left > 0 {
                let samples = left.min(CHUNK);
                self.emit(sources, outs, samples)?;
                left -= samples;
            }
            return Ok(());
        }
        for source in sources.iter_mut() {
            source.start(part)?;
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
            while sources.iter().all(|s| s.ready() >= CHUNK) {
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
            source.end()?;
        }
        while let Some(left) = sources.iter().map(Source::ready).min() {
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
                .map(|&(source, gain)| (&sources[source].sped[..len], gain))
                .collect();
            match out.sink {
                Sink::Encode(_) => mix_into(&mut self.mix, &inputs),
                Sink::Measure(_) | Sink::Keep(_) => sum_into(&mut self.mix, &inputs),
            }
            if !self.fades.is_none() {
                self.fades.apply(self.done, &mut self.mix);
            }
            match &mut out.sink {
                Sink::Encode(encoder) => out.packets.extend(encoder.push(&self.mix)?),
                Sink::Measure(meter) => meter.push(&self.mix)?,
                Sink::Keep(samples) => samples.extend_from_slice(&self.mix),
            }
        }
        for source in sources.iter_mut() {
            source.sped.drain(..len);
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
    /// The samples decoded of the part being rendered that did not go
    /// through its change of speed yet.
    pending: Pending,
    /// The last frame, converted.
    converted: Vec<f32>,
    /// Changes the speed of the part being rendered; `None` at speed 1.
    tempo: Option<Chain>,
    /// The samples of the part as the copy has them (at its speed) that
    /// are not mixed yet: interleaved stereo, 48 kHz.
    sped: Vec<f32>,
    /// Samples of the copy the part still has to give to `sped`.
    missing: usize,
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
            tempo: None,
            sped: Vec::new(),
            missing: 0,
        })
    }

    /// Gets ready to decode `part`, after a seek.
    fn start(&mut self, part: Part) -> Result<(), EditError> {
        self.decoder.flush();
        self.resampler = None;
        self.cursor = None;
        self.pending.start(part.from, part.to);
        self.tempo = if part.speed == 1.0 {
            None
        } else {
            Some(Chain::new(&atempo_chain(part.speed), false)?)
        };
        self.sped.clear();
        self.missing = part.length;
        Ok(())
    }

    /// Samples (per channel) of the copy that are ready to be mixed.
    fn ready(&self) -> usize {
        self.sped.len() / CHANNELS
    }

    /// Gives the samples decoded so far their speed: they are ready to be
    /// mixed (those `atempo` keeps to work on, later).
    fn speed_up(&mut self) -> Result<(), EditError> {
        let held = self.pending.len();
        if held == 0 {
            return Ok(());
        }
        match &mut self.tempo {
            Some(tempo) => {
                tempo.push(&self.pending.samples)?;
                self.take_sped()?;
            }
            None => {
                let kept = held.min(self.missing);
                self.sped
                    .extend_from_slice(&self.pending.samples[..kept * CHANNELS]);
                self.missing -= kept;
            }
        }
        self.pending.consume(held);
        Ok(())
    }

    /// Takes what `atempo` has ready, never more than the part is to give.
    fn take_sped(&mut self) -> Result<(), EditError> {
        if let Some(tempo) = &mut self.tempo {
            while let Some(filtered) = tempo.pull()? {
                self.missing -= take(&filtered, &mut self.sped, self.missing)?;
            }
        }
        Ok(())
    }

    /// Ends the part: what the track does not have of it is silence, and
    /// it gives the copy exactly the samples the part is to (`atempo`
    /// gives a few more or less).
    fn end(&mut self) -> Result<(), EditError> {
        self.pending.fill_to_end();
        self.speed_up()?;
        if let Some(tempo) = &mut self.tempo {
            tempo.finish()?;
        }
        self.take_sped()?;
        self.tempo = None;
        self.sped
            .resize(self.sped.len() + self.missing * CHANNELS, 0.0);
        self.missing = 0;
        Ok(())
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
        self.speed_up()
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

    #[test]
    fn loudness_gain_reaches_the_target_within_its_bounds() {
        let gain = |integrated: f64, peak: f64, wanted: f64| {
            let got = loudness_gain_db(integrated, peak);
            assert!(
                (got - wanted).abs() < 1e-9,
                "{integrated} LUFS, {peak} dBTP: {got} dB, not {wanted}"
            );
        };
        // Up or down to −14 LUFS.
        gain(-20.0, -10.0, 6.0);
        gain(-8.0, -0.5, -6.0);
        // No further than a true peak of −1 dBTP.
        gain(-14.0, 0.5, -1.5);
        gain(-20.0, -3.0, 2.0);
        // Silence, and what the measure cannot tell from it, is left alone.
        gain(-80.0, -60.0, 0.0);
        gain(-70.0, -60.0, 0.0);
        gain(f64::NEG_INFINITY, f64::NEG_INFINITY, 0.0);
        gain(f64::NAN, -3.0, 0.0);
        // Never more than 20 dB, either way.
        gain(-40.0, -35.0, 20.0);
        gain(10.0, 12.0, -20.0);
        // A peak that is not known (no sample above 0) bounds nothing.
        gain(-20.0, f64::NEG_INFINITY, 6.0);
        gain(-20.0, f64::NAN, 6.0);
    }

    #[test]
    fn atempo_chains_stay_between_half_and_twice() {
        assert_eq!(atempo_chain(0.25), "atempo=0.5,atempo=0.5");
        assert_eq!(atempo_chain(0.5), "atempo=0.5");
        assert_eq!(atempo_chain(0.75), "atempo=0.75");
        assert_eq!(atempo_chain(1.0), "atempo=1");
        assert_eq!(atempo_chain(1.5), "atempo=1.5");
        assert_eq!(atempo_chain(2.0), "atempo=2");
        assert_eq!(atempo_chain(3.0), "atempo=2,atempo=1.5");
        assert_eq!(atempo_chain(4.0), "atempo=2,atempo=2");
    }

    /// `seconds` of a stereo tone of `hz` that peaks at `peak`.
    fn sine(hz: f64, peak: f64, seconds: f64) -> Vec<f32> {
        (0..(seconds * f64::from(SAMPLE_RATE)) as usize)
            .flat_map(|n| {
                let angle = 2.0 * std::f64::consts::PI * hz * n as f64 / f64::from(SAMPLE_RATE);
                let v = (peak * angle.sin()) as f32;
                [v, v]
            })
            .collect()
    }

    #[test]
    fn the_meter_measures_loudness_and_true_peak() {
        // 1 kHz at half scale in both channels: −6 LUFS, −6 dBTP.
        let mut meter = Meter::new().unwrap();
        for chunk in sine(1000.0, 0.5, 3.0).chunks(CHUNK * CHANNELS) {
            meter.push(chunk).unwrap();
        }
        let (integrated, peak) = meter.finish().unwrap().expect("a measure");
        assert!((integrated + 6.0).abs() <= 0.2, "{integrated} LUFS");
        assert!((peak + 6.0).abs() <= 0.2, "{peak} dBTP");

        // Silence: nothing above the gate of the measure, no gain.
        let mut meter = Meter::new().unwrap();
        for _ in 0..30 {
            meter.push(&[0.0; CHUNK * CHANNELS]).unwrap();
        }
        let (integrated, peak) = meter.finish().unwrap().expect("a measure");
        assert!(integrated <= -70.0, "{integrated} LUFS");
        assert_eq!(loudness_gain_db(integrated, peak), 0.0);

        // Nothing given at all: nothing measured.
        assert_eq!(Meter::new().unwrap().finish().unwrap(), None);
    }

    #[test]
    fn a_very_quiet_sound_still_has_a_peak() {
        // Under what the filter writes (three decimals): −70,5 dBTP.
        let mut meter = Meter::new().unwrap();
        for chunk in sine(1000.0, 0.0003, 2.0).chunks(4096 * CHANNELS) {
            meter.push(chunk).unwrap();
        }
        let (_, peak) = meter.finish().unwrap().expect("a measure");
        assert!((peak + 70.46).abs() <= 0.1, "{peak} dBTP");
    }

    #[test]
    fn a_measure_takes_the_sum_before_it_is_clipped() {
        let mut out = [0.0f32; 2];
        sum_into(&mut out, &[(&[0.8, -0.9], 1.0), (&[0.8, -0.9], 1.0)]);
        assert_eq!(out, [1.6, -1.8]);
        sum_into(&mut out, &[(&[0.5], 0.5)]);
        assert_eq!(out, [0.25, 0.0]);
        // Louder than full scale: measured as such, so brought down enough.
        let loud: Vec<f32> = sine(1000.0, 1.0, 2.0).iter().map(|s| s * 2.0).collect();
        let mut clipped = loud.clone();
        for sample in &mut clipped {
            *sample = sample.clamp(-1.0, 1.0);
        }
        let measure = |samples: &[f32]| {
            let mut meter = Meter::new().unwrap();
            for chunk in samples.chunks(4096 * CHANNELS) {
                meter.push(chunk).unwrap();
            }
            meter.finish().unwrap().expect("a measure")
        };
        let (whole, whole_peak) = measure(&loud);
        let (cut, cut_peak) = measure(&clipped);
        // 1 kHz at twice full scale: +6 LUFS, +6 dBTP.
        assert!((whole - 6.0).abs() <= 0.3, "{whole} LUFS");
        assert!((whole_peak - 6.0).abs() <= 0.3, "{whole_peak} dBTP");
        assert!(loudness_gain_db(whole, whole_peak) < loudness_gain_db(cut, cut_peak));
    }

    #[test]
    fn fades_ramp_from_and_to_silence() {
        // 4 s, 500 ms in, 1 s out, pictures of 1 600 samples (30 per second).
        let fades = Fades {
            total: 192_000,
            fade_in: 24_000,
            fade_out: 48_000,
            hold: 1_600,
        };
        // Silent while the first picture (black) is shown, then a line up to
        // the full level where the fade ends.
        assert_eq!(fades.gain(0), 0.0);
        assert_eq!(fades.gain(1_600), 0.0);
        assert!((fades.gain(12_800) - 0.5).abs() < 1e-6);
        assert!(fades.gain(23_999) > 0.999 && fades.gain(23_999) < 1.0);
        assert_eq!(fades.gain(24_000), 1.0);
        assert_eq!(fades.gain(143_999), 1.0);
        // The same to the last picture (black), silent to the last sample.
        assert!(fades.gain(144_000) > 0.999 && fades.gain(144_000) < 1.0);
        assert!((fades.gain(167_199) - 0.5).abs() < 1e-6);
        assert_eq!(fades.gain(190_399), 0.0);
        assert_eq!(fades.gain(191_999), 0.0);
        // Applied to both channels of each sample.
        let mut samples = [1.0f32; 8];
        fades.apply(12_798, &mut samples);
        assert!(samples[0] == samples[1] && samples[2] == samples[3]);
        assert!(samples.windows(3).all(|w| w[0] <= w[2]), "{samples:?}");
        assert!((samples[4] - 0.5).abs() < 1e-6, "{samples:?}");

        // No fade: nothing changes.
        let none = Fades {
            fade_in: 0,
            fade_out: 0,
            ..fades
        };
        assert!(none.is_none() && !fades.is_none());
        assert_eq!((none.gain(0), none.gain(191_999)), (1.0, 1.0));

        // Fades longer than the copy are cut to it, and both apply where
        // they meet; without a frame rate, nothing is held.
        let short = Fades {
            total: 1_000,
            fade_in: 1_000,
            fade_out: 1_000,
            hold: 0,
        };
        assert_eq!((short.gain(0), short.gain(999)), (0.0, 0.0));
        assert!((short.gain(500) - 0.5 * 0.499).abs() < 1e-6);

        // What the plan asks, in samples of the copy.
        let plan_fades = Fades::new(500, 2_000, (60, 1), 480_000);
        assert_eq!(
            (plan_fades.fade_in, plan_fades.fade_out, plan_fades.hold),
            (24_000, 96_800, 800)
        );
        // The sound fades with the pictures: 1 s to black in 120 pictures
        // starts on the picture 89 (sample 142 400), the last one is black.
        let timed = Fades::new(0, 1_000, (30, 1), 192_000);
        assert_eq!(timed.gain(142_399), 1.0);
        assert!(timed.gain(142_400) < 1.0 && timed.gain(142_400) > 0.999);
        assert!(timed.gain(190_398) > 0.0);
        assert_eq!(timed.gain(190_399), 0.0);
        // A fade as long as the copy starts at once.
        let whole = Fades::new(0, 4_000, (30, 1), 192_000);
        assert_eq!((whole.fade_out, whole.hold), (192_000, 1_600));
        let cut = Fades::new(2_000, 250, (0, 0), 48_000);
        assert_eq!((cut.fade_in, cut.fade_out, cut.hold), (48_000, 12_000, 0));
        // A picture longer than half a fade does not hold all of it.
        let slow = Fades::new(250, 250, (3, 1), 480_000);
        assert_eq!(slow.hold, 6_000);
    }

    #[test]
    fn a_tempo_chain_shortens_the_sound() {
        let mut chain = Chain::new(&atempo_chain(2.0), false).unwrap();
        let mut out = Vec::new();
        for chunk in sine(1000.0, 0.5, 2.0).chunks(1024 * CHANNELS) {
            chain.push(chunk).unwrap();
            while let Some(frame) = chain.pull().unwrap() {
                take(&frame, &mut out, usize::MAX).unwrap();
            }
        }
        chain.finish().unwrap();
        while let Some(frame) = chain.pull().unwrap() {
            take(&frame, &mut out, usize::MAX).unwrap();
        }
        let samples = out.len() / CHANNELS;
        assert!((47_000..=49_000).contains(&samples), "{samples} samples");
        // No more than asked is taken of a frame.
        let mut chain = Chain::new("anull", false).unwrap();
        chain.push(&sine(1000.0, 0.5, 0.1)).unwrap();
        chain.finish().unwrap();
        let mut out = Vec::new();
        let frame = chain.pull().unwrap().expect("a frame");
        assert_eq!(take(&frame, &mut out, 100).unwrap(), 100);
        assert_eq!(out.len(), 100 * CHANNELS);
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
