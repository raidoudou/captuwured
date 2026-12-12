//! Audio: capture, timeline, mixing and AAC encoding of the audio tracks.

pub mod aac;

pub use aac::AacEncoder;

/// Sample rate of every audio track (Hz).
pub const SAMPLE_RATE: u32 = 48_000;
/// Channels of every audio track (stereo, interleaved L R).
pub const CHANNELS: usize = 2;
