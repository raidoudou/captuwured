//! Export presets. The built-in ones (per format: the plain one, then the
//! one for Discord, under a size) always exist; the user's own come from
//! `%APPDATA%\Captuwured\presets\*.toml` ([`load_presets`],
//! [`import_preset`]).

use std::io::Write;
use std::path::{Path, PathBuf};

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
    /// Largest size of the copy, in MiB (what Windows and Discord call MB):
    /// the video gets the bitrate that fits, its size and its rate lowered
    /// when that is little. `None`: no limit.
    #[serde(default)]
    pub max_size_mb: Option<u32>,
    pub audio: PresetAudio,
    /// One of the user's (a file of the presets folder): it may be deleted.
    #[serde(default)]
    pub own: bool,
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

/// Size limit of the built-in presets for Discord, in MiB: the one of a
/// fresh configuration. The app puts the limit of its settings in its place.
pub const DISCORD_SIZE_MB: u32 = clipper_core::config::DISCORD_FREE_LIMIT_MIB;

/// The built-in presets: one per format (« Original », « Vertical ·
/// rognage », « Vertical · fond flou »), then one per format for Discord:
/// H.264, the Mix alone, under [`DISCORD_SIZE_MB`]. Their names are frozen:
/// edits keep them.
pub fn builtin_presets() -> Vec<Preset> {
    let vertical = |name: &str, format| Preset {
        name: name.into(),
        format,
        width: Some(1080),
        height: Some(1920),
        codec: PresetCodec::H264,
        video_bitrate_bps: None,
        max_duration_s: None,
        max_size_mb: None,
        audio: PresetAudio::MixOnly,
        own: false,
    };
    let discord = |preset: Preset| Preset {
        name: format!("{} · Discord", preset.name),
        codec: PresetCodec::H264,
        max_size_mb: Some(DISCORD_SIZE_MB),
        audio: PresetAudio::MixOnly,
        ..preset
    };
    let plain = vec![
        Preset {
            name: "Original".into(),
            format: FormatKind::Original,
            width: None,
            height: None,
            codec: PresetCodec::Same,
            video_bitrate_bps: None,
            max_duration_s: None,
            max_size_mb: None,
            audio: PresetAudio::AllTracks,
            own: false,
        },
        vertical("Vertical · rognage", FormatKind::VerticalCrop),
        vertical("Vertical · fond flou", FormatKind::VerticalBlur),
    ];
    let sized: Vec<Preset> = plain.iter().cloned().map(discord).collect();
    plain.into_iter().chain(sized).collect()
}

/// The built-in preset of a format: the plain one.
pub fn builtin_preset(kind: FormatKind) -> Preset {
    builtin_presets()
        .into_iter()
        .find(|preset| preset.format == kind)
        .expect("one built-in preset per format")
}

/// Width range of a vertical preset: never larger than the built-in
/// 1080 × 1920 (what every AMF encoder takes).
const MIN_VERTICAL_WIDTH: u32 = 360;
const MAX_VERTICAL_WIDTH: u32 = 1080;
const MAX_BITRATE_MBPS: u32 = 200;
/// Largest `max_size_mb` of a preset file.
const MAX_SIZE_MB: u32 = 10_000;

/// A preset file, as written (README, « Préréglages d'export »). Every field
/// but `name` and `format` may be left out: the built-in preset of the
/// format gives it. Also what the window sends to save one
/// ([`save_preset`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetFile {
    pub name: String,
    pub format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub codec: Option<String>,
    pub video_bitrate_mbps: Option<u32>,
    pub max_duration_s: Option<u32>,
    pub max_size_mb: Option<u32>,
    pub audio: Option<String>,
}

