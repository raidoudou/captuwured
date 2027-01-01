//! The encoder of the graphics card fed with NV12 frames in system memory:
//! the encoder of the precise export and of the preview copy. And the software
//! `gif` encoder of an animated GIF ([`GifEncoder`]).
//!
//! Unlike the recorder's `clipper_core::encode::hw::HwEncoder` (BGRA D3D11
//! textures of the capture device), nothing here is tied to a D3D11 device of
//! ours: the encoder creates its own and uploads each frame. The options are
//! those of the recording ([`Backend::options`], peak at 1.5 times the bitrate,
//! no B-frames), at the best quality whatever its speed, with one key frame per
//! second.

use std::ffi::{CString, c_int};
use std::ptr;

use clipper_core::encode::hw::{Labels, complete, mf};
use clipper_core::encode::{Backend, first_that_works, memory_backends};
use clipper_core::settings::Codec;
use ffmpeg_next::format::Pixel;
use ffmpeg_next::packet::Mut as _;
use ffmpeg_next::{Packet, Rational, codec, ffi, frame};

use crate::EditError;

fn invalid(msg: impl Into<String>) -> EditError {
    EditError::Invalid(msg.into())
}

fn ff_err(what: &str, code: c_int) -> EditError {
    EditError::Ffmpeg(format!("{what}: {}", ffmpeg_next::Error::from(code)))
}

/// Owned `AVCodecContext`.
struct CodecContext(*mut ffi::AVCodecContext);

impl Drop for CodecContext {
    fn drop(&mut self) {
        // SAFETY: we own this context; `avcodec_free_context` accepts null.
        unsafe { ffi::avcodec_free_context(&mut self.0) };
    }
}

/// Encoder parameters derived from checked arguments.
#[derive(Debug, PartialEq, Eq)]
struct Config {
    width: c_int,
    height: c_int,
    fps: Rational,
    bit_rate: i64,
    max_rate: i64,
    gop: c_int,
}

impl Config {
    fn new(width: u32, height: u32, fps: Rational, bitrate_bps: u64) -> Result<Config, EditError> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err(invalid(format!(
                "invalid frame size {width}x{height}: width and height must be even and non-zero"
            )));
        }
        let Rational(num, den) = fps;
        if num <= 0 || den <= 0 {
            return Err(invalid(format!("invalid frame rate {num}/{den}")));
        }
        if bitrate_bps == 0 {
            return Err(invalid("invalid bitrate 0"));
        }
        let out_of_range = |what: &str| invalid(format!("{what} out of range"));
        let bit_rate = i64::try_from(bitrate_bps).map_err(|_| out_of_range("bitrate"))?;
        Ok(Config {
            width: c_int::try_from(width).map_err(|_| out_of_range("width"))?,
            height: c_int::try_from(height).map_err(|_| out_of_range("height"))?,
            fps,
            bit_rate,
            max_rate: bit_rate
                .checked_add(bit_rate / 2)
                .ok_or_else(|| out_of_range("bitrate"))?,
            // One key frame per second: the frame rate, rounded to the nearest.
            gop: c_int::try_from((i64::from(num) + i64::from(den) / 2) / i64::from(den))
                .map_err(|_| out_of_range("frame rate"))?
                .max(1),
        })
    }
}

/// Black pictures an encoder is tried on: more than any keeps before its
/// first packet.
const TRIED_FRAMES: i64 = 8;

/// The hardware encoder of this PC taking NV12 frames in system memory, with
/// timestamps counted in frames (time base `1/fps`).
pub struct MemoryEncoder {
    codec: CodecContext,
    labels: Option<Labels>,
    params: codec::Parameters,
    width: u32,
    height: u32,
    time_base: Rational,
}

// SAFETY: the codec context is only touched through `&mut self` and is not
// tied to the thread that created it (the encoder's own device and session
// live inside the context). `params` is a standalone `AVCodecParameters`.
unsafe impl Send for MemoryEncoder {}

