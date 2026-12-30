//! Video and audio settings, and default bitrate computation.

use crate::audio::devices::AudioDevice;

/// Reference point: 50 Mbps at 3440x1440@60.
const REFERENCE_BITRATE_BPS: u128 = 50_000_000;
const REFERENCE_PIXEL_RATE: u128 = 3440 * 1440 * 60;
const MIN_BITRATE_BPS: u64 = 8_000_000;
const MAX_BITRATE_BPS: u64 = 150_000_000;

/// Video codec, encoded by the graphics card ([`crate::encode`]). Written `hevc`,
/// `h264` or `av1` in the profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Codec {
    Hevc,
    H264,
    Av1,
}

/// Encoding and replay buffer settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoSettings {
    pub codec: Codec,
    pub fps: u32,
    /// Bitrate of the encoder when `auto_bitrate` is off. With it on, only
    /// an estimate for the size given to [`VideoSettings::default_for`]: the
    /// encoder's own is computed by [`encoder_settings`].
    pub bitrate_bps: u64,
    /// Whether the bitrate follows the encoded size and the frame rate
    /// ([`default_bitrate_bps`]) instead of being `bitrate_bps`.
    pub auto_bitrate: bool,
    /// Height of the encoded video; the width keeps the aspect ratio (see
    /// [`crate::scale::output_size`]). `None`, or a height that is not
    /// smaller than the captured one: the captured size.
    pub output_height: Option<u32>,
    pub keyframe_interval_s: u32,
    pub buffer_seconds: u32,
}

impl VideoSettings {
    /// Defaults for a given capture resolution: HEVC, 60 fps, bitrate
    /// proportional to pixel rate (and following the encoded size), native
    /// resolution, 1 s keyframe interval, 30 s buffer.
    pub fn default_for(width: u32, height: u32) -> VideoSettings {
        let fps = 60;
        VideoSettings {
            codec: Codec::Hevc,
            fps,
            bitrate_bps: default_bitrate_bps(width, height, fps),
            auto_bitrate: true,
            output_height: None,
            keyframe_interval_s: 1,
            buffer_seconds: 30,
        }
    }

    /// Approximate RAM needed by the replay buffer, in bytes.
    pub fn estimated_buffer_bytes(&self) -> u64 {
        self.bitrate_bps / 8 * u64::from(self.buffer_seconds)
    }
}

/// An audio track of the clips, in their fixed MP4 order (after the video).
/// Written `mix`, `game`, `voice`, `mic` or `gvm` in the profiles.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Track {
    /// Everything the user hears (all the system but us) plus the microphone.
    Mix,
    /// The game's process tree.
    Game,
    /// The Discord process tree.
    Voice,
    /// The microphone.
    Mic,
    /// Game, voice and microphone summed (without the other system sounds).
    #[serde(rename = "gvm")]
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

    /// Title of the MP4 track, in the files written now.
    pub fn title(self) -> &'static str {
        match self {
            Track::Mix => "Mix",
            Track::Game => "Game",
            Track::Voice => "Voice",
            Track::Mic => "Mic",
            Track::GameVoiceMic => "Game + Voice + Mic",
        }
    }

    /// Title of the MP4 track in the files written while the app named the
    /// tracks in French.
    fn legacy_title(self) -> &'static str {
        match self {
            Track::Mix => "Mix",
            Track::Game => "Jeu",
            Track::Voice => "Voix",
            Track::Mic => "Micro",
            Track::GameVoiceMic => "Jeu + Voix + Micro",
        }
    }

    /// The track an MP4 track title names: the title of [`Track::title`] or
    /// the former French one, exact case, spaces around ignored.
    pub fn from_title(title: &str) -> Option<Track> {
        let title = title.trim();
        Track::ALL
            .into_iter()
            .find(|track| track.title() == title || track.legacy_title() == title)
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
    /// The microphone chosen; `None`, or while it is not plugged in: the
    /// default one of Windows.
    pub input: Option<AudioDevice>,
}

impl Default for AudioSettings {
    /// The five tracks, game process taken from the captured window.
    fn default() -> Self {
        AudioSettings {
            tracks: Track::ALL.to_vec(),
            game_pid: None,
            mic: true,
            voice: true,
            input: None,
        }
    }
}

impl AudioSettings {
    /// The `tracks` in MP4 order without duplicates, minus [`Track::Mic`]
    /// when `!mic` and [`Track::Voice`] when `!voice`.
    pub fn with_tracks(
        tracks: &[Track],
        mic: bool,
        voice: bool,
        game_pid: Option<u32>,
    ) -> AudioSettings {
        let mut tracks = tracks.to_vec();
        tracks.sort();
        tracks.dedup();
        tracks.retain(|&t| !(!mic && t == Track::Mic || !voice && t == Track::Voice));
        AudioSettings {
            tracks,
            game_pid,
            mic,
            voice,
            input: None,
        }
    }

