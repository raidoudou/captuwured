//! The share copies: the plan of the copy of a whole clip sent to a web
//! host (Fireshare, `.sxcu` uploaders) or put on the clipboard for Discord,
//! made by the precise export ([`crate::export`]).

use clipper_core::settings::{Codec, Track};

use crate::filters::even;
use crate::model::{Container, Quality};
use crate::plan::{
    AudioCodec, ExportPlan, MIN_PRECISE_BITRATE_BPS, OutTrack, SourceInfo, can_copy_video,
    discord_stem, to_keyframes,
};

/// Which share copy to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareCopy {
    /// The copy sent to a web host: at most 1080 high, at most 60 fps.
    Web,
    /// The copy for Discord: under `limit_bytes` (aimed at 95 % of it).
    Discord { limit_bytes: u64 },
}

/// The sound of a share copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareAudio {
    /// The Mix, else « Jeu + Voix + Micro », else the Game, else none.
    Default,
    /// The Game alone: never the voice nor the microphone.
    StripVoice,
}

/// Why a share copy cannot be made; the app tells the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ShareRefusal {
    /// The clip has no duration that can be read.
    #[error("the clip has no readable duration")]
    NoDuration,
    /// Too long for Discord even at the lowest tier: to be cut in the
    /// editor, or shared to Fireshare.
    #[error("too long for Discord")]
    TooLongForDiscord,
    /// The voice and the microphone cannot be left out: the clip has no
    /// Game track (to be shared from the editor).
    #[error("no game track to share without the voice")]
    NoGameTrack,
    /// The clip does not have the sound chosen ([`SoundChoice`]).
    #[error("the clip does not have this sound")]
    NoSuchSound,
}

/// The sound of a copy at the quality of the clip ([`original_plan`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundChoice {
    /// The game, the voices and the microphone, nothing else of the PC.
    Voices,
    /// The Mix: all the sound of the PC.
    Everything,
    /// The game alone.
    Game,
}

/// Highest height of a share copy, and of a Discord copy of the first tier.
const MAX_HEIGHT: u32 = 1080;
/// Highest frame rate of a share copy, and of a Discord copy of the first
/// tier.
const MAX_FPS: i32 = 60;
/// Video bitrate of a web copy of 1920 × 1080 at 60 fps; other sizes and
/// rates in proportion of their pixels per second.
const WEB_BITRATE_1080P60_BPS: u128 = 12_000_000;
/// Lowest video bitrate of a web copy.
const WEB_MIN_BITRATE_BPS: u64 = 4_000_000;
/// AAC bitrate of the sound of a Discord copy.
const DISCORD_AUDIO_BPS: u64 = 128_000;
/// Share of the Discord limit a copy aims at, in percent.
const DISCORD_AIM_PERCENT: u128 = 95;
/// Lowest video bitrate of a Discord copy at most 1080 high, 60 fps.
const DISCORD_1080_BPS: u64 = 2_500_000;
/// Lowest video bitrate of a Discord copy at most 720 high, 30 fps; below,
/// the clip is refused.
const DISCORD_720_BPS: u64 = 1_000_000;

