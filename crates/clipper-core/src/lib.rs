//! Captuwured engine: capture, hardware encoding, replay buffer, clip
//! saving, screenshots (hotsampling included), game detection, settings.

use std::sync::OnceLock;

pub use ffmpeg_next;

pub mod app_dirs;
pub mod audio;
pub mod capture;
pub mod clipboard;
pub mod clock;
pub mod config;
pub mod d3d;
pub mod diagnostic;
pub mod display;
pub mod encode;
pub mod engine;
pub mod game;
pub mod hotkey;
pub mod hotsample;
pub mod library;
pub mod mux;
pub mod readback;
pub mod recorder;
pub mod replay;
pub mod scale;
pub mod screenshot;
pub mod settings;
pub mod shot;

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
    #[error("audio error: {0}")]
    Audio(String),
    #[error("audio device lost")]
    AudioDeviceLost,
    #[error("capture error: {0}")]
    Capture(String),
    #[error("capture target closed")]
    TargetClosed,
    #[error("{0}")]
    Hotkey(String),
    #[error("screenshot error: {0}")]
    Screenshot(String),
    /// A PNG file refused at decoding for its size: over
    /// [`screenshot::MAX_PNG_PIXELS`], or more data than its size allows.
    #[error("screenshot error: PNG decoding: picture too large ({width}x{height})")]
    PngTooLarge { width: u32, height: u32 },
    /// No memory could be had for a `width` × `height` picture.
    #[error("not enough memory for {width}x{height} pixels")]
    OutOfMemory { width: u32, height: u32 },
    /// The clipboard refused a copy (text, files, image).
    #[error("clipboard: {0}")]
    Clipboard(String),
    /// A hotsampling screenshot that could not be taken.
    #[error("hotsampling: {0}")]
    Hotsample(String),
    #[error("game detection error: {0}")]
    Detection(String),
    /// An invalid settings file; the message names the file and the key.
    #[error("{0}")]
    Config(String),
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

static COM_INIT: OnceLock<()> = OnceLock::new();

/// Keeps the COM multithreaded apartment alive until the process exits.
/// Safe to call repeatedly; capture and audio call it before using COM.
///
/// windows-rs caches the WinRT activation factories for the whole process,
/// and only pins the MTA itself when COM is not initialized at all at that
/// moment. If the MTA exists just because another component holds it for a
/// while (the input stack of a window, a driver thread…), it is torn down
/// when that component lets go: Windows then unloads the WinRT DLLs
/// (`WinTypes.dll`…) and the next use of a cached factory is an access
/// violation (observed on Windows 11 build 26300: a window capture, then
/// another capture once the window's thread had cleaned up).
pub fn init_com() {
    COM_INIT.get_or_init(|| {
        if let Err(e) = windows::core::init_mta() {
            tracing::warn!("cannot keep the COM multithreaded apartment alive: {e}");
        }
    });
}
