//! Export presets. The three built-in ones (one per format) always exist; the
//! user's own come later from `%APPDATA%\Raidtech Clipper\presets\*.toml`.

use serde::{Deserialize, Serialize};

use crate::model::FormatKind;

/// What an export produces, besides the edit itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub format: FormatKind,
    /// Output size; `None`: given by the format (the source's, or cropped).
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub codec: PresetCodec,
    /// `None`: computed from the source and the format.
    pub video_bitrate_bps: Option<u64>,
    pub max_duration_s: Option<u32>,
    pub audio: PresetAudio,
}

/// Video codec of the copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetCodec {
    /// The source's.
    Same,
    H264,
    Hevc,
}

/// Audio tracks of the copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetAudio {
    /// The Mix, then Game, Voice and Mic when present.
    AllTracks,
    /// The Mix alone.
    MixOnly,
}

/// The built-in presets, one per format: « Original », « Vertical · rognage »,
/// « Vertical · fond flou ».
pub fn builtin_presets() -> Vec<Preset> {
    let vertical = |name: &str, format| Preset {
        name: name.into(),
        format,
        width: Some(1080),
        height: Some(1920),
        codec: PresetCodec::H264,
        video_bitrate_bps: None,
        max_duration_s: None,
        audio: PresetAudio::MixOnly,
    };
    vec![
        Preset {
            name: "Original".into(),
            format: FormatKind::Original,
            width: None,
            height: None,
            codec: PresetCodec::Same,
            video_bitrate_bps: None,
            max_duration_s: None,
            audio: PresetAudio::AllTracks,
        },
        vertical("Vertical · rognage", FormatKind::VerticalCrop),
        vertical("Vertical · fond flou", FormatKind::VerticalBlur),
    ]
}

/// The built-in preset of a format.
pub fn builtin_preset(kind: FormatKind) -> Preset {
    builtin_presets()
        .into_iter()
        .find(|preset| preset.format == kind)
        .expect("one built-in preset per format")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_builtin_preset_per_format() {
        let presets = builtin_presets();
        let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["Original", "Vertical · rognage", "Vertical · fond flou"]
        );
        let original = builtin_preset(FormatKind::Original);
        assert_eq!(original.codec, PresetCodec::Same);
        assert_eq!(original.audio, PresetAudio::AllTracks);
        assert_eq!((original.width, original.height), (None, None));
        assert_eq!(original.video_bitrate_bps, None);
        for kind in [FormatKind::VerticalCrop, FormatKind::VerticalBlur] {
            let vertical = builtin_preset(kind);
            assert_eq!((vertical.width, vertical.height), (Some(1080), Some(1920)));
            assert_eq!(vertical.codec, PresetCodec::H264);
            assert_eq!(vertical.video_bitrate_bps, None);
            assert_eq!(vertical.max_duration_s, None);
            assert_eq!(vertical.audio, PresetAudio::MixOnly);
        }
    }
}
