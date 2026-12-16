//! Opus encoder (`libopus`, CPU) for the 48 kHz stereo tracks of a WebM.
//!
//! The twin of `clipper_core::audio::AacEncoder`: takes interleaved stereo
//! `f32` samples of any length, cuts them into frames of the encoder's size
//! (960, 20 ms) and returns packets timestamped in µs:
//! `start_us + sample × 10⁶ / 48 000`. The encoder's delay (the Opus
//! pre-skip, 6.5 ms) is kept as reported: the first packet starts that much
//! before `start_us`, and the stream parameters carry it (`initial_padding`,
//! and the `OpusHead` in the extradata) for the muxer to write. At the other
//! end, libopus fills its last frame with silence: each packet says how much
//! of it is padding ([`AudioPacket::end_padding`]), for the muxer to write
//! too ([`set_end_padding`]).

use std::ffi::c_int;
use std::ptr;

use clipper_core::audio::{CHANNELS, SAMPLE_RATE, split_frames};
use clipper_core::mux::StreamParams;
use clipper_core::replay::{EncodedPacket, StreamKind};
use ffmpeg_next::packet::{Mut as _, Ref as _};
use ffmpeg_next::{Packet, codec, ffi, frame};

use crate::EditError;
use crate::audio::AudioPacket;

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

/// The bitrates an Opus track is kept within: under 64 kb/s stereo music
/// suffers, over 192 kb/s nothing is gained.
const MIN_BITRATE_BPS: u64 = 64_000;
const MAX_BITRATE_BPS: u64 = 192_000;

fn err(msg: impl Into<String>) -> EditError {
    EditError::Ffmpeg(msg.into())
}

