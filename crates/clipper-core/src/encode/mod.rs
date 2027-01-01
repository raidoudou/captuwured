//! Video encoding by the graphics card, behind the [`VideoEncoder`]
//! abstraction.
//!
//! | Card | First | Then |
//! |---|---|---|
//! | AMD | AMF | Media Foundation |
//! | NVIDIA | NVENC | Media Foundation |
//! | Intel, others | Media Foundation | |
//!
//! Media Foundation is the encoder of Windows: each driver puts its own card
//! behind it. All of them are encoders of FFmpeg, driven by [`hw`].

use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};

use crate::mux::StreamParams;
use crate::replay::EncodedPacket;
use crate::settings::{Codec, VideoSettings};
use crate::{CoreError, d3d};

pub mod hw;

use hw::HwEncoder;

/// A hardware encoder fed with D3D11 textures.
pub trait VideoEncoder: Send {
    /// Encodes one frame. `pts_us` is in microseconds and must increase.
    /// Returns the packets that became available (possibly none: encoders
    /// may buffer a few frames).
    fn encode(
        &mut self,
        texture: &ID3D11Texture2D,
        pts_us: i64,
    ) -> Result<Vec<EncodedPacket>, CoreError>;

    /// Drains the encoder. No frame may be encoded afterwards.
    fn flush(&mut self) -> Result<Vec<EncodedPacket>, CoreError>;

    /// Parameters of the encoded stream, for muxing.
    fn stream_params(&self) -> StreamParams;

    /// Frame size the encoder was created for, `(width, height)`.
    fn size(&self) -> (u32, u32);
}

/// PCI vendors of the graphics cards.
const AMD: u32 = 0x1002;
const NVIDIA: u32 = 0x10DE;

/// A family of encoders of FFmpeg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Backend {
    Amf,
    Nvenc,
    MediaFoundation,
}

impl Backend {
    /// Name of the FFmpeg encoder of `codec`.
    pub fn encoder_name(self, codec: Codec) -> &'static str {
        match (self, codec) {
            (Backend::Amf, Codec::Hevc) => "hevc_amf",
            (Backend::Amf, Codec::H264) => "h264_amf",
            (Backend::Amf, Codec::Av1) => "av1_amf",
            (Backend::Nvenc, Codec::Hevc) => "hevc_nvenc",
            (Backend::Nvenc, Codec::H264) => "h264_nvenc",
            (Backend::Nvenc, Codec::Av1) => "av1_nvenc",
            (Backend::MediaFoundation, Codec::Hevc) => "hevc_mf",
            (Backend::MediaFoundation, Codec::H264) => "h264_mf",
            (Backend::MediaFoundation, Codec::Av1) => "av1_mf",
        }
    }

    /// Its own options: good quality, a bitrate that varies up to the peak.
    pub fn options(self) -> &'static [(&'static std::ffi::CStr, &'static std::ffi::CStr)] {
        match self {
            Backend::Amf => &[
                (c"usage", c"transcoding"),
                (c"quality", c"quality"),
                (c"rc", c"vbr_peak"),
            ],
            Backend::Nvenc => &[
                (c"preset", c"p5"),
                (c"tune", c"hq"),
                (c"rc", c"vbr"),
                // Each packet as soon as it is ready: a clip saved now ends now.
                (c"delay", c"0"),
            ],
            Backend::MediaFoundation => &[(c"hw_encoding", c"1"), (c"rate_control", c"pc_vbr")],
        }
    }

    /// [`options`](Self::options) for a recording, which has to keep up while
    /// a game keeps the card busy.
    ///
    /// On its best quality, the H.264 of AMD then takes up to 30 ms for a
    /// picture of 3440x1440 (on an RX 7900 XT): at 60 fps, pictures are lost
    /// and others are there twice. Its AV1 loses some too. Its HEVC keeps up.
    pub fn live_options(
        self,
        codec: Codec,
    ) -> impl Iterator<Item = (&'static std::ffi::CStr, &'static std::ffi::CStr)> {
        let faster = self == Backend::Amf && codec != Codec::Hevc;
        self.options().iter().map(move |&(key, value)| {
            if faster && key == c"quality" {
                (key, c"balanced")
            } else {
                (key, value)
            }
        })
    }
}

/// How the pictures of the capture reach an encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feed {
    /// Copied as they are, on the card.
    Bgra,
    /// Converted to NV12, on the card.
    Nv12,
    /// Converted to NV12, then read back to the memory: slower, for the
    /// drivers that refuse the textures.
    Memory,
}

/// A way to encode.
pub type Way = (Backend, Feed);

const WAYS: [(&str, Way); 4] = [
    ("amf", (Backend::Amf, Feed::Bgra)),
    ("nvenc", (Backend::Nvenc, Feed::Nv12)),
    ("mf", (Backend::MediaFoundation, Feed::Nv12)),
    ("mf-memory", (Backend::MediaFoundation, Feed::Memory)),
];

/// The ways to try on a card of `vendor`, the best first. `wanted` (the
/// CAPTUWURED_ENCODER variable: `amf`, `nvenc`, `mf` or `mf-memory`) leaves
/// that one alone; what it does not know is ignored.
fn ways(vendor: u32, wanted: Option<&str>) -> Vec<Way> {
    if let Some((_, way)) = WAYS.iter().find(|(name, _)| Some(*name) == wanted) {
        return vec![*way];
    }
    WAYS.iter()
        .map(|&(_, way)| way)
        .filter(|(backend, _)| match backend {
            Backend::Amf => vendor == AMD,
            Backend::Nvenc => vendor == NVIDIA,
            Backend::MediaFoundation => true,
        })
        .collect()
}

