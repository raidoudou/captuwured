//! The export plan: what an export of an edit writes, computed by the core
//! alone. The front shows it as is (fast-mode cuts, warnings) and never moves
//! cuts to keyframes itself.

use std::path::PathBuf;

use clipper_core::library::{EDITED_WORD, is_edited_word};
use clipper_core::settings::{Codec, Track};
use serde::Serialize;

use crate::EditError;
use crate::filters::{
    Finish, VERTICAL_HEIGHT, VERTICAL_WIDTH, even, finished, fit_crop, lanczos_scaled_to,
    moving_filter, scaled_to, vertical_frame, video_filter_to,
};
use crate::look::look_filter;
use crate::model::{AudioMode, Container, EditState, Format, FormatKind, Quality, Rect};
use crate::moves::FrameKey;
use crate::presets::{Preset, PresetAudio, PresetCodec};

/// Tallest animated GIF, in pixels: a taller image is scaled down.
pub const GIF_MAX_HEIGHT: u32 = 480;
/// Highest frame rate of an animated GIF: a slower clip keeps its own.
pub const GIF_FPS: i32 = 15;
/// Length of an animated GIF beyond which the plan warns, in seconds.
pub const GIF_WARN_S: u64 = 30;

/// What an export plan warns of; the app puts it into words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanWarning {
    /// Removed passages the fast export keeps anyway: too short for it
    /// (how many; at least 1).
    RemovalsKept(u32),
    /// Longer than the preset's limit (`max_duration_s`, in seconds): the
    /// platform may refuse the copy.
    LongerThan(u32),
    /// An animated GIF longer than [`GIF_WARN_S`]: a very heavy file.
    LongGif,
    /// Too long for the size limit of the preset (`max_size_mb`, in MiB):
    /// even small and at the lowest bitrate, the copy may be larger.
    TooLongForSize(u32),
}

/// What the export needs to know of its source (read by the clip analysis).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceInfo {
    pub duration_us: i64,
    pub width: u32,
    pub height: u32,
    /// Frame rate, `(numerator, denominator)`.
    pub fps: (i32, i32),
    /// `None`: a codec the app does not encode.
    pub codec: Option<Codec>,
    pub video_bitrate_bps: u64,
    pub has_b_frames: bool,
    /// Times of the video keyframes, sorted.
    pub keyframes_us: Vec<i64>,
    /// The recognized audio tracks ([`Track::GameVoiceMic`] is never listed).
    pub tracks: Vec<SourceTrack>,
    /// Stream of the « Jeu + Voix + Micro » track, kept apart from `tracks`
    /// (the editor does not show it): the sound of a share copy of a clip
    /// without Mix. Not shown to the front.
    #[serde(skip)]
    pub gvm_stream: Option<usize>,
    /// How many audio streams the file has, those not recognized included.
    /// Not shown to the front.
    #[serde(skip)]
    pub audio_streams: usize,
}

/// One audio track of the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SourceTrack {
    pub stream_index: usize,
    pub track: Track,
}

/// Everything an export writes.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExportPlan {
    /// The quality used: [`Quality::Precise`] whenever fast is not allowed.
    pub quality: Quality,
    /// Whether this edit can be exported without re-encoding the video.
    pub fast_allowed: bool,
    /// Parts of the source written, in µs; in fast mode, with their starts
    /// moved back to keyframes.
    pub segments_us: Vec<(i64, i64)>,
    /// How much earlier than asked the copy starts (fast mode), in ms.
    pub start_extra_ms: u64,
    /// Removed passages kept anyway by the fast mode (too short).
    pub removals_dropped: u32,
    /// Length of the copy: of each part, its length divided by its speed.
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    pub codec: Codec,
    pub video_bitrate_bps: u64,
    /// Frame rate of the copy, `(numerator, denominator)`: the source's, or
    /// lower for a share copy or a GIF. Not shown to the front.
    #[serde(skip)]
    pub fps: (i32, i32),
    /// FFmpeg video filter of the precise export, the look and the fades
    /// included; empty in fast mode and without video.
    pub video_filter: String,
    /// The filters of the look ([`look_filter`]), as `video_filter` has
    /// them; `None`: a neutral look, or no picture. Not shown to the front.
    #[serde(skip)]
    pub look: Option<String>,
    /// Fade from black and from silence at the start, in ms; 0: none. Not
    /// shown to the front.
    #[serde(skip)]
    pub fade_in_ms: u32,
    /// Fade to black and to silence at the end, in ms; 0: none. Not shown
    /// to the front.
    #[serde(skip)]
    pub fade_out_ms: u32,
    /// Whether the loudness of the sound is normalised (never without
    /// sound). Not shown to the front.
    #[serde(skip)]
    pub normalize: bool,
    /// The speed of each part of `segments_us`, in order. Not shown to the
    /// front.
    #[serde(skip)]
    pub speeds: Vec<f64>,
    /// The positions of the vertical frame, at moments of the source, when
    /// it moves: each picture is cut there before `video_filter`. Empty
    /// otherwise. Not shown to the front.
    #[serde(skip)]
    pub moves: Vec<FrameKey>,
    /// The picture drawn over those of the copy (a transparent PNG of the
    /// size of the copy); `None`: nothing is drawn. Not shown to the front.
    #[serde(skip)]
    pub overlay: Option<PathBuf>,
    /// Audio tracks of the copy, in order; none in a GIF.
    pub audio: Vec<OutTrack>,
    /// Codec of the audio tracks.
    pub audio_codec: AudioCodec,
    /// Whether the copy has a video stream (not an M4A: `width` and `height`
    /// are then 0).
    pub has_video: bool,
    /// Container of the copy.
    pub container: Container,
    /// `moov` at the start of the file (a vertical MP4, an M4A).
    pub faststart: bool,
    /// File name of the copy, without ` (2)` and without extension.
    pub file_stem: String,
    /// The size limit of the preset, in bytes: a copy that comes out
    /// larger is made again at a lower video bitrate ([`crate::export`]).
    /// `None`: no limit. Not shown to the front.
    #[serde(skip)]
    pub max_bytes: Option<u64>,
    /// Not sent as is: the app sends them in words.
    #[serde(skip)]
    pub warnings: Vec<PlanWarning>,
}

/// Codec of the audio tracks of a copy: AAC, Opus in a WebM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioCodec {
    Aac,
    Opus,
}

/// One audio track of the copy: the sum of `sources` (`(stream_index, gain)`,
/// gain 0 when muted).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutTrack {
    pub title: String,
    pub track: Track,
    pub sources: Vec<(usize, f32)>,
    /// Whether the track has the « default » disposition (the Mix only).
    pub default: bool,
    /// AAC bitrate: [`Track::bitrate_bps`], lower for a Discord copy. Not
    /// shown to the front.
    #[serde(skip)]
    pub bitrate_bps: u64,
}

/// Whether the video packets of `info` can be copied into another file as
/// they are.
pub(crate) fn can_copy_video(info: &SourceInfo) -> bool {
    !info.has_b_frames && info.codec.is_some() && !info.keyframes_us.is_empty()
}