impl MemoryEncoder {
    /// Opens the encoder of `codec` for NV12 frames of exactly
    /// `width`x`height` (both even, else [`EditError::Invalid`]) at `fps`.
    pub fn new(
        codec: Codec,
        width: u32,
        height: u32,
        fps: Rational,
        bitrate_bps: u64,
    ) -> Result<Self, EditError> {
        // Refused whatever the encoder.
        Config::new(width, height, fps, bitrate_bps)?;
        let none = || EditError::Ffmpeg("no encoder for this graphics card".into());
        first_that_works(&memory_backends(), none, |backend| {
            // An encoder may open and then refuse the pictures: but for AMF,
            // each is tried first.
            let opened = if backend == Backend::Amf {
                Self::open(backend, codec, width, height, fps, bitrate_bps)
            } else {
                Self::open_tried(backend, codec, width, height, fps, bitrate_bps)
            };
            if let Err(e) = &opened {
                tracing::warn!("encoder {} not used: {e}", backend.encoder_name(codec));
            }
            opened
        })
    }

    /// As [`open`](Self::open), after a try on a few black pictures, which
    /// also gives the parameter sets when the encoder keeps them for its
    /// packets.
    fn open_tried(
        backend: Backend,
        codec: Codec,
        width: u32,
        height: u32,
        fps: Rational,
        bitrate_bps: u64,
    ) -> Result<Self, EditError> {
        let mut tried = Self::open(backend, codec, width, height, fps, bitrate_bps)?;
        let mut packets = Vec::new();
        for pts in 0..TRIED_FRAMES {
            let mut black = frame::Video::new(Pixel::NV12, width, height);
            black.data_mut(0).fill(16);
            black.data_mut(1).fill(128);
            black.set_pts(Some(pts));
            packets.extend(tried.encode(&black)?);
        }
        packets.extend(tried.flush()?);
        let first = packets
            .first()
            .filter(|packet| packet.is_key())
            .ok_or_else(|| EditError::Ffmpeg("the encoder gave no picture back".into()))?;
        drop(tried);
        let mut encoder = Self::open(backend, codec, width, height, fps, bitrate_bps)?;
        if backend == Backend::MediaFoundation {
            complete(&mut encoder.params, first)
                .map_err(|e| EditError::Ffmpeg(format!("parameter sets not found: {e}")))?;
        }
        Ok(encoder)
    }

