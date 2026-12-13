//! Export presets. The three built-in ones (one per format) always exist; the
//! user's own come from `%APPDATA%\Raidtech Clipper\presets\*.toml`
//! ([`load_presets`], [`import_preset`]).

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

/// Width range of a vertical preset: never larger than the built-in
/// 1080 × 1920 (what every AMF encoder takes).
const MIN_VERTICAL_WIDTH: u32 = 360;
const MAX_VERTICAL_WIDTH: u32 = 1080;
const MAX_BITRATE_MBPS: u32 = 200;

/// A preset file, as written (README, « Préréglages d'export »). Every field
/// but `name` and `format` may be left out: the built-in preset of the
/// format gives it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PresetFile {
    name: String,
    format: String,
    width: Option<u32>,
    height: Option<u32>,
    codec: Option<String>,
    video_bitrate_mbps: Option<u32>,
    max_duration_s: Option<u32>,
    audio: Option<String>,
}

/// The preset of the TOML `text`, or why it is refused (in French, but TOML's
/// own messages).
pub fn parse_preset(text: &str) -> Result<Preset, String> {
    let file: PresetFile = toml::from_str(text).map_err(|e| format!("invalid TOML: {e}"))?;
    let name = file.name.trim().to_string();
    if name.is_empty() {
        return Err("name : le nom est vide".into());
    }
    let format = match file.format.as_str() {
        "original" => FormatKind::Original,
        "vertical_crop" => FormatKind::VerticalCrop,
        "vertical_blur" => FormatKind::VerticalBlur,
        other => {
            return Err(format!(
                "format = \"{other}\" : choisissez original, vertical_crop ou vertical_blur"
            ));
        }
    };
    let builtin = builtin_preset(format);
    let (width, height) = match (file.width, file.height) {
        (None, None) => (builtin.width, builtin.height),
        (Some(_), Some(_)) if !format.is_vertical() => {
            return Err("width et height : formats verticaux seulement".into());
        }
        (Some(w), Some(h)) => {
            if w % 2 != 0 {
                return Err(format!("width = {w} : la largeur doit être paire"));
            }
            if h % 2 != 0 {
                return Err(format!("height = {h} : la hauteur doit être paire"));
            }
            if !(MIN_VERTICAL_WIDTH..=MAX_VERTICAL_WIDTH).contains(&w) {
                return Err(format!(
                    "width = {w} : entre {MIN_VERTICAL_WIDTH} et {MAX_VERTICAL_WIDTH}"
                ));
            }
            if u64::from(w) * 16 != u64::from(h) * 9 {
                return Err(format!("{w}×{h} : il faut du 9:16 (1080×1920, 720×1280…)"));
            }
            (Some(w), Some(h))
        }
        _ => return Err("width et height vont ensemble".into()),
    };
    let codec = match file.codec.as_deref() {
        None => builtin.codec,
        Some("same") => PresetCodec::Same,
        Some("h264") => PresetCodec::H264,
        Some("hevc") => PresetCodec::Hevc,
        Some(other) => {
            return Err(format!(
                "codec = \"{other}\" : choisissez same, h264 ou hevc"
            ));
        }
    };
    let video_bitrate_bps = match file.video_bitrate_mbps {
        None => None,
        Some(mbps) if (1..=MAX_BITRATE_MBPS).contains(&mbps) => Some(u64::from(mbps) * 1_000_000),
        Some(mbps) => {
            return Err(format!(
                "video_bitrate_mbps = {mbps} : entre 1 et {MAX_BITRATE_MBPS}"
            ));
        }
    };
    if file.max_duration_s == Some(0) {
        return Err("max_duration_s = 0 : au moins 1".into());
    }
    let audio = match file.audio.as_deref() {
        None => builtin.audio,
        Some("mix") => PresetAudio::MixOnly,
        Some("all") if format.is_vertical() => {
            return Err("audio = \"all\" : les formats verticaux n'ont que le Mix".into());
        }
        Some("all") => PresetAudio::AllTracks,
        Some(other) => return Err(format!("audio = \"{other}\" : choisissez mix ou all")),
    };
    Ok(Preset {
        name,
        format,
        width,
        height,
        codec,
        video_bitrate_bps,
        max_duration_s: file.max_duration_s,
        audio,
    })
}

fn taken(presets: &[Preset], name: &str) -> bool {
    presets
        .iter()
        .any(|preset| preset.name.to_lowercase() == name.to_lowercase())
}

fn name_taken(name: &str) -> String {
    format!("le nom « {name} » est déjà pris")
}

/// Largest preset file read: a preset is a few hundred bytes; anything
/// larger is not one (and is not read into memory).
pub const MAX_PRESET_BYTES: u64 = 64 * 1024;

/// The text of the preset file `path`, refused (its size read first) when
/// larger than [`MAX_PRESET_BYTES`].
fn read_preset_file(path: &Path) -> Result<String, String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("file not readable: {e}"))?
        .len();
    if size > MAX_PRESET_BYTES {
        return Err(format!(
            "fichier trop gros ({size} octets) : un préréglage fait au plus {} Kio",
            MAX_PRESET_BYTES / 1024
        ));
    }
    std::fs::read_to_string(path).map_err(|e| format!("file not readable: {e}"))
}

