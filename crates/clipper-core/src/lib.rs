//! Raidtech Clipper engine: capture, hardware encoding, replay buffer, clip saving.

use std::sync::OnceLock;

pub use ffmpeg_next;

pub mod replay;
pub mod settings;

/// Errors produced by the clipper engine.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("FFmpeg initialization failed: {0}")]
    FfmpegInit(ffmpeg_next::Error),
}

static FFMPEG_INIT: OnceLock<Result<(), ffmpeg_next::Error>> = OnceLock::new();

/// Initializes FFmpeg once per process. Safe to call repeatedly.
pub fn init() -> Result<(), CoreError> {
    (*FFMPEG_INIT.get_or_init(ffmpeg_next::init)).map_err(CoreError::FfmpegInit)
}