    fn open(
        backend: Backend,
        codec: Codec,
        width: u32,
        height: u32,
        fps: Rational,
        bitrate_bps: u64,
    ) -> Result<Self, EditError> {
        let cfg = Config::new(width, height, fps, bitrate_bps)?;
        clipper_core::init()?;
        if backend == Backend::MediaFoundation {
            mf::prepare();
        }
        let time_base = fps.invert();
        let name = backend.encoder_name(codec);
        let c_name = CString::new(name).map_err(|_| invalid(format!("invalid name {name:?}")))?;

        // SAFETY: every FFmpeg object is checked for null / error before use;
        // the codec context is owned by an RAII wrapper, so early returns free it.
        unsafe {
            let encoder = ffi::avcodec_find_encoder_by_name(c_name.as_ptr());
            if encoder.is_null() {
                return Err(EditError::Ffmpeg(format!(
                    "encoder {name} not found in this FFmpeg build"
                )));
            }
            let context = CodecContext(ffi::avcodec_alloc_context3(encoder));
            let ctx = context.0;
            if ctx.is_null() {
                return Err(EditError::Ffmpeg("avcodec_alloc_context3 failed".into()));
            }
            (*ctx).width = cfg.width;
            (*ctx).height = cfg.height;
            (*ctx).pix_fmt = ffi::AVPixelFormat::AV_PIX_FMT_NV12;
            (*ctx).time_base = time_base.into();
            (*ctx).framerate = cfg.fps.into();
            (*ctx).bit_rate = cfg.bit_rate;
            (*ctx).rc_max_rate = cfg.max_rate;
            (*ctx).gop_size = cfg.gop;
            // `bf=0`: packets leave in display order. The AV1 of AMF has none.
            if (backend, codec) != (Backend::Amf, Codec::Av1) {
                (*ctx).max_b_frames = 0;
            }
            if backend == Backend::MediaFoundation && codec == Codec::H264 {
                (*ctx).profile = ffi::AV_PROFILE_H264_HIGH; // Baseline otherwise
            }
            // What the recorder writes in its clips, and what players assume.
            (*ctx).color_range = ffi::AVColorRange::AVCOL_RANGE_MPEG;
            (*ctx).colorspace = ffi::AVColorSpace::AVCOL_SPC_BT709;
            (*ctx).color_primaries = ffi::AVColorPrimaries::AVCOL_PRI_BT709;
            (*ctx).color_trc = ffi::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
            // MP4 needs the parameter sets out of band (extradata).
            (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
            for (key, value) in backend.options() {
                let ret = ffi::av_opt_set((*ctx).priv_data, key.as_ptr(), value.as_ptr(), 0);
                if ret < 0 {
                    return Err(ff_err(&format!("{name} option {key:?}={value:?}"), ret));
                }
            }
            let ret = ffi::avcodec_open2(ctx, encoder, ptr::null_mut());
            if ret < 0 {
                if backend == Backend::MediaFoundation {
                    mf::failed();
                }
                return Err(ff_err(&format!("opening {name}"), ret));
            }

            let mut params = codec::Parameters::new();
            let ret = ffi::avcodec_parameters_from_context(params.as_mut_ptr(), ctx);
            if ret < 0 {
                return Err(ff_err("avcodec_parameters_from_context", ret));
            }

            let labels = (backend == Backend::MediaFoundation)
                .then(|| Labels::new(codec, &mut params))
                .transpose()
                .map_err(|e| EditError::Ffmpeg(format!("colour labels: {e}")))?;

            Ok(MemoryEncoder {
                codec: context,
                labels,
                params,
                width,
                height,
                time_base,
            })
        }
    }

    /// Encodes one NV12 frame of the encoder's size, whose pts counts frames
    /// (time base [`Self::time_base`]). Returns the packets ready so far,
    /// timestamps in the same time base.
    pub fn encode(&mut self, frame: &frame::Video) -> Result<Vec<Packet>, EditError> {
        if frame.format() != Pixel::NV12 {
            return Err(invalid(format!(
                "frame format {:?} is not NV12",
                frame.format()
            )));
        }
        if (frame.width(), frame.height()) != (self.width, self.height) {
            return Err(invalid(format!(
                "frame is {}x{}, encoder expects {}x{}",
                frame.width(),
                frame.height(),
                self.width,
                self.height
            )));
        }
        if frame.pts().is_none() {
            return Err(invalid("frame without pts"));
        }
        let packets = self.codec.encode(frame)?;
        self.labelled(packets)
    }

    /// Ends the stream and returns the packets still inside the encoder.
    pub fn flush(&mut self) -> Result<Vec<Packet>, EditError> {
        let packets = self.codec.flush()?;
        self.labelled(packets)
    }

    fn labelled(&mut self, mut packets: Vec<Packet>) -> Result<Vec<Packet>, EditError> {
        if let Some(labels) = &mut self.labels {
            for packet in &mut packets {
                labels
                    .write(packet)
                    .map_err(|e| EditError::Ffmpeg(format!("colour labels: {e}")))?;
            }
        }
        Ok(packets)
    }

    /// Parameters of the encoded stream (extradata included), for a muxer.
    pub fn parameters(&self) -> codec::Parameters {
        self.params.clone()
    }

    /// Time base of the packets: one frame (`fps` inverted).
    pub fn time_base(&self) -> Rational {
        self.time_base
    }
}

impl CodecContext {
    /// Gives `frame`, of the format and size the (open) encoder was opened
    /// for, to the encoder. Returns the packets ready so far.
    fn encode(&mut self, frame: &frame::Video) -> Result<Vec<Packet>, EditError> {
        let mut out = Vec::new();
        // SAFETY: the codec context is open and `frame` is a valid frame of
        // the format and size it was opened for; the encoder does not keep
        // the pointer (it takes its own reference or copy of the data).
        unsafe {
            let mut ret = ffi::avcodec_send_frame(self.0, frame.as_ptr());
            if ret == ffi::AVERROR(ffi::EAGAIN) {
                // Output must be read before the encoder takes more input.
                self.drain(&mut out)?;
                ret = ffi::avcodec_send_frame(self.0, frame.as_ptr());
            }
            if ret < 0 {
                return Err(ff_err("avcodec_send_frame", ret));
            }
        }
        self.drain(&mut out)?;
        Ok(out)
    }

