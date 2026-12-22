//! The sound of the evening to share: a part of several clips, each at its
//! time, with short fades and all at the same loudness.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use clipper_core::audio::{CHANNELS, SAMPLE_RATE};
use clipper_core::settings::Track;

use crate::audio::{aac_track, loudness_gain, samples_of};
use crate::export::{Sound, cancelled};
use crate::mux::Writer;
use crate::source::{open, tracks};
use crate::{Container, EditError};

/// One clip in the sound: `length_us` of it from `start_us`, placed at
/// `at_us`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundPart {
    pub clip: PathBuf,
    pub start_us: i64,
    pub length_us: i64,
    pub at_us: i64,
}

/// Whether the voices (friends, microphone) are in the sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voices {
    /// The Game track alone; a clip without one is silent.
    Without,
    /// The Mix, else Game + Voice + Mic, else the Game, else the first
    /// track.
    With,
}

impl Voices {
    /// The title of a track made with them: what reads the file later trusts
    /// it to know whether voices are in it.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Voices::Without => "Game",
            Voices::With => "Mix",
        }
    }
}

/// Bitrate of the sound of the preview.
const PREVIEW_BPS: u64 = 128_000;

/// Samples of the fades at both ends of a part: 50 ms.
const FADE: usize = 2_400;

/// The stream of the clip to hear; `None`: nothing.
fn track_of(clip: &Path, voices: Voices) -> Result<Option<usize>, EditError> {
    let (tracks, game_voice_mic) = tracks(&open(clip)?);
    let find = |wanted: Track| {
        let track = tracks.iter().find(|track| track.track == wanted);
        track.map(|track| track.stream_index)
    };
    Ok(match voices {
        Voices::Without => find(Track::Game),
        Voices::With => find(Track::Mix)
            .or(game_voice_mic)
            .or_else(|| find(Track::Game))
            .or_else(|| tracks.first().map(|track| track.stream_index)),
    })
}

/// Whether the clip has a Game track: something to hear without the voices.
pub fn has_game_sound(clip: &Path) -> Result<bool, EditError> {
    let (tracks, _) = tracks(&open(clip)?);
    Ok(tracks.iter().any(|track| track.track == Track::Game))
}

/// The sound of `parts`: interleaved stereo at 48 kHz, `total_us` long,
/// silent where nothing plays.
pub fn recap_sound(
    parts: &[SoundPart],
    voices: Voices,
    total_us: i64,
    cancel: &AtomicBool,
) -> Result<Vec<f32>, EditError> {
    let samples = |us: i64| (us.max(0) * i64::from(SAMPLE_RATE) / 1_000_000) as usize;
    let mut sound = vec![0f32; samples(total_us) * CHANNELS];
    for part in parts {
        cancelled(cancel)?;
        let Some(stream) = track_of(&part.clip, voices)? else {
            continue;
        };
        let mut heard = samples_of(&part.clip, stream, part.start_us, part.length_us, cancel)?;
        let gain = loudness_gain(&heard)?;
        let count = heard.len() / CHANNELS;
        for (index, sample) in heard.chunks_mut(CHANNELS).enumerate() {
            // From silence and back to it, in a line.
            let edge = index.min(count - 1 - index) as f32 / FADE as f32;
            for value in sample {
                *value = (*value * gain).clamp(-1.0, 1.0) * edge.min(1.0);
            }
        }
        let at = samples(part.at_us) * CHANNELS;
        if let Some(room) = sound.get_mut(at..) {
            for (to, from) in room.iter_mut().zip(&heard) {
                *to = (*to + from).clamp(-1.0, 1.0);
            }
        }
    }
    Ok(sound)
}

/// Writes `samples` (interleaved stereo at 48 kHz) as the M4A `out`: what the
/// page plays with the preview. `voices`: those of `samples`.
pub fn sound_file(samples: &[f32], voices: Voices, out: &Path) -> Result<PathBuf, EditError> {
    let (stream, packets) = aac_track(samples, voices.title(), PREVIEW_BPS)?;
    let mut writer = Writer::create(out, &[stream], Container::M4a, true)?;
    Sound::new(std::slice::from_ref(&packets), 0).write_until(&mut writer, i64::MAX)?;
    writer.finish()
}
