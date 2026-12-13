//! Raidtech Clipper editor engine: everything the clip editor needs that does
//! not depend on Tauri. For now the export encoder ([`AmfSoftEncoder`]).

mod encode;

pub use encode::AmfSoftEncoder;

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
    #[error(transparent)]
    Core(#[from] clipper_core::CoreError),
}
