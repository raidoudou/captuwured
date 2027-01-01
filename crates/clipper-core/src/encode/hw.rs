//! A hardware encoder of FFmpeg ([`Backend`]) fed with D3D11 textures.
//!
//! FFmpeg's D3D11VA hardware context is built around **our** `ID3D11Device`,
//! so the captured texture can be copied or converted GPU-side into a frame
//! of FFmpeg's pool and handed to the encoder without ever leaving VRAM.
//! [`Feed::Memory`] is the exception: the picture is read back.

use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_int};
use std::sync::Once;
use std::{ptr, slice};

use bytes::Bytes;
use ffmpeg_next::ffi;
use ffmpeg_next::packet::{Mut as _, Ref as _};
use ffmpeg_next::{Packet, codec, frame};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
    D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Resource,
    ID3D11Texture2D, ID3D11VideoProcessorOutputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
    DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{HRESULT, IUnknown, Interface, s, w};

use super::{Backend, Feed, VideoEncoder, Way};
use crate::mux::StreamParams;
use crate::replay::{EncodedPacket, StreamKind};
use crate::scale::{Output, Processor};
use crate::settings::{Codec, VideoSettings};
use crate::{CoreError, d3d};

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

impl CodecContext {
    /// Takes an encoder of AMD to the end of its stream. Closed before that
    /// with textures it was given, it never gives its session back: hundreds
    /// of handles and of megabytes on the card, until the app ends.
    fn finish_amf(&mut self) {
        // SAFETY: the context is null or ours; an open one has a codec, whose
        // name is a static string. A null frame signals the end of the
        // stream, and the packets left are dropped.
        unsafe {
            if self.0.is_null() || ffi::avcodec_is_open(self.0) == 0 {
                return;
            }
            let name = CStr::from_ptr((*(*self.0).codec).name);
            if !name.to_bytes().ends_with(b"_amf") {
                return;
            }
            ffi::avcodec_send_frame(self.0, ptr::null());
            let mut packet = Packet::empty();
            while ffi::avcodec_receive_packet(self.0, packet.as_mut_ptr()) >= 0 {}
        }
    }
}

impl Drop for CodecContext {
    fn drop(&mut self) {
        self.finish_amf();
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

/// Black pictures an encoder is tried on: more than any keeps before its
/// first packet.
const TRIED_FRAMES: i64 = 8;

/// Pictures kept after Media Foundation took them ([`HwEncoder::held`]).
const HELD_FRAMES: usize = 4;

/// Media Foundation, before and after FFmpeg uses it.
///
/// When FFmpeg finds no encoder, it ends its use of COM and of Media
/// Foundation twice: that would take them away from another encoder of the
/// app, or from the thread. [`failed`](mf::failed) gives one back; one too
/// many costs nothing.
pub mod mf {
    use super::*;

    /// Before an encoder opens: the threads of the app stay usable whatever
    /// is undone on them, and Media Foundation never stops under an encoder
    /// at work, not even between the two ends and [`failed`].
    pub fn prepare() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            // SAFETY: a plain call; the cookie is dropped on purpose, the
            // apartment stays until the app ends.
            let _ = unsafe { CoIncrementMTAUsage() };
            startup();
        });
    }

    /// After an encoder did not open.
    pub fn failed() {
        // SAFETY: a plain call.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        startup();
    }

    fn startup() {
        const MF_VERSION: u32 = 0x0002_0070;
        type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
        // SAFETY: `MFStartup` has this signature. Looked up at run time: the
        // N editions of Windows have no mfplat.dll, and must start the app.
        unsafe {
            let Ok(dll) = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
            else {
                return;
            };
            if let Some(startup) = GetProcAddress(dll, s!("MFStartup")) {
                let startup: Startup = std::mem::transmute(startup);
                let _ = startup(MF_VERSION, 0);
            }
        }
    }
}

fn check(ret: c_int) -> Result<(), ffmpeg_next::Error> {
    if ret < 0 {
        Err(ffmpeg_next::Error::from(ret))
    } else {
        Ok(())
    }
}

