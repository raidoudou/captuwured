//! AAC encoder (FFmpeg native `aac`, CPU) for 48 kHz stereo tracks.
//!
//! Takes interleaved stereo `f32` samples of any length, cuts them into
//! frames of the encoder's size (1024) and returns packets timestamped in µs
//! on the recorder clock: `start_us + sample × 10⁶ / 48 000`. The encoder's
//! priming delay is kept as reported: the first packet starts one frame
//! (~21.3 ms) before `start_us`.

use std::ffi::c_int;
use std::ptr;

use bytes::Bytes;
use ffmpeg_next::ffi;
use ffmpeg_next::packet::Mut as _;
use ffmpeg_next::{Packet, codec, frame};

use super::frames::split_frames;
use super::{CHANNELS, SAMPLE_RATE};
use crate::CoreError;
use crate::mux::StreamParams;
use crate::replay::{EncodedPacket, StreamKind};

/// Encoder time base: one tick per sample.
const SAMPLES: ffi::AVRational = ffi::AVRational {
    num: 1,
    den: SAMPLE_RATE as c_int,
};
/// Time base of [`EncodedPacket`]: microseconds.
const MICROS: ffi::AVRational = ffi::AVRational {
    num: 1,
    den: 1_000_000,
};

fn err(msg: impl Into<String>) -> CoreError {
    CoreError::Audio(msg.into())
}

fn ff_err(what: &str, code: c_int) -> CoreError {
    err(format!("{what}: {}", ffmpeg_next::Error::from(code)))
}

/// Owned `AVCodecContext`.
struct CodecContext(*mut ffi::AVCodecContext);

impl Drop for CodecContext {
    fn drop(&mut self) {
        // SAFETY: we own this context; `avcodec_free_context` accepts null.
        unsafe { ffi::avcodec_free_context(&mut self.0) };
    }
}

/// FFmpeg native `aac` encoder for one audio track (48 kHz stereo, `fltp`).
pub struct AacEncoder {
    codec: CodecContext,
    params: codec::Parameters,
    track: u8,
    start_us: i64,
    /// Samples per frame (per channel) required by the encoder.
    frame_size: usize,
    /// Whether the encoder accepts a shorter last frame.
    small_last_frame: bool,
    /// Interleaved samples not yet sent (less than one frame).
    pending: Vec<f32>,
    /// Samples (per channel) sent so far: pts of the next frame.
    next_sample: i64,
    flushed: bool,
}

// SAFETY: the codec context is only touched through `&mut self` and is not
// tied to the thread that created it; `params` is a standalone
// `AVCodecParameters` (no shared owner).
unsafe impl Send for AacEncoder {}

impl AacEncoder {
    /// Opens an AAC encoder for track `track` at `bitrate_bps`. Sample 0 of
    /// the track is at `start_us` (µs on the recorder clock).
    pub fn new(track: u8, bitrate_bps: u64, start_us: i64) -> Result<Self, CoreError> {
        if bitrate_bps == 0 {
            return Err(err("invalid AAC bitrate: must not be 0"));
        }
        let bit_rate =
            i64::try_from(bitrate_bps).map_err(|_| err("invalid AAC bitrate: out of range"))?;
        crate::init()?;

        // SAFETY: every FFmpeg object is checked for null / error before use
        // and owned by an RAII wrapper, so early returns free everything.
        unsafe {
            let encoder = ffi::avcodec_find_encoder_by_name(c"aac".as_ptr());
            if encoder.is_null() {
                return Err(err("encoder aac not found in this FFmpeg build"));
            }
            let codec = CodecContext(ffi::avcodec_alloc_context3(encoder));
            let ctx = codec.0;
            if ctx.is_null() {
                return Err(err("avcodec_alloc_context3 failed"));
            }
            (*ctx).sample_fmt = ffi::AVSampleFormat::AV_SAMPLE_FMT_FLTP;
            (*ctx).sample_rate = SAMPLE_RATE as c_int;
            ffi::av_channel_layout_default(&mut (*ctx).ch_layout, CHANNELS as c_int);
            (*ctx).bit_rate = bit_rate;
            (*ctx).time_base = SAMPLES;
            // MP4 needs the AudioSpecificConfig out of band (extradata).
            (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
            let ret = ffi::avcodec_open2(ctx, encoder, ptr::null_mut());
            if ret < 0 {
                return Err(ff_err("opening aac", ret));
            }
            let frame_size = usize::try_from((*ctx).frame_size)
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| err("aac encoder reports no frame size"))?;
            let small_last_frame =
                (*encoder).capabilities & ffi::AV_CODEC_CAP_SMALL_LAST_FRAME as c_int != 0;

            let mut params = codec::Parameters::new();
            let ret = ffi::avcodec_parameters_from_context(params.as_mut_ptr(), ctx);
            if ret < 0 {
                return Err(ff_err("avcodec_parameters_from_context", ret));
            }

            Ok(AacEncoder {
                codec,
                params,
                track,
                start_us,
                frame_size,
                small_last_frame,
                pending: Vec::with_capacity(frame_size * CHANNELS),
                next_sample: 0,
                flushed: false,
            })
        }
    }