    /// These settings, with the microphone `input`.
    pub fn with_input(self, input: Option<AudioDevice>) -> AudioSettings {
        AudioSettings { input, ..self }
    }

    /// No audio at all.
    pub fn disabled() -> Self {
        AudioSettings {
            tracks: Vec::new(),
            ..AudioSettings::default()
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

/// The settings an encoder of frames of `size` is created with. `size` is
/// the encoded size (after any downscaling to `output_height`): with
/// `auto_bitrate`, the bitrate is recomputed for it and the frame rate
/// ([`default_bitrate_bps`]); otherwise `settings` unchanged.
pub fn encoder_settings(settings: &VideoSettings, size: (u32, u32)) -> VideoSettings {
    let mut settings = settings.clone();
    if settings.auto_bitrate {
        settings.bitrate_bps = default_bitrate_bps(size.0, size.1, settings.fps);
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_bitrate_follows_the_encoded_size_and_the_frame_rate() {
        // Whatever size the defaults were made for.
        let mut auto = VideoSettings::default_for(640, 360);
        assert!(auto.auto_bitrate);
        assert_eq!(auto.output_height, None);
        assert_eq!(
            encoder_settings(&auto, (1920, 1080)).bitrate_bps,
            default_bitrate_bps(1920, 1080, 60)
        );
        auto.fps = 120;
        let at_120 = encoder_settings(&auto, (3440, 1440));
        assert_eq!(at_120.bitrate_bps, 100_000_000);
        // Nothing else changes.
        auto.bitrate_bps = 100_000_000;
        assert_eq!(at_120, auto);
    }

    #[test]
    fn a_fixed_bitrate_is_kept_whatever_the_size() {
        let mut fixed = VideoSettings::default_for(3440, 1440);
        fixed.auto_bitrate = false;
        fixed.bitrate_bps = 40_000_000;
        for size in [(640, 360), (1920, 1080), (7680, 4320)] {
            assert_eq!(encoder_settings(&fixed, size), fixed, "{size:?}");
        }
    }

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
            ["Mix", "Game", "Voice", "Mic", "Game + Voice + Mic"]
        );
        // The clips recorded before keep their French titles: still known.
        for (title, track) in [
            ("Game", Track::Game),
            ("Jeu", Track::Game),
            (" Voix ", Track::Voice),
            ("Micro", Track::Mic),
            ("Mic", Track::Mic),
            ("Jeu + Voix + Micro", Track::GameVoiceMic),
            ("Game + Voice + Mic", Track::GameVoiceMic),
            ("Mix", Track::Mix),
        ] {
            assert_eq!(Track::from_title(title), Some(track), "{title}");
        }
        assert_eq!(Track::from_title("jeu"), None);
        assert_eq!(Track::from_title("Commentary"), None);
        let bitrates: Vec<_> = Track::ALL.iter().map(|t| t.bitrate_bps()).collect();
        assert_eq!(bitrates, [192_000, 160_000, 160_000, 160_000, 160_000]);
    }

    #[test]
    fn with_tracks_sorts_dedups_and_drops_the_disabled_sources() {
        let all = AudioSettings::with_tracks(&Track::ALL, true, true, Some(7));
        assert_eq!(
            all,
            AudioSettings {
                tracks: Track::ALL.to_vec(),
                game_pid: Some(7),
                ..AudioSettings::default()
            }
        );
        let some = AudioSettings::with_tracks(
            &[Track::GameVoiceMic, Track::Mic, Track::Mix, Track::Mic],
            true,
            true,
            None,
        );
        assert_eq!(some.tracks, [Track::Mix, Track::Mic, Track::GameVoiceMic]);
        let without = AudioSettings::with_tracks(&Track::ALL, false, false, None);
        assert_eq!(
            without.tracks,
            [Track::Mix, Track::Game, Track::GameVoiceMic]
        );
        assert!(!without.mic && !without.voice);
    }

    #[test]
    fn defaults() {
        let s = VideoSettings::default_for(3440, 1440);
        assert_eq!(
            (s.codec, s.fps, s.keyframe_interval_s, s.buffer_seconds),
            (Codec::Hevc, 60, 1, 30)
        );
        assert_eq!(s.estimated_buffer_bytes(), 187_500_000);
    }
}
