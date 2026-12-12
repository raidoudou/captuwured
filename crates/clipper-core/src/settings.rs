//! Video and audio settings, and default bitrate computation.

/// Reference point: 50 Mbps at 3440x1440@60.
const REFERENCE_BITRATE_BPS: u128 = 50_000_000;
const REFERENCE_PIXEL_RATE: u128 = 3440 * 1440 * 60;
const MIN_BITRATE_BPS: u64 = 8_000_000;
const MAX_BITRATE_BPS: u64 = 150_000_000;

/// Video codec, encoded with the AMD AMF hardware encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Hevc,
    H264,
    Av1,
}

impl Codec {
    /// Name of the matching FFmpeg encoder.
    pub fn ffmpeg_encoder_name(self) -> &'static str {
        match self {
            Codec::Hevc => "hevc_amf",
            Codec::H264 => "h264_amf",
            Codec::Av1 => "av1_amf",
        }
    }
}

/// Encoding and replay buffer settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoSettings {
    pub codec: Codec,
    pub fps: u32,
    pub bitrate_bps: u64,
    pub keyframe_interval_s: u32,
    pub buffer_seconds: u32,
}

impl VideoSettings {
    /// Defaults for a given capture resolution: HEVC, 60 fps, bitrate
    /// proportional to pixel rate, 1 s keyframe interval, 120 s buffer.
    pub fn default_for(width: u32, height: u32) -> VideoSettings {
        let fps = 60;
        VideoSettings {
            codec: Codec::Hevc,
            fps,
            bitrate_bps: default_bitrate_bps(width, height, fps),
            keyframe_interval_s: 1,
            buffer_seconds: 120,
        }
    }

    /// Approximate RAM needed by the replay buffer, in bytes.
    pub fn estimated_buffer_bytes(&self) -> u64 {
        self.bitrate_bps / 8 * u64::from(self.buffer_seconds)
    }
}

/// An audio track of the clips, in their fixed MP4 order (after the video).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Track {
    /// Everything the user hears (all the system but us) plus the microphone.
    Mix,
    /// The game's process tree.
    Game,
    /// The Discord process tree.
    Voice,
    /// The default microphone.
    Mic,
    /// Game, voice and microphone summed (without the other system sounds).
    GameVoiceMic,
}

impl Track {
    /// Every track, in MP4 order.
    pub const ALL: [Track; 5] = [
        Track::Mix,
        Track::Game,
        Track::Voice,
        Track::Mic,
        Track::GameVoiceMic,
    ];

    /// Title of the MP4 track.
    pub fn title(self) -> &'static str {
        match self {
            Track::Mix => "Mix",
            Track::Game => "Jeu",
            Track::Voice => "Voix",
            Track::Mic => "Micro",
            Track::GameVoiceMic => "Jeu + Voix + Micro",
        }
    }

    /// AAC bitrate: 192 kbit/s for the mix, 160 kbit/s for the others.
    pub fn bitrate_bps(self) -> u64 {
        match self {
            Track::Mix => 192_000,
            _ => 160_000,
        }
    }
}

/// Which audio tracks to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSettings {
    /// Wanted tracks (any order; recorded in [`Track::ALL`] order).
    pub tracks: Vec<Track>,
    /// Process of the game, for [`Track::Game`] and [`Track::GameVoiceMic`].
    /// `None`: taken from the captured window, if a window is captured.
    pub game_pid: Option<u32>,
    /// `false`: the microphone is not captured at all, in any track.
    pub mic: bool,
    /// `false`: Discord is not captured on its own: no [`Track::Voice`], no
    /// Discord in [`Track::GameVoiceMic`]. It stays in [`Track::Mix`], which
    /// is everything the user hears.
    pub voice: bool,
}

impl Default for AudioSettings {
    /// The five tracks, game process taken from the captured window.
    fn default() -> Self {
        AudioSettings {
            tracks: Track::ALL.to_vec(),
            game_pid: None,
            mic: true,
            voice: true,
        }
    }
}

impl AudioSettings {
    /// No audio at all.
    pub fn disabled() -> Self {
        AudioSettings {
            tracks: Vec::new(),
            game_pid: None,
            mic: true,
            voice: true,
        }
    }
}

/// Default bitrate: 50 Mbps at 3440x1440@60, scaled by pixel rate, rounded,
/// clamped to [8 Mbps, 150 Mbps].
pub fn default_bitrate_bps(width: u32, height: u32, fps: u32) -> u64 {
    let pixel_rate = u128::from(width) * u128::from(height) * u128::from(fps);
    let scaled =
        (REFERENCE_BITRATE_BPS * pixel_rate + REFERENCE_PIXEL_RATE / 2) / REFERENCE_PIXEL_RATE;
    u64::try_from(scaled)
        .unwrap_or(u64::MAX)
        .clamp(MIN_BITRATE_BPS, MAX_BITRATE_BPS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitrate_reference_point() {
        assert_eq!(default_bitrate_bps(3440, 1440, 60), 50_000_000);
    }

    #[test]
    fn bitrate_scales_with_pixel_rate() {
        let b = default_bitrate_bps(1920, 1080, 60);
        assert!((20_000_000..=22_000_000).contains(&b)); // 1080p60 ≈ 20.9 Mbps
        assert_eq!(default_bitrate_bps(3440, 1440, 120), 100_000_000);
    }

    #[test]
    fn bitrate_has_floor_and_ceiling() {
        assert_eq!(default_bitrate_bps(640, 360, 30), 8_000_000);
        assert_eq!(default_bitrate_bps(7680, 4320, 120), 150_000_000);
    }

    #[test]
    fn audio_defaults_and_track_properties() {
        let all = AudioSettings::default();
        assert_eq!(all.tracks, Track::ALL);
        assert_eq!(all.game_pid, None);
        assert!(AudioSettings::disabled().tracks.is_empty());
        assert_eq!(AudioSettings::disabled().game_pid, None);
        assert!(all.mic && all.voice);
        assert!(AudioSettings::disabled().mic && AudioSettings::disabled().voice);
        let titles: Vec<_> = Track::ALL.iter().map(|t| t.title()).collect();
        assert_eq!(
            titles,
            ["Mix", "Jeu", "Voix", "Micro", "Jeu + Voix + Micro"]
        );
        let bitrates: Vec<_> = Track::ALL.iter().map(|t| t.bitrate_bps()).collect();
        assert_eq!(bitrates, [192_000, 160_000, 160_000, 160_000, 160_000]);
    }

    #[test]
    fn defaults() {
        let s = VideoSettings::default_for(3440, 1440);
        assert_eq!(
            (s.codec, s.fps, s.keyframe_interval_s, s.buffer_seconds),
            (Codec::Hevc, 60, 1, 120)
        );
        assert_eq!(s.estimated_buffer_bytes(), 750_000_000);
    }
}