    /// Ends the stream and returns the packets still inside the encoder.
    fn flush(&mut self) -> Result<Vec<Packet>, EditError> {
        // SAFETY: a null frame signals end of stream to an open encoder.
        let ret = unsafe { ffi::avcodec_send_frame(self.0, ptr::null()) };
        // AVERROR_EOF: already flushed; draining then just reports the end.
        if ret < 0 && ret != ffi::AVERROR_EOF {
            return Err(ff_err("avcodec_send_frame (flush)", ret));
        }
        let mut out = Vec::new();
        self.drain(&mut out)?;
        Ok(out)
    }

    /// Receives every packet currently available.
    fn drain(&mut self, out: &mut Vec<Packet>) -> Result<(), EditError> {
        loop {
            let mut pkt = Packet::empty();
            // SAFETY: the codec context is open and `pkt` is a valid packet.
            let ret = unsafe { ffi::avcodec_receive_packet(self.0, pkt.as_mut_ptr()) };
            if ret == ffi::AVERROR(ffi::EAGAIN) || ret == ffi::AVERROR_EOF {
                return Ok(());
            }
            if ret < 0 {
                return Err(ff_err("avcodec_receive_packet", ret));
            }
            if pkt.pts().is_none() {
                return Err(EditError::Ffmpeg(
                    "encoder produced a packet without pts".into(),
                ));
            }
            if pkt.dts().is_none() {
                pkt.set_dts(pkt.pts());
            }
            if pkt.duration() <= 0 {
                pkt.set_duration(1); // one frame
            }
            out.push(pkt);
        }
    }
}

/// The `gif` encoder of FFmpeg (software, on the caller's thread) taking
/// `pal8` frames, each with its palette, with timestamps counted in frames
/// (time base `1/fps`): the encoder of an animated GIF.
pub(crate) struct GifEncoder {
    codec: CodecContext,
    params: codec::Parameters,
    width: u32,
    height: u32,
    time_base: Rational,
}

impl GifEncoder {
    /// Opens the encoder for `pal8` frames of exactly `width`x`height` at
    /// `fps`.
    pub(crate) fn new(width: u32, height: u32, fps: Rational) -> Result<Self, EditError> {
        let size = |n: u32| {
            c_int::try_from(n)
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| invalid(format!("invalid frame size {width}x{height}")))
        };
        let (w, h) = (size(width)?, size(height)?);
        let Rational(num, den) = fps;
        if num <= 0 || den <= 0 {
            return Err(invalid(format!("invalid frame rate {num}/{den}")));
        }
        clipper_core::init()?;
        let time_base = fps.invert();