/// The plan of the export of `state` (validated first) from `info`, with
/// `preset` (one of `state`'s format). `source_stem`: name of the original
/// without extension; `edited`: the word of the suffix of an edited copy in
/// the language in use ([`export_stem`]).
pub fn plan_export(
    state: &EditState,
    info: &SourceInfo,
    preset: &Preset,
    source_stem: &str,
    edited: &str,
) -> Result<ExportPlan, EditError> {
    let state = state.clone().validate()?;
    let kind = state.format.kind();
    if preset.format != kind {
        return Err(EditError::Invalid(format!(
            "preset {:?} is for {:?}, not {kind:?}",
            preset.name, preset.format
        )));
    }
    let vertical = kind.is_vertical();
    let container = state.container;
    let has_video = container != Container::M4a;
    // The kept parts, each at its speed. A look, a fade, a speed or an
    // overlay changes the pictures: they are encoded again. Normalisation
    // does not: the sound always is.
    let parts = state.kept_parts();
    let sped = parts.iter().any(|&(_, _, speed)| speed != 1.0);
    let fast_allowed = matches!(container, Container::Mp4 | Container::Mkv)
        && state.look.is_neutral()
        && !sped
        && state.fade_in_ms == 0
        && state.fade_out_ms == 0
        && state.overlays.is_empty()
        && state.format == (Format::Original { crop: None })
        && can_copy_video(info)
        && preset.codec == PresetCodec::Same
        && preset.width.is_none()
        && preset.height.is_none()
        && preset.video_bitrate_bps.is_none()
        && preset.max_size_mb.is_none();
    let quality = if fast_allowed {
        state.quality
    } else {
        Quality::Precise
    };
    let fast = quality == Quality::Fast;

    let exact: Vec<(i64, i64)> = parts
        .iter()
        .map(|&(from, to, _)| (ms_to_us(from), ms_to_us(to)))
        .collect();
    let mut warnings = Vec::new();
    let (segments_us, removals_dropped) = if fast {
        to_keyframes(&exact, &info.keyframes_us)
    } else {
        (exact.clone(), 0)
    };
    if removals_dropped > 0 {
        warnings.push(PlanWarning::RemovalsKept(removals_dropped));
    }
    let start_extra_ms = match (exact.first(), segments_us.first()) {
        (Some(asked), Some(written)) => ((asked.0 - written.0).max(0) / 1000) as u64,
        _ => 0,
    };
    // In fast mode no part has a speed, and the cuts may have merged some.
    let speeds: Vec<f64> = if fast {
        vec![1.0; segments_us.len()]
    } else {
        parts.iter().map(|&(_, _, speed)| speed).collect()
    };
    let duration_ms = if fast {
        let total: i64 = segments_us.iter().map(|(from, to)| to - from).sum();
        (total / 1000) as u64
    } else {
        let total: f64 = parts
            .iter()
            .map(|&(from, to, speed)| (to - from) as f64 / speed)
            .sum();
        total.round() as u64
    };

    let (width, height, codec, video_bitrate_bps) = if vertical {
        let (num, den) = info.fps;
        let fps = if den > 0 {
            f64::from(num) / f64::from(den)
        } else {
            0.0
        };
        let computed = if fps > 30.0 { 16_000_000 } else { 10_000_000 };
        (
            even(preset.width.unwrap_or(VERTICAL_WIDTH)).max(2),
            even(preset.height.unwrap_or(VERTICAL_HEIGHT)).max(2),
            preset_codec(preset.codec, info),
            preset.video_bitrate_bps.unwrap_or(computed),
        )
    } else if fast {
        let codec = info.codec.expect("fast export needs a known codec");
        (info.width, info.height, codec, info.video_bitrate_bps)
    } else {
        let full = Rect {
            x: 0,
            y: 0,
            w: info.width,
            h: info.height,
        };
        let crop = match state.format {
            Format::Original { crop } => crop.unwrap_or(full),
            _ => full,
        };
        let area = fit_crop(crop, info.width, info.height);
        let codec = preset_codec(preset.codec, info);
        let source_area = u128::from(info.width) * u128::from(info.height);
        let kept_area = u128::from(area.w) * u128::from(area.h);
        let scaled = (u128::from(info.video_bitrate_bps) * kept_area)
            .checked_div(source_area)
            .unwrap_or(0);
        let computed = u64::try_from(scaled)
            .unwrap_or(u64::MAX)
            .max(MIN_PRECISE_BITRATE_BPS);
        (
            area.w,
            area.h,
            codec,
            preset.video_bitrate_bps.unwrap_or(computed),
        )
    };

    // A WebM is AV1; a GIF is at most 480 pixels high (the width follows,
    // even); an M4A has no image.
    let codec = if container == Container::Webm {
        Codec::Av1
    } else {
        codec
    };
    let unaligned = (width, height);
    let mix_only = vertical || preset.audio == PresetAudio::MixOnly;
    let mut audio = if container == Container::Gif {
        Vec::new()
    } else {
        out_tracks(&state, info, mix_only)
    };
    // A size limit: the video gets the bitrate the sound leaves it, smaller
    // and slower pictures when that is little. A GIF has no bitrate, an M4A
    // no video.
    let limit = preset
        .max_size_mb
        .filter(|_| has_video && container != Container::Gif);
    let mut max_fps = None;
    let (width, height, video_bitrate_bps) = match limit {
        None => (width, height, video_bitrate_bps),
        Some(mb) => {
            for track in &mut audio {
                track.bitrate_bps = track.bitrate_bps.min(SIZED_AUDIO_BPS);
            }
            let sound: u64 = audio.iter().map(|track| track.bitrate_bps).sum();
            let room = sized_bitrate(mb, duration_ms).saturating_sub(sound);
            if room < SIZED_SMALL_BPS {
                warnings.push(PlanWarning::TooLongForSize(mb));
            }
            // Room for the pictures as they are: nothing is made smaller.
            let (width, height) = if room >= ample_bitrate(width, height, info.fps) {
                (width, height)
            } else if room >= SIZED_FULL_BPS {
                max_fps = Some(60);
                fit_short_side(width, height, 1080)
            } else {
                max_fps = Some(30);
                fit_short_side(width, height, 720)
            };
            (
                width,
                height,
                video_bitrate_bps.min(room).max(SIZED_MIN_BPS),
            )
        }
    };
    let (width, height) = match container {
        Container::Gif if height > GIF_MAX_HEIGHT => {
            let scaled = u64::from(width) * u64::from(GIF_MAX_HEIGHT) / u64::from(height);
            (even(scaled as u32).max(2), GIF_MAX_HEIGHT)
        }
        Container::Webm => av1_size(width, height),
        Container::M4a => (0, 0),
        _ => (width, height),
    };
    let video_bitrate_bps = if has_video { video_bitrate_bps } else { 0 };
    // A GIF shows at most 15 pictures per second; a slower clip keeps its
    // rate (no picture is written twice).
    let fps = if container == Container::Gif {
        let (num, den) = info.fps;
        let slower = num > 0 && den > 0 && i64::from(num) < i64::from(GIF_FPS) * i64::from(den);
        if slower { info.fps } else { (GIF_FPS, 1) }
    } else {
        match (max_fps, info.fps) {
            (Some(max), (num, den))
                if num <= 0 || den <= 0 || i64::from(num) > i64::from(max) * i64::from(den) =>
            {
                (max, 1)
            }
            _ => info.fps,
        }
    };

    // What is seen only: a copy without pictures has no look.
    let look = if has_video {
        look_filter(&state.look)
    } else {
        None
    };
    let finish = Finish {
        look: look.as_deref(),
        fade_in_ms: state.fade_in_ms,
        fade_out_ms: state.fade_out_ms,
        duration_ms,
        fps,
    };
    // An image narrower than the frame has no room for it to move.
    let moves = if has_video
        && kind == FormatKind::VerticalCrop
        && vertical_frame(0.5, info.width, info.height).w < even(info.width)
    {
        state.frame_keys.clone()
    } else {
        Vec::new()
    };
    let video_filter = if fast || !has_video {
        String::new()
    } else {
        let filter = if moves.is_empty() {
            video_filter_to(&state.format, info.width, info.height, (width, height))
        } else {
            moving_filter((width, height))
        };
        let sized = match container {
            // The original image (cropped or not) scaled to the AV1 size.
            Container::Webm if !vertical => scaled_to(&filter, unaligned, width, height),
            // The pictures of a GIF get their look at the size of the GIF
            // (grain and sharpness are not scaled away, and far fewer
            // pixels are worked on), before its palette is made.
            Container::Gif if !vertical && finish.changes() => {
                lanczos_scaled_to(&filter, unaligned, width, height)
            }
            // The original image made smaller for a size limit.
            Container::Mp4 | Container::Mkv if !vertical => {
                scaled_to(&filter, unaligned, width, height)
            }
            _ => filter,
        };
        finished(&sized, &finish)
    };
    if let Some(max) = preset.max_duration_s
        && duration_ms > u64::from(max) * 1000
    {
        warnings.push(PlanWarning::LongerThan(max));
    }
    if container == Container::Gif && duration_ms > GIF_WARN_S * 1000 {
        warnings.push(PlanWarning::LongGif);
    }
    if container == Container::M4a && audio.is_empty() {
        return Err(EditError::Silent);
    }

    Ok(ExportPlan {
        quality,
        fast_allowed,
        segments_us,
        start_extra_ms,
        removals_dropped,
        duration_ms,
        width,
        height,
        codec,
        video_bitrate_bps,
        fps,
        video_filter,
        look,
        fade_in_ms: state.fade_in_ms,
        fade_out_ms: state.fade_out_ms,
        normalize: state.normalize && !audio.is_empty(),
        speeds,
        moves,
        // Drawn by the page, once the size of the copy is known: given to
        // the export, never planned.
        overlay: None,
        audio,
        audio_codec: if container == Container::Webm {
            AudioCodec::Opus
        } else {
            AudioCodec::Aac
        },
        has_video,
        container,
        faststart: match container {
            Container::Mp4 => vertical,
            Container::M4a => true,
            Container::Mkv | Container::Webm | Container::Gif => false,
        },
        file_stem: export_stem(source_stem, kind, edited),
        max_bytes: limit.map(|mb| u64::from(mb) * 1024 * 1024),
        warnings,
    })
}

/// The size of an AV1 copy. AMF's AV1 encoder (RDNA 3) codes a width that
/// is a multiple of 64 and a height that is a multiple of 16: any other size
/// gets black columns or lines that only a cropping hint hides, and browsers
/// and Discord ignore that hint. The copy is scaled to the nearest such size
/// instead (under 1 % of stretch at usual sizes; a tie goes down).
fn av1_size(width: u32, height: u32) -> (u32, u32) {
    fn nearest(value: u32, step: u32) -> u32 {
        (((value + step / 2 - 1) / step) * step).max(step)
    }
    (nearest(width, 64), nearest(height, 16))
}