/// The plan of the share copy `copy` of the whole clip `info`, named after
/// `source_stem` (the name of the clip without extension): precise, H.264,
/// `moov` first, with one audio track, the « Mix », made of the source track
/// `audio` picks.
///
/// - web: at most 1080 high (the format kept, sizes even, never enlarged),
///   at most 60 fps, `12 Mbit/s × pixels × fps / (1920 × 1080 × 60)` but at
///   least 4 Mbit/s, AAC 192 kbit/s, named `<name>`;
/// - Discord: aims at 95 % of the limit, the video getting what the AAC
///   128 kbit/s sound leaves; at least 2.5 Mbit/s: at most 1080 high and
///   60 fps, at least 1 Mbit/s: at most 720 high and 30 fps, less: refused.
///   The video bitrate is never above the web copy's of the same size and
///   rate. Named `<name> (Discord)`.
///
/// A clip without duration is refused. `rate_scale` multiplies the video
/// bitrate (the Discord tier is chosen on the uncapped bitrate times it):
/// 1.0, or 0.85 to make again a copy that came out too big.
pub fn share_plan(
    info: &SourceInfo,
    copy: ShareCopy,
    audio: ShareAudio,
    source_stem: &str,
    rate_scale: f32,
) -> Result<ExportPlan, ShareRefusal> {
    if info.duration_us <= 0 {
        return Err(ShareRefusal::NoDuration);
    }
    let duration_us = info.duration_us;
    let source = audio_source(info, audio)?;
    let scale = f64::from(rate_scale);
    // The Discord copy: what the limit leaves the video, and its tier.
    let discord = match copy {
        ShareCopy::Web => None,
        ShareCopy::Discord { limit_bytes } => {
            let aimed_bits = u128::from(limit_bytes) * 8 * DISCORD_AIM_PERCENT / 100;
            let total_bps =
                u64::try_from(aimed_bits * 1_000_000 / duration_us.unsigned_abs() as u128)
                    .unwrap_or(u64::MAX);
            let room = total_bps.saturating_sub(DISCORD_AUDIO_BPS);
            let tier = scaled(room, scale);
            let (max_height, max_fps) = if tier >= DISCORD_1080_BPS {
                (MAX_HEIGHT, MAX_FPS)
            } else if tier >= DISCORD_720_BPS {
                (720, 30)
            } else {
                return Err(ShareRefusal::TooLongForDiscord);
            };
            Some((room, max_height, max_fps))
        }
    };
    let (max_height, max_fps) = discord.map_or((MAX_HEIGHT, MAX_FPS), |(_, h, f)| (h, f));
    let (width, height) = fit_height(info.width, info.height, max_height);
    let fps = cap_fps(info.fps, max_fps);
    let web = web_bitrate(width, height, fps);
    let (video_bitrate_bps, audio_bitrate_bps, file_stem) = match discord {
        None => (
            scaled(web, scale),
            Track::Mix.bitrate_bps(),
            source_stem.to_string(),
        ),
        // Never more than the web copy of the same size and rate.
        Some((room, _, _)) => (
            scaled(room.min(web), scale),
            DISCORD_AUDIO_BPS,
            discord_stem(source_stem),
        ),
    };
    Ok(ExportPlan {
        quality: Quality::Precise,
        fast_allowed: false,
        segments_us: vec![(0, duration_us)],
        start_extra_ms: 0,
        removals_dropped: 0,
        duration_ms: (duration_us / 1000) as u64,
        width,
        height,
        codec: Codec::H264,
        video_bitrate_bps,
        fps,
        video_filter: format!("scale={width}:{height},setsar=1,format=nv12"),
        look: None,
        fade_in_ms: 0,
        fade_out_ms: 0,
        normalize: false,
        speeds: vec![1.0],
        moves: Vec::new(),
        overlay: None,
        audio: source
            .map(|index| OutTrack {
                title: Track::Mix.title().into(),
                track: Track::Mix,
                sources: vec![(index, 1.0)],
                default: true,
                bitrate_bps: audio_bitrate_bps,
            })
            .into_iter()
            .collect(),
        audio_codec: AudioCodec::Aac,
        has_video: true,
        container: Container::Mp4,
        faststart: true,
        file_stem,
        // The app checks the size of a Discord copy, and makes it again.
        max_bytes: None,
        warnings: Vec::new(),
    })
}

/// The sounds a copy of `info` can have, the one it has by default first.
/// The Mix is offered only without a voice track to add to the game: it
/// holds everything the PC played.
pub fn sound_choices(info: &SourceInfo) -> Vec<SoundChoice> {
    let has = |choice| !sound_sources(info, choice).is_empty();
    let voices = has(SoundChoice::Voices);
    [
        (SoundChoice::Voices, voices),
        (
            SoundChoice::Everything,
            !voices && has(SoundChoice::Everything),
        ),
        (SoundChoice::Game, has(SoundChoice::Game)),
    ]
    .into_iter()
    .filter_map(|(choice, offered)| offered.then_some(choice))
    .collect()
}