/// The presets an export may use: the built-in ones, then the user's own
/// (the `*.toml` of `dir`, `%APPDATA%\Raidtech Clipper\presets`) by name.
/// A file larger than [`MAX_PRESET_BYTES`] is not read.
/// A file that cannot be read, is not a valid preset, or gives a name
/// already taken (case aside; files read in the order of their names) is
/// left out and listed with the reason; none stops the others. No folder:
/// the built-in presets alone.
pub fn load_presets(dir: &Path) -> (Vec<Preset>, Vec<(PathBuf, String)>) {
    let mut presets = builtin_presets();
    let mut errors = Vec::new();
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| is_toml(path) && path.is_file())
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            errors.push((dir.to_path_buf(), format!("folder not readable: {e}")));
            Vec::new()
        }
    };
    files.sort();
    let mut own = Vec::new();
    for path in files {
        let read = read_preset_file(&path).and_then(|text| parse_preset(&text));
        match read {
            Ok(preset) if taken(&presets, &preset.name) || taken(&own, &preset.name) => {
                errors.push((path, name_taken(&preset.name)));
            }
            Ok(preset) => own.push(preset),
            Err(why) => errors.push((path, why)),
        }
    }
    own.sort_by_key(|preset| preset.name.to_lowercase());
    presets.extend(own);
    (presets, errors)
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
pub fn import_preset(dir: &Path, file: &Path) -> Result<PathBuf, String> {
    let text = read_preset_file(file)?;
    let preset = parse_preset(&text)?;
    if taken(&load_presets(dir).0, &preset.name) {
        return Err(name_taken(&preset.name));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("folder not created: {e}"))?;
    let stem = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .filter(|stem| !stem.trim().is_empty())
        .unwrap_or_else(|| "préréglage".into());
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
                        Err(format!("file not written: {e}"))
                    }
                };
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("file not written: {e}")),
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
                audio: PresetAudio::MixOnly,
            }
        );
        // Only the name and the format are needed: the rest is the built-in
        // preset's of that format.
        let minimal = parse_preset("name = \"Mon original\"\nformat = \"original\"").unwrap();
        assert_eq!(
            minimal,
            Preset {
                name: "Mon original".into(),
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
            "width = 1081 : la largeur doit être paire"
        );
        assert_eq!(
            refused(&vertical("width = 1080\nheight = 1921")),
            "height = 1921 : la hauteur doit être paire"
        );
        assert_eq!(
            refused("name = \"C\"\nformat = \"carré\""),
            "format = \"carré\" : choisissez original, vertical_crop ou vertical_blur"
        );
        assert_eq!(
            refused(&vertical("width = 1080\nheight = 1350")),
            "1080×1350 : il faut du 9:16 (1080×1920, 720×1280…)"
        );
        assert_eq!(
            refused(&vertical("width = 2160\nheight = 3840")),
            "width = 2160 : entre 360 et 1080"
        );
        assert_eq!(
            refused(&vertical("width = 1080")),
            "width et height vont ensemble"
        );
        assert_eq!(
            refused("name = \"O\"\nformat = \"original\"\nwidth = 1920\nheight = 1080"),
            "width et height : formats verticaux seulement"
        );
        assert_eq!(
            refused(&vertical("codec = \"av1\"")),
            "codec = \"av1\" : choisissez same, h264 ou hevc"
        );
        assert_eq!(
            refused(&vertical("audio = \"5.1\"")),
            "audio = \"5.1\" : choisissez mix ou all"
        );
        assert_eq!(
            refused(&vertical("audio = \"all\"")),
            "audio = \"all\" : les formats verticaux n'ont que le Mix"
        );
        assert_eq!(
            refused(&vertical("video_bitrate_mbps = 0")),
            "video_bitrate_mbps = 0 : entre 1 et 200"
        );
        assert_eq!(
            refused(&vertical("max_duration_s = 0")),
            "max_duration_s = 0 : au moins 1"
        );
        assert_eq!(
            refused("name = \"  \"\nformat = \"original\""),
            "name : le nom est vide"
        );
        // Not TOML, a missing field, a field unknown (a typo): TOML's own
        // message, in English.
        assert!(refused("name = ").starts_with("invalid TOML: "));
        assert!(refused("format = \"original\"").starts_with("invalid TOML: "));
        assert!(refused(&vertical("bitrate = 12")).starts_with("invalid TOML: "));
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
                "Archive",
                "TikTok 60 s"
            ]
        );
        let errors: Vec<(String, String)> = errors
            .into_iter()
            .map(|(path, why)| (path.file_name().unwrap().to_string_lossy().into(), why))
            .collect();
        assert_eq!(
            errors,
            [
                (
                    "bad.toml".to_string(),
                    "format = \"carré\" : choisissez original, vertical_crop ou vertical_blur"
                        .to_string()
                ),
                (
                    "original.toml".to_string(),
                    "le nom « Original » est déjà pris".to_string()
                ),
                (
                    "z.toml".to_string(),
                    "le nom « tiktok 60 S » est déjà pris".to_string()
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
            "le nom « TikTok 60 s » est déjà pris"
        );
        // An invalid file: refused with the reason, nothing copied.
        write(&picked, "carre.toml", "name = \"C\"\nformat = \"carré\"");
        assert_eq!(
            import_preset(&dir, &picked.join("carre.toml")).unwrap_err(),
            "format = \"carré\" : choisissez original, vertical_crop ou vertical_blur"
        );
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(files, ["tiktok (2).toml", "tiktok.toml"]);
        let (presets, errors) = load_presets(&dir);
        assert_eq!(presets.len(), 5);
        assert!(errors.is_empty());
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
            format!("fichier trop gros ({size} octets) : un préréglage fait au plus 64 Kio")
        );

        let picked = temp.path().join("picked");
        std::fs::create_dir_all(&picked).unwrap();
        write(&picked, "gros.toml", &big);
        let refused = import_preset(&dir, &picked.join("gros.toml")).unwrap_err();
        assert!(refused.starts_with("fichier trop gros"), "{refused}");
        assert!(!dir.join("gros (2).toml").exists(), "nothing copied");
    }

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