fn wanted() -> Option<String> {
    std::env::var("CAPTUWURED_ENCODER").ok()
}

/// Names of the ways [`open`] tries on the main card of this PC, in order
/// (`amf`, `nvenc`, `mf`, `mf-memory`): for a problem report.
pub fn planned() -> Vec<&'static str> {
    names(&ways(d3d::default_vendor(), wanted().as_deref()))
}

fn names(ways: &[Way]) -> Vec<&'static str> {
    ways.iter()
        .filter_map(|way| WAYS.iter().find(|(_, w)| w == way).map(|(name, _)| *name))
        .collect()
}

/// The backends to try for pictures in memory, the best first, on the main
/// card of this PC.
pub fn memory_backends() -> Vec<Backend> {
    let mut backends: Vec<Backend> = ways(d3d::default_vendor(), wanted().as_deref())
        .into_iter()
        .map(|(backend, _)| backend)
        .collect();
    backends.dedup();
    backends
}

/// Tries `ways` in order. `Err`: the error of the first, the one meant for
/// this card.
pub fn first_that_works<W: Copy, T, E>(
    ways: &[W],
    none: impl FnOnce() -> E,
    mut open: impl FnMut(W) -> Result<T, E>,
) -> Result<T, E> {
    let mut first = None;
    for &way in ways {
        match open(way) {
            Ok(opened) => return Ok(opened),
            Err(e) => {
                first.get_or_insert(e);
            }
        }
    }
    Err(first.unwrap_or_else(none))
}

/// Opens the best encoder of the card of `device` for frames of exactly
/// `width`x`height` (both even).
///
/// An encoder may open and then refuse the pictures: but for AMF, each is
/// tried on a few black ones first.
pub fn open(
    device: &ID3D11Device,
    width: u32,
    height: u32,
    settings: &VideoSettings,
) -> Result<HwEncoder, CoreError> {
    let ways = ways(d3d::vendor_of(device), wanted().as_deref());
    let none = || CoreError::Encoder("no encoder for this graphics card".into());
    first_that_works(&ways, none, |way| {
        let opened = if way.0 == Backend::Amf {
            HwEncoder::open(way, device, width, height, settings)
        } else {
            HwEncoder::open_tried(way, device, width, height, settings)
        };
        let name = way.0.encoder_name(settings.codec);
        match opened {
            Ok(encoder) => {
                tracing::info!("encoder {name} ({:?}) for {width}x{height}", way.1);
                Ok(encoder)
            }
            Err(e) => {
                tracing::warn!("encoder {name} ({:?}) not used: {e}", way.1);
                Err(e)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTEL: u32 = 0x8086;

    #[test]
    fn a_recording_gives_up_the_best_quality_where_it_cannot_keep_up() {
        let quality = |backend: Backend, codec| {
            backend
                .live_options(codec)
                .find(|(key, _)| *key == c"quality")
                .map(|(_, value)| value)
        };
        assert_eq!(quality(Backend::Amf, Codec::H264), Some(c"balanced"));
        assert_eq!(quality(Backend::Amf, Codec::Av1), Some(c"balanced"));
        assert_eq!(quality(Backend::Amf, Codec::Hevc), Some(c"quality"));
        // The others are as they were.
        for backend in [Backend::Nvenc, Backend::MediaFoundation] {
            let live: Vec<_> = backend.live_options(Codec::H264).collect();
            assert_eq!(live, backend.options());
        }
    }

    #[test]
    fn each_card_has_its_own_encoder_then_the_one_of_windows() {
        let mf = [
            (Backend::MediaFoundation, Feed::Nv12),
            (Backend::MediaFoundation, Feed::Memory),
        ];
        assert_eq!(ways(AMD, None)[0], (Backend::Amf, Feed::Bgra));
        assert_eq!(ways(AMD, None)[1..], mf);
        assert_eq!(ways(NVIDIA, None)[0], (Backend::Nvenc, Feed::Nv12));
        assert_eq!(ways(NVIDIA, None)[1..], mf);
        for vendor in [INTEL, 0, 0x5143] {
            assert_eq!(ways(vendor, None), mf, "{vendor:x}");
        }
    }

    #[test]
    fn a_wanted_encoder_is_the_only_one_tried() {
        assert_eq!(ways(AMD, Some("nvenc")), [(Backend::Nvenc, Feed::Nv12)]);
        assert_eq!(
            ways(NVIDIA, Some("mf-memory")),
            [(Backend::MediaFoundation, Feed::Memory)]
        );
        assert_eq!(ways(AMD, Some("later")), ways(AMD, None));
    }

    #[test]
    fn the_ways_are_named_as_the_variable_names_them() {
        assert_eq!(names(&ways(NVIDIA, None)), ["nvenc", "mf", "mf-memory"]);
        assert_eq!(names(&ways(AMD, Some("mf"))), ["mf"]);
    }

    #[test]
    fn the_error_told_is_that_of_the_encoder_of_the_card() {
        let open = |good: u32| {
            let mut tried = vec![];
            let result = first_that_works(&[1, 2, 3], || 0, |n| {
                tried.push(n);
                if n == good { Ok(n) } else { Err(n * 10) }
            });
            (result, tried)
        };
        assert_eq!(open(2), (Ok(2), vec![1, 2]));
        assert_eq!(open(9), (Err(10), vec![1, 2, 3]));
        assert_eq!(first_that_works(&[], || 0, Ok::<u32, u32>), Err(0));
    }
}