/// Why a preset file is refused; the app tells the user. The values the
/// file gave are kept as written, and TOML's own message (English) too.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PresetError {
    /// Not TOML, a field missing or unknown: TOML's message.
    #[error("invalid TOML: {0}")]
    Toml(String),
    #[error("name: the name is empty")]
    EmptyName,
    /// `format` is none of `original`, `vertical_crop`, `vertical_blur`.
    #[error("format = \"{0}\": expected original, vertical_crop or vertical_blur")]
    Format(String),
    /// `width` and `height` on a format that is not vertical.
    #[error("width and height: vertical formats only")]
    SizeNotVertical,
    #[error("width = {0}: the width must be even")]
    OddWidth(u32),
    #[error("height = {0}: the height must be even")]
    OddHeight(u32),
    #[error("width = {width}: expected {min} to {max}")]
    Width { width: u32, min: u32, max: u32 },
    /// Not 9:16.
    #[error("{width}×{height}: expected 9:16 (1080×1920, 720×1280…)")]
    NotVertical { width: u32, height: u32 },
    /// `width` without `height`, or the other way round.
    #[error("width and height go together")]
    SizeAlone,
    #[error("codec = \"{0}\": expected same, h264 or hevc")]
    Codec(String),
    #[error("video_bitrate_mbps = {mbps}: expected 1 to {max}")]
    Bitrate { mbps: u32, max: u32 },
    #[error("max_duration_s = 0: at least 1")]
    NoDuration,
    #[error("max_size_mb = {mb}: expected 1 to {max}")]
    MaxSize { mb: u32, max: u32 },
    /// `max_size_mb` with `video_bitrate_mbps`: the size gives the bitrate.
    #[error("max_size_mb and video_bitrate_mbps: one or the other")]
    SizeAndBitrate,
    /// `audio = "all"` on a vertical format: the Mix only.
    #[error("audio = \"all\": the vertical formats have the Mix only")]
    AllTracksVertical,
    #[error("audio = \"{0}\": expected mix or all")]
    Audio(String),
    /// Another preset has this name (case aside).
    #[error("the name \"{0}\" is already taken")]
    NameTaken(String),
    /// Larger than [`MAX_PRESET_BYTES`]: not read.
    #[error("file too large ({size} bytes): a preset is at most {max_kib} KiB")]
    TooLarge { size: u64, max_kib: u64 },
    /// The file (or the folder of the presets) could not be read: the
    /// system's message.
    #[error("not readable: {0}")]
    Unreadable(String),
    /// The copy of an import could not be written: the system's message.
    #[error("file not written: {0}")]
    NotWritten(String),
    /// No preset of the user has this name.
    #[error("no preset is named \"{0}\"")]
    NotFound(String),
    /// The file did not go to the recycle bin: why.
    #[error("file not deleted: {0}")]
    NotDeleted(String),
}

/// The preset of the TOML `text`, or why it is refused.
pub fn parse_preset(text: &str) -> Result<Preset, PresetError> {
    preset_of(toml::from_str(text).map_err(|e| PresetError::Toml(e.to_string()))?)
}