        // SAFETY: every FFmpeg object is checked for null / error before use;
        // the codec context is owned by an RAII wrapper, so early returns free it.
        unsafe {
            let encoder = ffi::avcodec_find_encoder(ffi::AVCodecID::AV_CODEC_ID_GIF);
            if encoder.is_null() {
                return Err(EditError::Ffmpeg(
                    "encoder gif not found in this FFmpeg build".into(),
                ));
            }
            let context = CodecContext(ffi::avcodec_alloc_context3(encoder));
            let ctx = context.0;
            if ctx.is_null() {
                return Err(EditError::Ffmpeg("avcodec_alloc_context3 failed".into()));
            }
            (*ctx).width = w;
            (*ctx).height = h;
            (*ctx).pix_fmt = ffi::AVPixelFormat::AV_PIX_FMT_PAL8;
            (*ctx).time_base = time_base.into();
            (*ctx).framerate = fps.into();
            // No thread of FFmpeg's own: the caller chose this one.
            (*ctx).thread_count = 1;
            let ret = ffi::avcodec_open2(ctx, encoder, ptr::null_mut());
            if ret < 0 {
                return Err(ff_err("opening gif", ret));
            }

            let mut params = codec::Parameters::new();
            let ret = ffi::avcodec_parameters_from_context(params.as_mut_ptr(), ctx);
            if ret < 0 {
                return Err(ff_err("avcodec_parameters_from_context", ret));
            }

            Ok(GifEncoder {
                codec: context,
                params,
                width,
                height,
                time_base,
            })
        }
    }

    /// Encodes one `pal8` frame of the encoder's size, whose pts counts
    /// frames (time base [`Self::time_base`]). Returns the packets ready so
    /// far, timestamps in the same time base.
    pub(crate) fn encode(&mut self, frame: &frame::Video) -> Result<Vec<Packet>, EditError> {
        if frame.format() != Pixel::PAL8 {
            return Err(invalid(format!(
                "frame format {:?} is not PAL8",
                frame.format()
            )));
        }
        if (frame.width(), frame.height()) != (self.width, self.height) {
            return Err(invalid(format!(
                "frame is {}x{}, encoder expects {}x{}",
                frame.width(),
                frame.height(),
                self.width,
                self.height
            )));
        }
        if frame.pts().is_none() {
            return Err(invalid("frame without pts"));
        }
        self.codec.encode(frame)
    }

    /// Ends the stream and returns the packets still inside the encoder.
    pub(crate) fn flush(&mut self) -> Result<Vec<Packet>, EditError> {
        self.codec.flush()
    }

    /// Parameters of the encoded stream, for a muxer.
    pub(crate) fn parameters(&self) -> codec::Parameters {
        self.params.clone()
    }

    /// Time base of the packets: one frame (`fps` inverted).
    pub(crate) fn time_base(&self) -> Rational {
        self.time_base
    }
}

#[cfg(test)]
mod tests {
    use ffmpeg_next::format::Pixel;

    use super::*;

    /// A uniform NV12 frame: luma `gray`, neutral chroma.
    fn gray_frame(width: u32, height: u32, gray: u8, pts: i64) -> frame::Video {
        let mut f = frame::Video::new(Pixel::NV12, width, height);
        f.data_mut(0).fill(gray);
        f.data_mut(1).fill(128);
        f.set_pts(Some(pts));
        f
    }

    #[test]
    fn odd_sizes_are_refused() {
        for (w, h) in [(1081, 1920), (1080, 1921), (0, 1920), (1080, 0)] {
            match MemoryEncoder::new(Codec::H264, w, h, Rational(60, 1), 10_000_000) {
                Err(EditError::Invalid(_)) => {}
                Err(e) => panic!("{w}x{h}: {e:?}"),
                Ok(_) => panic!("{w}x{h}: accepted"),
            }
        }
    }

    #[test]
    fn a_zero_rate_is_refused() {
        for (fps, bitrate) in [
            (Rational(0, 1), 10_000_000),
            (Rational(60, 0), 10_000_000),
            (Rational(-60, 1), 10_000_000),
            (Rational(60, 1), 0),
            (Rational(60, 1), u64::MAX),
        ] {
            match MemoryEncoder::new(Codec::H264, 1080, 1920, fps, bitrate) {
                Err(EditError::Invalid(_)) => {}
                Err(e) => panic!("{fps:?} {bitrate}: {e:?}"),
                Ok(_) => panic!("{fps:?} {bitrate}: accepted"),
            }
        }
    }

    #[test]
    #[ignore = "needs AMD GPU"]
    fn encodes_two_seconds_of_nv12() {
        let fps = Rational(60, 1);
        two_seconds(MemoryEncoder::new(Codec::H264, 1080, 1920, fps, 10_000_000).unwrap());
    }

