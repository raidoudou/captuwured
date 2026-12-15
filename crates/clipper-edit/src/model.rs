//! The edit model: what the user changed on one clip, saved per clip and sent
//! between the front and the core as JSON (`snake_case` names, `version: 1`).
//!
//! Cuts are cut points: the clip from `start_ms` to `end_ms` is split at every
//! point of `splits_ms`, and each piece is named by its start (`start_ms` or a
//! point); `removed_ms` lists the starts of the pieces taken out.

use serde::{Deserialize, Serialize};

use crate::EditError;

/// Current version of the JSON of [`EditState`].
pub const EDIT_STATE_VERSION: u32 = 1;

/// The fewest milliseconds an edit must keep.
pub const MIN_KEPT_MS: u64 = 100;

const TOO_SHORT: &str = "Il faut garder au moins 100 ms du clip";
const SOURCE_CHANGED: &str = "Le clip a changé depuis la dernière édition : les coupes au-delà de sa durée ont été ramenées.";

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
    /// [`MIN_KEPT_MS`] kept). The crop is only checked for an empty size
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
            return Err(EditError::Invalid(TOO_SHORT.into()));
        }
        Ok(self)
    }

    /// The state moved onto a new version of its file: what lies beyond the
    /// new duration is brought back or dropped. The message says so, only if
    /// something moved.
    pub fn fit(mut self, stamp: SourceStamp) -> (EditState, Option<String>) {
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
        (self, moved.then(|| SOURCE_CHANGED.to_string()))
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

    fn invalid_message(result: Result<EditState, EditError>) -> String {
        match result {
            Err(EditError::Invalid(message)) => message,
            other => panic!("expected Invalid, got {other:?}"),
        }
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
        assert_eq!(
            invalid_message(state_all_removed().validate()),
            "Il faut garder au moins 100 ms du clip"
        );
        let short = state(10_000, 1_000, 10_000, &[1_099], &[1_099]);
        assert_eq!(short.kept_ms(), 99);
        assert_eq!(
            invalid_message(short.validate()),
            "Il faut garder au moins 100 ms du clip"
        );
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
        let (fitted, warning) = state.clone().fit(stamp(90_000));
        assert_eq!(fitted.source.duration_ms, 90_000);
        assert_eq!(fitted.end_ms, 90_000);
        assert_eq!(fitted.splits_ms, vec![48_000, 65_000]);
        assert_eq!(fitted.removed_ms, vec![48_000]);
        assert_eq!(
            warning.as_deref(),
            Some(
                "Le clip a changé depuis la dernière édition : les coupes au-delà de sa durée ont été ramenées."
            )
        );
        let (same, warning) = state.clone().fit(stamp(120_000));
        assert_eq!(same, state);
        assert_eq!(warning, None);
        // A new file of the same length or longer: nothing moves, no warning.
        let longer = SourceStamp {
            bytes: 1,
            ..stamp(150_000)
        };
        let (moved, warning) = state.clone().fit(longer);
        assert_eq!(moved.source, longer);
        assert_eq!(moved.end_ms, 120_000);
        assert_eq!(warning, None);
        // A start beyond the new end goes back to the start of the clip.
        let (fitted, warning) = state.fit(stamp(10_000));
        assert_eq!((fitted.start_ms, fitted.end_ms), (0, 10_000));
        assert!(fitted.splits_ms.is_empty() && fitted.removed_ms.is_empty());
        assert!(warning.is_some());
    }

    /// The complete state of `edit-state.json`.
    fn fixture_state() -> EditState {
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
        vec![
            ("edit-state", serde_json::to_value(fixture_state()).unwrap()),
            ("kept-ranges", serde_json::Value::Array(kept)),
        ]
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
        assert_eq!(
            EditState::new(stamp(60_000), false).audio.mode,
            AudioMode::Separate
        );
    }
}
