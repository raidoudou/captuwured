//! Captuwured editor engine: everything the clip editor needs that does
//! not depend on Tauri: the edit model ([`EditState`]), the built-in presets,
//! the export plan ([`plan_export`]), the FFmpeg filters, the export encoder
//! ([`AmfSoftEncoder`]), the analysis of a clip ([`analyze`],
//! [`extract_track`], [`waveform`], [`filmstrip`]), the export of a copy
//! ([`export`], [`render_audio`], [`Writer`]), the preview proxy
//! ([`make_proxy`]), the export of a screenshot in another picture format
//! ([`export_image`]) and the looks ([`look_filter`], [`load_looks`]).

mod audio;
mod encode;
mod export;
pub mod filters;
mod image;
mod look;
mod looks;
mod model;
mod mux;
mod opus;
mod plan;
mod presets;
mod share;
mod source;
mod video;

pub use audio::{AudioPacket, atempo_chain, loudness_gain_db, mix_into, render_audio};
pub use encode::AmfSoftEncoder;
pub use export::export;
pub use filters::{even, proxy_filter, video_filter};
pub use image::{ImageFormat, export_image};
pub use look::{
    LOOK_INPUT, Look, LookError, LookValues, NEUTRAL_TEMPERATURE, builtin_looks, look_filter,
};
pub use looks::{MAX_LOOK_BYTES, delete_look, import_look, load_looks, parse_look, save_look};
pub use model::{
    AudioEdit, AudioMode, Container, EDIT_STATE_VERSION, EditState, FADES_MS, Format, FormatKind,
    MAX_OVERLAY_TEXT, MAX_OVERLAYS, MIN_KEPT_MS, OVERLAY_FONTS, Overlay, OverlayContent,
    PieceSpeed, Quality, Rect, SPEEDS, SourceStamp, TrackGain,
};
pub use mux::Writer;
pub use plan::{
    AudioCodec, DISCORD, ExportPlan, GIF_FPS, GIF_MAX_HEIGHT, GIF_WARN_S, OutTrack, PlanWarning,
    SourceInfo, SourceTrack, discord_stem, export_stem, plan_export,
};
pub use presets::{
    MAX_PRESET_BYTES, Preset, PresetAudio, PresetCodec, PresetError, builtin_preset,
    builtin_presets, import_preset, load_presets, parse_preset,
};
pub use share::{ShareAudio, ShareCopy, ShareRefusal, fits_as_is, share_plan};
pub use source::{analyze, extract_track, filmstrip, waveform};
pub use video::make_proxy;

/// Errors produced by the editor engine.
#[derive(Debug, thiserror::Error)]
pub enum EditError {
    /// An FFmpeg call failed; the message says which one and why.
    #[error("FFmpeg error: {0}")]
    Ffmpeg(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The work was cancelled before its end.
    #[error("cancelled")]
    Cancelled,
    /// A request that cannot be carried out as given (sizes, edit model…).
    #[error("{0}")]
    Invalid(String),
    /// A picture larger than its export format allows (`max` pixels a
    /// side), or with more pixels than are ever decoded.
    #[error(
        "a {width}x{height} picture is too large: at most {max} pixels a side in this format, and a bounded number of pixels to decode"
    )]
    TooLarge { width: u32, height: u32, max: u32 },
    #[error(transparent)]
    Core(#[from] clipper_core::CoreError),
    /// The edit keeps less than [`MIN_KEPT_MS`] of the clip.
    #[error("the edit keeps less than {} ms of the clip", MIN_KEPT_MS)]
    TooShort,
    /// An audio-only copy (M4A) of a clip without sound.
    #[error("the clip has no sound")]
    Silent,
}

#[cfg(test)]
mod tests {
    /// The project's slim FFmpeg must contain every filter the editor uses
    /// (preview proxy, precise export, blurred-background vertical layout, GIF palette,
    /// and the post-processing: looks, fades, loudness, speed).
    #[test]
    fn the_ffmpeg_build_has_the_editor_filters() {
        clipper_core::init().unwrap();
        let missing: Vec<&str> = [
            "buffer",
            "buffersink",
            "abuffer",
            "abuffersink",
            "format",
            "null",
            "scale",
            "crop",
            "split",
            "avgblur",
            "overlay",
            "setsar",
            "fps",
            "palettegen",
            "paletteuse",
            "exposure",
            "colorlevels",
            "huesaturation",
            "vibrance",
            "colortemperature",
            "cas",
            "vignette",
            "noise",
            "fade",
            "ebur128",
            "atempo",
        ]
        .into_iter()
        .filter(|name| ffmpeg_next::filter::find(name).is_none())
        .collect();
        assert!(missing.is_empty(), "missing FFmpeg filters: {missing:?}");
    }
}