/// The preset `file` describes, or why it is refused.
fn preset_of(file: PresetFile) -> Result<Preset, PresetError> {
    let name = file.name.trim().to_string();
    if name.is_empty() {
        return Err(PresetError::EmptyName);
    }
    let format = match file.format.as_str() {
        "original" => FormatKind::Original,
        "vertical_crop" => FormatKind::VerticalCrop,
        "vertical_blur" => FormatKind::VerticalBlur,
        other => return Err(PresetError::Format(other.to_string())),
    };
    let builtin = builtin_preset(format);
    let (width, height) = match (file.width, file.height) {
        (None, None) => (builtin.width, builtin.height),
        (Some(_), Some(_)) if !format.is_vertical() => {
            return Err(PresetError::SizeNotVertical);
        }
        (Some(w), Some(h)) => {
            if w % 2 != 0 {
                return Err(PresetError::OddWidth(w));
            }
            if h % 2 != 0 {
                return Err(PresetError::OddHeight(h));
            }
            if !(MIN_VERTICAL_WIDTH..=MAX_VERTICAL_WIDTH).contains(&w) {
                return Err(PresetError::Width {
                    width: w,
                    min: MIN_VERTICAL_WIDTH,
                    max: MAX_VERTICAL_WIDTH,
                });
            }
            if u64::from(w) * 16 != u64::from(h) * 9 {
                return Err(PresetError::NotVertical {
                    width: w,
                    height: h,
                });
            }
            (Some(w), Some(h))
        }
        _ => return Err(PresetError::SizeAlone),
    };
    let codec = match file.codec.as_deref() {
        None => builtin.codec,
        Some("same") => PresetCodec::Same,
        Some("h264") => PresetCodec::H264,
        Some("hevc") => PresetCodec::Hevc,
        Some(other) => return Err(PresetError::Codec(other.to_string())),
    };
    let video_bitrate_bps = match file.video_bitrate_mbps {
        None => None,
        Some(mbps) if (1..=MAX_BITRATE_MBPS).contains(&mbps) => Some(u64::from(mbps) * 1_000_000),
        Some(mbps) => {
            return Err(PresetError::Bitrate {
                mbps,
                max: MAX_BITRATE_MBPS,
            });
        }
    };
    if file.max_duration_s == Some(0) {
        return Err(PresetError::NoDuration);
    }
    if let Some(mb) = file.max_size_mb {
        if !(1..=MAX_SIZE_MB).contains(&mb) {
            return Err(PresetError::MaxSize {
                mb,
                max: MAX_SIZE_MB,
            });
        }
        if video_bitrate_bps.is_some() {
            return Err(PresetError::SizeAndBitrate);
        }
    }
    let audio = match file.audio.as_deref() {
        None => builtin.audio,
        Some("mix") => PresetAudio::MixOnly,
        Some("all") if format.is_vertical() => return Err(PresetError::AllTracksVertical),
        Some("all") => PresetAudio::AllTracks,
        Some(other) => return Err(PresetError::Audio(other.to_string())),
    };
    Ok(Preset {
        name,
        format,
        width,
        height,
        codec,
        video_bitrate_bps,
        max_duration_s: file.max_duration_s,
        max_size_mb: file.max_size_mb,
        audio,
        own: true,
    })
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn taken(presets: &[Preset], name: &str) -> bool {
    presets.iter().any(|preset| same_name(&preset.name, name))
}

/// Largest preset file read: a preset is a few hundred bytes; anything
/// larger is not one (and is not read into memory).
pub const MAX_PRESET_BYTES: u64 = 64 * 1024;

/// The text of the preset file `path`, refused (its size read first) when
/// larger than [`MAX_PRESET_BYTES`].
fn read_preset_file(path: &Path) -> Result<String, PresetError> {
    let unreadable = |e: std::io::Error| PresetError::Unreadable(e.to_string());
    let size = std::fs::metadata(path).map_err(unreadable)?.len();
    if size > MAX_PRESET_BYTES {
        return Err(PresetError::TooLarge {
            size,
            max_kib: MAX_PRESET_BYTES / 1024,
        });
    }
    std::fs::read_to_string(path).map_err(unreadable)
}

/// The presets an export may use: the built-in ones, then the user's own
/// (the `*.toml` of `dir`, `%APPDATA%\Captuwured\presets`) by name.
/// A file larger than [`MAX_PRESET_BYTES`] is not read.
/// A file that cannot be read, is not a valid preset, or gives a name
/// already taken (case aside; files read in the order of their names) is
/// left out and listed with the reason; none stops the others. No folder:
/// the built-in presets alone.
pub fn load_presets(dir: &Path) -> (Vec<Preset>, Vec<(PathBuf, PresetError)>) {
    let (own, errors) = own_presets(dir);
    let mut presets = builtin_presets();
    presets.extend(own.into_iter().map(|(_, preset)| preset));
    (presets, errors)
}

/// A preset of the user, with its file.
type OwnPreset = (PathBuf, Preset);

/// The user's presets of `dir`, by name, and the files left out.
fn own_presets(dir: &Path) -> (Vec<OwnPreset>, Vec<(PathBuf, PresetError)>) {
    let builtins = builtin_presets();
    let mut errors = Vec::new();
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| is_toml(path) && path.is_file())
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            errors.push((dir.to_path_buf(), PresetError::Unreadable(e.to_string())));
            Vec::new()
        }
    };
    files.sort();
    let mut own: Vec<OwnPreset> = Vec::new();
    for path in files {
        let read = read_preset_file(&path).and_then(|text| parse_preset(&text));
        match read {
            Ok(preset)
                if taken(&builtins, &preset.name)
                    || own
                        .iter()
                        .any(|(_, other)| same_name(&other.name, &preset.name)) =>
            {
                errors.push((path, PresetError::NameTaken(preset.name)));
            }
            Ok(preset) => own.push((path, preset)),
            Err(why) => errors.push((path, why)),
        }
    }
    own.sort_by_key(|(_, preset)| preset.name.to_lowercase());
    (own, errors)
}

