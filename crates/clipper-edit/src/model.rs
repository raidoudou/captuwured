//! The edit model: what the user changed on one clip, saved per clip and sent
//! between the front and the core as JSON (`snake_case` names, `version: 1`).
//!
//! Cuts are cut points: the clip from `start_ms` to `end_ms` is split at every
//! point of `splits_ms`, and each piece is named by its start (`start_ms` or a
//! point); `removed_ms` lists the starts of the pieces taken out.

use serde::{Deserialize, Serialize};

use crate::EditError;
use crate::look::{LookValues, MAX_LOOK_NAME};
use crate::moves::{self, FrameKey, MAX_FRAME_KEYS};

/// Current version of the JSON of [`EditState`].
pub const EDIT_STATE_VERSION: u32 = 1;

/// The fewest milliseconds an edit must keep.
pub const MIN_KEPT_MS: u64 = 100;

/// The lengths a fade may have, in ms; 0: no fade.
pub const FADES_MS: [u32; 5] = [0, 250, 500, 1000, 2000];

/// The speeds a piece may be played at.
pub const SPEEDS: [f64; 8] = [0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0];

/// The most overlays an edit may have.
pub const MAX_OVERLAYS: usize = 8;

/// The most characters the text of an overlay may have.
pub const MAX_OVERLAY_TEXT: usize = 200;

/// The fonts of a text overlay: all shipped with Windows.
pub const OVERLAY_FONTS: [&str; 6] = [
    "Segoe UI",
    "Segoe UI Black",
    "Bahnschrift",
    "Consolas",
    "Georgia",
    "Impact",
];

/// Everything the user set on one clip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditState {
    pub version: u32,
    /// The file the edit was made on.
    pub source: SourceStamp,
    pub start_ms: u64,
    pub end_ms: u64,
    /// Cut points, strictly between `start_ms` and `end_ms`, sorted.
    pub splits_ms: Vec<u64>,
    /// Starts of the removed pieces: `start_ms` or points of `splits_ms`.
    pub removed_ms: Vec<u64>,
    pub format: Format,
    pub audio: AudioEdit,
    /// Last export quality chosen.
    pub quality: Quality,
    /// Name of the last preset chosen; `None`: the built-in one of the format.
    pub preset: Option<String>,
    /// Container of the copy; MP4 for an edit saved before it could be chosen.
    #[serde(default)]
    pub container: Container,
    /// The sliders of the look; neutral for an edit saved before the looks.
    #[serde(default)]
    pub look: LookValues,
    /// Name of the look chosen, for the page: `look` is what counts.
    #[serde(default)]
    pub look_name: Option<String>,
    /// Fade from black (and from silence) at the start, in ms: one of
    /// [`FADES_MS`].
    #[serde(default)]
    pub fade_in_ms: u32,
    /// Fade to black (and to silence) at the end, in ms: one of [`FADES_MS`].
    #[serde(default)]
    pub fade_out_ms: u32,
    /// Whether the loudness of the copy is normalised.
    #[serde(default)]
    pub normalize: bool,
    /// The pieces played at another speed than 1, each named by its start
    /// (as in `removed_ms`), sorted.
    #[serde(default)]
    pub speeds: Vec<PieceSpeed>,
    /// Texts and images drawn over the pictures, at most [`MAX_OVERLAYS`].
    #[serde(default)]
    pub overlays: Vec<Overlay>,
    /// The positions of a moving vertical frame, sorted; none: it stays at
    /// the `center_x` of the format. Kept with the other formats, unused.
    #[serde(default)]
    pub frame_keys: Vec<FrameKey>,
}

/// The speed of one piece: `start_ms` is the start of the piece (`start_ms`
/// of the edit or a point of `splits_ms`), `speed` one of [`SPEEDS`] but 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PieceSpeed {
    pub start_ms: u64,
    pub speed: f64,
}

/// What an overlay shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OverlayContent {
    /// A text: `font` is one of [`OVERLAY_FONTS`], `color` a `#RRGGBB`.
    Text {
        text: String,
        font: String,
        bold: bool,
        color: String,
        shadow: bool,
    },
    /// An image of the overlays folder, by its file name.
    Image { file: String },
    /// The name of the game and the date of the clip.
    GameDate,
}

/// Something drawn over the pictures of the copy. `x` and `y` (0 to 1) are
/// its centre in the output frame, `width` (0.02 to 1) its width as a share
/// of the frame's, `opacity` goes from 0 to 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Overlay {
    pub content: OverlayContent,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub opacity: f64,
}

impl Overlay {
    /// `Ok` when the overlay can be drawn: its place, size and opacity in
    /// range (a NaN is in none), a text of 1 to [`MAX_OVERLAY_TEXT`]
    /// characters, none a control character (one line), in a known font and
    /// a `#RRGGBB` colour, an image named without a folder, a drive or a
    /// stream.
    pub fn validate(&self) -> Result<(), EditError> {
        let refused = |what: String| Err(EditError::Invalid(format!("overlay: {what}")));
        for (name, value, min) in [
            ("x", self.x, 0.0),
            ("y", self.y, 0.0),
            ("width", self.width, 0.02),
            ("opacity", self.opacity, 0.0),
        ] {
            if !(min..=1.0).contains(&value) {
                return refused(format!("{name} {value} is not in {min}..1"));
            }
        }
        match &self.content {
            OverlayContent::Text {
                text, font, color, ..
            } => {
                if text.is_empty() {
                    return refused("an empty text".into());
                }
                if text.chars().any(char::is_control) {
                    return refused(format!("{text:?} has a control character"));
                }
                let length = text.chars().count();
                if length > MAX_OVERLAY_TEXT {
                    return refused(format!(
                        "a text of {length} characters, at most {MAX_OVERLAY_TEXT}"
                    ));
                }
                if !OVERLAY_FONTS.contains(&font.as_str()) {
                    return refused(format!("unknown font {font:?}"));
                }
                let hex = color.strip_prefix('#').unwrap_or("");
                if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return refused(format!("{color:?} is not a #RRGGBB colour"));
                }
            }
            OverlayContent::Image { file } => {
                // No folder, no drive (`C:logo.png` is a file of the current
                // folder of the drive C), no stream of a file (`a.png:b`).
                if file.is_empty() || file.contains(['/', '\\', ':']) || file.contains("..") {
                    return refused(format!("{file:?} is not the name of an image"));
                }
            }
            OverlayContent::GameDate => {}
        }
        Ok(())
    }
}