    /// Encodes interleaved stereo samples (`L R L R…`, any whole number of
    /// sample pairs). Returns the packets the encoder produced so far.
    pub fn push(&mut self, interleaved: &[f32]) -> Result<Vec<EncodedPacket>, CoreError> {
        if !interleaved.len().is_multiple_of(CHANNELS) {
            return Err(err(format!(
                "{} samples is not a whole number of stereo frames",
                interleaved.len()
            )));
        }
        if self.flushed {
            return Err(err("AAC encoder already flushed"));
        }
        let mut out = Vec::new();
        let frame_len = self.frame_size * CHANNELS;
        // Taken out while the frames are sent: `send` borrows the encoder.
        let mut pending = std::mem::take(&mut self.pending);
        let sent = split_frames(&mut pending, interleaved, frame_len, |frame| {
            self.send(frame, &mut out)
        });
        self.pending = pending;
        sent?;
        Ok(out)
    }

    /// Encodes the remaining samples and drains the encoder. Further pushes
    /// are refused; flushing again returns nothing.
    pub fn flush(&mut self) -> Result<Vec<EncodedPacket>, CoreError> {
        let mut out = Vec::new();
        if !self.flushed && !self.pending.is_empty() {
            let mut last = std::mem::take(&mut self.pending);
            if !self.small_last_frame {
                last.resize(self.frame_size * CHANNELS, 0.0);
            }
            self.send(&last, &mut out)?;
        }
        self.flushed = true;
        // SAFETY: a null frame signals end of stream to an open encoder.
        let ret = unsafe { ffi::avcodec_send_frame(self.codec.0, ptr::null()) };
        // AVERROR_EOF: already flushed; draining then just reports the end.
        if ret < 0 && ret != ffi::AVERROR_EOF {
            return Err(ff_err("avcodec_send_frame (flush)", ret));
        }
        self.drain(&mut out)?;
        Ok(out)
    }

    /// Stream parameters of the track for the muxer.
    pub fn stream_params(&self, title: &str, default: bool) -> StreamParams {
        StreamParams {
            kind: StreamKind::Audio(self.track),
            parameters: self.params.clone(),
            title: Some(title.to_owned()),
            default,
        }
    }

    /// Sends one frame (`interleaved.len() / CHANNELS` samples, at most
    /// `frame_size`), then drains the encoder into `out`.
    fn send(&mut self, interleaved: &[f32], out: &mut Vec<EncodedPacket>) -> Result<(), CoreError> {
        let samples = interleaved.len() / CHANNELS;
        let nb_samples = c_int::try_from(samples).map_err(|_| err("audio frame too large"))?;
        let mut frame = frame::Audio::empty();
        // SAFETY: `frame` is a valid empty AVFrame. After
        // `av_frame_get_buffer` with format `fltp` and two channels,
        // `data[0]` and `data[1]` point to writable planes of at least
        // `nb_samples` f32 each (the frame is new, so not shared).
        unsafe {
            let f = frame.as_mut_ptr();
            (*f).format = ffi::AVSampleFormat::AV_SAMPLE_FMT_FLTP as c_int;
            (*f).nb_samples = nb_samples;
            (*f).sample_rate = SAMPLE_RATE as c_int;
            let ret = ffi::av_channel_layout_copy(&mut (*f).ch_layout, &(*self.codec.0).ch_layout);
            if ret < 0 {
                return Err(ff_err("av_channel_layout_copy", ret));
            }
            let ret = ffi::av_frame_get_buffer(f, 0);
            if ret < 0 {
                return Err(ff_err("av_frame_get_buffer", ret));
            }
            let left = std::slice::from_raw_parts_mut((*f).data[0].cast::<f32>(), samples);
            let right = std::slice::from_raw_parts_mut((*f).data[1].cast::<f32>(), samples);
            let (pairs, _) = interleaved.as_chunks::<CHANNELS>();
            for (i, &[l, r]) in pairs.iter().enumerate() {
                left[i] = l;
                right[i] = r;
            }
            (*f).pts = self.next_sample;

            let mut ret = ffi::avcodec_send_frame(self.codec.0, f);
            if ret == ffi::AVERROR(ffi::EAGAIN) {
                // Output must be read before the encoder takes more input.
                self.drain(out)?;
                ret = ffi::avcodec_send_frame(self.codec.0, f);
            }
            if ret < 0 {
                return Err(ff_err("avcodec_send_frame", ret));
            }
        }
        self.next_sample += i64::from(nb_samples);
        self.drain(out)?;
        Ok(())
    }