/// Completes `parameters` with the parameter sets of `first`, the first
/// packet of a try of the same encoder. Media Foundation may give them there
/// alone, or not whole before (the HEVC of AMD comes without its VPS), and an
/// MP4 needs them all apart.
pub fn complete(
    parameters: &mut codec::Parameters,
    first: &Packet,
) -> Result<(), ffmpeg_next::Error> {
    match extradata_in(parameters, first) {
        Ok(extradata) => set_extradata(parameters, &extradata),
        // Not repeated in the packets: those given apart are whole.
        Err(_) if has_extradata(parameters) => Ok(()),
        Err(e) => Err(e),
    }
}

/// The parameter sets at the head of `packet`, a key frame.
fn extradata_in(
    parameters: &codec::Parameters,
    packet: &Packet,
) -> Result<Vec<u8>, ffmpeg_next::Error> {
    let mut packet = packet.clone();
    let mut out = Packet::empty();
    // SAFETY: the filter context is checked, freed once at the end, and only
    // used in between; `packet` is a reference of ours the filter takes over;
    // the side data belongs to `out` and is copied before it goes.
    unsafe {
        let filter = ffi::av_bsf_get_by_name(c"extract_extradata".as_ptr());
        if filter.is_null() {
            return Err(ffmpeg_next::Error::BsfNotFound);
        }
        let mut ctx = ptr::null_mut();
        check(ffi::av_bsf_alloc(filter, &mut ctx))?;
        let result = (|| {
            check(ffi::avcodec_parameters_copy((*ctx).par_in, parameters.as_ptr()))?;
            check(ffi::av_bsf_init(ctx))?;
            check(ffi::av_bsf_send_packet(ctx, packet.as_mut_ptr()))?;
            check(ffi::av_bsf_receive_packet(ctx, out.as_mut_ptr()))?;
            let mut size = 0;
            let data = ffi::av_packet_get_side_data(
                out.as_ptr(),
                ffi::AVPacketSideDataType::AV_PKT_DATA_NEW_EXTRADATA,
                &mut size,
            );
            if data.is_null() || size == 0 {
                return Err(ffmpeg_next::Error::InvalidData);
            }
            Ok(slice::from_raw_parts(data, size).to_vec())
        })();
        ffi::av_bsf_free(&mut ctx);
        result
    }
}

/// Whether `parameters` hold the parameter sets.
fn has_extradata(parameters: &codec::Parameters) -> bool {
    // SAFETY: `parameters` owns a valid `AVCodecParameters`.
    unsafe { (*parameters.as_ptr()).extradata_size > 0 }
}

/// Puts `extradata` in `parameters`, in place of its own.
fn set_extradata(
    parameters: &mut codec::Parameters,
    extradata: &[u8],
) -> Result<(), ffmpeg_next::Error> {
    let padding = ffi::AV_INPUT_BUFFER_PADDING_SIZE as usize;
    let size = c_int::try_from(extradata.len()).map_err(|_| ffmpeg_next::Error::InvalidData)?;
    // SAFETY: the buffer is FFmpeg's, large enough, with its zeroed padding;
    // `parameters` owns it from then on, and its former one is freed.
    unsafe {
        let copy = ffi::av_mallocz(extradata.len() + padding).cast::<u8>();
        if copy.is_null() {
            return Err(ffmpeg_next::Error::Other {
                errno: ffmpeg_next::error::ENOMEM,
            });
        }
        ptr::copy_nonoverlapping(extradata.as_ptr(), copy, extradata.len());
        let p = &mut *parameters.as_mut_ptr();
        ffi::av_freep((&raw mut p.extradata).cast());
        p.extradata = copy;
        p.extradata_size = size;
    }
    Ok(())
}

/// Writes in a stream that its colours are BT.709, limited range.
///
/// Not every encoder of Media Foundation says it whole (that of AMD leaves
/// the matrix of HEVC out), and a player then guesses another one.
pub struct Labels(*mut ffi::AVBSFContext);

// SAFETY: the filter context is ours alone, only touched through `&mut`, and
// is not tied to a thread.
unsafe impl Send for Labels {}

impl Drop for Labels {
    fn drop(&mut self) {
        // SAFETY: allocated by `av_bsf_list_parse_str`, freed once.
        unsafe { ffi::av_bsf_free(&mut self.0) };
    }
}

