//! Audio: capture, timeline, mixing and AAC encoding of the audio tracks.

pub mod aac;
pub mod devices;
pub mod frames;
pub mod mix;
pub mod process;
pub mod recorder;
pub mod timeline;
pub mod wasapi;

pub use aac::AacEncoder;
pub use devices::{AudioDevice, AudioFlow, Endpoint, MissingDevice, list_devices};
pub use frames::split_frames;
pub use mix::mix_into;
pub use timeline::AudioTimeline;
pub use wasapi::{AudioCapture, AudioChunk, AudioSource};

/// Sample rate of every audio track (Hz).
pub const SAMPLE_RATE: u32 = 48_000;
/// Channels of every audio track (stereo, interleaved L R).
pub const CHANNELS: usize = 2;
