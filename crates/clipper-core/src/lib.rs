//! Raidtech Clipper engine: capture, hardware encoding, replay buffer, clip saving.

use std::sync::OnceLock;

pub use ffmpeg_next;

pub mod capture;
pub mod d3d;
pub mod encode;
pub mod hotkey;
pub mod mux;
pub mod recorder;
pub mod replay;
pub mod settings;

/// Errors produced by the clipper engine.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("FFmpeg initialization failed: {0}")]
    FfmpegInit(ffmpeg_next::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("FFmpeg error: {0}")]
    Ffmpeg(#[from] ffmpeg_next::Error),
    #[error("nothing to save: replay buffer is empty")]
    NothingToSave,
    #[error("encoder error: {0}")]
    Encoder(String),
    #[error("capture error: {0}")]
    Capture(String),
    #[error("capture target closed")]
    TargetClosed,
    #[error("{0}")]
    Hotkey(String),
}

static FFMPEG_INIT: OnceLock<Result<(), ffmpeg_next::Error>> = OnceLock::new();

/// Initializes FFmpeg once per process. Safe to call repeatedly.
///
/// FFmpeg's own logging is limited to warnings and errors (its info-level
/// messages are noise for the engine).
pub fn init() -> Result<(), CoreError> {
    (*FFMPEG_INIT.get_or_init(|| {
        ffmpeg_next::init()?;
        ffmpeg_next::log::set_level(ffmpeg_next::log::Level::Warning);
        Ok(())
    }))
    .map_err(CoreError::FfmpegInit)
}