fn ff_err(what: &str, code: c_int) -> EditError {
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

/// `libopus` encoder for one audio track (48 kHz stereo, `flt`).
pub(crate) struct OpusEncoder {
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
unsafe impl Send for OpusEncoder {}

impl OpusEncoder {
    /// Opens an Opus encoder for track `track` at `bitrate_bps`, brought
    /// within 64 and 192 kb/s. Sample 0 of the track is at `start_us` (µs).
    pub(crate) fn new(track: u8, bitrate_bps: u64, start_us: i64) -> Result<Self, EditError> {
        if bitrate_bps == 0 {
            return Err(EditError::Invalid(
                "invalid Opus bitrate: must not be 0".into(),
            ));
        }
        let bit_rate = bitrate_bps.clamp(MIN_BITRATE_BPS, MAX_BITRATE_BPS) as i64;
        clipper_core::init()?;

        // SAFETY: every FFmpeg object is checked for null / error before use
        // and owned by an RAII wrapper, so early returns free everything.
        unsafe {
            let encoder = ffi::avcodec_find_encoder_by_name(c"libopus".as_ptr());
            if encoder.is_null() {
                return Err(err("encoder libopus not found in this FFmpeg build"));
            }
            let codec = CodecContext(ffi::avcodec_alloc_context3(encoder));
            let ctx = codec.0;
            if ctx.is_null() {
                return Err(err("avcodec_alloc_context3 failed"));
            }
            (*ctx).sample_fmt = ffi::AVSampleFormat::AV_SAMPLE_FMT_FLT;
            (*ctx).sample_rate = SAMPLE_RATE as c_int;
            ffi::av_channel_layout_default(&mut (*ctx).ch_layout, CHANNELS as c_int);
            (*ctx).bit_rate = bit_rate;
            (*ctx).time_base = SAMPLES;
            // The `OpusHead` out of band (extradata): libopus always writes
            // it, the flag says so to whoever reads the context.
            (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
            let (key, value) = (c"application", c"audio");
            let ret = ffi::av_opt_set((*ctx).priv_data, key.as_ptr(), value.as_ptr(), 0);
            if ret < 0 {
                return Err(ff_err("libopus option application=audio", ret));
            }
            let ret = ffi::avcodec_open2(ctx, encoder, ptr::null_mut());
            if ret < 0 {
                return Err(ff_err("opening libopus", ret));
            }
            let frame_size = usize::try_from((*ctx).frame_size)
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| err("libopus encoder reports no frame size"))?;
            let small_last_frame =
                (*encoder).capabilities & ffi::AV_CODEC_CAP_SMALL_LAST_FRAME as c_int != 0;

            // With `initial_padding` (the pre-skip) and the extradata.
            let mut params = codec::Parameters::new();
            let ret = ffi::avcodec_parameters_from_context(params.as_mut_ptr(), ctx);
            if ret < 0 {
                return Err(ff_err("avcodec_parameters_from_context", ret));
            }

            Ok(OpusEncoder {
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
    pub(crate) fn push(&mut self, interleaved: &[f32]) -> Result<Vec<AudioPacket>, EditError> {
        if !interleaved.len().is_multiple_of(CHANNELS) {
            return Err(EditError::Invalid(format!(
                "{} samples is not a whole number of stereo frames",
                interleaved.len()
            )));
        }
        if self.flushed {
            return Err(EditError::Invalid("Opus encoder already flushed".into()));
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
    pub(crate) fn flush(&mut self) -> Result<Vec<AudioPacket>, EditError> {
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
    pub(crate) fn stream_params(&self, title: &str, default: bool) -> StreamParams {
        StreamParams {
            kind: StreamKind::Audio(self.track),
            parameters: self.params.clone(),
            title: Some(title.to_owned()),
            default,
        }
    }

    /// Sends one frame (`interleaved.len() / CHANNELS` samples, at most
    /// `frame_size`), then drains the encoder into `out`.
    fn send(&mut self, interleaved: &[f32], out: &mut Vec<AudioPacket>) -> Result<(), EditError> {
        let samples = interleaved.len() / CHANNELS;
        let nb_samples = c_int::try_from(samples).map_err(|_| err("audio frame too large"))?;
        let mut frame = frame::Audio::empty();
        // SAFETY: `frame` is a valid empty AVFrame. After
        // `av_frame_get_buffer` with format `flt` (packed) and two channels,
        // `data[0]` points to a writable plane of at least
        // `nb_samples × CHANNELS` f32 (the frame is new, so not shared).
        unsafe {
            let f = frame.as_mut_ptr();
            (*f).format = ffi::AVSampleFormat::AV_SAMPLE_FMT_FLT as c_int;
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
            std::slice::from_raw_parts_mut((*f).data[0].cast::<f32>(), samples * CHANNELS)
                .copy_from_slice(&interleaved[..samples * CHANNELS]);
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
    fn drain(&mut self, out: &mut Vec<AudioPacket>) -> Result<(), EditError> {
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
                .ok_or_else(|| err("libopus encoder produced a packet without pts"))?;
            // The last packet is as long as the samples it really holds.
            let samples = if pkt.duration() > 0 {
                pkt.duration()
            } else {
                self.frame_size as i64
            };
            // Both ends converted from samples: no cumulative rounding drift.
            let pts_us = self.to_us(pts);
            out.push(AudioPacket {
                packet: EncodedPacket {
                    stream: StreamKind::Audio(self.track),
                    data: pkt.data().unwrap_or_default().to_vec().into(),
                    pts: pts_us,
                    dts: pts_us,
                    duration: self.to_us(pts + samples) - pts_us,
                    keyframe: true,
                },
                end_padding: end_padding(&pkt),
            });
        }
    }
}

/// Size of an `AV_PKT_DATA_SKIP_SAMPLES` side data: the samples to skip at
/// the start (`u32`, little endian), those to drop at the end (the same),
/// and one byte each for why.
const SKIP_SAMPLES_LEN: usize = 10;

/// The samples at the end of `packet` that are padding, as the encoder says
/// (`AV_PKT_DATA_SKIP_SAMPLES`): libopus only codes whole frames, fills the
/// last one with silence and declares that silence here. 0 when it says
/// nothing.
fn end_padding(packet: &Packet) -> u32 {
    let mut size = 0;
    // SAFETY: `packet` is a valid packet; the side data returned, if any,
    // holds `size` bytes and lives as long as the packet.
    unsafe {
        let data = ffi::av_packet_get_side_data(
            packet.as_ptr(),
            ffi::AVPacketSideDataType::AV_PKT_DATA_SKIP_SAMPLES,
            &mut size,
        );
        if data.is_null() || size < SKIP_SAMPLES_LEN {
            return 0;
        }
        let bytes = std::slice::from_raw_parts(data, SKIP_SAMPLES_LEN);
        u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
    }
}

/// Declares on `packet` that the last `samples` samples it decodes to are
/// padding (`AV_PKT_DATA_SKIP_SAMPLES`): the Matroska muxer writes it as the
/// `DiscardPadding` of the block, and players drop them. Nothing for 0.
///
/// Not tied to a container: the side data goes to whatever muxer writes
/// the packet, and one that has no use for it leaves it out.
pub(crate) fn set_end_padding(packet: &mut Packet, samples: u32) -> Result<(), EditError> {
    if samples == 0 {
        return Ok(());
    }
    // SAFETY: `packet` is a valid packet; the side data it allocates holds
    // `SKIP_SAMPLES_LEN` writable bytes, owned by the packet.
    unsafe {
        let data = ffi::av_packet_new_side_data(
            packet.as_mut_ptr(),
            ffi::AVPacketSideDataType::AV_PKT_DATA_SKIP_SAMPLES,
            SKIP_SAMPLES_LEN,
        );
        if data.is_null() {
            return Err(err("av_packet_new_side_data failed"));
        }
        let bytes = std::slice::from_raw_parts_mut(data, SKIP_SAMPLES_LEN);
        bytes.fill(0);
        bytes[4..8].copy_from_slice(&samples.to_le_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One Opus frame (960 samples) in µs.
    const FRAME_US: i64 = 20_000;

    #[test]
    fn opus_encodes_a_second_of_silence() {
        let mut encoder = OpusEncoder::new(2, 160_000, 0).unwrap();
        // SAFETY: the context is open while `encoder` lives.
        let (time_base, frame_size) =
            unsafe { ((*encoder.codec.0).time_base, (*encoder.codec.0).frame_size) };
        assert_eq!((time_base.num, time_base.den), (1, 48_000));
        assert_eq!(frame_size, 960);

        // 48 000 stereo samples, in chunks that are not whole frames.
        let silence = vec![0.0f32; SAMPLE_RATE as usize * CHANNELS];
        let mut packets = Vec::new();
        for chunk in silence.chunks(1_000 * CHANNELS) {
            packets.extend(encoder.push(chunk).unwrap());
        }
        packets.extend(encoder.flush().unwrap());
        assert!(encoder.flush().unwrap().is_empty());
        assert!(encoder.push(&[0.0; 2]).is_err());
        // 48 312 samples with the pre-skip: 50 frames and 312 samples of a
        // last one, whose 648 others are padding.
        let padding: Vec<u32> = packets.iter().map(|p| p.end_padding).collect();
        let packets: Vec<EncodedPacket> = packets.into_iter().map(|p| p.packet).collect();

        // 50 frames, and one more for the delay of the encoder.
        assert!(
            (50..=52).contains(&packets.len()),
            "{} packets",
            packets.len()
        );
        for packet in &packets {
            assert_eq!(packet.stream, StreamKind::Audio(2));
            assert!(packet.keyframe);
            assert_eq!(packet.dts, packet.pts);
            assert!(!packet.data.is_empty());
            assert!(packet.duration > 0);
        }
        // The first packet starts before 0 by the pre-skip, the packets
        // follow each other every 20 ms, and the sound ends at 1 s.
        let first = packets[0].pts;
        assert!((-FRAME_US..=0).contains(&first), "first pts {first}");
        for pair in packets.windows(2) {
            assert_eq!(pair[1].pts - pair[0].pts, FRAME_US);
        }
        let last = packets.last().unwrap();
        assert_eq!(last.pts + last.duration, 1_000_000);

        // What a WebM needs of the stream: 48 kHz stereo Opus, its
        // `OpusHead` and its pre-skip.
        let params = encoder.stream_params("Mix", true);
        assert_eq!(params.kind, StreamKind::Audio(2));
        assert_eq!(params.title.as_deref(), Some("Mix"));
        assert!(params.default);
        // SAFETY: `parameters` owns a valid AVCodecParameters, whose
        // extradata holds `extradata_size` bytes.
        let (par, head) = unsafe {
            let par = &*params.parameters.as_ptr();
            let head = std::slice::from_raw_parts(par.extradata, par.extradata_size as usize);
            (par, head)
        };
        assert_eq!(par.codec_id, ffi::AVCodecID::AV_CODEC_ID_OPUS);
        assert_eq!(par.sample_rate, 48_000);
        assert_eq!(par.ch_layout.nb_channels, CHANNELS as i32);
        assert!(head.starts_with(b"OpusHead"), "{head:?}");
        assert!(par.initial_padding > 0);
        assert_eq!(
            i64::from(par.initial_padding) * 1_000_000 / 48_000,
            -first,
            "pre-skip {}",
            par.initial_padding
        );
        // The pre-skip of the `OpusHead` (bytes 10 and 11, little endian).
        assert_eq!(
            i32::from(u16::from_le_bytes([head[10], head[11]])),
            par.initial_padding
        );
        // The silence that fills the last frame is declared, on it alone.
        let held = (par.initial_padding as usize + SAMPLE_RATE as usize) % 960;
        let (last, others) = padding.split_last().unwrap();
        assert!(others.iter().all(|&p| p == 0), "{padding:?}");
        assert_eq!(*last as usize, (960 - held) % 960, "{padding:?}");
    }

    /// The pre-skip of a new encoder, in samples.
    fn pre_skip() -> usize {
        let encoder = OpusEncoder::new(0, 128_000, 0).unwrap();
        // SAFETY: the context is open while `encoder` lives.
        let padding = unsafe { (*encoder.codec.0).initial_padding };
        usize::try_from(padding).unwrap()
    }

    /// Whatever the length of the track, a decoder that drops the pre-skip
    /// at the start and the padding declared at the end gives the samples
    /// pushed, to the sample.
    #[test]
    fn the_padding_of_the_last_frame_is_declared() {
        let pre_skip = pre_skip();
        assert!(pre_skip < 960, "pre-skip {pre_skip}");
        // The last: the pre-skip and the samples fill whole frames.
        for samples in [1, 959, 960, 48_100, 211_200, 960 * 10 - pre_skip] {
            let mut encoder = OpusEncoder::new(0, 128_000, 0).unwrap();
            let sound = vec![0.0f32; samples * CHANNELS];
            let mut packets = Vec::new();
            for chunk in sound.chunks(4_800 * CHANNELS) {
                packets.extend(encoder.push(chunk).unwrap());
            }
            packets.extend(encoder.flush().unwrap());

            let decoded = packets.len() * 960;
            let padding: usize = packets.iter().map(|p| p.end_padding as usize).sum();
            assert_eq!(
                decoded - pre_skip - padding,
                samples,
                "{samples} samples: {} packets, {padding} of padding",
                packets.len()
            );
            // Only the last packet is padded, and never whole.
            let (last, others) = packets.split_last().unwrap();
            assert!(others.iter().all(|p| p.end_padding == 0), "{samples}");
            assert!(last.end_padding < 960, "{samples}: {}", last.end_padding);
            assert_eq!(
                last.end_padding as usize,
                (960 - (pre_skip + samples) % 960) % 960,
                "{samples} samples"
            );
            // And the times say the same: the sound ends where it ends.
            let end_us = (samples as i64 * 1_000_000 + 24_000) / 48_000;
            assert_eq!(last.packet.pts + last.packet.duration, end_us, "{samples}");
        }
    }

    #[test]
    fn the_bitrate_is_kept_within_64_and_192_kbps() {
        for (asked, given) in [
            (32_000, 64_000),
            (128_000, 128_000),
            (320_000, 192_000),
            (u64::MAX, 192_000),
        ] {
            let encoder = OpusEncoder::new(0, asked, 0).unwrap();
            // SAFETY: the context is open while `encoder` lives.
            let bit_rate = unsafe { (*encoder.codec.0).bit_rate };
            assert_eq!(bit_rate, given, "asked {asked}");
        }
        assert!(matches!(
            OpusEncoder::new(0, 0, 0),
            Err(EditError::Invalid(_))
        ));
    }
}