/// The codec of a copy with `codec`: « same » is the source's, H.264 when
/// the app does not encode that one.
fn preset_codec(codec: PresetCodec, info: &SourceInfo) -> Codec {
    match codec {
        PresetCodec::Same => info.codec.unwrap_or(Codec::H264),
        PresetCodec::H264 => Codec::H264,
        PresetCodec::Hevc => Codec::Hevc,
    }
}

/// Lowest video bitrate of a precise export in the original format.
pub(crate) const MIN_PRECISE_BITRATE_BPS: u64 = 4_000_000;

/// Share of a size limit a copy aims at, in percent: the rest is for the
/// container, and for what an encoder writes over its bitrate.
const SIZED_AIM_PERCENT: u128 = 95;
/// Highest bitrate of an audio track of a copy with a size limit.
const SIZED_AUDIO_BPS: u64 = 128_000;
/// Lowest video bitrate of a copy with a size limit whose short side is at
/// most 1080 pixels, at 60 pictures per second at most; with less, 720
/// pixels and 30 pictures per second.
const SIZED_FULL_BPS: u64 = 2_500_000;
/// Lowest video bitrate of such a smaller copy that still looks like
/// something: with less, the user is told the clip is too long.
const SIZED_SMALL_BPS: u64 = 1_000_000;
/// Video bitrate a copy with a size limit never goes under (it is then
/// larger than the limit).
const SIZED_MIN_BPS: u64 = 300_000;

/// The video bitrate from which pictures of `width` × `height` at `fps`
/// are kept as they are under a size limit: 12 Mbit/s for 1920 × 1080 at
/// 60 pictures per second, in proportion of the pixels per second.
fn ample_bitrate(width: u32, height: u32, (num, den): (i32, i32)) -> u64 {
    let (num, den) = if num > 0 && den > 0 {
        (num.unsigned_abs(), den.unsigned_abs())
    } else {
        (60, 1)
    };
    let rate = u128::from(width) * u128::from(height) * u128::from(num) * 12_000_000;
    u64::try_from(rate / (1920 * 1080 * 60 * u128::from(den))).unwrap_or(u64::MAX)
}

/// The bitrate, sound included, of a copy of `duration_ms` that aims at
/// [`SIZED_AIM_PERCENT`] of `mb` MiB.
fn sized_bitrate(mb: u32, duration_ms: u64) -> u64 {
    let aimed_bits = u128::from(mb) * 1024 * 1024 * 8 * SIZED_AIM_PERCENT / 100;
    u64::try_from(aimed_bits * 1000 / u128::from(duration_ms.max(1))).unwrap_or(u64::MAX)
}

/// The size of a picture of `width` × `height` whose short side is brought
/// to at most `max`, its format kept, both sides even; never enlarged.
fn fit_short_side(width: u32, height: u32, max: u32) -> (u32, u32) {
    let short = width.min(height);
    if short <= max || short == 0 {
        return (width, height);
    }
    let scaled = |side: u32| {
        let exact = (u64::from(side) * u64::from(max) + u64::from(short) / 2) / u64::from(short);
        even(u32::try_from(exact).unwrap_or(u32::MAX)).max(2)
    };
    (scaled(width), scaled(height))
}

fn ms_to_us(ms: u64) -> i64 {
    i64::try_from(ms).unwrap_or(i64::MAX / 1000) * 1000
}

/// The kept parts with their starts moved back to the keyframe before them
/// (no B-frames: a part may end on any frame). Parts that then touch or
/// overlap are merged: the removed passage between them is kept anyway, and
/// counted.
pub(crate) fn to_keyframes(kept: &[(i64, i64)], keyframes: &[i64]) -> (Vec<(i64, i64)>, u32) {
    let mut segments: Vec<(i64, i64)> = Vec::new();
    let mut dropped = 0;
    for &(from, to) in kept {
        let start = keyframes
            .iter()
            .copied()
            .take_while(|&k| k <= from)
            .last()
            .unwrap_or(0);
        match segments.last_mut() {
            Some(last) if start <= last.1 => {
                last.1 = last.1.max(to);
                dropped += 1;
            }
            _ => segments.push((start, to)),
        }
    }
    (segments, dropped)
}

/// The audio tracks of the copy: the Mix first (the source's in « Son
/// d'origine », else the sum of Game, Voice and Mic), then, unless
/// `mix_only`, Game, Voice and Mic when present.
fn out_tracks(state: &EditState, info: &SourceInfo, mix_only: bool) -> Vec<OutTrack> {
    let find = |track| {
        info.tracks
            .iter()
            .find(|source| source.track == track)
            .map(|source| source.stream_index)
    };
    let audio = &state.audio;
    let separate: Vec<(Track, usize, f32)> = [
        (Track::Game, audio.game),
        (Track::Voice, audio.voice),
        (Track::Mic, audio.mic),
    ]
    .into_iter()
    .filter_map(|(track, gain)| find(track).map(|index| (track, index, gain.effective())))
    .collect();

    let mix_sources = match (audio.mode, find(Track::Mix)) {
        (AudioMode::Original, Some(index)) => vec![(index, audio.mix.effective())],
        _ => separate
            .iter()
            .map(|&(_, index, gain)| (index, gain))
            .collect(),
    };
    let mut tracks = Vec::new();
    if !mix_sources.is_empty() {
        tracks.push(OutTrack {
            title: Track::Mix.title().into(),
            track: Track::Mix,
            sources: mix_sources,
            default: true,
            bitrate_bps: Track::Mix.bitrate_bps(),
        });
    }
    if !mix_only {
        tracks.extend(separate.into_iter().map(|(track, index, gain)| OutTrack {
            title: track.title().into(),
            track,
            sources: vec![(index, gain)],
            default: false,
            bitrate_bps: track.bitrate_bps(),
        }));
    }
    tracks
}

const VERTICAL: &str = " (vertical)";
/// Suffix of the name of the Discord copy of a clip.
pub const DISCORD: &str = " (Discord)";

/// Name of a copy of `source_stem` in format `kind`, without ` (2)` and
/// without extension: `<name> (<edited>)` or `<name> (vertical)`, where
/// `edited` is the word of the language in use (`edited`, `édité`; an empty
/// one is [`EDITED_WORD`]). A copy of a copy (a Discord copy too) is named
/// after the original (no nesting), whatever the language its suffix is in.
/// The names already on disk are never changed.
pub fn export_stem(source_stem: &str, kind: FormatKind, edited: &str) -> String {
    let original = original_stem(source_stem, edited);
    if kind.is_vertical() {
        return format!("{original}{VERTICAL}");
    }
    let edited = if edited.trim().is_empty() {
        EDITED_WORD
    } else {
        edited.trim()
    };
    format!("{original} ({edited})")
}

/// Name of the Discord copy of `source_stem`, without ` (2)` and without
/// extension: `<name> (Discord)`, named after the original as
/// [`export_stem`].
pub fn discord_stem(source_stem: &str) -> String {
    format!("{}{DISCORD}", original_stem(source_stem, ""))
}

/// `stem` without the suffixes of the copies (and their ` (2)`): the name
/// of the original. An edited copy's suffix is known in English, in French
/// ([`is_edited_word`]) and as `edited`.
fn original_stem<'a>(mut stem: &'a str, edited: &str) -> &'a str {
    let edited = edited.trim();
    loop {
        let unnumbered = strip_number(stem);
        let copy = [VERTICAL, DISCORD]
            .into_iter()
            .find_map(|suffix| unnumbered.strip_suffix(suffix))
            .or_else(|| {
                let inner = unnumbered.strip_suffix(')')?;
                let open = inner.rfind(" (")?;
                let word = &inner[open + 2..];
                (is_edited_word(word) || (!edited.is_empty() && word == edited))
                    .then(|| &inner[..open])
            });
        match copy {
            Some(original) => stem = original,
            None => return stem,
        }
    }
}