    /// The encoder of the cards that are neither AMD's nor NVIDIA's, which
    /// every card with a driver has.
    #[test]
    #[ignore = "needs a GPU"]
    fn encodes_two_seconds_of_nv12_with_media_foundation() {
        let (backend, fps) = (Backend::MediaFoundation, Rational(60, 1));
        two_seconds(
            MemoryEncoder::open_tried(backend, Codec::H264, 1080, 1920, fps, 10_000_000).unwrap(),
        );
    }

    fn two_seconds(mut enc: MemoryEncoder) {
        assert_eq!(enc.time_base(), Rational(1, 60));

        let mut packets = Vec::new();
        for i in 0..120i64 {
            let frame = gray_frame(1080, 1920, 16 + (i % 200) as u8, i);
            packets.extend(enc.encode(&frame).unwrap());
        }
        packets.extend(enc.flush().unwrap());

        assert!(packets.len() >= 100, "{} packets", packets.len());
        assert!(packets[0].is_key());
        let keys: Vec<usize> = (0..packets.len())
            .filter(|&i| packets[i].is_key())
            .collect();
        assert_eq!(keys.len(), 2, "{keys:?}");
        assert_eq!(keys[0], 0);
        assert!((59..=61).contains(&keys[1]), "{keys:?}");
        // Timestamps in 1/fps, in order, without B-frames.
        let pts: Vec<i64> = packets.iter().map(|p| p.pts().unwrap()).collect();
        assert_eq!(pts, (0..packets.len() as i64).collect::<Vec<_>>());
        assert!(packets.iter().all(|p| p.dts() == p.pts()));
        assert!(packets.iter().all(|p| p.duration() == 1));

        // A frame of another size or format is refused, the encoder goes on.
        let wrong = gray_frame(1920, 1080, 16, 120);
        assert!(matches!(enc.encode(&wrong), Err(EditError::Invalid(_))));
        let wrong = frame::Video::new(Pixel::YUV420P, 1080, 1920);
        assert!(matches!(enc.encode(&wrong), Err(EditError::Invalid(_))));

        let params = enc.parameters();
        assert_eq!(params.id(), codec::Id::H264);
        // SAFETY: `params` owns a valid `AVCodecParameters`.
        let (w, h, extradata) = unsafe {
            let p = &*params.as_ptr();
            (p.width, p.height, p.extradata_size)
        };
        assert_eq!((w, h), (1080, 1920));
        // MP4 needs the parameter sets out of band.
        assert!(extradata > 0);
    }

    #[test]
    #[ignore = "needs AMD GPU"]
    fn every_codec_opens_on_memory_frames() {
        for backend in [Backend::Amf, Backend::MediaFoundation] {
            every_codec_opens(backend);
        }
    }

    fn every_codec_opens(backend: Backend) {
        for (codec, id) in [
            (Codec::H264, codec::Id::H264),
            (Codec::Hevc, codec::Id::HEVC),
            (Codec::Av1, codec::Id::AV1),
        ] {
            // 30000/1001 fps: one key frame every 30 frames.
            let mut enc =
                MemoryEncoder::open_tried(backend, codec, 1280, 720, Rational(30_000, 1001), 8_000_000)
                    .unwrap();
            assert_eq!(enc.time_base(), Rational(1001, 30_000), "{codec:?}");
            let mut packets = Vec::new();
            for i in 0..45i64 {
                let frame = gray_frame(1280, 720, 16 + (i * 4) as u8, i);
                packets.extend(enc.encode(&frame).unwrap());
            }
            packets.extend(enc.flush().unwrap());
            assert_eq!(packets.len(), 45, "{codec:?}");
            let keys: Vec<usize> = (0..packets.len())
                .filter(|&i| packets[i].is_key())
                .collect();
            assert_eq!(keys, [0, 30], "{codec:?}");
            assert_eq!(enc.parameters().id(), id);
        }
    }
}