fn is_toml(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
}

/// « Importer un préréglage »: the preset file `file`, checked, copied into
/// `dir` under its own name, or ` (2)`, ` (3)`… when that one is taken (a
/// file there is never overwritten). Refused, without copying, when it is
/// not a valid preset (or larger than [`MAX_PRESET_BYTES`]) or when its name
/// is already taken. Returns where it
/// was copied.
pub fn import_preset(dir: &Path, file: &Path) -> Result<PathBuf, PresetError> {
    let text = read_preset_file(file)?;
    let preset = parse_preset(&text)?;
    if taken(&load_presets(dir).0, &preset.name) {
        return Err(PresetError::NameTaken(preset.name));
    }
    let stem = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.trim().is_empty())
        .unwrap_or_else(|| "preset".into());
    write_new(dir, &stem, &text)
}

/// « Save as a preset »: `file`, checked as a preset file is, written into
/// `dir` under a file name made of its name (a file there is never
/// overwritten). Refused when it is not valid or its name is already taken.
/// Returns the preset.
pub fn save_preset(dir: &Path, file: &PresetFile) -> Result<Preset, PresetError> {
    let preset = preset_of(file.clone())?;
    if taken(&load_presets(dir).0, &preset.name) {
        return Err(PresetError::NameTaken(preset.name));
    }
    let file = PresetFile {
        name: preset.name.clone(),
        ..file.clone()
    };
    let text = toml::to_string(&file).map_err(|e| PresetError::Toml(e.to_string()))?;
    write_new(
        dir,
        &clipper_core::library::sanitize_name(&preset.name),
        &text,
    )?;
    Ok(preset)
}

/// Deletes the user's preset `name` (case aside) of `dir`: its file goes to
/// the recycle bin. A built-in preset is none of them.
pub fn delete_preset(dir: &Path, name: &str) -> Result<(), PresetError> {
    let Some((path, _)) = own_presets(dir)
        .0
        .into_iter()
        .find(|(_, preset)| same_name(&preset.name, name))
    else {
        return Err(PresetError::NotFound(name.into()));
    };
    let report = clipper_library::move_to_recycle_bin(std::slice::from_ref(&path))
        .map_err(|e| PresetError::NotDeleted(e.to_string()))?;
    match report.kept.into_iter().next() {
        Some((_, why)) => Err(PresetError::NotDeleted(why)),
        None => Ok(()),
    }
}

