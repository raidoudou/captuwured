//! AMD AMF hardware encoder fed with D3D11 textures (zero-copy).
//!
//! FFmpeg's D3D11VA hardware context is built around **our** `ID3D11Device`,
//! so the captured texture can be copied GPU-side into a frame of FFmpeg's
//! pool and handed to `*_amf` without ever leaving VRAM.

use std::ffi::{CString, c_int};
use std::ptr;

use bytes::Bytes;
use ffmpeg_next::ffi;
use ffmpeg_next::packet::Mut as _;
use ffmpeg_next::{Packet, codec, frame};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, ID3D11Device,
    ID3D11DeviceContext, ID3D11Multithread, ID3D11Resource, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
};
use windows::core::{IUnknown, Interface};

use super::VideoEncoder;
use crate::CoreError;
use crate::mux::StreamParams;
use crate::replay::{EncodedPacket, StreamKind};
use crate::settings::{Codec, VideoSettings};

/// Time base of the encoder: microseconds, like [`EncodedPacket`].
const MICROS: ffi::AVRational = ffi::AVRational {
    num: 1,
    den: 1_000_000,
};

fn err(msg: impl Into<String>) -> CoreError {
    CoreError::Encoder(msg.into())
}

fn ff_err(what: &str, code: c_int) -> CoreError {
    err(format!("{what}: {}", ffmpeg_next::Error::from(code)))
}

/// Owned `AVBufferRef`.
struct BufferRef(*mut ffi::AVBufferRef);

impl Drop for BufferRef {
    fn drop(&mut self) {
        // SAFETY: we own this reference; `av_buffer_unref` accepts null.
        unsafe { ffi::av_buffer_unref(&mut self.0) };
    }
}

/// Owned `AVCodecContext`.
struct CodecContext(*mut ffi::AVCodecContext);

impl Drop for CodecContext {
    fn drop(&mut self) {
        // SAFETY: we own this context; `avcodec_free_context` accepts null.
        unsafe { ffi::avcodec_free_context(&mut self.0) };
    }
}

/// Encoder parameters derived from validated settings.
#[derive(Debug, PartialEq, Eq)]
struct Config {
    width: c_int,
    height: c_int,
    fps: c_int,
    bit_rate: i64,
    max_rate: i64,
    gop: c_int,
}

impl Config {
    fn new(width: u32, height: u32, s: &VideoSettings) -> Result<Config, CoreError> {
        if width == 0 || height == 0 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err(err(format!(
                "invalid frame size {width}x{height}: width and height must be even and non-zero"
            )));
        }
        if s.fps == 0 {
            return Err(err("invalid settings: fps must not be 0"));
        }
        if s.keyframe_interval_s == 0 {
            return Err(err("invalid settings: keyframe interval must not be 0"));
        }
        if s.bitrate_bps == 0 {
            return Err(err("invalid settings: bitrate must not be 0"));
        }
        let out_of_range = |what: &str| err(format!("invalid settings: {what} out of range"));
        let bit_rate = i64::try_from(s.bitrate_bps).map_err(|_| out_of_range("bitrate"))?;
        Ok(Config {
            width: c_int::try_from(width).map_err(|_| out_of_range("width"))?,
            height: c_int::try_from(height).map_err(|_| out_of_range("height"))?,
            fps: c_int::try_from(s.fps).map_err(|_| out_of_range("fps"))?,
            bit_rate,
            max_rate: bit_rate
                .checked_add(bit_rate / 2)
                .ok_or_else(|| out_of_range("bitrate"))?,
            gop: s
                .fps
                .checked_mul(s.keyframe_interval_s)
                .and_then(|g| c_int::try_from(g).ok())
                .ok_or_else(|| out_of_range("keyframe interval"))?,
        })
    }
}

/// `hevc_amf` / `h264_amf` / `av1_amf` encoder taking BGRA D3D11 textures.
pub struct AmfEncoder {
    // Field order is drop order: the codec context goes first, then the
    // frame pool, then the device context they both reference.
    codec: CodecContext,
    frames: BufferRef,
    _device: BufferRef,
    /// FFmpeg's view of our device (owned by `_device`), for its lock.
    d3d: *mut ffi::AVD3D11VADeviceContext,
    /// COM identity of the device, to reject textures of another device.
    device_identity: IUnknown,
    context: ID3D11DeviceContext,
    params: codec::Parameters,
    width: u32,
    height: u32,
    /// Fallback packet duration when the encoder reports none.
    frame_duration_us: i64,
}