/// The streams the sound `choice` is made of, added together; none: the
/// clip does not have it.
fn sound_sources(info: &SourceInfo, choice: SoundChoice) -> Vec<usize> {
    let of = |tracks: &[Track]| -> Vec<usize> {
        info.tracks
            .iter()
            .filter(|source| tracks.contains(&source.track))
            .map(|source| source.stream_index)
            .collect()
    };
    match choice {
        SoundChoice::Voices => match info.gvm_stream {
            Some(combined) => vec![combined],
            None if of(&[Track::Voice, Track::Mic]).is_empty() => Vec::new(),
            None => of(&[Track::Game, Track::Voice, Track::Mic]),
        },
        SoundChoice::Everything => of(&[Track::Mix]),
        SoundChoice::Game => of(&[Track::Game]),
    }
}

/// The plan of the copy of the whole clip `info` at its own size, rate and
/// codec, with one audio track, `sound` (`None`: the first of
/// [`sound_choices`]), `moov` first, named `source_stem`. The video packets
/// are copied when they can be, else encoded again at the bitrate of the
/// clip.
///
/// `None`: the file has that one track at most, it goes untouched. Every
/// audio stream counts, those not recognized too: they may hold voices.
pub fn original_plan(
    info: &SourceInfo,
    sound: Option<SoundChoice>,
    source_stem: &str,
) -> Result<Option<ExportPlan>, ShareRefusal> {
    if info.duration_us <= 0 {
        return Err(ShareRefusal::NoDuration);
    }
    let sources = match sound.or_else(|| sound_choices(info).first().copied()) {
        None => Vec::new(),
        Some(choice) => {
            let sources = sound_sources(info, choice);
            if sources.is_empty() {
                return Err(match choice {
                    SoundChoice::Game => ShareRefusal::NoGameTrack,
                    _ => ShareRefusal::NoSuchSound,
                });
            }
            sources
        }
    };
    if info.audio_streams <= 1 {
        return Ok(None);
    }
    let fast = can_copy_video(info);
    let whole = vec![(0, info.duration_us)];
    let segments_us = if fast {
        to_keyframes(&whole, &info.keyframes_us).0
    } else {
        whole
    };
    let (width, height, video_bitrate_bps, video_filter) = if fast {
        (
            info.width,
            info.height,
            info.video_bitrate_bps,
            String::new(),
        )
    } else {
        let (width, height) = (even(info.width).max(2), even(info.height).max(2));
        (
            width,
            height,
            info.video_bitrate_bps.max(MIN_PRECISE_BITRATE_BPS),
            format!("scale={width}:{height},setsar=1,format=nv12"),
        )
    };
    Ok(Some(ExportPlan {
        quality: if fast { Quality::Fast } else { Quality::Precise },
        fast_allowed: fast,
        speeds: vec![1.0; segments_us.len()],
        segments_us,
        start_extra_ms: 0,
        removals_dropped: 0,
        duration_ms: (info.duration_us / 1000) as u64,
        width,
        height,
        codec: info.codec.unwrap_or(Codec::H264),
        video_bitrate_bps,
        fps: info.fps,
        video_filter,
        look: None,
        fade_in_ms: 0,
        fade_out_ms: 0,
        normalize: false,
        moves: Vec::new(),
        overlay: None,
        audio: vec![OutTrack {
            title: Track::Mix.title().into(),
            track: Track::Mix,
            sources: sources.into_iter().map(|index| (index, 1.0)).collect(),
            default: true,
            bitrate_bps: Track::Mix.bitrate_bps(),
        }],
        audio_codec: AudioCodec::Aac,
        has_video: true,
        container: Container::Mp4,
        faststart: true,
        file_stem: source_stem.to_string(),
        max_bytes: None,
        warnings: Vec::new(),
    }))
}

/// Whether the file `info` describes (`bytes` long) can be shared as it is
/// as `copy`: H.264, at most one audio track, at most 1080 high and, for
/// Discord, not over the limit. For an export of the editor.
pub fn fits_as_is(info: &SourceInfo, copy: ShareCopy, bytes: u64) -> bool {
    let small_enough = match copy {
        ShareCopy::Web => true,
        ShareCopy::Discord { limit_bytes } => bytes <= limit_bytes,
    };
    info.codec == Some(Codec::H264)
        && info.tracks.len() <= 1
        && info.height <= MAX_HEIGHT
        && small_enough
}