impl Labels {
    /// For the stream of `parameters`, whose parameter sets, if any, are
    /// rewritten.
    pub fn new(
        codec: Codec,
        parameters: &mut codec::Parameters,
    ) -> Result<Self, ffmpeg_next::Error> {
        // 1 is BT.709 in the three fields of the three standards.
        let filter = match codec {
            Codec::Hevc => {
                c"hevc_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0"
            }
            Codec::H264 => {
                c"h264_metadata=colour_primaries=1:transfer_characteristics=1:matrix_coefficients=1:video_full_range_flag=0"
            }
            Codec::Av1 => {
                c"av1_metadata=color_primaries=1:transfer_characteristics=1:matrix_coefficients=1:color_range=tv"
            }
        };
        let mut labels = Labels(ptr::null_mut());
        // SAFETY: the contexts are checked before use and owned by `labels`;
        // `parameters` owns a valid `AVCodecParameters`.
        unsafe {
            check(ffi::av_bsf_list_parse_str(filter.as_ptr(), &mut labels.0))?;
            check(ffi::avcodec_parameters_copy(
                (*labels.0).par_in,
                parameters.as_ptr(),
            ))?;
            if ffi::av_bsf_init(labels.0) < 0 {
                // Parameter sets that are not whole ([`complete`]): without.
                let p = &mut *parameters.as_mut_ptr();
                ffi::av_freep((&raw mut p.extradata).cast());
                p.extradata_size = 0;
                labels = Labels(ptr::null_mut());
                check(ffi::av_bsf_list_parse_str(filter.as_ptr(), &mut labels.0))?;
                check(ffi::avcodec_parameters_copy(
                    (*labels.0).par_in,
                    parameters.as_ptr(),
                ))?;
                check(ffi::av_bsf_init(labels.0))?;
            }
            check(ffi::avcodec_parameters_copy(
                parameters.as_mut_ptr(),
                (*labels.0).par_out,
            ))?;
        }
        Ok(labels)
    }

    /// Rewrites the parameter sets of `packet`: they are with the key frames.
    pub fn write(&mut self, packet: &mut Packet) -> Result<(), ffmpeg_next::Error> {
        if !packet.is_key() {
            return Ok(());
        }
        // SAFETY: the context is initialized; it takes the data of `packet`
        // over and gives one packet back for each.
        unsafe {
            check(ffi::av_bsf_send_packet(self.0, packet.as_mut_ptr()))?;
            check(ffi::av_bsf_receive_packet(self.0, packet.as_mut_ptr()))
        }
    }
}

/// What stands between the captured texture and the encoder.
enum Input {
    Bgra,
    Nv12(Processor),
    Memory {
        processor: Processor,
        nv12: ID3D11Texture2D,
        view: ID3D11VideoProcessorOutputView,
        /// Where the memory is read from.
        staging: ID3D11Texture2D,
    },
}

/// An encoder of FFmpeg taking BGRA D3D11 textures.
pub struct HwEncoder {
    // Field order is drop order: the codec context goes first, then the
    // frame pool, then the device context they both reference.
    codec: CodecContext,
    /// The last pictures given to Media Foundation: FFmpeg lets go of them
    /// at once, while the encoder of the card may not have read them yet.
    /// Their textures must not go back to the pool, to be written again.
    held: VecDeque<frame::Video>,
    frames: BufferRef,
    _device: BufferRef,
    input: Input,
    /// Media Foundation only.
    labels: Option<Labels>,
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
unsafe impl Send for HwEncoder {}

impl HwEncoder {
    /// As [`open`](Self::open), for an encoder this card may not have: it is
    /// tried on black pictures first, and its parameters are completed.
    pub fn open_tried(
        way: Way,
        device: &ID3D11Device,
        width: u32,
        height: u32,
        settings: &VideoSettings,
    ) -> Result<Self, CoreError> {
        let mut tried = HwEncoder::open(way, device, width, height, settings)?;
        let black =
            d3d::solid_bgra_texture(device, &tried.context, width, height, [0, 0, 0, 255])?;
        let mut packets = vec![];
        for i in 0..TRIED_FRAMES {
            packets.extend(tried.encode(&black, i * tried.frame_duration_us)?);
        }
        packets.extend(tried.flush()?);
        let first = packets
            .first()
            .filter(|packet| packet.keyframe && !packet.data.is_empty())
            .ok_or_else(|| err("the encoder gave no picture back"))?;
        let mut packet = Packet::copy(&first.data);
        packet.set_flags(codec::packet::Flags::KEY);
        drop(tried);
        let mut encoder = HwEncoder::open(way, device, width, height, settings)?;
        if way.0 == Backend::MediaFoundation {
            complete(&mut encoder.params, &packet)
                .map_err(|e| err(format!("parameter sets not found: {e}")))?;
        }
        Ok(encoder)
    }