/// Refuses a `look_name` longer than [`MAX_LOOK_NAME`] characters.
pub(crate) fn check_look_name(name: Option<&str>) -> Result<(), EditError> {
    match name {
        Some(name) if name.chars().count() > MAX_LOOK_NAME => Err(EditError::Invalid(format!(
            "a look name of {} characters, at most {MAX_LOOK_NAME}",
            name.chars().count()
        ))),
        _ => Ok(()),
    }
}

/// What an edit saved by an older version may hold that `validate` now
/// refuses, made right so that the edit still opens: the control characters
/// of a text removed, a text left empty dropped, a look name too long
/// forgotten (the values of the look stay).
pub fn tidy_saved(overlays: &mut Vec<Overlay>, look_name: &mut Option<String>) {
    for overlay in overlays.iter_mut() {
        if let OverlayContent::Text { text, .. } = &mut overlay.content {
            text.retain(|c| !c.is_control());
        }
    }
    overlays
        .retain(|o| !matches!(&o.content, OverlayContent::Text { text, .. } if text.is_empty()));
    if check_look_name(look_name.as_deref()).is_err() {
        *look_name = None;
    }
}

/// What identifies the version of the file an edit was made on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceStamp {
    pub bytes: u64,
    pub mtime_ms: i64,
    pub duration_ms: u64,
}

/// Output format.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Format {
    /// The source's framing, optionally cropped.
    Original { crop: Option<Rect> },
    /// A fixed 9:16 frame cut out of the source; `center_x` (0 to 1) is the
    /// centre of the frame across the width.
    VerticalCrop { center_x: f64 },
    /// The whole image over a blurred, enlarged copy of itself.
    VerticalBlur,
}

/// The kind of a [`Format`], without its settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatKind {
    Original,
    VerticalCrop,
    VerticalBlur,
}

impl Format {
    pub fn kind(&self) -> FormatKind {
        match self {
            Format::Original { .. } => FormatKind::Original,
            Format::VerticalCrop { .. } => FormatKind::VerticalCrop,
            Format::VerticalBlur => FormatKind::VerticalBlur,
        }
    }
}

impl FormatKind {
    pub fn is_vertical(self) -> bool {
        self != FormatKind::Original
    }
}

/// A rectangle in pixels of the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Sound settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AudioEdit {
    pub mode: AudioMode,
    pub mix: TrackGain,
    pub game: TrackGain,
    pub voice: TrackGain,
    pub mic: TrackGain,
}

impl Default for AudioEdit {
    fn default() -> Self {
        AudioEdit {
            mode: AudioMode::Original,
            mix: TrackGain::default(),
            game: TrackGain::default(),
            voice: TrackGain::default(),
            mic: TrackGain::default(),
        }
    }
}

/// « Son d'origine » (the Mix alone) or « Pistes séparées » (Game, Voice, Mic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioMode {
    Original,
    Separate,
}

/// Volume of one track: `gain` from 0.0 to 2.0 (0 to 200 %).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrackGain {
    pub gain: f32,
    pub muted: bool,
}

impl Default for TrackGain {
    fn default() -> Self {
        TrackGain {
            gain: 1.0,
            muted: false,
        }
    }
}

impl TrackGain {
    /// The gain applied: 0 when muted.
    pub fn effective(self) -> f32 {
        if self.muted { 0.0 } else { self.gain }
    }

    fn clamped(self) -> TrackGain {
        let gain = if self.gain.is_finite() {
            self.gain.clamp(0.0, 2.0)
        } else {
            1.0
        };
        TrackGain { gain, ..self }
    }
}

/// Export quality: packet copy (fast) or re-encoding (precise).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    Fast,
    Precise,
}

/// Container of the copy: MP4 (the default, the only one the library
/// indexes), MKV, WebM (AV1 + Opus), animated GIF (no sound) or the sound
/// alone (M4A).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Container {
    #[default]
    Mp4,
    Mkv,
    Webm,
    Gif,
    M4a,
}

impl Container {
    /// Extension of the file written, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mkv => "mkv",
            Container::Webm => "webm",
            Container::Gif => "gif",
            Container::M4a => "m4a",
        }
    }

    /// Name of the FFmpeg muxer that writes it.
    pub fn muxer(self) -> &'static str {
        match self {
            Container::Mp4 | Container::M4a => "mp4",
            Container::Mkv => "matroska",
            Container::Webm => "webm",
            Container::Gif => "gif",
        }
    }
}

impl EditState {
    /// The raw clip: all of it, no cut, original format without crop.
    pub fn new(stamp: SourceStamp, has_mix: bool) -> EditState {
        EditState {
            version: EDIT_STATE_VERSION,
            source: stamp,
            start_ms: 0,
            end_ms: stamp.duration_ms,
            splits_ms: Vec::new(),
            removed_ms: Vec::new(),
            format: Format::Original { crop: None },
            audio: AudioEdit {
                mode: if has_mix {
                    AudioMode::Original
                } else {
                    AudioMode::Separate
                },
                ..AudioEdit::default()
            },
            quality: Quality::Fast,
            preset: None,
            container: Container::Mp4,
            look: LookValues::default(),
            look_name: None,
            fade_in_ms: 0,
            fade_out_ms: 0,
            normalize: false,
            speeds: Vec::new(),
            overlays: Vec::new(),
            frame_keys: Vec::new(),
        }
    }

    /// The kept parts, in ms, sorted, with touching pieces merged. Points
    /// outside `(start_ms, end_ms)` are ignored, as [`EditState::validate`]
    /// drops them.
    pub fn kept_ranges(&self) -> Vec<(u64, u64)> {
        let mut bounds = self.points();
        bounds.insert(0, self.start_ms);
        bounds.push(self.end_ms);
        let mut kept: Vec<(u64, u64)> = Vec::new();
        for piece in bounds.windows(2) {
            let (from, to) = (piece[0], piece[1]);
            if from >= to || self.removed_ms.contains(&from) {
                continue;
            }
            match kept.last_mut() {
                Some(last) if last.1 == from => last.1 = to,
                _ => kept.push((from, to)),
            }
        }
        kept
    }