/// The stream of the source the sound of a share copy is made of; `None`:
/// a copy without sound.
fn audio_source(info: &SourceInfo, audio: ShareAudio) -> Result<Option<usize>, ShareRefusal> {
    let find = |track| {
        info.tracks
            .iter()
            .find(|source| source.track == track)
            .map(|source| source.stream_index)
    };
    match audio {
        ShareAudio::Default => Ok(find(Track::Mix)
            .or(info.gvm_stream)
            .or_else(|| find(Track::Game))),
        ShareAudio::StripVoice => find(Track::Game).map(Some).ok_or(ShareRefusal::NoGameTrack),
    }
}

/// The size of a picture of `width` × `height` brought to at most
/// `max_height` high, its format kept, both sides even; never enlarged.
fn fit_height(width: u32, height: u32, max_height: u32) -> (u32, u32) {
    if height <= max_height || height == 0 {
        return (even(width).max(2), even(height).max(2));
    }
    let out_height = even(max_height).max(2);
    let out_width =
        (u64::from(width) * u64::from(out_height) + u64::from(height) / 2) / u64::from(height);
    (
        even(u32::try_from(out_width).unwrap_or(u32::MAX)).max(2),
        out_height,
    )
}

/// `fps` capped at `max` frames per second (a rate that is not one: `max`).
fn cap_fps((num, den): (i32, i32), max: i32) -> (i32, i32) {
    if num <= 0 || den <= 0 || i64::from(num) > i64::from(max) * i64::from(den) {
        (max, 1)
    } else {
        (num, den)
    }
}

/// Video bitrate of a web copy of `width` × `height` at `fps`.
fn web_bitrate(width: u32, height: u32, (num, den): (i32, i32)) -> u64 {
    let rate = u128::from(width)
        * u128::from(height)
        * u128::from(num.unsigned_abs())
        * WEB_BITRATE_1080P60_BPS;
    let full = 1920 * 1080 * 60 * u128::from(den.unsigned_abs());
    let bitrate = u64::try_from(rate.checked_div(full).unwrap_or(0)).unwrap_or(u64::MAX);
    bitrate.max(WEB_MIN_BITRATE_BPS)
}