    /// Opens the encoder `way` for `settings.codec` on `device`, for frames
    /// of exactly `width`x`height` (both even).
    pub fn open(
        way: Way,
        device: &ID3D11Device,
        width: u32,
        height: u32,
        settings: &VideoSettings,
    ) -> Result<Self, CoreError> {
        let (backend, feed) = way;
        let cfg = Config::new(width, height, settings)?;
        crate::init()?;
        if backend == Backend::MediaFoundation {
            mf::prepare();
        }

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

        let input = match feed {
            Feed::Bgra => Input::Bgra,
            Feed::Nv12 | Feed::Memory => {
                let size = (width, height);
                let processor = Processor::new(device, &context, size, size, Output::Nv12)?;
                if feed == Feed::Nv12 {
                    Input::Nv12(processor)
                } else {
                    let nv12 = nv12_texture(device, width, height, false)?;
                    Input::Memory {
                        view: processor.output_view(&nv12)?,
                        staging: nv12_texture(device, width, height, true)?,
                        processor,
                        nv12,
                    }
                }
            }
        };

        // SAFETY: every FFmpeg object is checked for null / error before use
        // and owned by an RAII wrapper, so early returns free everything.
        unsafe {
            let name = backend.encoder_name(settings.codec);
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

            // Pool of frames (one texture per frame, allocated on demand).
            let frames = BufferRef(ffi::av_hwframe_ctx_alloc(device_ref.0));
            if frames.0.is_null() {
                return Err(err("av_hwframe_ctx_alloc failed"));
            }
            let frames_ctx = (*frames.0).data.cast::<ffi::AVHWFramesContext>();
            (*frames_ctx).format = ffi::AVPixelFormat::AV_PIX_FMT_D3D11;
            (*frames_ctx).sw_format = match feed {
                Feed::Bgra => ffi::AVPixelFormat::AV_PIX_FMT_BGRA,
                Feed::Nv12 | Feed::Memory => ffi::AVPixelFormat::AV_PIX_FMT_NV12,
            };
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
            (*ctx).pix_fmt = match feed {
                Feed::Bgra | Feed::Nv12 => ffi::AVPixelFormat::AV_PIX_FMT_D3D11,
                Feed::Memory => ffi::AVPixelFormat::AV_PIX_FMT_NV12,
            };
            (*ctx).time_base = MICROS;
            (*ctx).framerate = ffi::AVRational {
                num: cfg.fps,
                den: 1,
            };
            (*ctx).bit_rate = cfg.bit_rate;
            (*ctx).rc_max_rate = cfg.max_rate;
            (*ctx).gop_size = cfg.gop;
            // `bf=0`: no reordering latency. The AV1 of AMF has none and says so.
            if (backend, settings.codec) != (Backend::Amf, Codec::Av1) {
                (*ctx).max_b_frames = 0;
            }
            if backend == Backend::MediaFoundation && settings.codec == Codec::H264 {
                (*ctx).profile = ffi::AV_PROFILE_H264_HIGH; // Baseline otherwise
            }
            // RGB input is converted by AMF: tell it (and players) which YUV.
            (*ctx).color_range = ffi::AVColorRange::AVCOL_RANGE_MPEG;
            (*ctx).colorspace = ffi::AVColorSpace::AVCOL_SPC_BT709;
            (*ctx).color_primaries = ffi::AVColorPrimaries::AVCOL_PRI_BT709;
            (*ctx).color_trc = ffi::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
            // MP4 needs the parameter sets out of band (extradata).
            (*ctx).flags |= ffi::AV_CODEC_FLAG_GLOBAL_HEADER as c_int;
            if feed != Feed::Memory {
                (*ctx).hw_frames_ctx = ffi::av_buffer_ref(frames.0);
                if (*ctx).hw_frames_ctx.is_null() {
                    return Err(err("av_buffer_ref failed"));
                }
            }
            for (key, value) in backend.live_options(settings.codec) {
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
                .then(|| Labels::new(settings.codec, &mut params))
                .transpose()
                .map_err(|e| err(format!("colour labels: {e}")))?;

            Ok(HwEncoder {
                codec,
                held: VecDeque::new(),
                frames,
                _device: device_ref,
                input,
                labels,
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
            if let Some(labels) = &mut self.labels {
                labels
                    .write(&mut pkt)
                    .map_err(|e| err(format!("colour labels: {e}")))?;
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

impl HwEncoder {
    /// `texture` in a frame of the pool of FFmpeg, on the card.
    fn pool_frame(&mut self, texture: &ID3D11Texture2D) -> Result<frame::Video, CoreError> {
        let mut frame = frame::Video::empty();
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

            // GPU-side work, under FFmpeg's device lock (set by hwdevice init).
            let d3d = &*self.d3d;
            if let Some(lock) = d3d.lock {
                lock(d3d.lock_ctx);
            }
            let written = match &mut self.input {
                Input::Nv12(processor) => dst
                    .cast::<ID3D11Texture2D>()
                    .map_err(|e| err(format!("pool texture: {e}")))
                    .and_then(|dst| processor.output_view(&dst))
                    .and_then(|view| processor.run(texture, &view)),
                Input::Bgra | Input::Memory { .. } => {
                    self.context
                        .CopySubresourceRegion(dst, index, 0, 0, 0, texture, 0, None);
                    Ok(())
                }
            };
            if let Some(unlock) = d3d.unlock {
                unlock(d3d.lock_ctx);
            }
            written?;
        }
        Ok(frame)
    }

    /// `texture` read back to the memory, in NV12. Waits for the card.
    fn memory_frame(&mut self, texture: &ID3D11Texture2D) -> Result<frame::Video, CoreError> {
        let Input::Memory {
            processor,
            nv12,
            view,
            staging,
        } = &mut self.input
        else {
            return Err(err("this encoder takes textures"));
        };
        processor.run(texture, view)?;
        let mut frame =
            frame::Video::new(ffmpeg_next::format::Pixel::NV12, self.width, self.height);
        let (width, height) = (self.width as usize, self.height as usize);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: both textures are NV12 of the same size and device. Mapped,
        // the staging one holds `height` rows of luma then `height / 2` of
        // chroma, each of `RowPitch` bytes (at least `width`), until `Unmap`.
        unsafe {
            self.context.CopyResource(&*staging, &*nv12);
            self.context
                .Map(&*staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| err(format!("reading the picture back: {e}")))?;
            let pitch = mapped.RowPitch as usize;
            let base = mapped.pData.cast::<u8>().cast_const();
            for (plane, first, rows) in [(0, 0, height), (1, height, height / 2)] {
                let stride = frame.stride(plane);
                let data = frame.data_mut(plane);
                for (row, line) in data.chunks_mut(stride).take(rows).enumerate() {
                    let source = slice::from_raw_parts(base.add((first + row) * pitch), width);
                    line[..width].copy_from_slice(source);
                }
            }
            self.context.Unmap(&*staging, 0);
        }
        Ok(frame)
    }
}

/// An NV12 texture: one the video processor writes, or (`staging`) one the
/// memory is read from.
fn nv12_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
    staging: bool,
) -> Result<ID3D11Texture2D, CoreError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if staging {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: if staging {
            0
        } else {
            D3D11_BIND_RENDER_TARGET.0 as u32
        },
        CPUAccessFlags: if staging {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: `desc` and the out pointer are valid for the call.
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(|e| err(format!("NV12 texture: {e}")))?;
    texture.ok_or_else(|| err("CreateTexture2D returned no texture"))
}

impl VideoEncoder for HwEncoder {
    fn encode(
        &mut self,
        texture: &ID3D11Texture2D,
        pts_us: i64,
    ) -> Result<Vec<EncodedPacket>, CoreError> {
        self.check_texture(texture)?;
        let mut frame = if matches!(self.input, Input::Memory { .. }) {
            self.memory_frame(texture)?
        } else {
            self.pool_frame(texture)?
        };
        let mut out = Vec::new();
        // SAFETY: `frame` is a picture of the format and size the open
        // encoder takes; it takes its own reference to it.
        unsafe {
            let f = frame.as_mut_ptr();
            (*f).pts = pts_us;
            (*f).duration = self.frame_duration_us;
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
        if self.labels.is_some() && matches!(self.input, Input::Nv12(_)) {
            self.held.push_back(frame);
            if self.held.len() > HELD_FRAMES {
                self.held.pop_front();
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