    /// Total kept length, in ms.
    pub fn kept_ms(&self) -> u64 {
        self.kept_ranges().iter().map(|(from, to)| to - from).sum()
    }

    /// The kept parts with their speed, `(from, to, speed)` in ms, sorted:
    /// [`EditState::kept_ranges`], but touching pieces are one part only
    /// when they have the same speed.
    pub fn kept_parts(&self) -> Vec<(u64, u64, f64)> {
        let mut bounds = self.points();
        bounds.insert(0, self.start_ms);
        bounds.push(self.end_ms);
        let mut kept: Vec<(u64, u64, f64)> = Vec::new();
        for piece in bounds.windows(2) {
            let (from, to) = (piece[0], piece[1]);
            if from >= to || self.removed_ms.contains(&from) {
                continue;
            }
            let speed = self.speed_of(from);
            match kept.last_mut() {
                Some(last) if last.1 == from && last.2 == speed => last.1 = to,
                _ => kept.push((from, to, speed)),
            }
        }
        kept
    }

    /// The speed of the piece that starts at `piece_ms`: 1 unless `speeds`
    /// says another.
    pub fn speed_of(&self, piece_ms: u64) -> f64 {
        self.speeds
            .iter()
            .find(|piece| piece.start_ms == piece_ms)
            .map_or(1.0, |piece| piece.speed)
    }

    /// The starts of the pieces: `start_ms`, then the cut points.
    fn piece_starts(&self) -> Vec<u64> {
        let mut starts = self.points();
        starts.insert(0, self.start_ms);
        starts
    }

    /// Keeps the speeds of the pieces that still exist: one whose start is
    /// no longer `start_ms` or a cut point is dropped (never given to
    /// another piece), and so is a speed of 1 or a second speed for the
    /// same piece.
    fn tidy_speeds(&mut self) {
        let starts = self.piece_starts();
        let mut seen = Vec::new();
        self.speeds.retain(|piece| {
            let kept = piece.speed != 1.0
                && starts.contains(&piece.start_ms)
                && !seen.contains(&piece.start_ms);
            seen.push(piece.start_ms);
            kept
        });
        self.speeds.sort_by_key(|piece| piece.start_ms);
    }

    /// The cut points inside `(start_ms, end_ms)`, sorted, without duplicates.
    fn points(&self) -> Vec<u64> {
        let mut points: Vec<u64> = self
            .splits_ms
            .iter()
            .copied()
            .filter(|&p| p > self.start_ms && p < self.end_ms)
            .collect();
        points.sort_unstable();
        points.dedup();
        points
    }

    /// Keeps the points inside the clip and the removed pieces that start on
    /// `start_ms` or on a point.
    fn tidy_cuts(&mut self) {
        self.splits_ms = self.points();
        let starts: Vec<u64> = std::iter::once(self.start_ms)
            .chain(self.splits_ms.iter().copied())
            .collect();
        self.removed_ms.retain(|r| starts.contains(r));
        self.removed_ms.sort_unstable();
        self.removed_ms.dedup();
    }

    /// The state made consistent (points inside the clip, gains and frame
    /// position in range), or an error if it cannot be (bounds, less than
    /// [`MIN_KEPT_MS`] kept, a look, a fade, a speed or an overlay that is
    /// not one the editor offers, a speed for a piece that does not exist).
    /// The crop is only checked for an empty size
    /// here: the image size is known to the export plan, which brings the
    /// crop inside the image.
    pub fn validate(mut self) -> Result<EditState, EditError> {
        if self.version != EDIT_STATE_VERSION {
            return Err(EditError::Invalid(format!(
                "unsupported edit state version {}",
                self.version
            )));
        }
        if self.start_ms >= self.end_ms || self.end_ms > self.source.duration_ms {
            return Err(EditError::Invalid(format!(
                "edit bounds {}..{} ms do not fit a clip of {} ms",
                self.start_ms, self.end_ms, self.source.duration_ms
            )));
        }
        self.tidy_cuts();
        let audio = &mut self.audio;
        for track in [
            &mut audio.mix,
            &mut audio.game,
            &mut audio.voice,
            &mut audio.mic,
        ] {
            *track = track.clamped();
        }
        match &mut self.format {
            Format::Original { crop: Some(crop) } if crop.w == 0 || crop.h == 0 => {
                return Err(EditError::Invalid(format!(
                    "empty crop {}x{}",
                    crop.w, crop.h
                )));
            }
            Format::VerticalCrop { center_x } => {
                *center_x = if center_x.is_finite() {
                    center_x.clamp(0.0, 1.0)
                } else {
                    0.5
                };
            }
            _ => {}
        }
        if self.kept_ms() < MIN_KEPT_MS {
            return Err(EditError::TooShort);
        }
        self.look
            .validate()
            .map_err(|e| EditError::Invalid(format!("look: {e}")))?;
        check_look_name(self.look_name.as_deref())?;
        for fade in [self.fade_in_ms, self.fade_out_ms] {
            if !FADES_MS.contains(&fade) {
                return Err(EditError::Invalid(format!(
                    "a fade of {fade} ms is not one of {FADES_MS:?}"
                )));
            }
        }
        let starts = self.piece_starts();
        for (index, piece) in self.speeds.iter().enumerate() {
            if !SPEEDS.contains(&piece.speed) {
                return Err(EditError::Invalid(format!(
                    "a speed of {} is not one of {SPEEDS:?}",
                    piece.speed
                )));
            }
            let again = self.speeds[..index]
                .iter()
                .any(|other| other.start_ms == piece.start_ms);
            if again || !starts.contains(&piece.start_ms) {
                return Err(EditError::Invalid(format!(
                    "a speed for {} ms, which is not the start of one piece",
                    piece.start_ms
                )));
            }
        }
        // A speed of 1 is never stored.
        self.tidy_speeds();
        if self.overlays.len() > MAX_OVERLAYS {
            return Err(EditError::Invalid(format!(
                "{} overlays, at most {MAX_OVERLAYS}",
                self.overlays.len()
            )));
        }
        for overlay in &self.overlays {
            overlay.validate()?;
        }
        moves::tidy(&mut self.frame_keys, self.source.duration_ms);
        if self.frame_keys.len() > MAX_FRAME_KEYS {
            return Err(EditError::Invalid(format!(
                "{} positions of the frame, at most {MAX_FRAME_KEYS}",
                self.frame_keys.len()
            )));
        }
        Ok(self)
    }

