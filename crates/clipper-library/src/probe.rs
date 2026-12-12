//! Metadata read from the media files themselves.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use clipper_core::ffmpeg_next::{self as ff, color, media};

use crate::model::MediaKind;

/// What could be read from a file; `None` (and `hdr == false`) when unreadable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Probe {
    pub duration_ms: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub hdr: bool,
}

/// Duration and size of a clip (FFmpeg demuxer), or size of a screenshot
/// (PNG header). A file that cannot be read gives an empty [`Probe`]: it is
/// indexed anyway.
pub(crate) fn probe(path: &Path, kind: MediaKind) -> Probe {
    let probe = match kind {
        MediaKind::Clip => probe_mp4(path),
        MediaKind::Screenshot => probe_png(path),
    };
    probe.unwrap_or_else(|e| {
        tracing::debug!("cannot read the metadata of {}: {e}", path.display());
        Probe::default()
    })
}

fn probe_mp4(path: &Path) -> Result<Probe, String> {
    clipper_core::init().map_err(|e| e.to_string())?;
    let input = ff::format::input(path).map_err(|e| e.to_string())?;
    let duration = input.duration();
    let duration_ms = (duration > 0).then_some((duration / 1000) as u64);
    let mut probe = Probe {
        duration_ms,
        ..Probe::default()
    };
    if let Some(stream) = input.streams().best(media::Type::Video) {
        let ctx =
            ff::codec::Context::from_parameters(stream.parameters()).map_err(|e| e.to_string())?;
        let video = ctx.decoder().video().map_err(|e| e.to_string())?;
        if video.width() > 0 && video.height() > 0 {
            probe.width = Some(video.width());
            probe.height = Some(video.height());
        }
        probe.hdr = matches!(
            video.color_transfer_characteristic(),
            color::TransferCharacteristic::SMPTE2084 | color::TransferCharacteristic::ARIB_STD_B67
        );
    }
    Ok(probe)
}

fn probe_png(path: &Path) -> Result<Probe, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let reader = png::Decoder::new(BufReader::new(file))
        .read_info()
        .map_err(|e| e.to_string())?;
    let info = reader.info();
    Ok(Probe {
        duration_ms: None,
        width: Some(info.width),
        height: Some(info.height),
        hdr: false,
    })
}