/// `bitrate × scale`, exact at 1.0.
fn scaled(bitrate: u64, scale: f64) -> u64 {
    if scale == 1.0 {
        bitrate
    } else {
        (bitrate as f64 * scale) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::SourceTrack;

    const MIX: usize = 1;
    const GAME: usize = 2;
    const VOICE: usize = 3;
    const MIC: usize = 4;
    const GVM: usize = 5;
    const MIB: u64 = 1024 * 1024;
    const STEM: &str = "Jeu 2026-12-13 21-04-00";

    /// A clip with `tracks`; a « Jeu + Voix + Micro » among them is set
    /// apart, as [`crate::analyze`] does.
    fn info(width: u32, height: u32, seconds: i64, tracks: &[(usize, Track)]) -> SourceInfo {
        let is_gvm = |track: &Track| *track == Track::GameVoiceMic;
        SourceInfo {
            gvm_stream: tracks
                .iter()
                .find(|(_, track)| is_gvm(track))
                .map(|&(index, _)| index),
            audio_streams: tracks.len(),
            duration_us: seconds * 1_000_000,
            width,
            height,
            fps: (60, 1),
            codec: Some(Codec::Hevc),
            video_bitrate_bps: 50_000_000,
            has_b_frames: false,
            keyframes_us: (0..seconds).map(|s| s * 1_000_000).collect(),
            tracks: tracks
                .iter()
                .filter(|(_, track)| !is_gvm(track))
                .map(|&(stream_index, track)| SourceTrack {
                    stream_index,
                    track,
                })
                .collect(),
        }
    }

    fn recording() -> Vec<(usize, Track)> {
        vec![
            (MIX, Track::Mix),
            (GAME, Track::Game),
            (VOICE, Track::Voice),
            (MIC, Track::Mic),
            (GVM, Track::GameVoiceMic),
        ]
    }

    fn web(info: &SourceInfo) -> ExportPlan {
        share_plan(info, ShareCopy::Web, ShareAudio::Default, STEM, 1.0).unwrap()
    }

    fn discord(info: &SourceInfo, limit_bytes: u64) -> Result<ExportPlan, ShareRefusal> {
        share_plan(
            info,
            ShareCopy::Discord { limit_bytes },
            ShareAudio::Default,
            STEM,
            1.0,
        )
    }

    /// The one audio track of a share copy, made of the source `index`.
    fn mix_of(index: usize, bitrate_bps: u64) -> Vec<OutTrack> {
        vec![OutTrack {
            title: "Mix".into(),
            track: Track::Mix,
            sources: vec![(index, 1.0)],
            default: true,
            bitrate_bps,
        }]
    }

    /// The sources of the one track of an original copy; `None`: the file
    /// goes untouched.
    fn sources(info: &SourceInfo, sound: Option<SoundChoice>) -> Option<Vec<(usize, f32)>> {
        let mut plan = original_plan(info, sound, STEM).unwrap()?;
        assert_eq!(plan.audio.len(), 1);
        Some(plan.audio.remove(0).sources)
    }

    #[test]
    fn the_sounds_offered_are_those_of_the_clip() {
        use SoundChoice::{Everything, Game, Voices};
        let choices = |tracks: &[(usize, Track)]| sound_choices(&info(1920, 1080, 10, tracks));
        assert_eq!(choices(&recording()), [Voices, Game]);
        assert_eq!(
            choices(&[(MIX, Track::Mix), (GAME, Track::Game)]),
            [Everything, Game]
        );
        assert_eq!(choices(&[(MIX, Track::Mix)]), [Everything]);
        assert_eq!(choices(&[(GAME, Track::Game)]), [Game]);
        assert_eq!(
            choices(&[(GAME, Track::Game), (MIC, Track::Mic)]),
            [Voices, Game]
        );
        assert_eq!(choices(&[]), []);
    }

    #[test]
    fn the_voices_are_the_combined_track_else_the_three_added() {
        let voices = Some(SoundChoice::Voices);
        let all = info(1920, 1080, 10, &recording());
        assert_eq!(sources(&all, voices), Some(vec![(GVM, 1.0)]));
        let apart = info(1920, 1080, 10, &recording()[..4]);
        assert_eq!(
            sources(&apart, voices),
            Some(vec![(GAME, 1.0), (VOICE, 1.0), (MIC, 1.0)])
        );
        // Nothing chosen: the first choice.
        assert_eq!(sources(&all, None), Some(vec![(GVM, 1.0)]));
    }

    #[test]
    fn a_file_of_one_track_goes_untouched() {
        let one = info(1920, 1080, 10, &[(MIX, Track::Mix)]);
        assert_eq!(sources(&one, Some(SoundChoice::Everything)), None);
        assert_eq!(sources(&one, None), None);
        assert_eq!(sources(&info(1920, 1080, 10, &[]), None), None);
    }

    #[test]
    fn game_only_never_keeps_a_track_that_was_not_recognized() {
        let game = Some(SoundChoice::Game);
        let hidden = info(
            1920,
            1080,
            10,
            &[(GAME, Track::Game), (GVM, Track::GameVoiceMic)],
        );
        assert_eq!(sources(&hidden, game), Some(vec![(GAME, 1.0)]));
        let mut unknown = info(1920, 1080, 10, &[(GAME, Track::Game)]);
        unknown.audio_streams = 2;
        assert_eq!(sources(&unknown, game), Some(vec![(GAME, 1.0)]));
        assert_eq!(
            original_plan(&info(1920, 1080, 10, &[(MIX, Track::Mix)]), game, STEM),
            Err(ShareRefusal::NoGameTrack)
        );
        assert_eq!(
            original_plan(
                &info(1920, 1080, 10, &[(GAME, Track::Game)]),
                Some(SoundChoice::Voices),
                STEM
            ),
            Err(ShareRefusal::NoSuchSound)
        );
    }

    #[test]
    fn an_original_copy_keeps_the_picture_as_it_is() {
        let mut clip = info(3440, 1440, 40, &recording());
        clip.fps = (120, 1);
        let plan = original_plan(&clip, None, STEM).unwrap().unwrap();
        assert_eq!(plan.quality, Quality::Fast);
        assert_eq!((plan.width, plan.height), (3440, 1440));
        assert_eq!((plan.fps, plan.codec), ((120, 1), Codec::Hevc));
        assert_eq!(plan.segments_us, vec![(0, 40_000_000)]);
        assert_eq!(plan.duration_ms, 40_000);
        assert!(plan.faststart);
        assert_eq!(plan.audio, mix_of(GVM, 192_000));
        assert_eq!(plan.file_stem, STEM);

        // Its packets cannot be copied: encoded again, at its own size.
        clip.has_b_frames = true;
        let plan = original_plan(&clip, None, STEM).unwrap().unwrap();
        assert_eq!(plan.quality, Quality::Precise);
        assert_eq!((plan.width, plan.height), (3440, 1440));
        assert_eq!((plan.fps, plan.codec), ((120, 1), Codec::Hevc));
        assert_eq!(plan.video_bitrate_bps, 50_000_000);
        clip.duration_us = 0;
        assert_eq!(
            original_plan(&clip, None, STEM),
            Err(ShareRefusal::NoDuration)
        );
    }

    #[test]
    fn web_plan_scales_to_1080() {
        let plan = web(&info(3440, 1440, 40, &recording()));
        assert_eq!((plan.width, plan.height), (2580, 1080));
        assert_eq!(plan.video_filter, "scale=2580:1080,setsar=1,format=nv12");
        // 12 Mbit/s × (2580 × 1080 × 60) / (1920 × 1080 × 60).
        assert_eq!(plan.video_bitrate_bps, 16_125_000);
        assert_eq!(plan.fps, (60, 1));
        assert_eq!(plan.quality, Quality::Precise);
        assert!(!plan.fast_allowed);
        assert_eq!(plan.codec, Codec::H264);
        assert!(plan.faststart);
        assert_eq!(plan.segments_us, vec![(0, 40_000_000)]);
        assert_eq!(plan.duration_ms, 40_000);
        assert_eq!(plan.start_extra_ms, 0);
        assert_eq!(plan.removals_dropped, 0);
        assert!(plan.warnings.is_empty());
        assert_eq!(plan.audio, mix_of(MIX, 192_000));
        assert_eq!(plan.file_stem, STEM);

        // Not enlarged; the bitrate never under 4 Mbit/s.
        let mut small = info(1280, 720, 40, &recording());
        small.fps = (30, 1);
        let plan = web(&small);
        assert_eq!((plan.width, plan.height), (1280, 720));
        assert_eq!(plan.video_filter, "scale=1280:720,setsar=1,format=nv12");
        assert_eq!(plan.fps, (30, 1));
        assert_eq!(plan.video_bitrate_bps, 4_000_000);

        // The frame rate is capped at 60; the bitrate follows it.
        let mut fast = info(1920, 1080, 40, &recording());
        fast.fps = (144, 1);
        let plan = web(&fast);
        assert_eq!(plan.fps, (60, 1));
        assert_eq!(plan.video_bitrate_bps, 12_000_000);
        // 59.94 fps stays.
        fast.fps = (60_000, 1_001);
        assert_eq!(web(&fast).fps, (60_000, 1_001));

        // An odd size is made even, the format kept.
        let plan = web(&info(1281, 721, 40, &recording()));
        assert_eq!((plan.width, plan.height), (1280, 720));
        let plan = web(&info(2560, 1600, 40, &recording()));
        assert_eq!((plan.width, plan.height), (1728, 1080));

        // The retry scale lowers the bitrate.
        let scaled = share_plan(
            &info(1920, 1080, 40, &recording()),
            ShareCopy::Web,
            ShareAudio::Default,
            STEM,
            0.85,
        )
        .unwrap();
        assert_eq!(scaled.video_bitrate_bps, 10_200_000);
    }

    #[test]
    fn discord_ladder() {
        let limit = 20 * MIB;
        // 20 MiB × 0.95 × 8 = 159 383 552 bits.
        let short = discord(&info(3440, 1440, 30, &recording()), limit).unwrap();
        assert_eq!((short.width, short.height), (2580, 1080));
        assert_eq!(short.fps, (60, 1));
        assert_eq!(short.video_bitrate_bps, 159_383_552 / 30 - 128_000);
        assert_eq!(short.video_filter, "scale=2580:1080,setsar=1,format=nv12");
        assert_eq!(short.audio, mix_of(MIX, 128_000));
        assert_eq!(short.codec, Codec::H264);
        assert!(short.faststart);
        assert_eq!(short.segments_us, vec![(0, 30_000_000)]);
        assert_eq!(short.file_stem, format!("{STEM} (Discord)"));

        let middle = discord(&info(3440, 1440, 90, &recording()), limit).unwrap();
        assert_eq!((middle.width, middle.height), (1720, 720));
        assert_eq!(middle.fps, (30, 1));
        assert_eq!(middle.video_bitrate_bps, 159_383_552 / 90 - 128_000);
        assert_eq!(middle.video_filter, "scale=1720:720,setsar=1,format=nv12");

        assert!(discord(&info(3440, 1440, 180, &recording()), limit).is_err());

        // The retry at 85 % lowers the bitrate, and may lower the tier.
        // 56 s: 2.72 Mbit/s, then 2.31 Mbit/s.
        let retry = share_plan(
            &info(3440, 1440, 56, &recording()),
            ShareCopy::Discord { limit_bytes: limit },
            ShareAudio::Default,
            STEM,
            0.85,
        )
        .unwrap();
        let full = 159_383_552 / 56 - 128_000;
        assert_eq!(
            retry.video_bitrate_bps,
            (full as f64 * f64::from(0.85f32)) as u64
        );
        assert_eq!((retry.height, retry.fps), (720, (30, 1)));
        let first = discord(&info(3440, 1440, 56, &recording()), limit).unwrap();
        assert_eq!((first.height, first.video_bitrate_bps), (1080, full));
    }

    #[test]
    fn a_clip_too_long_for_discord_is_refused() {
        // 5 minutes at 10 MiB.
        let refused = discord(&info(1920, 1080, 300, &recording()), 10 * MIB).unwrap_err();
        assert_eq!(refused, ShareRefusal::TooLongForDiscord);
    }

    #[test]
    fn share_audio_follows_the_rule() {
        let audio = |tracks: &[(usize, Track)], audio| {
            share_plan(
                &info(1920, 1080, 30, tracks),
                ShareCopy::Web,
                audio,
                STEM,
                1.0,
            )
            .unwrap()
            .audio
        };
        let d = ShareAudio::Default;
        assert_eq!(audio(&recording(), d), mix_of(MIX, 192_000));
        assert_eq!(
            audio(&[(1, Track::GameVoiceMic), (2, Track::Game)], d),
            mix_of(1, 192_000)
        );
        assert_eq!(audio(&[(1, Track::Game)], d), mix_of(1, 192_000));
        assert_eq!(
            audio(&[(1, Track::Voice), (2, Track::Mic)], d),
            vec![],
            "neither Mix, nor Game"
        );
        assert_eq!(audio(&[], d), vec![]);
        assert_eq!(
            audio(
                &[
                    (MIX, Track::Mix),
                    (GAME, Track::Game),
                    (VOICE, Track::Voice)
                ],
                ShareAudio::StripVoice
            ),
            mix_of(GAME, 192_000)
        );
        // For Discord: 128 kbit/s.
        let plan = share_plan(
            &info(1920, 1080, 30, &recording()),
            ShareCopy::Discord {
                limit_bytes: 20 * MIB,
            },
            ShareAudio::StripVoice,
            STEM,
            1.0,
        )
        .unwrap();
        assert_eq!(plan.audio, mix_of(GAME, 128_000));
    }

    #[test]
    fn strip_voice_without_a_game_track_is_refused() {
        for tracks in [
            vec![(MIX, Track::Mix), (VOICE, Track::Voice)],
            vec![(GVM, Track::GameVoiceMic)],
            vec![],
        ] {
            for copy in [
                ShareCopy::Web,
                ShareCopy::Discord {
                    limit_bytes: 20 * MIB,
                },
            ] {
                let refused = share_plan(
                    &info(1920, 1080, 30, &tracks),
                    copy,
                    ShareAudio::StripVoice,
                    STEM,
                    1.0,
                )
                .unwrap_err();
                assert_eq!(refused, ShareRefusal::NoGameTrack, "{tracks:?} {copy:?}");
            }
        }
    }

    #[test]
    fn discord_stem_replaces_other_suffixes() {
        assert_eq!(
            discord_stem("Jeu 2026-12-13 21-04-00 (edited) (2)"),
            "Jeu 2026-12-13 21-04-00 (Discord)"
        );
        assert_eq!(
            discord_stem("Jeu 2026-12-13 21-04-00"),
            "Jeu 2026-12-13 21-04-00 (Discord)"
        );
        assert_eq!(
            discord_stem("Jeu 2026-12-13 21-04-00 (Discord) (3)"),
            "Jeu 2026-12-13 21-04-00 (Discord)"
        );
        assert_eq!(
            discord_stem("Jeu 2026-12-13 21-04-00 (vertical)"),
            "Jeu 2026-12-13 21-04-00 (Discord)"
        );
        // A number that is not a copy's is part of the name.
        assert_eq!(discord_stem("X (2)"), "X (2) (Discord)");
    }

    #[test]
    fn fits_as_is_cases() {
        let mut export = info(1920, 1080, 30, &[(MIX, Track::Mix)]);
        export.codec = Some(Codec::H264);
        let discord = |limit_bytes| ShareCopy::Discord { limit_bytes };
        assert!(fits_as_is(&export, ShareCopy::Web, 900 * MIB));
        assert!(fits_as_is(&export, discord(10 * MIB), 10 * MIB));
        assert!(!fits_as_is(&export, discord(10 * MIB), 10 * MIB + 1));
        // Without sound: still one copy to send as is.
        let mut silent = export.clone();
        silent.tracks.clear();
        assert!(fits_as_is(&silent, ShareCopy::Web, MIB));
        // HEVC, AV1 or unknown: re-encoded.
        for codec in [Some(Codec::Hevc), Some(Codec::Av1), None] {
            let mut other = export.clone();
            other.codec = codec;
            assert!(!fits_as_is(&other, ShareCopy::Web, MIB), "{codec:?}");
        }
        // Higher than 1080.
        let mut tall = export.clone();
        tall.height = 1440;
        assert!(!fits_as_is(&tall, ShareCopy::Web, MIB));
        // Several audio tracks.
        let mut tracks = export.clone();
        tracks.tracks = info(1920, 1080, 30, &recording()).tracks;
        assert!(!fits_as_is(&tracks, ShareCopy::Web, MIB));
    }

    #[test]
    fn a_short_discord_copy_is_capped_at_the_web_bitrate() {
        // 2 s at 20 MiB: about 79.6 Mbit/s of room.
        let plan = discord(&info(1920, 1080, 2, &recording()), 20 * MIB).unwrap();
        assert_eq!((plan.width, plan.height, plan.fps), (1920, 1080, (60, 1)));
        assert_eq!(plan.video_bitrate_bps, 12_000_000);
        // The retry still lowers it.
        let retry = share_plan(
            &info(1920, 1080, 2, &recording()),
            ShareCopy::Discord {
                limit_bytes: 20 * MIB,
            },
            ShareAudio::Default,
            STEM,
            0.85,
        )
        .unwrap();
        assert_eq!(
            retry.video_bitrate_bps,
            (12_000_000f64 * f64::from(0.85f32)) as u64
        );
        // Ultrawide: the web copy's 16.125 Mbit/s.
        let wide = discord(&info(3440, 1440, 2, &recording()), 20 * MIB).unwrap();
        assert_eq!(wide.video_bitrate_bps, 16_125_000);
    }

    #[test]
    fn a_clip_without_duration_is_refused() {
        for copy in [
            ShareCopy::Web,
            ShareCopy::Discord {
                limit_bytes: 20 * MIB,
            },
        ] {
            let refused = share_plan(
                &info(1920, 1080, 0, &recording()),
                copy,
                ShareAudio::Default,
                STEM,
                1.0,
            )
            .unwrap_err();
            assert_eq!(refused, ShareRefusal::NoDuration);
            let mut negative = info(1920, 1080, 10, &recording());
            negative.duration_us = -1;
            assert!(
                share_plan(&negative, copy, ShareAudio::Default, STEM, 1.0).is_err(),
                "{copy:?}"
            );
        }
    }

    #[test]
    fn export_stems_drop_the_discord_suffix() {
        use crate::model::FormatKind;
        assert_eq!(
            crate::export_stem("X (Discord)", FormatKind::Original, "edited"),
            "X (edited)"
        );
        assert_eq!(crate::DISCORD, " (Discord)");
    }
}