    /// The state moved onto a new version of its file: what lies beyond the
    /// new duration is brought back or dropped. `true` when a cut moved (the
    /// user is to be told).
    pub fn fit(mut self, stamp: SourceStamp) -> (EditState, bool) {
        let before = self.clone();
        self.source = stamp;
        let duration = stamp.duration_ms;
        if self.end_ms > duration {
            self.end_ms = duration;
        }
        if self.start_ms >= self.end_ms {
            self.start_ms = 0;
            self.end_ms = duration;
        }
        self.tidy_cuts();
        self.tidy_speeds();
        moves::tidy(&mut self.frame_keys, duration);
        let moved = (
            self.start_ms,
            self.end_ms,
            &self.splits_ms,
            &self.removed_ms,
        ) != (
            before.start_ms,
            before.end_ms,
            &before.splits_ms,
            &before.removed_ms,
        );
        (self, moved)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn stamp(duration_ms: u64) -> SourceStamp {
        SourceStamp {
            bytes: 742_000_000,
            mtime_ms: 1_765_569_873_000,
            duration_ms,
        }
    }

    pub(crate) fn state(
        duration_ms: u64,
        start_ms: u64,
        end_ms: u64,
        splits_ms: &[u64],
        removed_ms: &[u64],
    ) -> EditState {
        EditState {
            start_ms,
            end_ms,
            splits_ms: splits_ms.to_vec(),
            removed_ms: removed_ms.to_vec(),
            ..EditState::new(stamp(duration_ms), true)
        }
    }

    /// The case of the mock-up: the start trimmed, one passage removed.
    pub(crate) fn maquette() -> EditState {
        state(120_000, 12_000, 120_000, &[48_000, 65_000], &[48_000])
    }

    #[test]
    fn kept_ranges_skip_removed_pieces() {
        let state = maquette();
        assert_eq!(
            state.kept_ranges(),
            vec![(12_000, 48_000), (65_000, 120_000)]
        );
        assert_eq!(state.kept_ms(), 91_000);
    }

    #[test]
    fn kept_ranges_merge_touching_pieces() {
        let state = state(10_000, 0, 10_000, &[2_000, 4_000, 6_000], &[4_000]);
        assert_eq!(state.kept_ranges(), vec![(0, 4_000), (6_000, 10_000)]);
        let state = state_all_removed();
        assert_eq!(state.kept_ranges(), Vec::new());
        assert_eq!(state.kept_ms(), 0);
    }

    fn state_all_removed() -> EditState {
        state(10_000, 0, 10_000, &[5_000], &[0, 5_000])
    }

    #[test]
    fn at_least_100_ms_must_stay() {
        assert!(matches!(
            state_all_removed().validate(),
            Err(EditError::TooShort)
        ));
        let short = state(10_000, 1_000, 10_000, &[1_099], &[1_099]);
        assert_eq!(short.kept_ms(), 99);
        assert!(matches!(short.validate(), Err(EditError::TooShort)));
        let enough = state(10_000, 1_000, 10_000, &[1_100], &[1_100]);
        assert_eq!(enough.validate().unwrap().kept_ms(), 100);
        // The same at the very start and the very end of the clip.
        let end = state(10_000, 0, 10_000, &[9_900], &[0]);
        assert_eq!(end.validate().unwrap().kept_ranges(), vec![(9_900, 10_000)]);
    }

    #[test]
    fn validate_rejects_bad_bounds() {
        assert!(matches!(
            state(10_000, 5_000, 5_000, &[], &[]).validate(),
            Err(EditError::Invalid(_))
        ));
        assert!(matches!(
            state(10_000, 0, 10_001, &[], &[]).validate(),
            Err(EditError::Invalid(_))
        ));
        let mut bad_crop = state(10_000, 0, 10_000, &[], &[]);
        bad_crop.format = Format::Original {
            crop: Some(Rect {
                x: 0,
                y: 0,
                w: 0,
                h: 100,
            }),
        };
        assert!(matches!(bad_crop.validate(), Err(EditError::Invalid(_))));
    }

    #[test]
    fn validate_drops_points_outside_and_clamps_gains() {
        let mut state = state(
            120_000,
            6_000,
            120_000,
            &[50_000, 5_000, 30_000, 30_000, 120_000],
            &[5_000, 30_000, 77_000],
        );
        state.audio.mix.gain = 3.5;
        state.audio.voice.gain = -1.0;
        state.format = Format::VerticalCrop { center_x: 1.4 };
        let state = state.validate().unwrap();
        assert_eq!(state.splits_ms, vec![30_000, 50_000]);
        assert_eq!(state.removed_ms, vec![30_000]);
        assert_eq!(state.audio.mix.gain, 2.0);
        assert_eq!(state.audio.voice.gain, 0.0);
        assert_eq!(state.format, Format::VerticalCrop { center_x: 1.0 });
    }

    #[test]
    fn fit_clamps_to_a_shorter_source() {
        let state = state(
            120_000,
            12_000,
            120_000,
            &[48_000, 65_000, 95_000],
            &[48_000, 95_000],
        );
        let (fitted, moved) = state.clone().fit(stamp(90_000));
        assert_eq!(fitted.source.duration_ms, 90_000);
        assert_eq!(fitted.end_ms, 90_000);
        assert_eq!(fitted.splits_ms, vec![48_000, 65_000]);
        assert_eq!(fitted.removed_ms, vec![48_000]);
        assert!(moved);
        let (same, moved) = state.clone().fit(stamp(120_000));
        assert_eq!(same, state);
        assert!(!moved);
        // A new file of the same length or longer: nothing moves, no warning.
        let longer = SourceStamp {
            bytes: 1,
            ..stamp(150_000)
        };
        let (kept, moved) = state.clone().fit(longer);
        assert_eq!(kept.source, longer);
        assert_eq!(kept.end_ms, 120_000);
        assert!(!moved);
        // A start beyond the new end goes back to the start of the clip.
        let (fitted, moved) = state.fit(stamp(10_000));
        assert_eq!((fitted.start_ms, fitted.end_ms), (0, 10_000));
        assert!(fitted.splits_ms.is_empty() && fitted.removed_ms.is_empty());
        assert!(moved);
    }

    /// The complete state of `edit-state.json`.
    fn fixture_state() -> EditState {
        let mut state = old_fixture_state();
        state.look = LookValues {
            contrast: 0.15,
            saturation: 0.2,
            vibrance: 0.3,
            sharpness: 0.3,
            ..LookValues::default()
        };
        state.look_name = Some("Vivid".into());
        state.fade_in_ms = 500;
        state.fade_out_ms = 1000;
        state.normalize = true;
        state.speeds = vec![PieceSpeed {
            start_ms: 65_000,
            speed: 2.0,
        }];
        state.overlays = vec![
            Overlay {
                content: OverlayContent::Text {
                    text: "GG".into(),
                    font: "Impact".into(),
                    bold: true,
                    color: "#FFD400".into(),
                    shadow: true,
                },
                x: 0.5,
                y: 0.1,
                width: 0.4,
                opacity: 1.0,
            },
            Overlay {
                content: OverlayContent::Image {
                    file: "logo.png".into(),
                },
                x: 0.9,
                y: 0.9,
                width: 0.12,
                opacity: 0.8,
            },
            Overlay {
                content: OverlayContent::GameDate,
                x: 0.2,
                y: 0.95,
                width: 0.3,
                opacity: 0.6,
            },
        ];
        state.frame_keys = vec![
            FrameKey {
                at_ms: 14_000,
                center_x: 0.625,
            },
            FrameKey {
                at_ms: 70_000,
                center_x: 0.3,
            },
        ];
        state
    }

    /// The state of `edit-state.json` as it was before the looks, the
    /// fades, the speeds and the overlays.
    fn old_fixture_state() -> EditState {
        let mut state = maquette();
        state.format = Format::VerticalCrop { center_x: 0.625 };
        state.audio = AudioEdit {
            mode: AudioMode::Separate,
            mix: TrackGain::default(),
            game: TrackGain {
                gain: 1.5,
                muted: false,
            },
            voice: TrackGain {
                gain: 0.5,
                muted: true,
            },
            mic: TrackGain::default(),
        };
        state.preset = Some("Vertical · rognage".into());
        state
    }

    /// The cases of `kept-ranges.json`: the front computes the kept parts too
    /// and must find the same.
    fn kept_ranges_cases() -> Vec<EditState> {
        vec![
            maquette(),
            EditState::new(stamp(120_000), true),
            // The first piece removed.
            state(60_000, 0, 60_000, &[10_000], &[0]),
            // The last piece removed.
            state(60_000, 0, 60_000, &[50_000], &[50_000]),
            // Kept pieces on each side of a cut point are one part.
            state(
                60_000,
                5_000,
                55_000,
                &[10_000, 20_000, 30_000, 40_000],
                &[20_000],
            ),
            // Two removed pieces in a row.
            state(
                60_000,
                0,
                60_000,
                &[10_000, 20_000, 30_000],
                &[10_000, 20_000],
            ),
            // Only the last 100 ms kept.
            state(60_000, 0, 60_000, &[59_900], &[0]),
        ]
    }

    fn fixtures() -> Vec<(&'static str, serde_json::Value)> {
        let kept: Vec<serde_json::Value> = kept_ranges_cases()
            .into_iter()
            .map(|state| {
                let kept = state.kept_ranges();
                serde_json::json!({ "state": state, "kept": kept })
            })
            .collect();
        let keys: Vec<FrameKey> = [
            (1_000, 0.2),
            (2_000, 0.5),
            (4_000, 0.9),
            (4_100, 0.1),
            (6_000, 0.1),
        ]
        .into_iter()
        .map(|(at_ms, center_x)| FrameKey { at_ms, center_x })
        .collect();
        let centers: Vec<(u64, Option<f64>)> = (0..=7_000)
            .step_by(130)
            .map(|ms| (ms, moves::center_at(&keys, ms as f64)))
            .collect();
        vec![
            (
                "frame-moves",
                serde_json::json!({ "keys": keys, "centers": centers }),
            ),
            ("edit-state", serde_json::to_value(fixture_state()).unwrap()),
            ("kept-ranges", serde_json::Value::Array(kept)),
        ]
    }

    #[test]
    fn the_positions_of_the_frame_follow_the_clip() {
        let key = |at_ms, center_x| FrameKey { at_ms, center_x };
        let mut state = maquette();
        state.frame_keys = vec![key(90_000, 0.9), key(10_000, 1.2)];
        let state = state.validate().unwrap();
        // One before the start stays: the start may move back.
        assert_eq!(state.frame_keys, [key(10_000, 1.0), key(90_000, 0.9)]);
        let (shorter, _) = state.clone().fit(stamp(80_000));
        assert_eq!(shorter.frame_keys, [key(10_000, 1.0)]);
        let mut many = state;
        many.frame_keys = (0..=MAX_FRAME_KEYS as u64).map(|i| key(i, 0.5)).collect();
        assert!(matches!(many.validate(), Err(EditError::Invalid(_))));
    }

    #[test]
    fn json_round_trip_and_field_names() {
        let state = fixture_state();
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["start_ms"], 12_000);
        assert_eq!(json["end_ms"], 120_000);
        assert_eq!(json["splits_ms"], serde_json::json!([48_000, 65_000]));
        assert_eq!(json["removed_ms"], serde_json::json!([48_000]));
        assert_eq!(json["source"]["duration_ms"], 120_000);
        assert_eq!(json["format"]["kind"], "vertical_crop");
        assert_eq!(json["format"]["center_x"], 0.625);
        assert_eq!(json["audio"]["mode"], "separate");
        assert_eq!(json["audio"]["voice"]["muted"], true);
        assert_eq!(json["quality"], "fast");
        assert_eq!(json["preset"], "Vertical · rognage");
        assert_eq!(json["look"]["contrast"], 0.15);
        assert_eq!(json["look"]["temperature"], 6500.0);
        assert_eq!(json["look_name"], "Vivid");
        assert_eq!(json["fade_in_ms"], 500);
        assert_eq!(json["fade_out_ms"], 1000);
        assert_eq!(json["normalize"], true);
        assert_eq!(
            json["speeds"],
            serde_json::json!([{ "start_ms": 65_000, "speed": 2.0 }])
        );
        assert_eq!(
            json["overlays"][0],
            serde_json::json!({
                "content": {
                    "kind": "text",
                    "text": "GG",
                    "font": "Impact",
                    "bold": true,
                    "color": "#FFD400",
                    "shadow": true
                },
                "x": 0.5,
                "y": 0.1,
                "width": 0.4,
                "opacity": 1.0
            })
        );
        assert_eq!(
            json["overlays"][1]["content"],
            serde_json::json!({ "kind": "image", "file": "logo.png" })
        );
        assert_eq!(
            json["overlays"][2]["content"],
            serde_json::json!({ "kind": "game_date" })
        );
        assert_eq!(fixture_state().validate().unwrap(), fixture_state());
        let back: EditState = serde_json::from_value(json).unwrap();
        assert_eq!(back, state);
        for (format, kind) in [
            (Format::Original { crop: None }, "original"),
            (Format::VerticalBlur, "vertical_blur"),
        ] {
            assert_eq!(serde_json::to_value(format).unwrap()["kind"], kind);
        }
        let precise = serde_json::to_value(Quality::Precise).unwrap();
        assert_eq!(precise, "precise");
        assert_eq!(
            serde_json::to_value(AudioMode::Original).unwrap(),
            "original"
        );

        // The fixtures of the front: compared, or written with UPDATE_FIXTURES=1.
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\app\src\lib\fixtures");
        let update = std::env::var_os("UPDATE_FIXTURES").is_some_and(|v| v == "1");
        let mut stale = Vec::new();
        for (name, value) in fixtures() {
            let file = dir.join(format!("{name}.json"));
            if update {
                std::fs::create_dir_all(&dir).unwrap();
                let text = serde_json::to_string_pretty(&value).unwrap() + "\n";
                std::fs::write(&file, text).unwrap();
                continue;
            }
            let written: Option<serde_json::Value> = std::fs::read_to_string(&file)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok());
            if written.as_ref() != Some(&value) {
                stale.push(name);
            }
        }
        assert!(
            stale.is_empty(),
            "fixtures out of date: {stale:?} (UPDATE_FIXTURES=1 cargo test -p clipper-edit rewrites them)"
        );
    }

    #[test]
    fn an_edit_without_container_is_mp4() {
        let mut json = serde_json::to_value(fixture_state()).unwrap();
        json.as_object_mut().unwrap().remove("container");
        let read: EditState = serde_json::from_value(json).unwrap();
        assert_eq!(read.container, Container::Mp4);
        assert_eq!(read, fixture_state());
        // Its JSON names and file extensions.
        for (container, name, extension, muxer) in [
            (Container::Mp4, "mp4", "mp4", "mp4"),
            (Container::Mkv, "mkv", "mkv", "matroska"),
            (Container::Webm, "webm", "webm", "webm"),
            (Container::Gif, "gif", "gif", "gif"),
            (Container::M4a, "m4a", "m4a", "mp4"),
        ] {
            assert_eq!(serde_json::to_value(container).unwrap(), name);
            assert_eq!(container.extension(), extension);
            assert_eq!(container.muxer(), muxer);
        }
    }

    /// `edit-state.json` as it was written before the looks, the fades, the
    /// speeds and the overlays: an edit saved then.
    const OLD_EDIT_STATE: &str = r#"{
        "audio": {
            "game": { "gain": 1.5, "muted": false },
            "mic": { "gain": 1.0, "muted": false },
            "mix": { "gain": 1.0, "muted": false },
            "mode": "separate",
            "voice": { "gain": 0.5, "muted": true }
        },
        "container": "mp4",
        "end_ms": 120000,
        "format": { "center_x": 0.625, "kind": "vertical_crop" },
        "preset": "Vertical · rognage",
        "quality": "fast",
        "removed_ms": [48000],
        "source": { "bytes": 742000000, "duration_ms": 120000, "mtime_ms": 1765569873000 },
        "splits_ms": [48000, 65000],
        "start_ms": 12000,
        "version": 1
    }"#;

    #[test]
    fn an_edit_without_the_new_fields_reads_as_before() {
        let read: EditState = serde_json::from_str(OLD_EDIT_STATE).unwrap();
        assert_eq!(read, old_fixture_state());
        assert_eq!(read.version, EDIT_STATE_VERSION);
        assert!(read.look.is_neutral());
        assert_eq!(read.look_name, None);
        assert_eq!((read.fade_in_ms, read.fade_out_ms), (0, 0));
        assert!(!read.normalize);
        assert!(read.speeds.is_empty());
        assert!(read.overlays.is_empty());
        // Nothing of it changes what the edit keeps, and it is still valid.
        assert_eq!(read.clone().validate().unwrap(), read);
        assert_eq!(
            read.kept_parts(),
            vec![(12_000, 48_000, 1.0), (65_000, 120_000, 1.0)]
        );
    }

    fn speed(start_ms: u64, speed: f64) -> PieceSpeed {
        PieceSpeed { start_ms, speed }
    }

    #[test]
    fn a_speed_outside_the_list_or_on_no_piece_is_refused() {
        let with = |speeds: &[PieceSpeed]| {
            let mut state = maquette();
            state.speeds = speeds.to_vec();
            state.validate()
        };
        // Every speed of the list, on the first piece and on a cut point.
        for value in SPEEDS {
            let state = with(&[speed(12_000, value), speed(65_000, value)]).unwrap();
            if value == 1.0 {
                // A speed of 1 is never stored.
                assert!(state.speeds.is_empty());
            } else {
                assert_eq!(state.speeds, [speed(12_000, value), speed(65_000, value)]);
            }
        }
        // Sorted by piece.
        let state = with(&[speed(65_000, 2.0), speed(12_000, 0.5)]).unwrap();
        assert_eq!(state.speeds, [speed(12_000, 0.5), speed(65_000, 2.0)]);
        // A removed piece keeps its speed: it may come back.
        assert_eq!(
            with(&[speed(48_000, 4.0)]).unwrap().speeds,
            [speed(48_000, 4.0)]
        );
        for bad in [0.0, 0.3, 1.25, 5.0, -2.0, f64::NAN, f64::INFINITY] {
            let refused = with(&[speed(12_000, bad)]);
            assert!(matches!(refused, Err(EditError::Invalid(_))), "{bad}");
        }
        // Not the start of a piece: before the start, inside a piece, the
        // end, a point that is not one, the start of the clip.
        for start_ms in [0, 11_999, 30_000, 120_000, 48_001] {
            let refused = with(&[speed(start_ms, 2.0)]);
            assert!(matches!(refused, Err(EditError::Invalid(_))), "{start_ms}");
        }
        // Two speeds for one piece.
        let refused = with(&[speed(65_000, 2.0), speed(65_000, 0.5)]);
        assert!(matches!(refused, Err(EditError::Invalid(_))));
    }

    #[test]
    fn fit_drops_speeds_whose_piece_is_gone() {
        let mut state = state(120_000, 12_000, 120_000, &[48_000, 65_000, 95_000], &[]);
        state.speeds = vec![
            speed(12_000, 0.5),
            speed(48_000, 2.0),
            speed(65_000, 1.0),
            speed(95_000, 4.0),
            speed(95_000, 3.0),
        ];
        // The clip got shorter: the point at 95 s is gone, and its speed
        // with it. The others stay on their pieces.
        let (fitted, moved) = state.clone().fit(stamp(90_000));
        assert!(moved);
        assert_eq!(fitted.splits_ms, vec![48_000, 65_000]);
        assert_eq!(fitted.speeds, [speed(12_000, 0.5), speed(48_000, 2.0)]);
        assert_eq!(
            fitted.kept_parts(),
            vec![
                (12_000, 48_000, 0.5),
                (48_000, 65_000, 2.0),
                (65_000, 90_000, 1.0)
            ]
        );
        assert!(fitted.validate().is_ok());

        // A split moved by the page (48 s to 50 s) before the file changed:
        // the speed of the piece that started at 48 s is given to no other.
        let mut moved_split = state.clone();
        moved_split.splits_ms = vec![50_000, 65_000, 95_000];
        let (fitted, _) = moved_split.fit(stamp(120_000));
        assert_eq!(fitted.speeds, [speed(12_000, 0.5), speed(95_000, 4.0)]);
        assert_eq!(fitted.speed_of(50_000), 1.0);

        // The start went back to 0: the first piece is another one.
        let (fitted, moved) = state.fit(stamp(10_000));
        assert!(moved);
        assert_eq!((fitted.start_ms, fitted.end_ms), (0, 10_000));
        assert!(fitted.speeds.is_empty());
    }

    #[test]
    fn kept_parts_split_where_the_speed_changes() {
        let mut state = state(
            60_000,
            0,
            60_000,
            &[10_000, 20_000, 30_000, 40_000],
            &[20_000],
        );
        // No speed: the kept ranges.
        assert_eq!(
            state.kept_parts(),
            vec![(0, 20_000, 1.0), (30_000, 60_000, 1.0)]
        );
        state.speeds = vec![speed(10_000, 2.0), speed(30_000, 0.5), speed(40_000, 0.5)];
        assert_eq!(
            state.kept_parts(),
            vec![
                (0, 10_000, 1.0),
                (10_000, 20_000, 2.0),
                (30_000, 60_000, 0.5)
            ]
        );
        // The kept ranges do not know of the speeds.
        assert_eq!(state.kept_ranges(), vec![(0, 20_000), (30_000, 60_000)]);
        assert_eq!(state.speed_of(10_000), 2.0);
        assert_eq!(state.speed_of(0), 1.0);
    }

    #[test]
    fn looks_and_fades_are_checked() {
        let with = |change: fn(&mut EditState)| {
            let mut state = maquette();
            change(&mut state);
            state.validate()
        };
        for fade in FADES_MS {
            let mut state = maquette();
            (state.fade_in_ms, state.fade_out_ms) = (fade, fade);
            assert!(state.validate().is_ok(), "{fade}");
        }
        assert!(matches!(
            with(|s| s.fade_in_ms = 300),
            Err(EditError::Invalid(_))
        ));
        assert!(matches!(
            with(|s| s.fade_out_ms = 4000),
            Err(EditError::Invalid(_))
        ));
        assert!(with(|s| s.look.exposure = 2.0).is_ok());
        assert!(matches!(
            with(|s| s.look.exposure = 2.5),
            Err(EditError::Invalid(_))
        ));
        assert!(matches!(
            with(|s| s.look.temperature = f64::NAN),
            Err(EditError::Invalid(_))
        ));
    }

    #[test]
    fn overlays_are_checked() {
        let text = |text: &str, font: &str, color: &str| Overlay {
            content: OverlayContent::Text {
                text: text.into(),
                font: font.into(),
                bold: false,
                color: color.into(),
                shadow: false,
            },
            x: 0.5,
            y: 0.5,
            width: 0.5,
            opacity: 1.0,
        };
        let image = |file: &str| Overlay {
            content: OverlayContent::Image { file: file.into() },
            ..text("", "Segoe UI", "#FFFFFF")
        };
        let good = text("GG", "Segoe UI", "#FFFFFF");
        assert!(good.validate().is_ok());
        for font in OVERLAY_FONTS {
            assert!(text("GG", font, "#000000").validate().is_ok(), "{font}");
        }
        // The swatches, and any accent of a theme.
        for color in [
            "#FFFFFF", "#000000", "#FFD400", "#E81123", "#16C60C", "#00B7C3", "#E3008C", "#3a7bd5",
        ] {
            assert!(text("GG", "Impact", color).validate().is_ok(), "{color}");
        }
        assert!(
            text(&"é".repeat(200), "Impact", "#FFFFFF")
                .validate()
                .is_ok()
        );
        assert!(image("logo.png").validate().is_ok());
        assert!(image("my logo (2).png").validate().is_ok());
        let game_date = Overlay {
            content: OverlayContent::GameDate,
            ..good.clone()
        };
        assert!(game_date.validate().is_ok());

        let refused = |overlay: Overlay| {
            let result = overlay.validate();
            assert!(matches!(result, Err(EditError::Invalid(_))), "{overlay:?}");
        };
        refused(text(&"é".repeat(201), "Impact", "#FFFFFF"));
        refused(text("GG", "Comic Sans MS", "#FFFFFF"));
        refused(text("GG", "impact", "#FFFFFF"));
        for color in ["FFFFFF", "#FFF", "#GGGGGG", "#FFFFFF00", "red", "", "#éééé"] {
            refused(text("GG", "Impact", color));
        }
        for file in [
            "",
            "..",
            "../logo.png",
            "a/logo.png",
            r"a\logo.png",
            r"C:\logo.png",
            "C:logo.png",
            "a.png:b",
            "logo.png::$DATA",
            ":",
            "logo..png",
        ] {
            refused(image(file));
        }
        // Place, size and opacity: their bounds are in, nothing else.
        type Field = fn(&mut Overlay) -> &mut f64;
        let fields: [(Field, f64); 4] = [
            (|o| &mut o.x, 0.0),
            (|o| &mut o.y, 0.0),
            (|o| &mut o.width, 0.02),
            (|o| &mut o.opacity, 0.0),
        ];
        for (field, min) in fields {
            for inside in [min, 1.0] {
                let mut overlay = good.clone();
                *field(&mut overlay) = inside;
                assert!(overlay.validate().is_ok(), "{overlay:?}");
            }
            for outside in [min - 0.001, 1.001, f64::NAN, f64::INFINITY] {
                let mut overlay = good.clone();
                *field(&mut overlay) = outside;
                refused(overlay);
            }
        }

        // In an edit: every overlay is checked, and there are at most 8.
        let mut state = maquette();
        state.overlays = vec![good.clone(); MAX_OVERLAYS];
        assert!(state.clone().validate().is_ok());
        state.overlays.push(good.clone());
        assert!(matches!(state.validate(), Err(EditError::Invalid(_))));
        let mut state = maquette();
        state.overlays = vec![good, image("../x.png")];
        assert!(matches!(state.validate(), Err(EditError::Invalid(_))));
    }

    /// The cases of the plan, one by one (`overlays_are_checked` has the
    /// bounds themselves).
    #[test]
    fn an_overlay_outside_its_ranges_is_refused() {
        let good = Overlay {
            content: OverlayContent::Text {
                text: "GG".into(),
                font: "Segoe UI".into(),
                bold: true,
                color: "#FFD400".into(),
                shadow: true,
            },
            x: 0.5,
            y: 0.5,
            width: 0.3,
            opacity: 1.0,
        };
        assert!(good.validate().is_ok());
        let refused = |overlay: Overlay| {
            assert!(
                matches!(overlay.validate(), Err(EditError::Invalid(_))),
                "{overlay:?}"
            );
        };
        refused(Overlay {
            x: 1.2,
            ..good.clone()
        });
        refused(Overlay {
            width: 0.0,
            ..good.clone()
        });
        refused(Overlay {
            opacity: 2.0,
            ..good.clone()
        });
        let text = |text: String, font: &str| Overlay {
            content: OverlayContent::Text {
                text,
                font: font.into(),
                bold: false,
                color: "#FFFFFF".into(),
                shadow: false,
            },
            ..good.clone()
        };
        refused(text("GG".into(), "Papyrus"));
        refused(text("a".repeat(201), "Impact"));
        assert!(text("a".repeat(200), "Impact").validate().is_ok());
        // One line of at least one character: no control character.
        refused(text(String::new(), "Impact"));
        for bad in ["GG\n", "G\tG", "\r", "GG\u{7}", "GG\u{85}"] {
            refused(text(bad.into(), "Impact"));
        }
        assert!(text(" ".into(), "Impact").validate().is_ok());
        let mut state = maquette();
        state.overlays = vec![good; 9];
        assert!(matches!(state.validate(), Err(EditError::Invalid(_))));
    }

    #[test]
    fn a_look_name_has_at_most_64_characters() {
        let mut state = maquette();
        state.look_name = Some("é".repeat(MAX_LOOK_NAME));
        assert!(state.clone().validate().is_ok());
        state.look_name = Some("é".repeat(MAX_LOOK_NAME + 1));
        assert!(matches!(state.validate(), Err(EditError::Invalid(_))));
    }

    #[test]
    fn an_edit_saved_before_the_rules_still_opens() {
        let text = |text: &str| Overlay {
            content: OverlayContent::Text {
                text: text.into(),
                font: "Impact".into(),
                bold: false,
                color: "#FFFFFF".into(),
                shadow: false,
            },
            x: 0.5,
            y: 0.5,
            width: 0.4,
            opacity: 1.0,
        };
        let mut state = maquette();
        state.overlays = vec![text(""), text("G\tG"), text("\n"), text("GG")];
        state.look_name = Some("a".repeat(MAX_LOOK_NAME + 1));
        tidy_saved(&mut state.overlays, &mut state.look_name);
        assert_eq!(state.overlays, [text("GG"), text("GG")]);
        assert_eq!(state.look_name, None);
        assert!(state.clone().validate().is_ok());
        // What is valid stays as it is.
        let mut named = Some("Vivid".to_string());
        let mut kept = vec![text("GG")];
        tidy_saved(&mut kept, &mut named);
        assert_eq!((kept, named.as_deref()), (vec![text("GG")], Some("Vivid")));
    }

    #[test]
    fn new_state_follows_the_tracks() {
        let with_mix = EditState::new(stamp(60_000), true);
        assert_eq!(with_mix.version, 1);
        assert_eq!((with_mix.start_ms, with_mix.end_ms), (0, 60_000));
        assert_eq!(with_mix.format, Format::Original { crop: None });
        assert_eq!(with_mix.audio.mode, AudioMode::Original);
        assert_eq!(with_mix.quality, Quality::Fast);
        assert_eq!(with_mix.preset, None);
        assert_eq!(with_mix.container, Container::Mp4);
        assert!(with_mix.look.is_neutral() && with_mix.look_name.is_none());
        assert_eq!((with_mix.fade_in_ms, with_mix.fade_out_ms), (0, 0));
        assert!(!with_mix.normalize);
        assert!(with_mix.speeds.is_empty() && with_mix.overlays.is_empty());
        assert_eq!(
            EditState::new(stamp(60_000), false).audio.mode,
            AudioMode::Separate
        );
    }
}
