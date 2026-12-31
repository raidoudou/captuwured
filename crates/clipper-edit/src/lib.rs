//! Captuwured editor engine: everything the clip editor needs that does
//! not depend on Tauri: the edit model ([`EditState`]), the built-in presets,
//! the export plan ([`plan_export`]), the FFmpeg filters, the export encoder
//! ([`MemoryEncoder`]), the analysis of a clip ([`analyze`],
//! [`extract_track`], [`waveform`], [`filmstrip`]), the export of a copy
//! ([`export`], [`render_audio`], [`Writer`]), the preview proxy
//! ([`make_proxy`]), the export of a screenshot in another picture format
//! ([`export_image`]), the looks ([`look_filter`], [`load_looks`]) and the
//! edits of a screenshot ([`ImageEditState`], [`export_edited_image`]).

mod audio;
mod encode;
mod export;
pub mod filters;
mod image;
mod image_edit;
mod look;
mod looks;
mod model;
mod moves;
mod mux;
mod opus;
mod plan;
mod presets;
mod recap;
mod recap_audio;
mod share;
mod source;
mod video;

pub use audio::{AudioPacket, atempo_chain, loudness_gain_db, mix_into, render_audio};
pub use encode::MemoryEncoder;
pub use export::export;
pub use filters::{even, proxy_filter, video_filter};
pub use image::{ImageFormat, export_image};
pub use image_edit::{
    IMAGE_EDIT_VERSION, ImageEditState, ImageOutput, ImageScale, ImageStamp, MAX_BLUR_ZONES,
    MAX_IMAGE_SIDE, export_edited_image, forget_preview_source, image_filter, image_output_size,
    preview_edited_image,
};
pub use look::{
    LOOK_INPUT, Look, LookError, LookValues, MAX_LOOK_NAME, NEUTRAL_TEMPERATURE, builtin_looks,
    look_filter,
};
pub use looks::{
    MAX_LOOK_BYTES, delete_look, delete_look_file, import_look, load_looks, load_looks_reserving,
    parse_look, save_look,
};
pub use model::{
    AudioEdit, AudioMode, Container, EDIT_STATE_VERSION, EditState, FADES_MS, Format, FormatKind,
    MAX_OVERLAY_TEXT, MAX_OVERLAYS, MIN_KEPT_MS, OVERLAY_FONTS, Overlay, OverlayContent,
    PieceSpeed, Quality, Rect, SPEEDS, SourceStamp, TrackGain, tidy_saved,
};
pub use moves::{FrameKey, MAX_FRAME_KEYS, center_at};
pub use mux::Writer;
pub use plan::{
    AudioCodec, DISCORD, ExportPlan, GIF_FPS, GIF_MAX_HEIGHT, GIF_WARN_S, OutTrack, PlanWarning,
    SourceInfo, SourceTrack, discord_stem, export_stem, plan_export,
};
pub use presets::{
    DISCORD_SIZE_MB, MAX_PRESET_BYTES, Preset, PresetAudio, PresetCodec, PresetError, PresetFile,
    builtin_preset, builtin_presets, delete_preset, import_preset, load_presets, parse_preset,
    save_preset,
};
pub use recap::{
    Extract, RecapDone, RecapJob, RecapKind, default_start_ms, encode_recap, extract_frames, jpeg_size,
    try_video_encoder,
};
pub use recap_audio::{SoundPart, Voices, has_game_sound, recap_sound, sound_file};
pub use share::{
    ShareAudio, ShareCopy, ShareRefusal, SoundChoice, fits_as_is, original_plan, share_plan,
    sound_choices,
};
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
    /// The overlay layer is not of the size of the copy (`width` ×
    /// `height`): it was drawn for another crop, format or size, and is to
    /// be drawn again, never stretched.
    #[error(
        "the overlay layer is {layer_width}x{layer_height}, the copy {width}x{height}"
    )]
    OverlaySize {
        layer_width: u32,
        layer_height: u32,
        width: u32,
        height: u32,
    },
    /// The edit has overlays and no overlay layer was given for the copy
    /// (`width` × `height`).
    #[error("the overlays of the edit need an overlay layer of {width}x{height}")]
    OverlayMissing { width: u32, height: u32 },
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