/// `stem` without a final ` (<number>)`.
fn strip_number(stem: &str) -> &str {
    let Some(inner) = stem.strip_suffix(')') else {
        return stem;
    };
    let Some(open) = inner.rfind(" (") else {
        return stem;
    };
    let digits = &inner[open + 2..];
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        &inner[..open]
    } else {
        stem
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::{FADE_INPUT, gif_filter_at, gif_palette_filter_at};
    use crate::look::{LOOK_INPUT, LookValues};
    use crate::model::tests::state;
    use crate::model::{Overlay, OverlayContent, PieceSpeed};
    use crate::presets::builtin_preset;

    const MIX: usize = 1;
    const GAME: usize = 2;
    const VOICE: usize = 3;
    const MIC: usize = 4;

    fn info() -> SourceInfo {
        SourceInfo {
            duration_us: 120_000_000,
            width: 3440,
            height: 1440,
            fps: (60, 1),
            codec: Some(Codec::Hevc),
            video_bitrate_bps: 50_000_000,
            has_b_frames: false,
            keyframes_us: (0..120).map(|s| s * 1_000_000).collect(),
            tracks: vec![
                SourceTrack {
                    stream_index: MIX,
                    track: Track::Mix,
                },
                SourceTrack {
                    stream_index: GAME,
                    track: Track::Game,
                },
                SourceTrack {
                    stream_index: VOICE,
                    track: Track::Voice,
                },
                SourceTrack {
                    stream_index: MIC,
                    track: Track::Mic,
                },
            ],
            gvm_stream: None,
            audio_streams: 0,
        }
    }

    fn plan(state: &EditState, info: &SourceInfo) -> ExportPlan {
        let preset = builtin_preset(state.format.kind());
        plan_export(
            state,
            info,
            &preset,
            "Star Citizen 2026-12-12 21-14-03",
            "edited",
        )
        .unwrap()
    }

    fn cuts(quality: Quality) -> EditState {
        let mut state = state(120_000, 12_400, 120_000, &[48_000, 65_300], &[48_000]);
        state.quality = quality;
        state
    }

    /// `(title, sources, default)` of one output track.
    type Row<'a> = (&'a str, Vec<(usize, f32)>, bool);

    fn tracks(plan: &ExportPlan) -> Vec<Row<'_>> {
        plan.audio
            .iter()
            .map(|t| (t.title.as_str(), t.sources.clone(), t.default))
            .collect()
    }

    #[test]
    fn a_moving_frame_is_cut_picture_by_picture() {
        let mut state = cuts(Quality::Precise);
        let key = FrameKey {
            at_ms: 20_000,
            center_x: 0.3,
        };
        state.frame_keys = vec![key];
        // Only the cut-out vertical format has a frame.
        assert!(plan(&state, &info()).moves.is_empty());
        state.format = Format::VerticalCrop { center_x: 0.5 };
        let moving = plan(&state, &info());
        assert_eq!(moving.moves, [key]);
        assert_eq!(moving.video_filter, "scale=1080:1920,setsar=1,format=nv12");
        let mut narrow = info();
        (narrow.width, narrow.height) = (720, 1600);
        let still = plan(&state, &narrow);
        assert!(still.moves.is_empty());
        assert!(still.video_filter.starts_with("crop="));
    }

    #[test]
    fn fast_moves_segment_starts_back_to_keyframes() {
        let plan = plan(&cuts(Quality::Fast), &info());
        assert!(plan.fast_allowed);
        assert_eq!(plan.quality, Quality::Fast);
        assert_eq!(
            plan.segments_us,
            vec![(12_000_000, 48_000_000), (65_000_000, 120_000_000)]
        );
        assert_eq!(plan.start_extra_ms, 400);
        assert_eq!(plan.removals_dropped, 0);
        assert_eq!(plan.duration_ms, 36_000 + 55_000);
        assert!(plan.warnings.is_empty());
        assert_eq!(plan.codec, Codec::Hevc);
        assert_eq!((plan.width, plan.height), (3440, 1440));
        assert_eq!(plan.video_filter, "");
        assert!(!plan.faststart);
        assert_eq!(plan.file_stem, "Star Citizen 2026-12-12 21-14-03 (edited)");
    }

    #[test]
    fn precise_keeps_exact_cuts() {
        let plan = plan(&cuts(Quality::Precise), &info());
        assert!(plan.fast_allowed);
        assert_eq!(plan.quality, Quality::Precise);
        assert_eq!(
            plan.segments_us,
            vec![(12_400_000, 48_000_000), (65_300_000, 120_000_000)]
        );
        assert_eq!(plan.start_extra_ms, 0);
        assert_eq!(plan.duration_ms, 35_600 + 54_700);
        assert_eq!(plan.video_filter, "setsar=1,format=nv12");
    }

    #[test]
    fn a_removal_shorter_than_the_keyframe_gap_is_dropped_and_counted() {
        let mut info = info();
        info.keyframes_us = vec![0, 10_000_000];
        let one = state(120_000, 0, 20_000, &[3_000, 4_000], &[3_000]);
        let fast = plan(&one, &info);
        assert_eq!(fast.segments_us, vec![(0, 20_000_000)]);
        assert_eq!(fast.removals_dropped, 1);
        assert_eq!(fast.duration_ms, 20_000);
        assert_eq!(fast.warnings, [PlanWarning::RemovalsKept(1)]);
        // Two of them: the plural.
        let two = state(
            120_000,
            0,
            20_000,
            &[3_000, 4_000, 5_000, 6_000],
            &[3_000, 5_000],
        );
        let fast = plan(&two, &info);
        assert_eq!(fast.removals_dropped, 2);
        assert_eq!(fast.warnings, [PlanWarning::RemovalsKept(2)]);
        // In precise mode, nothing is dropped.
        let mut precise = two;
        precise.quality = Quality::Precise;
        let exact = plan(&precise, &info);
        assert_eq!(exact.removals_dropped, 0);
        assert!(exact.warnings.is_empty());
        assert_eq!(exact.segments_us.len(), 3);
    }

    #[test]
    fn fast_is_not_allowed_with_crop_vertical_or_b_frames() {
        let mut cropped = cuts(Quality::Fast);
        cropped.format = Format::Original {
            crop: Some(Rect {
                x: 0,
                y: 0,
                w: 1720,
                h: 720,
            }),
        };
        let mut vertical = cuts(Quality::Fast);
        vertical.format = Format::VerticalCrop { center_x: 0.5 };
        let mut b_frames = info();
        b_frames.has_b_frames = true;
        for plan in [
            plan(&cropped, &info()),
            plan(&vertical, &info()),
            plan(&cuts(Quality::Fast), &b_frames),
        ] {
            assert!(!plan.fast_allowed);
            assert_eq!(plan.quality, Quality::Precise);
            assert_eq!(plan.start_extra_ms, 0);
            assert_eq!(plan.segments_us[0], (12_400_000, 48_000_000));
        }
    }

    #[test]
    fn vertical_has_one_mix_track_h264_1080x1920_faststart() {
        for format in [Format::VerticalCrop { center_x: 0.5 }, Format::VerticalBlur] {
            let mut state = cuts(Quality::Fast);
            state.format = format;
            let mut info = info();
            let plan60 = plan(&state, &info);
            info.fps = (30, 1);
            let plan30 = plan(&state, &info);
            for plan in [&plan60, &plan30] {
                assert_eq!((plan.width, plan.height), (1080, 1920));
                assert_eq!(plan.codec, Codec::H264);
                assert!(plan.faststart);
                assert_eq!(plan.audio.len(), 1);
                assert_eq!(plan.audio[0].title, "Mix");
                assert_eq!(plan.audio[0].track, Track::Mix);
                assert_eq!(plan.audio[0].sources, vec![(MIX, 1.0)]);
                assert!(plan.audio[0].default);
                assert_eq!(
                    plan.file_stem,
                    "Star Citizen 2026-12-12 21-14-03 (vertical)"
                );
            }
            assert_eq!(plan60.video_bitrate_bps, 16_000_000);
            assert_eq!(plan30.video_bitrate_bps, 10_000_000);
        }
        // 29.97 fps is not above 30.
        let mut state = cuts(Quality::Fast);
        state.format = Format::VerticalBlur;
        let mut info = info();
        info.fps = (30_000, 1_001);
        assert_eq!(plan(&state, &info).video_bitrate_bps, 10_000_000);
    }

    #[test]
    fn original_tracks_by_audio_mode() {
        let mut state = cuts(Quality::Fast);
        state.audio.mix.gain = 0.5;
        let plan1 = plan(&state, &info());
        assert_eq!(
            tracks(&plan1),
            vec![
                ("Mix", vec![(MIX, 0.5)], true),
                ("Game", vec![(GAME, 1.0)], false),
                ("Voice", vec![(VOICE, 1.0)], false),
                ("Mic", vec![(MIC, 1.0)], false),
            ]
        );

        state.audio.mode = AudioMode::Separate;
        state.audio.game.gain = 1.5;
        state.audio.voice.muted = true;
        state.audio.mic.gain = 0.25;
        let plan2 = plan(&state, &info());
        assert_eq!(
            tracks(&plan2),
            vec![
                ("Mix", vec![(GAME, 1.5), (VOICE, 0.0), (MIC, 0.25)], true),
                ("Game", vec![(GAME, 1.5)], false),
                ("Voice", vec![(VOICE, 0.0)], false),
                ("Mic", vec![(MIC, 0.25)], false),
            ]
        );
        assert_eq!(plan2.audio[0].track, Track::Mix);
        assert_eq!(plan2.audio[3].track, Track::Mic);

        // A source without voice: no Voice track, nor in the Mix.
        let mut no_voice = info();
        no_voice.tracks.retain(|t| t.track != Track::Voice);
        let plan3 = plan(&state, &no_voice);
        assert_eq!(
            tracks(&plan3),
            vec![
                ("Mix", vec![(GAME, 1.5), (MIC, 0.25)], true),
                ("Game", vec![(GAME, 1.5)], false),
                ("Mic", vec![(MIC, 0.25)], false),
            ]
        );

        // A source without a Mix in « Son d'origine »: the Mix is recomputed.
        let mut no_mix = info();
        no_mix.tracks.retain(|t| t.track != Track::Mix);
        state.audio.mode = AudioMode::Original;
        assert_eq!(
            tracks(&plan(&state, &no_mix))[0],
            ("Mix", vec![(GAME, 1.5), (VOICE, 0.0), (MIC, 0.25)], true)
        );

        // A source without audio.
        let mut silent = info();
        silent.tracks.clear();
        assert!(plan(&state, &silent).audio.is_empty());
        let mut vertical = state.clone();
        vertical.format = Format::VerticalBlur;
        assert!(plan(&vertical, &silent).audio.is_empty());
    }

    #[test]
    fn original_precise_bitrate_follows_the_kept_area() {
        let mut state = cuts(Quality::Precise);
        let crop = |w, h| Format::Original {
            crop: Some(Rect { x: 0, y: 0, w, h }),
        };
        state.format = crop(1720, 720);
        let plan1 = plan(&state, &info());
        assert_eq!(plan1.video_bitrate_bps, 12_500_000);
        assert_eq!((plan1.width, plan1.height), (1720, 720));
        assert_eq!(plan1.codec, Codec::Hevc);
        assert_eq!(plan1.video_filter, "crop=1720:720:0:0,setsar=1,format=nv12");
        state.format = crop(688, 144);
        assert_eq!(plan(&state, &info()).video_bitrate_bps, 4_000_000);
        // Without crop: the source's bitrate.
        state.format = Format::Original { crop: None };
        assert_eq!(plan(&state, &info()).video_bitrate_bps, 50_000_000);
    }

    #[test]
    fn a_source_codec_the_app_does_not_encode_exports_precise_in_h264() {
        let mut info = info();
        info.codec = None;
        let plan = plan(&cuts(Quality::Fast), &info);
        assert!(!plan.fast_allowed);
        assert_eq!(plan.quality, Quality::Precise);
        assert_eq!(plan.codec, Codec::H264);
    }

    #[test]
    fn invalid_states_and_presets_are_refused() {
        let state = state(120_000, 0, 120_000, &[60_000], &[0, 60_000]);
        assert!(matches!(
            plan_export(
                &state,
                &info(),
                &builtin_preset(FormatKind::Original),
                "x",
                "edited"
            ),
            Err(EditError::TooShort)
        ));
        let state = cuts(Quality::Fast);
        assert!(matches!(
            plan_export(
                &state,
                &info(),
                &builtin_preset(FormatKind::VerticalBlur),
                "x",
                "edited"
            ),
            Err(EditError::Invalid(_))
        ));
    }

    #[test]
    fn a_copy_longer_than_the_preset_allows_is_warned_about() {
        let mut state = cuts(Quality::Precise);
        state.format = Format::VerticalBlur;
        let preset = |max| Preset {
            name: "TikTok 60 s".into(),
            max_duration_s: Some(max),
            ..builtin_preset(FormatKind::VerticalBlur)
        };
        // 35.6 s + 54.7 s kept.
        let long = plan_export(&state, &info(), &preset(60), "x", "edited").unwrap();
        assert_eq!(long.warnings, [PlanWarning::LongerThan(60)]);
        let fits = plan_export(&state, &info(), &preset(91), "x", "edited").unwrap();
        assert!(fits.warnings.is_empty());
        // Exactly the limit: no warning.
        let mut exact = state.clone();
        exact.start_ms = 60_000;
        exact.splits_ms.clear();
        exact.removed_ms.clear();
        let at = plan_export(&exact, &info(), &preset(60), "x", "edited").unwrap();
        assert_eq!(at.duration_ms, 60_000);
        assert!(at.warnings.is_empty());
        // Fast mode: the length written (cuts moved to keyframes) counts.
        let original = Preset {
            name: "Court".into(),
            max_duration_s: Some(91),
            ..builtin_preset(FormatKind::Original)
        };
        let fast = plan_export(&cuts(Quality::Fast), &info(), &original, "x", "edited").unwrap();
        assert_eq!(fast.quality, Quality::Fast);
        assert_eq!(fast.duration_ms, 91_000);
        assert!(fast.warnings.is_empty());
        let shorter = Preset {
            max_duration_s: Some(90),
            ..original
        };
        let fast = plan_export(&cuts(Quality::Fast), &info(), &shorter, "x", "edited").unwrap();
        assert_eq!(fast.warnings, [PlanWarning::LongerThan(90)]);
    }

    /// The built-in preset for Discord of `kind`, under `mb` MiB.
    fn sized(kind: FormatKind, mb: u32) -> Preset {
        let preset = crate::presets::builtin_presets()
            .into_iter()
            .find(|preset| preset.format == kind && preset.max_size_mb.is_some())
            .unwrap();
        Preset {
            max_size_mb: Some(mb),
            ..preset
        }
    }

    /// The first `ms` of the clip, in `container`, with `preset`.
    fn first(ms: u64, container: Container, format: Format, preset: &Preset) -> ExportPlan {
        let mut state = state(120_000, 0, ms, &[], &[]);
        state.container = container;
        state.format = format;
        plan_export(&state, &info(), preset, "x", "edited").unwrap()
    }

    #[test]
    fn a_size_limit_gives_the_bitrate_and_smaller_pictures_when_it_is_low() {
        let whole = Format::Original { crop: None };
        let discord = sized(FormatKind::Original, 10);
        // 10 s under 10 MiB: 95 % of it is 7.97 Mbit/s, 128 kbit/s of them
        // for the Mix. Not enough for 3440 × 1440: 1080 high, in H.264.
        let short = first(10_000, Container::Mp4, whole, &discord);
        assert_eq!(
            (short.fast_allowed, short.quality),
            (false, Quality::Precise)
        );
        assert_eq!(short.codec, Codec::H264);
        assert_eq!(
            (short.width, short.height, short.fps),
            (2580, 1080, (60, 1))
        );
        assert_eq!(short.video_bitrate_bps, 7_969_177 - 128_000);
        assert_eq!(short.video_filter, "scale=2580:1080,setsar=1,format=nv12");
        assert_eq!(tracks(&short), [("Mix", vec![(MIX, 1.0)], true)]);
        assert_eq!(short.audio[0].bitrate_bps, 128_000);
        assert!(short.warnings.is_empty());
        let size =
            |plan: &ExportPlan| (plan.video_bitrate_bps + 128_000) * plan.duration_ms / 8_000;
        assert!(size(&short) <= 10 * 1024 * 1024 * 95 / 100);

        // A minute: 1.2 Mbit/s, 720 high at 30 pictures per second.
        let minute = first(60_000, Container::Mkv, whole, &discord);
        assert_eq!(
            (minute.width, minute.height, minute.fps),
            (1720, 720, (30, 1))
        );
        assert_eq!(minute.video_bitrate_bps, 1_328_196 - 128_000);
        assert_eq!(minute.video_filter, "scale=1720:720,setsar=1,format=nv12");
        assert!(minute.warnings.is_empty());
        assert!(size(&minute) <= 10 * 1024 * 1024 * 95 / 100);

        // Two minutes: 536 kbit/s, too little, and said.
        let long = first(120_000, Container::Mp4, whole, &discord);
        assert_eq!((long.width, long.height, long.fps), (1720, 720, (30, 1)));
        assert_eq!(long.video_bitrate_bps, 664_098 - 128_000);
        assert_eq!(long.warnings, [PlanWarning::TooLongForSize(10)]);
        // Never under 300 kbit/s: the copy is then larger than the limit.
        let tiny = first(
            120_000,
            Container::Mp4,
            whole,
            &sized(FormatKind::Original, 1),
        );
        assert_eq!(tiny.video_bitrate_bps, 300_000);
        assert_eq!(tiny.warnings, [PlanWarning::TooLongForSize(1)]);

        // Room to spare (500 MiB for 10 s): the pictures as they are, at the
        // bitrate they would have without a limit.
        let nitro = first(
            10_000,
            Container::Mp4,
            whole,
            &sized(FormatKind::Original, 500),
        );
        assert_eq!(
            (nitro.width, nitro.height, nitro.fps),
            (3440, 1440, (60, 1))
        );
        assert_eq!(nitro.video_bitrate_bps, 50_000_000);
        assert_eq!(nitro.video_filter, "setsar=1,format=nv12");
        assert!(!nitro.fast_allowed);
        // 50 MiB for 10 s: 39.7 Mbit/s, the pictures as they are.
        let boost = first(
            10_000,
            Container::Mp4,
            whole,
            &sized(FormatKind::Original, 50),
        );
        assert_eq!((boost.width, boost.height), (3440, 1440));
        assert_eq!(boost.video_bitrate_bps, 39_845_888 - 128_000);

        // A crop is cut before it is made smaller.
        let crop = Format::Original {
            crop: Some(Rect {
                x: 0,
                y: 0,
                w: 2560,
                h: 1440,
            }),
        };
        let cropped = first(10_000, Container::Mp4, crop, &discord);
        assert_eq!((cropped.width, cropped.height), (1920, 1080));
        assert_eq!(
            cropped.video_filter,
            "crop=2560:1440:0:0,scale=1920:1080,setsar=1,format=nv12"
        );
    }

    #[test]
    fn a_size_limit_in_the_other_formats_and_files() {
        // Vertical: 1080 × 1920 while the bitrate allows, then 720 × 1280.
        for format in [Format::VerticalCrop { center_x: 0.5 }, Format::VerticalBlur] {
            let discord = sized(format.kind(), 10);
            let short = first(10_000, Container::Mp4, format, &discord);
            assert_eq!(
                (short.width, short.height, short.fps),
                (1080, 1920, (60, 1))
            );
            assert_eq!(short.video_bitrate_bps, 7_969_177 - 128_000);
            assert!(short.faststart);
            let minute = first(60_000, Container::Mp4, format, &discord);
            assert_eq!(
                (minute.width, minute.height, minute.fps),
                (720, 1280, (30, 1))
            );
            assert_eq!(
                minute.video_filter,
                video_filter_to(&format, 3440, 1440, (720, 1280))
            );
        }

        let whole = Format::Original { crop: None };
        let discord = sized(FormatKind::Original, 10);
        // A WebM: AV1 at a size it codes, Opus.
        let webm = first(10_000, Container::Webm, whole, &discord);
        assert_eq!(webm.codec, Codec::Av1);
        assert_eq!((webm.width, webm.height), (2560, 1072));
        assert_eq!(webm.video_filter, "scale=2560:1072,setsar=1,format=nv12");
        assert_eq!(webm.audio_codec, AudioCodec::Opus);
        assert_eq!(webm.video_bitrate_bps, 7_969_177 - 128_000);
        // A GIF has no bitrate: as without a limit (its codec is not used).
        let gif = first(10_000, Container::Gif, whole, &discord);
        let plain = first(
            10_000,
            Container::Gif,
            whole,
            &builtin_preset(FormatKind::Original),
        );
        assert_eq!(
            gif,
            ExportPlan {
                codec: Codec::H264,
                ..plain
            }
        );
        // The sound alone: the Mix as it is.
        let m4a = first(10_000, Container::M4a, whole, &discord);
        assert_eq!(m4a.video_bitrate_bps, 0);
        assert_eq!(tracks(&m4a), [("Mix", vec![(MIX, 1.0)], true)]);
        assert_eq!(m4a.audio[0].bitrate_bps, Track::Mix.bitrate_bps());

        // Speeds count: 20 s twice as fast are 10 s of copy.
        let mut state = state(120_000, 0, 20_000, &[], &[]);
        state.speeds = vec![PieceSpeed {
            start_ms: 0,
            speed: 2.0,
        }];
        let fast = plan_export(&state, &info(), &discord, "x", "edited").unwrap();
        assert_eq!(fast.duration_ms, 10_000);
        assert_eq!(fast.video_bitrate_bps, 7_969_177 - 128_000);
    }

    #[test]
    fn a_vertical_preset_gives_its_size_codec_and_bitrate() {
        let preset = |format| Preset {
            name: "Petit".into(),
            width: Some(720),
            height: Some(1280),
            codec: PresetCodec::Hevc,
            video_bitrate_bps: Some(6_000_000),
            ..builtin_preset(format)
        };
        let mut state = cuts(Quality::Fast);
        state.format = Format::VerticalCrop { center_x: 0.5 };
        let crop = plan_export(
            &state,
            &info(),
            &preset(FormatKind::VerticalCrop),
            "x",
            "edited",
        )
        .unwrap();
        assert_eq!((crop.width, crop.height), (720, 1280));
        assert_eq!(crop.codec, Codec::Hevc);
        assert_eq!(crop.video_bitrate_bps, 6_000_000);
        assert_eq!(
            crop.video_filter,
            "crop=810:1440:1314:0,scale=720:1280,setsar=1,format=nv12"
        );
        state.format = Format::VerticalBlur;
        let blur = plan_export(
            &state,
            &info(),
            &preset(FormatKind::VerticalBlur),
            "x",
            "edited",
        )
        .unwrap();
        assert_eq!((blur.width, blur.height), (720, 1280));
        assert_eq!(
            blur.video_filter,
            "split=2[bg][fg];[bg]scale=180:320:force_original_aspect_ratio=increase,crop=180:320,avgblur=sizeX=7,avgblur=sizeX=7,scale=720:1280,setsar=1[b];[fg]scale=720:-2,setsar=1[f];[b][f]overlay=0:(H-h)/2,format=nv12"
        );
        // « same »: the codec of the clip.
        let same = Preset {
            codec: PresetCodec::Same,
            ..preset(FormatKind::VerticalBlur)
        };
        assert_eq!(
            plan_export(&state, &info(), &same, "x", "edited")
                .unwrap()
                .codec,
            Codec::Hevc
        );
    }

    fn in_container(container: Container, quality: Quality) -> EditState {
        let mut state = cuts(quality);
        state.container = container;
        state
    }

    #[test]
    fn mp4_is_unchanged() {
        let plan = plan(&in_container(Container::Mp4, Quality::Fast), &info());
        assert_eq!(plan.container, Container::Mp4);
        assert_eq!(plan.audio_codec, AudioCodec::Aac);
        assert!(plan.has_video);
        assert!(plan.fast_allowed);
        assert_eq!(plan.fps, (60, 1));
        let mut vertical = in_container(Container::Mp4, Quality::Fast);
        vertical.format = Format::VerticalBlur;
        assert!(super::tests::plan(&vertical, &info()).faststart);
    }

    #[test]
    fn mkv_keeps_the_fast_export() {
        let plan = plan(&in_container(Container::Mkv, Quality::Fast), &info());
        assert_eq!(plan.container, Container::Mkv);
        assert!(plan.fast_allowed);
        assert_eq!(plan.quality, Quality::Fast);
        assert_eq!(plan.codec, Codec::Hevc);
        assert_eq!(plan.audio_codec, AudioCodec::Aac);
        assert!(plan.has_video);
        assert_eq!(plan.audio.len(), 4);
        assert!(!plan.faststart);
        // Not even for a vertical copy.
        let mut vertical = in_container(Container::Mkv, Quality::Fast);
        vertical.format = Format::VerticalBlur;
        assert!(!super::tests::plan(&vertical, &info()).faststart);
    }

    #[test]
    fn webm_is_av1_and_opus_and_precise() {
        let plan = plan(&in_container(Container::Webm, Quality::Fast), &info());
        assert_eq!(plan.container, Container::Webm);
        assert!(!plan.fast_allowed);
        assert_eq!(plan.quality, Quality::Precise);
        assert_eq!(plan.codec, Codec::Av1);
        assert_eq!(plan.audio_codec, AudioCodec::Opus);
        assert!(plan.has_video);
        // 3440 is not a multiple of 64: AMF would add 16 black columns.
        assert_eq!((plan.width, plan.height), (3456, 1440));
        assert_eq!(plan.video_filter, "scale=3456:1440,setsar=1,format=nv12");
        assert_eq!(plan.segments_us[0], (12_400_000, 48_000_000));
        assert_eq!(plan.audio.len(), 4);
        assert!(!plan.faststart);
        // A vertical copy too: 1080 wide would get 8 black columns.
        let mut vertical = in_container(Container::Webm, Quality::Fast);
        vertical.format = Format::VerticalCrop { center_x: 0.5 };
        let vertical = super::tests::plan(&vertical, &info());
        assert_eq!(vertical.codec, Codec::Av1);
        assert_eq!((vertical.width, vertical.height), (1088, 1920));
        assert!(vertical.video_filter.contains("scale=1088:1920,"));
    }

    #[test]
    fn a_webm_has_a_size_amf_encodes_without_black_edges() {
        // Width a multiple of 64, height of 16, the nearest one (a tie goes
        // down: never larger than needed).
        assert_eq!(av1_size(3440, 1440), (3456, 1440));
        assert_eq!(av1_size(1920, 1080), (1920, 1072));
        assert_eq!(av1_size(2560, 1080), (2560, 1072));
        assert_eq!(av1_size(1280, 720), (1280, 720));
        assert_eq!(av1_size(640, 360), (640, 352));
        assert_eq!(av1_size(720, 1280), (704, 1280));
        assert_eq!(av1_size(1080, 1920), (1088, 1920));
        // A tiny crop still has a picture.
        assert_eq!(av1_size(20, 6), (64, 16));
        // The other formats keep their size.
        let mp4 = plan(&in_container(Container::Mp4, Quality::Precise), &info());
        assert_eq!((mp4.width, mp4.height), (3440, 1440));
    }

    #[test]
    fn a_gif_is_480p_15_fps_without_sound() {
        // 35.6 s + 54.7 s kept: shortened to 20 s, under the warning.
        let mut state = in_container(Container::Gif, Quality::Fast);
        state.start_ms = 28_000;
        state.end_ms = 48_000;
        state.splits_ms.clear();
        state.removed_ms.clear();
        let plan = plan(&state, &info());
        assert_eq!(plan.container, Container::Gif);
        assert!(!plan.fast_allowed);
        assert_eq!(plan.quality, Quality::Precise);
        assert!(plan.audio.is_empty());
        assert!(plan.has_video);
        // 3440 × 1440 → 1146.67 × 480: even.
        assert_eq!((plan.width, plan.height), (1146, 480));
        assert_eq!(plan.fps, (GIF_FPS, 1));
        assert!(plan.warnings.is_empty());
        assert!(!plan.faststart);
        // A cropped image smaller than 480 keeps its size.
        state.format = Format::Original {
            crop: Some(Rect {
                x: 0,
                y: 0,
                w: 640,
                h: 360,
            }),
        };
        let small = super::tests::plan(&state, &info());
        assert_eq!((small.width, small.height), (640, 360));
        // A vertical one: 1080 × 1920 → 270 × 480.
        state.format = Format::VerticalBlur;
        let vertical = super::tests::plan(&state, &info());
        assert_eq!((vertical.width, vertical.height), (270, 480));
        assert!(vertical.audio.is_empty());
    }

    #[test]
    fn a_gif_is_never_faster_than_its_clip() {
        let state = in_container(Container::Gif, Quality::Precise);
        let fps = |fps| {
            let mut info = info();
            info.fps = fps;
            plan(&state, &info).fps
        };
        // Slower than 15 pictures per second: the rate of the clip, no
        // picture repeated.
        assert_eq!(fps((10, 1)), (10, 1));
        assert_eq!(fps((10_000, 1_001)), (10_000, 1_001));
        assert_eq!(fps((15_000, 1_001)), (15_000, 1_001));
        // From 15 up: 15.
        assert_eq!(fps((15, 1)), (GIF_FPS, 1));
        assert_eq!(fps((30_000, 1_001)), (GIF_FPS, 1));
        assert_eq!(fps((60, 1)), (GIF_FPS, 1));
        // A rate that is none: 15.
        assert_eq!(fps((0, 1)), (GIF_FPS, 1));
        assert_eq!(fps((30, 0)), (GIF_FPS, 1));
        assert_eq!(fps((-30, 1)), (GIF_FPS, 1));
    }

    #[test]
    fn a_long_gif_warns() {
        let mut state = in_container(Container::Gif, Quality::Precise);
        state.start_ms = 0;
        state.splits_ms.clear();
        state.removed_ms.clear();
        // Exactly 30 s: no warning.
        state.end_ms = GIF_WARN_S * 1000;
        assert!(plan(&state, &info()).warnings.is_empty());
        state.end_ms = GIF_WARN_S * 1000 + 1;
        assert_eq!(plan(&state, &info()).warnings, [PlanWarning::LongGif]);
    }

    #[test]
    fn m4a_has_no_video() {
        let plan = plan(&in_container(Container::M4a, Quality::Fast), &info());
        assert_eq!(plan.container, Container::M4a);
        assert!(!plan.fast_allowed);
        assert_eq!(plan.quality, Quality::Precise);
        assert!(!plan.has_video);
        assert_eq!((plan.width, plan.height), (0, 0));
        assert_eq!(plan.audio_codec, AudioCodec::Aac);
        assert_eq!(plan.audio.len(), 4);
        assert_eq!(plan.audio[0].title, "Mix");
        assert_eq!(plan.segments_us[0], (12_400_000, 48_000_000));
        assert_eq!(plan.duration_ms, 35_600 + 54_700);
        // `moov` first: the file is small, and plays while it downloads.
        assert!(plan.faststart);
    }

    #[test]
    fn m4a_of_a_silent_clip_is_refused() {
        let mut silent = info();
        silent.tracks.clear();
        let state = in_container(Container::M4a, Quality::Fast);
        let preset = builtin_preset(FormatKind::Original);
        match plan_export(&state, &silent, &preset, "x", "edited") {
            Err(EditError::Silent) => {}
            other => panic!("expected Silent, got {other:?}"),
        }
        // A clip without Mix still has sound: its Mix is recomputed.
        let mut no_mix = info();
        no_mix.tracks.retain(|t| t.track != Track::Mix);
        assert!(plan_export(&state, &no_mix, &preset, "x", "edited").is_ok());
    }

    fn brighter() -> LookValues {
        LookValues {
            exposure: 0.5,
            ..LookValues::default()
        }
    }

    fn stamp_overlay() -> Overlay {
        Overlay {
            content: OverlayContent::GameDate,
            x: 0.5,
            y: 0.9,
            width: 0.3,
            opacity: 1.0,
        }
    }

    fn speed(start_ms: u64, speed: f64) -> PieceSpeed {
        PieceSpeed { start_ms, speed }
    }

    #[test]
    fn fast_is_not_allowed_with_a_look_a_speed_a_fade_or_overlays() {
        type Change = fn(&mut EditState);
        let changes: [(&str, Change); 5] = [
            ("a look", |s| s.look = brighter()),
            ("a speed", |s| s.speeds = vec![speed(65_300, 2.0)]),
            ("a fade in", |s| s.fade_in_ms = 500),
            ("a fade out", |s| s.fade_out_ms = 250),
            ("an overlay", |s| s.overlays = vec![stamp_overlay()]),
        ];
        for (what, change) in changes {
            let mut state = cuts(Quality::Fast);
            change(&mut state);
            let plan = plan(&state, &info());
            assert!(!plan.fast_allowed, "{what}");
            assert_eq!(plan.quality, Quality::Precise, "{what}");
            assert_eq!(plan.start_extra_ms, 0, "{what}");
            assert_eq!(plan.segments_us[0], (12_400_000, 48_000_000), "{what}");
            assert_ne!(plan.video_filter, "", "{what}");
        }
        // Normalisation alone keeps the fast export: the sound is always
        // encoded again.
        let mut normalized = cuts(Quality::Fast);
        normalized.normalize = true;
        let plan1 = plan(&normalized, &info());
        assert!(plan1.fast_allowed);
        assert_eq!(plan1.quality, Quality::Fast);
        assert!(plan1.normalize);
        assert_eq!(plan1.video_filter, "");
        assert_eq!(plan1.look, None);
        assert_eq!((plan1.fade_in_ms, plan1.fade_out_ms), (0, 0));
        assert_eq!(plan1.speeds, [1.0, 1.0]);
        assert_eq!(plan1.overlay, None);
        // What changes nothing of the copy keeps it too: a look named but
        // neutral, a speed on a removed piece.
        let mut same = cuts(Quality::Fast);
        same.look_name = Some("Neutral".into());
        same.speeds = vec![speed(48_000, 2.0)];
        let plan2 = plan(&same, &info());
        assert!(plan2.fast_allowed);
        assert_eq!(plan2.quality, Quality::Fast);
        assert_eq!(plan2.duration_ms, 36_000 + 55_000);
        assert!(!plan2.normalize);
    }

    #[test]
    fn speed_changes_the_output_duration() {
        // 10 s at twice the speed, then 4 s at half of it: 5 s + 8 s.
        let mut state = state(120_000, 0, 14_000, &[10_000], &[]);
        state.quality = Quality::Precise;
        let whole = plan(&state, &info());
        assert_eq!(whole.segments_us, vec![(0, 14_000_000)]);
        assert_eq!(whole.speeds, [1.0]);
        assert_eq!(whole.duration_ms, 14_000);
        state.speeds = vec![speed(0, 2.0), speed(10_000, 0.5)];
        let plan1 = plan(&state, &info());
        assert_eq!(
            plan1.segments_us,
            vec![(0, 10_000_000), (10_000_000, 14_000_000)]
        );
        assert_eq!(plan1.speeds, [2.0, 0.5]);
        assert_eq!(plan1.duration_ms, 13_000);
        // Pieces of one speed that touch are one part; a removed piece
        // counts for nothing.
        let mut state = crate::model::tests::state(120_000, 0, 30_000, &[10_000, 20_000], &[]);
        state.speeds = vec![speed(0, 4.0), speed(10_000, 4.0), speed(20_000, 0.25)];
        let plan2 = plan(&state, &info());
        assert_eq!(
            plan2.segments_us,
            vec![(0, 20_000_000), (20_000_000, 30_000_000)]
        );
        assert_eq!(plan2.speeds, [4.0, 0.25]);
        assert_eq!(plan2.duration_ms, 5_000 + 40_000);
        state.removed_ms = vec![20_000];
        let plan3 = plan(&state, &info());
        assert_eq!(plan3.speeds, [4.0]);
        assert_eq!(plan3.duration_ms, 5_000);
        // The limit of a preset and the fade to black count the copy.
        state.fade_out_ms = 1000;
        let plan4 = plan(&state, &info());
        assert_eq!(
            plan4.video_filter,
            format!("{FADE_INPUT},fade=t=out:st=3.983333:d=1,setsar=1,format=nv12")
        );
        let short = Preset {
            name: "Short".into(),
            max_duration_s: Some(5),
            ..builtin_preset(FormatKind::Original)
        };
        let fits = plan_export(&state, &info(), &short, "x", "edited").unwrap();
        assert!(fits.warnings.is_empty());
        // 100 ms at four times the speed is still a copy.
        let mut tiny = crate::model::tests::state(120_000, 0, 100, &[], &[]);
        tiny.speeds = vec![speed(0, 4.0)];
        assert_eq!(plan(&tiny, &info()).duration_ms, 25);
    }

    #[test]
    fn the_plan_gives_the_look_and_the_fades_to_the_pictures() {
        let mut state = cuts(Quality::Precise);
        state.look = brighter();
        state.fade_in_ms = 500;
        state.fade_out_ms = 1000;
        state.normalize = true;
        // 35.6 s + 54.7 s kept at 60 pictures per second: the fade to black
        // ends on the last one, and starts 60 pictures before it.
        let effects = format!(
            "{LOOK_INPUT},exposure=exposure=0.5,{FADE_INPUT},fade=t=in:st=0:d=0.5,fade=t=out:st=89.283333:d=1"
        );
        let plan1 = plan(&state, &info());
        assert_eq!(plan1.look.as_deref(), Some("exposure=exposure=0.5"));
        assert_eq!((plan1.fade_in_ms, plan1.fade_out_ms), (500, 1000));
        assert!(plan1.normalize);
        assert_eq!(plan1.overlay, None);
        assert_eq!(
            plan1.video_filter,
            format!("{effects},setsar=1,format=nv12")
        );
        // After the crop, the scale of a WebM, a vertical layout.
        state.format = Format::Original {
            crop: Some(Rect {
                x: 0,
                y: 0,
                w: 1720,
                h: 720,
            }),
        };
        assert_eq!(
            plan(&state, &info()).video_filter,
            format!("crop=1720:720:0:0,{effects},setsar=1,format=nv12")
        );
        state.container = Container::Webm;
        assert_eq!(
            plan(&state, &info()).video_filter,
            format!("crop=1720:720:0:0,scale=1728:720,{effects},setsar=1,format=nv12")
        );
        state.container = Container::Mp4;
        state.format = Format::VerticalCrop { center_x: 0.5 };
        assert_eq!(
            plan(&state, &info()).video_filter,
            format!("crop=810:1440:1314:0,scale=1080:1920,{effects},setsar=1,format=nv12")
        );
        state.format = Format::VerticalBlur;
        let blur = plan(&state, &info()).video_filter;
        assert!(
            blur.ends_with(&format!("[b][f]overlay=0:(H-h)/2,{effects},format=nv12")),
            "{blur}"
        );
        // An invalid look or fade is refused, not exported.
        state.look.exposure = 3.0;
        let preset = builtin_preset(FormatKind::VerticalBlur);
        assert!(matches!(
            plan_export(&state, &info(), &preset, "x", "edited"),
            Err(EditError::Invalid(_))
        ));
    }

    #[test]
    fn a_gif_gets_the_look_before_its_palette() {
        // 20 s, as `a_gif_is_480p_15_fps_without_sound`.
        let mut state = in_container(Container::Gif, Quality::Fast);
        state.start_ms = 28_000;
        state.end_ms = 48_000;
        state.splits_ms.clear();
        state.removed_ms.clear();
        // Nothing asked: the filter of before.
        assert_eq!(plan(&state, &info()).video_filter, "setsar=1,format=nv12");
        state.look = brighter();
        state.fade_out_ms = 2000;
        state.normalize = true;
        let plan1 = plan(&state, &info());
        assert_eq!((plan1.width, plan1.height), (1146, 480));
        assert_eq!(plan1.look.as_deref(), Some("exposure=exposure=0.5"));
        // No sound: nothing to normalise.
        assert!(plan1.audio.is_empty());
        assert!(!plan1.normalize);
        // The look is given to the pictures of the GIF, at its size.
        let effects =
            format!("{LOOK_INPUT},exposure=exposure=0.5,{FADE_INPUT},fade=t=out:st=17.933333:d=2");
        assert_eq!(
            plan1.video_filter,
            format!("scale=1146:480:flags=lanczos,{effects},setsar=1,format=nv12")
        );
        // Both passes filter the same pictures: the palette is the one of
        // the pictures with their look, and they are drawn with it.
        let pictures = format!(
            "scale=1146:480:flags=lanczos,{effects},setsar=1,fps=15,scale=1146:480:flags=lanczos"
        );
        let palette = gif_palette_filter_at(&plan1.video_filter, 1146, 480, plan1.fps);
        assert_eq!(palette, format!("{pictures},palettegen=stats_mode=full"));
        let drawn = gif_filter_at(&plan1.video_filter, 1146, 480, plan1.fps);
        assert_eq!(
            drawn,
            format!("[in]{pictures}[gif_v];[gif_v][pal]paletteuse=dither=bayer:bayer_scale=4")
        );
        for filter in [&palette, &drawn] {
            let look = filter.find("exposure=").unwrap();
            let palette = filter.find("palette").unwrap();
            assert!(look < palette, "{filter}");
        }
        // A vertical GIF is already made at its size.
        state.format = Format::VerticalCrop { center_x: 0.5 };
        assert_eq!(
            plan(&state, &info()).video_filter,
            format!("crop=810:1440:1314:0,scale=270:480,{effects},setsar=1,format=nv12")
        );
        // A small one has no scale to add.
        state.format = Format::Original {
            crop: Some(Rect {
                x: 0,
                y: 0,
                w: 640,
                h: 360,
            }),
        };
        assert_eq!(
            plan(&state, &info()).video_filter,
            format!("crop=640:360:0:0,{effects},setsar=1,format=nv12")
        );
    }

    #[test]
    fn an_m4a_ignores_picture_settings() {
        let mut state = in_container(Container::M4a, Quality::Fast);
        let plain = plan(&state, &info());
        state.look = brighter();
        state.look_name = Some("Brighter".into());
        state.overlays = vec![stamp_overlay()];
        state.fade_in_ms = 500;
        state.fade_out_ms = 2000;
        state.normalize = true;
        state.speeds = vec![speed(65_300, 2.0)];
        let plan1 = plan(&state, &info());
        // No picture: no look, no overlay, no filter.
        assert!(!plan1.has_video);
        assert_eq!((plan1.width, plan1.height), (0, 0));
        assert_eq!(plan1.video_filter, "");
        assert_eq!(plan1.look, None);
        assert_eq!(plan1.overlay, None);
        // What is heard is kept: the fades, the normalisation, the speeds.
        assert_eq!((plan1.fade_in_ms, plan1.fade_out_ms), (500, 2000));
        assert!(plan1.normalize);
        assert_eq!(plan1.segments_us, plain.segments_us);
        assert_eq!(plan1.speeds, [1.0, 2.0]);
        assert_eq!(plan1.duration_ms, 35_600 + 54_700 / 2);
        assert_eq!(plan1.audio, plain.audio);
        assert_eq!(plan1.file_stem, plain.file_stem);
    }

    #[test]
    fn export_stems() {
        let stem = |source, kind| export_stem(source, kind, "edited");
        assert_eq!(
            stem("Star Citizen 2026-12-12 21-14-03", FormatKind::Original),
            "Star Citizen 2026-12-12 21-14-03 (edited)"
        );
        assert_eq!(
            stem("Star Citizen 2026-12-12 21-14-03", FormatKind::VerticalBlur),
            "Star Citizen 2026-12-12 21-14-03 (vertical)"
        );
        assert_eq!(
            stem("Star Citizen 2026-12-12 21-14-03", FormatKind::VerticalCrop),
            "Star Citizen 2026-12-12 21-14-03 (vertical)"
        );
        assert_eq!(stem("X (edited)", FormatKind::Original), "X (edited)");
        assert_eq!(stem("X (edited) (2)", FormatKind::Original), "X (edited)");
        assert_eq!(stem("X (vertical)", FormatKind::Original), "X (edited)");
        assert_eq!(
            stem("X (edited) (3)", FormatKind::VerticalCrop),
            "X (vertical)"
        );
        // A number that is not a copy's is part of the name.
        assert_eq!(stem("X (2)", FormatKind::Original), "X (2) (edited)");
        // No word given: English.
        assert_eq!(export_stem("X", FormatKind::Original, " "), "X (edited)");
    }

    #[test]
    fn an_edited_copy_takes_the_word_of_the_language_and_knows_the_others() {
        // In French: the French word.
        assert_eq!(
            export_stem("X 2026-12-12 21-14-03", FormatKind::Original, "édité"),
            "X 2026-12-12 21-14-03 (édité)"
        );
        // A copy of a copy made in the other language: named after the
        // original, in the language in use.
        assert_eq!(
            export_stem("X (édité) (2)", FormatKind::Original, "edited"),
            "X (edited)"
        );
        assert_eq!(
            export_stem("X (edited)", FormatKind::Original, "édité"),
            "X (édité)"
        );
        // The word of a language pack is known while it is in use.
        assert_eq!(
            export_stem("X (bearbeitet)", FormatKind::Original, "bearbeitet"),
            "X (bearbeitet)"
        );
        assert_eq!(discord_stem("X (édité) (2)"), "X (Discord)");
        assert_eq!(discord_stem("X (edited)"), "X (Discord)");
        // The plan names its copy with the word it is given.
        let plan = plan_export(
            &cuts(Quality::Fast),
            &info(),
            &builtin_preset(FormatKind::Original),
            "X",
            "édité",
        )
        .unwrap();
        assert_eq!(plan.file_stem, "X (édité)");
    }
}