// SAFETY: the FFmpeg contexts are only touched through `&mut self` and are
// not tied to the thread that created them. The immediate context is shared
// with other threads (capture): `new` turns on D3D11 multithread protection
// (`ID3D11Multithread`), which serializes every call on it; FFmpeg's device
// lock taken around our copy only orders us with FFmpeg's own users of the
// device. `params` is a standalone `AVCodecParameters` (no shared owner).
unsafe impl Send for AmfEncoder {}

impl AmfEncoder {
    /// Opens the AMF encoder for `settings.codec` on `device`, for frames of
    /// exactly `width`x`height` (both even).
    pub fn new(
        device: &ID3D11Device,
        width: u32,
        height: u32,
        settings: &VideoSettings,
    ) -> Result<Self, CoreError> {
        let cfg = Config::new(width, height, settings)?;
        crate::init()?;

        // The immediate context is shared with the capture thread: make sure
        // the device serializes its calls (idempotent; FFmpeg does not do it
        // for a user-supplied device). `Send` relies on this.
        // SAFETY: plain COM calls on live interfaces.
        let context = unsafe { device.GetImmediateContext() }
            .map_err(|e| err(format!("GetImmediateContext: {e}")))?;
        let multithread: ID3D11Multithread = context
            .cast()
            .map_err(|e| err(format!("ID3D11Multithread: {e}")))?;
        // SAFETY: as above.
        let _was_protected = unsafe { multithread.SetMultithreadProtected(true) };
        let device_identity: IUnknown = device
            .cast()
            .map_err(|e| err(format!("device IUnknown: {e}")))?;

        // SAFETY: every FFmpeg object is checked for null / error before use
        // and owned by an RAII wrapper, so early returns free everything.
        unsafe {
            let name = settings.codec.ffmpeg_encoder_name();
            let encoder = ffi::avcodec_find_encoder_by_name(cstring(name)?.as_ptr());
            if encoder.is_null() {
                return Err(err(format!(
                    "encoder {name} not found in this FFmpeg build"
                )));
            }

            // Hardware device context wrapping our device.
            let device_ref = BufferRef(ffi::av_hwdevice_ctx_alloc(
                ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA,
            ));
            if device_ref.0.is_null() {
                return Err(err("av_hwdevice_ctx_alloc failed"));
            }
            let device_ctx = (*device_ref.0).data.cast::<ffi::AVHWDeviceContext>();
            let d3d = (*device_ctx).hwctx.cast::<ffi::AVD3D11VADeviceContext>();
            // FFmpeg takes over this reference and releases it with the context.
            (*d3d).device = device.clone().into_raw().cast();
            let ret = ffi::av_hwdevice_ctx_init(device_ref.0);
            if ret < 0 {
                return Err(ff_err("av_hwdevice_ctx_init", ret));
            }

            // Pool of BGRA frames (one texture per frame, allocated on demand).
            let frames = BufferRef(ffi::av_hwframe_ctx_alloc(device_ref.0));
            if frames.0.is_null() {
                return Err(err("av_hwframe_ctx_alloc failed"));
            }
            let frames_ctx = (*frames.0).data.cast::<ffi::AVHWFramesContext>();
            (*frames_ctx).format = ffi::AVPixelFormat::AV_PIX_FMT_D3D11;
            (*frames_ctx).sw_format = ffi::AVPixelFormat::AV_PIX_FMT_BGRA;
            (*frames_ctx).width = cfg.width;
            (*frames_ctx).height = cfg.height;
            (*frames_ctx).initial_pool_size = 0;
            let frames_hw = (*frames_ctx).hwctx.cast::<ffi::AVD3D11VAFramesContext>();
            (*frames_hw).BindFlags =
                (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32;
            let ret = ffi::av_hwframe_ctx_init(frames.0);
            if ret < 0 {
                return Err(ff_err("av_hwframe_ctx_init", ret));
            }

            let codec = CodecContext(ffi::avcodec_alloc_context3(encoder));
            let ctx = codec.0;
            if ctx.is_null() {
                return Err(err("avcodec_alloc_context3 failed"));
            }
            (*ctx).width = cfg.width;
            (*ctx).height = cfg.height;
            (*ctx).pix_fmt = ffi::AVPixelFormat::AV_PIX_FMT_D3D11;
            (*ctx).time_base = MICROS;
            (*ctx).framerate = ffi::AVRational {
                num: cfg.fps,
                den: 1,
            };
            (*ctx).bit_rate = cfg.bit_rate;
            (*ctx).rc_max_rate = cfg.max_rate;
            (*ctx).gop_size = cfg.gop;
            if matches!(settings.codec, Codec::H264 | Codec::Hevc) {
                (*ctx).max_b_frames = 0; // `bf=0`: no reordering latency
            }
            // RGB input is converted by AMF: tell it (and players) which YUV.
            (*ctx).color_range = ffi::AVColorRange::AVCOL_RANGE_MPEG;
            (*ctx).colorspace = ffi::AVColorSpace::AVCOL_SPC_BT709;
            (*ctx).color_primaries = ffi::AVColorPrimaries::AVCOL_PRI_BT709;
            (*ctx).color_trc = ffi::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
            // MP4 needs the parameter sets out of band (extradata).
            (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
            (*ctx).hw_frames_ctx = ffi::av_buffer_ref(frames.0);
            if (*ctx).hw_frames_ctx.is_null() {
                return Err(err("av_buffer_ref failed"));
            }
            for (key, value) in [
                (c"usage", c"transcoding"),
                (c"quality", c"quality"),
                (c"rc", c"vbr_peak"),
            ] {
                let ret = ffi::av_opt_set((*ctx).priv_data, key.as_ptr(), value.as_ptr(), 0);
                if ret < 0 {
                    return Err(ff_err(&format!("{name} option {key:?}={value:?}"), ret));
                }
            }
            let ret = ffi::avcodec_open2(ctx, encoder, ptr::null_mut());
            if ret < 0 {
                return Err(ff_err(&format!("opening {name}"), ret));
            }

            let mut params = codec::Parameters::new();
            let ret = ffi::avcodec_parameters_from_context(params.as_mut_ptr(), ctx);
            if ret < 0 {
                return Err(ff_err("avcodec_parameters_from_context", ret));
            }

            Ok(AmfEncoder {
                codec,
                frames,
                _device: device_ref,
                d3d,
                device_identity,
                context,
                params,
                width,
                height,
                frame_duration_us: 1_000_000 / i64::from(cfg.fps),
            })
        }
    }

    /// Checks that `texture` is a BGRA texture of the encoder's device and size.
    fn check_texture(&self, texture: &ID3D11Texture2D) -> Result<(), CoreError> {
        // A copy between devices is undefined (it crashes the driver).
        // SAFETY: plain COM call on a live interface.
        let owner = unsafe { texture.GetDevice() }
            .and_then(|d| d.cast::<IUnknown>())
            .map_err(|e| err(format!("texture device: {e}")))?;
        if owner != self.device_identity {
            return Err(err("texture belongs to a different D3D11 device"));
        }
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `desc` is a valid out pointer.
        unsafe { texture.GetDesc(&mut desc) };
        if (desc.Width, desc.Height) != (self.width, self.height) {
            return Err(err(format!(
                "texture is {}x{}, encoder expects {}x{}",
                desc.Width, desc.Height, self.width, self.height
            )));
        }
        let bgra = [
            DXGI_FORMAT_B8G8R8A8_UNORM,
            DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
            DXGI_FORMAT_B8G8R8A8_TYPELESS,
        ];
        if !bgra.contains(&desc.Format) {
            return Err(err(format!("texture format {:?} is not BGRA", desc.Format)));
        }
        if desc.SampleDesc.Count != 1 {
            return Err(err("multisampled textures are not supported"));
        }
        Ok(())
    }

    /// Receives every packet currently available. Returns `true` at end of stream.
    fn drain(&mut self, out: &mut Vec<EncodedPacket>) -> Result<bool, CoreError> {
        let mut pkt = Packet::empty();
        loop {
            // SAFETY: the codec context is open and `pkt` is a valid packet.
            let ret = unsafe { ffi::avcodec_receive_packet(self.codec.0, pkt.as_mut_ptr()) };
            if ret == ffi::AVERROR(ffi::EAGAIN) {
                return Ok(false);
            }
            if ret == ffi::AVERROR_EOF {
                return Ok(true);
            }
            if ret < 0 {
                return Err(ff_err("avcodec_receive_packet", ret));
            }
            let pts = pkt
                .pts()
                .ok_or_else(|| err("encoder produced a packet without pts"))?;
            out.push(EncodedPacket {
                stream: StreamKind::Video,
                data: Bytes::copy_from_slice(pkt.data().unwrap_or_default()),
                pts,
                dts: pkt.dts().unwrap_or(pts),
                duration: if pkt.duration() > 0 {
                    pkt.duration()
                } else {
                    self.frame_duration_us
                },
                keyframe: pkt.is_key(),
            });
        }
    }
}

impl VideoEncoder for AmfEncoder {
    fn encode(
        &mut self,
        texture: &ID3D11Texture2D,
        pts_us: i64,
    ) -> Result<Vec<EncodedPacket>, CoreError> {
        self.check_texture(texture)?;
        let mut frame = frame::Video::empty();
        let mut out = Vec::new();
        // SAFETY: `frame` is a valid empty AVFrame; after
        // `av_hwframe_get_buffer` its `data[0]` is a live `ID3D11Texture2D`
        // of the pool and `data[1]` the array slice, as documented by
        // hwcontext_d3d11va.h. The frame keeps the pool texture alive until
        // the encoder releases it.
        unsafe {
            let f = frame.as_mut_ptr();
            let ret = ffi::av_hwframe_get_buffer(self.frames.0, f, 0);
            if ret < 0 {
                return Err(ff_err("av_hwframe_get_buffer", ret));
            }
            let dst_raw = (*f).data[0].cast::<std::ffi::c_void>();
            let dst = ID3D11Resource::from_raw_borrowed(&dst_raw)
                .ok_or_else(|| err("pool frame has no texture"))?;
            let index = u32::try_from((*f).data[1] as isize)
                .map_err(|_| err("pool frame has an invalid texture index"))?;

            // GPU-side copy, under FFmpeg's device lock (set by hwdevice init).
            let d3d = &*self.d3d;
            if let Some(lock) = d3d.lock {
                lock(d3d.lock_ctx);
            }
            self.context
                .CopySubresourceRegion(dst, index, 0, 0, 0, texture, 0, None);
            if let Some(unlock) = d3d.unlock {
                unlock(d3d.lock_ctx);
            }

            (*f).pts = pts_us;
            let mut ret = ffi::avcodec_send_frame(self.codec.0, f);
            if ret == ffi::AVERROR(ffi::EAGAIN) {
                // Output must be read before the encoder takes more input.
                self.drain(&mut out)?;
                ret = ffi::avcodec_send_frame(self.codec.0, f);
            }
            if ret < 0 {
                return Err(ff_err("avcodec_send_frame", ret));
            }
        }
        self.drain(&mut out)?;
        Ok(out)
    }

    fn flush(&mut self) -> Result<Vec<EncodedPacket>, CoreError> {
        // SAFETY: a null frame signals end of stream to an open encoder.
        let ret = unsafe { ffi::avcodec_send_frame(self.codec.0, ptr::null()) };
        // AVERROR_EOF: already flushed; draining then just reports the end.
        if ret < 0 && ret != ffi::AVERROR_EOF {
            return Err(ff_err("avcodec_send_frame (flush)", ret));
        }
        let mut out = Vec::new();
        self.drain(&mut out)?;
        Ok(out)
    }

    fn stream_params(&self) -> StreamParams {
        StreamParams {
            kind: StreamKind::Video,
            parameters: self.params.clone(),
            title: None,
            default: true,
        }
    }

    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

fn cstring(s: &str) -> Result<CString, CoreError> {
    CString::new(s).map_err(|_| err(format!("invalid name {s:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_from_default_settings() {
        let s = VideoSettings::default_for(3440, 1440);
        assert_eq!(
            Config::new(3440, 1440, &s).unwrap(),
            Config {
                width: 3440,
                height: 1440,
                fps: 60,
                bit_rate: 50_000_000,
                max_rate: 75_000_000,
                gop: 60,
            }
        );
    }

    #[test]
    fn config_rejects_invalid_settings() {
        let good = VideoSettings::default_for(1920, 1080);
        let with = |f: fn(&mut VideoSettings)| {
            let mut s = good.clone();
            f(&mut s);
            s
        };
        let cases = [
            (0, 1080, good.clone()),
            (1920, 0, good.clone()),
            (1921, 1080, good.clone()),
            (1920, 1081, good.clone()),
            (1920, 1080, with(|s| s.fps = 0)),
            (1920, 1080, with(|s| s.keyframe_interval_s = 0)),
            (1920, 1080, with(|s| s.bitrate_bps = 0)),
            (1920, 1080, with(|s| s.bitrate_bps = u64::MAX)),
            (1920, 1080, with(|s| s.keyframe_interval_s = u32::MAX)),
        ];
        for (w, h, s) in cases {
            let e = Config::new(w, h, &s).unwrap_err();
            assert!(matches!(e, CoreError::Encoder(_)), "{w}x{h} {s:?}: {e:?}");
        }
    }
}