/// Writes `text` as `<stem>.toml` in `dir`, or ` (2)`, ` (3)`… when that
/// name is taken. Returns where.
fn write_new(dir: &Path, stem: &str, text: &str) -> Result<PathBuf, PresetError> {
    let not_written = |e: std::io::Error| PresetError::NotWritten(e.to_string());
    std::fs::create_dir_all(dir).map_err(not_written)?;
    for n in 1u32.. {
        let name = if n == 1 {
            format!("{stem}.toml")
        } else {
            format!("{stem} ({n}).toml")
        };
        let target = dir.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(mut out) => {
                let written = out.write_all(text.as_bytes()).and_then(|()| out.sync_all());
                drop(out);
                return match written {
                    Ok(()) => Ok(target),
                    Err(e) => {
                        let _ = std::fs::remove_file(&target);
                        Err(not_written(e))
                    }
                };
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(not_written(e)),
        }
    }
    unreachable!("a free name is always found")
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIKTOK: &str = r#"
name = "TikTok 60 s"
format = "vertical_crop"   # original, vertical_crop, vertical_blur
width = 1080               # formats verticaux seulement
height = 1920
codec = "h264"             # same, h264, hevc
video_bitrate_mbps = 12    # absent : débit calculé
max_duration_s = 60        # absent : pas de limite (avertissement seulement)
audio = "mix"              # mix, all
"#;

    fn write(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
    }

    #[test]
    fn a_valid_file_is_read() {
        let preset = parse_preset(TIKTOK).unwrap();
        assert_eq!(
            preset,
            Preset {
                name: "TikTok 60 s".into(),
                format: FormatKind::VerticalCrop,
                width: Some(1080),
                height: Some(1920),
                codec: PresetCodec::H264,
                video_bitrate_bps: Some(12_000_000),
                max_duration_s: Some(60),
                max_size_mb: None,
                audio: PresetAudio::MixOnly,
                own: true,
            }
        );
        // A size in place of a bitrate.
        let sized =
            parse_preset("name = \"Nitro\"\nformat = \"original\"\nmax_size_mb = 500").unwrap();
        assert_eq!(
            sized,
            Preset {
                name: "Nitro".into(),
                max_size_mb: Some(500),
                own: true,
                ..builtin_preset(FormatKind::Original)
            }
        );
        // Only the name and the format are needed: the rest is the built-in
        // preset's of that format.
        let minimal = parse_preset("name = \"Mon original\"\nformat = \"original\"").unwrap();
        assert_eq!(
            minimal,
            Preset {
                name: "Mon original".into(),
                own: true,
                ..builtin_preset(FormatKind::Original)
            }
        );
        let blur = parse_preset("name = \"Flou\"\nformat = \"vertical_blur\"\nwidth = 720\nheight = 1280\ncodec = \"hevc\"").unwrap();
        assert_eq!((blur.width, blur.height), (Some(720), Some(1280)));
        assert_eq!(blur.codec, PresetCodec::Hevc);
        assert_eq!(blur.audio, PresetAudio::MixOnly);
        let all = parse_preset(
            "name = \"Tout\"\nformat = \"original\"\naudio = \"all\"\ncodec = \"same\"",
        )
        .unwrap();
        assert_eq!(all.audio, PresetAudio::AllTracks);
    }

    #[test]
    fn invalid_files_are_refused_with_the_reason() {
        let refused = |text: &str| parse_preset(text).unwrap_err();
        let vertical = |more: &str| format!("name = \"V\"\nformat = \"vertical_crop\"\n{more}");
        assert_eq!(
            refused(&vertical("width = 1081\nheight = 1920")),
            PresetError::OddWidth(1081)
        );
        assert_eq!(
            refused(&vertical("width = 1080\nheight = 1921")),
            PresetError::OddHeight(1921)
        );
        assert_eq!(
            refused("name = \"C\"\nformat = \"carré\""),
            PresetError::Format("carré".into())
        );
        assert_eq!(
            refused(&vertical("width = 1080\nheight = 1350")),
            PresetError::NotVertical {
                width: 1080,
                height: 1350
            }
        );
        assert_eq!(
            refused(&vertical("width = 2160\nheight = 3840")),
            PresetError::Width {
                width: 2160,
                min: 360,
                max: 1080
            }
        );
        assert_eq!(refused(&vertical("width = 1080")), PresetError::SizeAlone);
        assert_eq!(
            refused("name = \"O\"\nformat = \"original\"\nwidth = 1920\nheight = 1080"),
            PresetError::SizeNotVertical
        );
        assert_eq!(
            refused(&vertical("codec = \"av1\"")),
            PresetError::Codec("av1".into())
        );
        assert_eq!(
            refused(&vertical("audio = \"5.1\"")),
            PresetError::Audio("5.1".into())
        );
        assert_eq!(
            refused(&vertical("audio = \"all\"")),
            PresetError::AllTracksVertical
        );
        assert_eq!(
            refused(&vertical("video_bitrate_mbps = 0")),
            PresetError::Bitrate { mbps: 0, max: 200 }
        );
        assert_eq!(
            refused(&vertical("max_duration_s = 0")),
            PresetError::NoDuration
        );
        for mb in [0, 10_001] {
            assert_eq!(
                refused(&vertical(&format!("max_size_mb = {mb}"))),
                PresetError::MaxSize { mb, max: 10_000 }
            );
        }
        assert_eq!(
            refused(&vertical("max_size_mb = 10\nvideo_bitrate_mbps = 8")),
            PresetError::SizeAndBitrate
        );
        assert_eq!(
            refused("name = \"  \"\nformat = \"original\""),
            PresetError::EmptyName
        );
        // Not TOML, a missing field, a field unknown (a typo): TOML's own
        // message, in English.
        assert!(matches!(refused("name = "), PresetError::Toml(_)));
        assert!(matches!(
            refused("format = \"original\""),
            PresetError::Toml(_)
        ));
        assert!(matches!(
            refused(&vertical("bitrate = 12")),
            PresetError::Toml(_)
        ));
    }

    #[test]
    fn presets_are_loaded_builtin_first_then_by_name() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        write(dir, "tiktok.toml", TIKTOK);
        write(dir, "a.toml", "name = \"Archive\"\nformat = \"original\"");
        write(dir, "bad.toml", "name = \"Carré\"\nformat = \"carré\"");
        // Same name as another file (case aside), or as a built-in preset:
        // ignored, with the reason.
        write(
            dir,
            "z.toml",
            "name = \"tiktok 60 S\"\nformat = \"vertical_blur\"",
        );
        write(
            dir,
            "original.toml",
            "name = \"Original\"\nformat = \"original\"",
        );
        // Not a preset file.
        write(dir, "notes.txt", "name = \"Notes\"\nformat = \"original\"");

        let (presets, errors) = load_presets(dir);
        let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Original",
                "Vertical · rognage",
                "Vertical · fond flou",
                "Original · Discord",
                "Vertical · rognage · Discord",
                "Vertical · fond flou · Discord",
                "Archive",
                "TikTok 60 s"
            ]
        );
        let errors: Vec<(String, PresetError)> = errors
            .into_iter()
            .map(|(path, why)| (path.file_name().unwrap().to_string_lossy().into(), why))
            .collect();
        assert_eq!(
            errors,
            [
                ("bad.toml".to_string(), PresetError::Format("carré".into())),
                (
                    "original.toml".to_string(),
                    PresetError::NameTaken("Original".into())
                ),
                (
                    "z.toml".to_string(),
                    PresetError::NameTaken("tiktok 60 S".into())
                ),
            ]
        );
    }

    #[test]
    fn without_a_folder_only_the_builtin_presets() {
        let temp = tempfile::tempdir().unwrap();
        let (presets, errors) = load_presets(&temp.path().join("presets"));
        assert_eq!(presets, builtin_presets());
        assert!(errors.is_empty());
    }

    #[test]
    fn import_copies_without_overwriting() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("presets");
        let picked = temp.path().join("picked");
        std::fs::create_dir_all(&picked).unwrap();
        write(&picked, "tiktok.toml", TIKTOK);

        let first = import_preset(&dir, &picked.join("tiktok.toml")).unwrap();
        assert_eq!(first, dir.join("tiktok.toml"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), TIKTOK);

        // Another preset in a file of the same name: copied beside it.
        let shorts = "name = \"Shorts\"\nformat = \"vertical_blur\"\nmax_duration_s = 60";
        write(&picked, "tiktok.toml", shorts);
        let second = import_preset(&dir, &picked.join("tiktok.toml")).unwrap();
        assert_eq!(second, dir.join("tiktok (2).toml"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), TIKTOK);
        assert_eq!(std::fs::read_to_string(&second).unwrap(), shorts);

        // The same preset again: its name is taken, nothing is copied.
        write(&picked, "tiktok.toml", TIKTOK);
        assert_eq!(
            import_preset(&dir, &picked.join("tiktok.toml")).unwrap_err(),
            PresetError::NameTaken("TikTok 60 s".into())
        );
        // An invalid file: refused with the reason, nothing copied.
        write(&picked, "carre.toml", "name = \"C\"\nformat = \"carré\"");
        assert_eq!(
            import_preset(&dir, &picked.join("carre.toml")).unwrap_err(),
            PresetError::Format("carré".into())
        );
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(files, ["tiktok (2).toml", "tiktok.toml"]);
        let (presets, errors) = load_presets(&dir);
        assert_eq!(presets.len(), builtin_presets().len() + 2);
        assert!(errors.is_empty());
    }

    #[test]
    fn a_preset_is_saved_as_a_file_read_again() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("presets");
        let asked = PresetFile {
            name: " Montage : 8 Mbit/s ".into(),
            format: "vertical_crop".into(),
            codec: Some("hevc".into()),
            video_bitrate_mbps: Some(8),
            ..PresetFile::default()
        };
        let saved = save_preset(&dir, &asked).unwrap();
        assert_eq!(saved.name, "Montage : 8 Mbit/s");
        assert!(saved.own);
        let (presets, errors) = load_presets(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(presets.last(), Some(&saved));
        assert_eq!(presets.iter().filter(|preset| preset.own).count(), 1);

        // Its name again, in other letters; a built-in one's; an invalid one.
        let refused = |name: &str, max_size_mb| {
            let file = PresetFile {
                name: name.into(),
                max_size_mb,
                ..asked.clone()
            };
            save_preset(&dir, &file).unwrap_err()
        };
        for name in ["montage : 8 mbit/S", "original"] {
            assert_eq!(refused(name, None), PresetError::NameTaken(name.into()));
        }
        assert_eq!(refused("Autre", Some(10)), PresetError::SizeAndBitrate);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(
            delete_preset(&dir, "Original").unwrap_err(),
            PresetError::NotFound("Original".into())
        );
    }

    #[test]
    fn a_file_too_large_is_neither_loaded_nor_imported() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("presets");
        std::fs::create_dir_all(&dir).unwrap();
        // A valid preset, padded with a comment past the cap.
        let padding = "#".repeat(MAX_PRESET_BYTES as usize);
        let big = format!("name = \"Gros\"\nformat = \"original\"\n{padding}\n");
        write(&dir, "gros.toml", &big);
        // At the cap exactly: read.
        let head = "name = \"Juste\"\nformat = \"original\"\n#";
        let fits = format!(
            "{head}{}",
            "x".repeat(MAX_PRESET_BYTES as usize - head.len())
        );
        assert_eq!(fits.len() as u64, MAX_PRESET_BYTES);
        write(&dir, "juste.toml", &fits);

        let (presets, errors) = load_presets(&dir);
        assert!(presets.iter().any(|p| p.name == "Juste"));
        assert!(!presets.iter().any(|p| p.name == "Gros"));
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].0, dir.join("gros.toml"));
        let size = big.len();
        assert_eq!(
            errors[0].1,
            PresetError::TooLarge {
                size: size as u64,
                max_kib: 64
            }
        );

        let picked = temp.path().join("picked");
        std::fs::create_dir_all(&picked).unwrap();
        write(&picked, "gros.toml", &big);
        let refused = import_preset(&dir, &picked.join("gros.toml")).unwrap_err();
        assert!(matches!(refused, PresetError::TooLarge { .. }), "{refused}");
        assert!(!dir.join("gros (2).toml").exists(), "nothing copied");
    }

    #[test]
    fn one_builtin_preset_per_format_then_one_for_discord() {
        let presets = builtin_presets();
        let names: Vec<&str> = presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Original",
                "Vertical · rognage",
                "Vertical · fond flou",
                "Original · Discord",
                "Vertical · rognage · Discord",
                "Vertical · fond flou · Discord",
            ]
        );
        // The ones for Discord: the plain one of the format, in H.264, with
        // the Mix alone, under the limit of a fresh configuration.
        for (plain, discord) in presets[..3].iter().zip(&presets[3..]) {
            assert_eq!(plain.max_size_mb, None);
            assert_eq!(
                *discord,
                Preset {
                    name: discord.name.clone(),
                    codec: PresetCodec::H264,
                    audio: PresetAudio::MixOnly,
                    max_size_mb: Some(DISCORD_SIZE_MB),
                    ..plain.clone()
                }
            );
        }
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