    /// `start_us` + `samples` converted to µs.
    fn to_us(&self, samples: i64) -> i64 {
        // SAFETY: pure arithmetic on valid rationals.
        self.start_us + unsafe { ffi::av_rescale_q(samples, SAMPLES, MICROS) }
    }

    /// Receives every packet currently available.
    fn drain(&mut self, out: &mut Vec<EncodedPacket>) -> Result<(), CoreError> {
        let mut pkt = Packet::empty();
        loop {
            // SAFETY: the codec context is open and `pkt` is a valid packet.
            let ret = unsafe { ffi::avcodec_receive_packet(self.codec.0, pkt.as_mut_ptr()) };
            if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
                return Ok(());
            }
            if ret < 0 {
                return Err(ff_err("avcodec_receive_packet", ret));
            }
            let pts = pkt
                .pts()
                .ok_or_else(|| err("aac encoder produced a packet without pts"))?;
            let samples = if pkt.duration() > 0 {
                pkt.duration()
            } else {
                self.frame_size as i64
            };
            // Both ends converted from samples: no cumulative rounding drift.
            let pts_us = self.to_us(pts);
            out.push(EncodedPacket {
                stream: StreamKind::Audio(self.track),
                data: Bytes::copy_from_slice(pkt.data().unwrap_or_default()),
                pts: pts_us,
                dts: pts_us,
                duration: self.to_us(pts + samples) - pts_us,
                keyframe: true,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CoreError;
    use crate::audio::{CHANNELS, SAMPLE_RATE};
    use crate::replay::StreamKind;

    const START_US: i64 = 5_000_000;
    /// One AAC frame (1024 samples) in µs.
    const FRAME_US: f64 = 1024.0 * 1_000_000.0 / SAMPLE_RATE as f64;

    /// `seconds` of a 440 Hz sine on the left channel, silence on the right,
    /// stereo interleaved (distinct channels catch L/R swaps and stride bugs).
    fn sine(seconds: f64) -> Vec<f32> {
        let n = (seconds * f64::from(SAMPLE_RATE)) as usize;
        (0..n)
            .flat_map(|i| {
                let t = i as f64 / f64::from(SAMPLE_RATE);
                let v = (0.5 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()) as f32;
                [v, 0.0]
            })
            .collect()
    }

    /// Encodes 1 s of [`sine`] on track 3 from `START_US`, pushed in chunks
    /// of `chunk_samples` stereo samples.
    fn encode_one_second(chunk_samples: usize) -> (Vec<EncodedPacket>, StreamParams) {
        let mut enc = AacEncoder::new(3, 160_000, START_US).unwrap();
        let mut packets = Vec::new();
        for chunk in sine(1.0).chunks(chunk_samples * CHANNELS) {
            packets.extend(enc.push(chunk).unwrap());
        }
        packets.extend(enc.flush().unwrap());
        (packets, enc.stream_params("Mix", true))
    }

    /// RMS of the left and right channels after decoding `packets`.
    fn decoded_rms(packets: &[EncodedPacket], params: &StreamParams) -> (f64, f64) {
        let ctx = codec::Context::from_parameters(params.parameters.clone()).unwrap();
        let mut dec = ctx.decoder().audio().unwrap();
        let mut sums = [0.0f64; CHANNELS];
        let mut count = 0usize;
        let mut frame = frame::Audio::empty();
        let mut receive = |dec: &mut ffmpeg_next::decoder::Audio| {
            while dec.receive_frame(&mut frame).is_ok() {
                assert!(frame.is_planar() && frame.channels() == CHANNELS as u16);
                for (ch, sum) in sums.iter_mut().enumerate() {
                    *sum += frame
                        .plane::<f32>(ch)
                        .iter()
                        .map(|&s| f64::from(s).powi(2))
                        .sum::<f64>();
                }
                count += frame.samples();
            }
        };
        for p in packets {
            dec.send_packet(&Packet::copy(&p.data)).unwrap();
            receive(&mut dec);
        }
        dec.send_eof().unwrap();
        receive(&mut dec);
        assert!(count > 0, "nothing decoded");
        let rms = |s: f64| (s / count as f64).sqrt();
        (rms(sums[0]), rms(sums[1]))
    }

    #[test]
    fn chunking_does_not_change_the_packets() {
        let (reference, _) = encode_one_second(480);
        let pts = |packets: &[EncodedPacket]| packets.iter().map(|p| p.pts).collect::<Vec<_>>();
        for chunk_samples in [SAMPLE_RATE as usize, 3000] {
            let (packets, _) = encode_one_second(chunk_samples);
            assert_eq!(packets.len(), reference.len(), "chunks of {chunk_samples}");
            assert_eq!(pts(&packets), pts(&reference), "chunks of {chunk_samples}");
        }
    }

    #[test]
    fn channels_are_not_swapped_or_mixed() {
        let (packets, params) = encode_one_second(480);
        let (left, right) = decoded_rms(&packets, &params);
        // A 0.5-amplitude sine has an RMS of ~0.35 (a bit less here, the
        // priming frame and the decoder delay add some silence).
        assert!(left > 0.2, "left RMS {left}");
        assert!(right < 0.01, "right RMS {right}");
    }

    #[test]
    fn one_second_of_sine_gives_timestamped_packets() {
        let (packets, _) = encode_one_second(480);

        // 48 000 samples = 46.9 frames, plus the encoder's priming frame.
        assert!(
            (46..=50).contains(&packets.len()),
            "{} packets",
            packets.len()
        );
        for p in &packets {
            assert_eq!(p.stream, StreamKind::Audio(3));
            assert!(p.keyframe);
            assert_eq!(p.dts, p.pts);
            assert!(!p.data.is_empty());
            assert!(p.duration > 0);
        }
        let first = packets[0].pts;
        assert!(
            (first - START_US).abs() as f64 <= FRAME_US + 1.0,
            "first pts {first}, start {START_US}"
        );
        for w in packets.windows(2) {
            let gap = (w[1].pts - w[0].pts) as f64;
            assert!(w[1].pts > w[0].pts, "pts not increasing: {w:?}");
            // The last packet may be a short frame, but gaps between
            // consecutive packets are always one full frame.
            assert!((gap - FRAME_US).abs() <= 1.0, "gap {gap} µs");
        }
        let last = packets.last().unwrap();
        assert_eq!(last.pts + last.duration, START_US + 1_000_000);
    }

    /// The frames sent to the encoder are the same however the samples are
    /// pushed: the packets are equal to the byte, with the count and the
    /// times they always had (46.9 frames and the priming one).
    #[test]
    fn the_packets_are_the_same_to_the_byte_whatever_the_chunks() {
        let (reference, _) = encode_one_second(SAMPLE_RATE as usize);
        assert_eq!(reference.len(), 48);
        // One frame before the start: 1024 samples, 21 333 µs.
        assert_eq!(reference[0].pts, START_US - 21_333);
        for chunk_samples in [1, 480, 1000, 1024, 1025, 3000] {
            let (packets, _) = encode_one_second(chunk_samples);
            assert!(packets == reference, "chunks of {chunk_samples}");
        }
    }

    #[test]
    fn empty_push_returns_nothing() {
        let mut enc = AacEncoder::new(1, 192_000, 0).unwrap();
        assert!(enc.push(&[]).unwrap().is_empty());
    }

    #[test]
    fn odd_length_is_rejected() {
        let mut enc = AacEncoder::new(1, 192_000, 0).unwrap();
        let e = enc.push(&[0.0; 3]).unwrap_err();
        assert!(matches!(e, CoreError::Audio(_)), "{e:?}");
    }

    #[test]
    fn stream_params_carry_title_default_and_extradata() {
        let enc = AacEncoder::new(2, 160_000, 0).unwrap();
        let params = enc.stream_params("Jeu", false);
        assert_eq!(params.kind, StreamKind::Audio(2));
        assert_eq!(params.title.as_deref(), Some("Jeu"));
        assert!(!params.default);
        // SAFETY: `parameters` owns a valid AVCodecParameters.
        let par = unsafe { &*params.parameters.as_ptr() };
        assert_eq!(par.codec_id, ffmpeg_next::ffi::AVCodecID::AV_CODEC_ID_AAC);
        assert_eq!(par.sample_rate, SAMPLE_RATE as i32);
        assert_eq!(par.ch_layout.nb_channels, CHANNELS as i32);
        assert!(par.extradata_size > 0, "no AudioSpecificConfig");
    }
}
