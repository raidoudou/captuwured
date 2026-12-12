//! Settings files: `config.toml` (general settings and the default profile
//! `[profile]`) and one `profiles\<exe>.toml` per game, all in
//! `%APPDATA%\Raidtech Clipper`.
//!
//! Every structure read refuses unknown keys, so that a typo (`fsp = 60`) is
//! reported instead of silently ignored. An invalid `config.toml` is an
//! error ([`load_config`]); an invalid game file only a warning
//! ([`profile::load_game_profiles`]).

pub mod edit;
pub mod profile;

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::CoreError;
use crate::hotkey::Hotkey;
use crate::settings::{Codec, Track};
use profile::{Bitrate, ProfileOverrides, Resolution};

/// The model written when there is no `config.toml` yet. Its values are
/// [`Config::default`].
pub const DEFAULT_CONFIG: &str = include_str!("default.toml");

/// Name of the settings folder in `%APPDATA%`.
const APP_DIR_NAME: &str = "Raidtech Clipper";

/// Where the settings files are. `dir` can be any folder (tests, a
/// `--config-dir` option); [`ConfigPaths::default_dir`] is the real one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPaths {
    pub dir: PathBuf,
}

impl ConfigPaths {
    /// `%APPDATA%\Raidtech Clipper`.
    pub fn default_dir() -> Result<Self, CoreError> {
        let appdata = std::env::var_os("APPDATA").ok_or_else(|| {
            CoreError::Io(std::io::Error::new(
                ErrorKind::NotFound,
                "APPDATA is not set",
            ))
        })?;
        Ok(ConfigPaths {
            dir: PathBuf::from(appdata).join(APP_DIR_NAME),
        })
    }

    /// `config.toml` in the settings folder.
    pub fn config_file(&self) -> PathBuf {
        self.dir.join("config.toml")
    }

    /// The `profiles` folder, one file per game.
    pub fn profiles_dir(&self) -> PathBuf {
        self.dir.join("profiles")
    }
}

/// The content of `config.toml`. A missing key takes its value from
/// [`Config::default`] (the model), except in `[profile]`, where a missing
/// key falls back to [`profile::Profile::builtin`] (same values).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Root of the clips and screenshots. `None`:
    /// [`crate::library::default_library_dir`].
    pub library_dir: Option<PathBuf>,
    /// A short sound when a clip or a screenshot is saved, or fails.
    pub feedback_sound: bool,
    pub hotkeys: HotkeyConfig,
    pub screenshots: ScreenshotConfig,
    pub detection: DetectionConfig,
    /// The default profile, inherited by every game.
    pub profile: ProfileOverrides,
    pub ui: UiConfig,
}

/// `[ui]`: how the windows look.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    pub theme: Theme,
}

/// Light or dark windows. Written `system` (follows the Windows app
/// setting), `light` or `dark`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// `[hotkeys]`: the three combinations, in the form [`Hotkey::parse`] reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct HotkeyConfig {
    pub clip: String,
    pub screenshot: String,
    pub toggle_buffer: String,
}

/// `[screenshots]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScreenshotConfig {
    /// Also copy every screenshot to the clipboard.
    pub clipboard: bool,
}

/// `[detection]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct DetectionConfig {
    /// Executables never taken for a game, on top of the built-in list.
    pub exclude: Vec<String>,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        HotkeyConfig {
            clip: "Alt+F10".into(),
            screenshot: "Alt+F1".into(),
            toggle_buffer: "Alt+F9".into(),
        }
    }
}

impl Default for Config {
    /// The values of the model ([`DEFAULT_CONFIG`]).
    fn default() -> Self {
        Config {
            library_dir: None,
            feedback_sound: true,
            hotkeys: HotkeyConfig::default(),
            screenshots: ScreenshotConfig::default(),
            detection: DetectionConfig::default(),
            profile: ProfileOverrides {
                auto_buffer: Some(true),
                buffer_seconds: Some(120),
                resolution: Some(Resolution::Native),
                fps: Some(60),
                bitrate_mbps: Some(Bitrate::Auto),
                codec: Some(Codec::Hevc),
                tracks: Some(Track::ALL.to_vec()),
                mic: Some(true),
                voice: Some(true),
                hotsampling: Some(false),
                hotsampling_factor: Some(2),
                upload_auto: None,
            },
            ui: UiConfig::default(),
        }
    }
}

impl Config {
    /// The clip, screenshot and buffer toggle hotkeys, in that order. An
    /// invalid combination, or one used twice, is a [`CoreError::Config`]
    /// that names its key.
    pub fn hotkeys(&self) -> Result<[Hotkey; 3], CoreError> {
        let named = [
            ("clip", &self.hotkeys.clip),
            ("screenshot", &self.hotkeys.screenshot),
            ("toggle_buffer", &self.hotkeys.toggle_buffer),
        ];
        let mut parsed: Vec<(&str, Hotkey)> = Vec::with_capacity(named.len());
        for (key, text) in named {
            let hotkey = Hotkey::parse(text).map_err(|e| {
                let message = match e {
                    CoreError::Hotkey(message) => message,
                    other => other.to_string(),
                };
                CoreError::Config(format!("config.toml: [hotkeys] {key}: {message}"))
            })?;
            if let Some((other, _)) = parsed.iter().find(|(_, h)| *h == hotkey) {
                return Err(CoreError::Config(format!(
                    "config.toml: [hotkeys] {key}: \"{text}\" is already the {other} hotkey"
                )));
            }
            parsed.push((key, hotkey));
        }
        Ok([parsed[0].1, parsed[1].1, parsed[2].1])
    }
}

/// `text` without the UTF-8 byte order mark some editors (Notepad) add.
pub(crate) fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// Reads `config.toml`. Missing: the model ([`DEFAULT_CONFIG`]) is written
/// (folder created) and [`Config::default`] returned. Invalid (syntax,
/// unknown key, value out of range in `[profile]`, bad hotkey): a
/// [`CoreError::Config`] with the file, and the line and column when `toml`
/// gives them.
pub fn load_config(paths: &ConfigPaths) -> Result<Config, CoreError> {
    let file = paths.config_file();
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            std::fs::create_dir_all(&paths.dir)?;
            edit::write_atomically(&file, DEFAULT_CONFIG)?;
            return Ok(Config::default());
        }
        Err(e) => return Err(CoreError::Config(format!("{}: {e}", file.display()))),
    };
    parse_config(&file, strip_bom(&text))
}

/// The settings `text` of `file` holds, checked as [`load_config`] checks
/// them.
pub(crate) fn parse_config(file: &Path, text: &str) -> Result<Config, CoreError> {
    let config: Config =
        toml::from_str(text).map_err(|e| CoreError::Config(describe_toml_error(file, text, &e)))?;
    config
        .profile
        .validate()
        .map_err(|message| CoreError::Config(format!("{}: [profile] {message}", file.display())))?;
    config.hotkeys()?;
    Ok(config)
}

/// `file: line L, column C: message` for a `toml` error in `text`.
pub(crate) fn describe_toml_error(file: &Path, text: &str, error: &toml::de::Error) -> String {
    let message = error.message().trim_end();
    match error.span() {
        Some(span) => {
            let before = text.get(..span.start).unwrap_or(text);
            let line = before.matches('\n').count() + 1;
            let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
            format!(
                "{}: line {line}, column {column}: {message}",
                file.display()
            )
        }
        None => format!("{}: {message}", file.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey::{MOD_ALT, VK_F1, VK_F10};

    fn temp_paths() -> (tempfile::TempDir, ConfigPaths) {
        let temp = tempfile::tempdir().unwrap();
        let paths = ConfigPaths {
            dir: temp.path().join("Raidtech Clipper"),
        };
        (temp, paths)
    }

    fn write_config(paths: &ConfigPaths, text: &str) {
        std::fs::create_dir_all(&paths.dir).unwrap();
        std::fs::write(paths.config_file(), text).unwrap();
    }

    fn config_error(text: &str) -> String {
        let (_temp, paths) = temp_paths();
        write_config(&paths, text);
        match load_config(&paths) {
            Err(CoreError::Config(message)) => message,
            other => panic!("expected a config error, got {other:?}"),
        }
    }

    #[test]
    fn the_model_reads_as_the_default_config() {
        let parsed: Config = toml::from_str(DEFAULT_CONFIG).unwrap();
        assert_eq!(parsed, Config::default());
        let default = Config::default();
        assert_eq!(default.library_dir, None);
        assert!(default.feedback_sound);
        assert!(!default.screenshots.clipboard);
        assert!(default.detection.exclude.is_empty());
        assert_eq!(default.ui.theme, Theme::System);
        assert!(
            DEFAULT_CONFIG
                .replace("\r\n", "\n")
                .contains("\n[ui]\ntheme = \"system\"")
        );
    }

    #[test]
    fn a_config_without_ui_follows_the_system_theme() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "feedback_sound = false\n");
        assert_eq!(load_config(&paths).unwrap().ui.theme, Theme::System);
        write_config(&paths, "[ui]\ntheme = \"dark\"\n");
        assert_eq!(load_config(&paths).unwrap().ui.theme, Theme::Dark);
    }

    #[test]
    fn an_unknown_theme_is_an_error_with_its_line_and_the_allowed_values() {
        let message = config_error("feedback_sound = true\n[ui]\ntheme = \"blue\"\n");
        assert!(message.contains("line 3"), "{message}");
        assert!(message.contains("blue"), "{message}");
        for allowed in ["system", "light", "dark"] {
            assert!(message.contains(allowed), "{message}");
        }
    }

    #[test]
    fn config_survives_a_json_round_trip() {
        let mut config = Config {
            library_dir: Some(PathBuf::from(r"D:\Clips")),
            ..Config::default()
        };
        config.ui.theme = Theme::Light;
        config.profile.resolution = Some(Resolution::Height(1440));
        config.profile.bitrate_mbps = Some(Bitrate::Mbps(80));
        config.profile.upload_auto = Some(false);
        for config in [Config::default(), config] {
            let json = serde_json::to_value(&config).unwrap();
            let back: Config = serde_json::from_value(json).unwrap();
            assert_eq!(back, config);
        }
        let json = serde_json::to_value(Config::default()).unwrap();
        assert_eq!(json["profile"]["resolution"], "native");
        assert_eq!(json["profile"]["bitrate_mbps"], "auto");
        assert_eq!(json["profile"]["codec"], "hevc");
        assert_eq!(json["profile"]["tracks"][4], "gvm");
        assert_eq!(json["ui"]["theme"], "system");
        // Unset profile keys are left out, not null.
        assert!(json["profile"].get("upload_auto").is_none(), "{json}");
        let mut config = Config::default();
        config.profile.resolution = Some(Resolution::Height(720));
        config.profile.bitrate_mbps = Some(Bitrate::Mbps(40));
        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json["profile"]["resolution"], "720p");
        assert_eq!(json["profile"]["bitrate_mbps"], 40);
    }

    #[test]
    fn paths_are_in_the_settings_folder() {
        let paths = ConfigPaths {
            dir: PathBuf::from(r"C:\cfg"),
        };
        assert_eq!(paths.config_file(), PathBuf::from(r"C:\cfg\config.toml"));
        assert_eq!(paths.profiles_dir(), PathBuf::from(r"C:\cfg\profiles"));
        let real = ConfigPaths::default_dir().unwrap();
        assert!(real.dir.ends_with("Raidtech Clipper"), "{real:?}");
    }

    #[test]
    fn an_empty_folder_gets_the_model() {
        let (_temp, paths) = temp_paths();
        assert_eq!(load_config(&paths).unwrap(), Config::default());
        let written = std::fs::read_to_string(paths.config_file()).unwrap();
        assert_eq!(written, DEFAULT_CONFIG);
        // And it reads back the same.
        assert_eq!(load_config(&paths).unwrap(), Config::default());
    }

    #[test]
    fn missing_keys_take_the_default_values() {
        let (_temp, paths) = temp_paths();
        write_config(
            &paths,
            "feedback_sound = false\nlibrary_dir = 'D:\\Clips'\n[hotkeys]\nclip = \"Ctrl+F10\"\n[profile]\nfps = 120\n",
        );
        let config = load_config(&paths).unwrap();
        assert!(!config.feedback_sound);
        assert_eq!(config.library_dir, Some(PathBuf::from(r"D:\Clips")));
        assert_eq!(config.hotkeys.clip, "Ctrl+F10");
        assert_eq!(config.hotkeys.screenshot, "Alt+F1");
        assert_eq!(config.screenshots, ScreenshotConfig::default());
        assert_eq!(
            config.profile,
            ProfileOverrides {
                fps: Some(120),
                ..ProfileOverrides::default()
            }
        );
    }

    #[test]
    fn an_unknown_key_in_config_toml_is_an_error_with_its_position() {
        let message = config_error("feedback_sound = true\n\n[profile]\nfsp = 60\n");
        assert!(message.contains("config.toml"), "{message}");
        assert!(message.contains("line 4"), "{message}");
        assert!(message.contains("column"), "{message}");
        assert!(message.contains("fsp"), "{message}");
    }

    #[test]
    fn a_syntax_error_in_config_toml_is_an_error_with_its_position() {
        let message = config_error("feedback_sound = \n");
        assert!(message.contains("line 1"), "{message}");
    }

    #[test]
    fn an_invalid_default_profile_is_an_error() {
        let message = config_error("[profile]\nfps = 0\n");
        assert!(message.contains("config.toml"), "{message}");
        assert!(message.contains("[profile]"), "{message}");
        assert!(message.contains("fps"), "{message}");
    }

    #[test]
    fn upload_auto_is_accepted_and_kept_for_later() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[profile]\nupload_auto = true\n");
        assert_eq!(load_config(&paths).unwrap().profile.upload_auto, Some(true));
    }

    #[test]
    fn default_hotkeys() {
        let [clip, screenshot, toggle] = Config::default().hotkeys().unwrap();
        assert_eq!(
            clip,
            Hotkey {
                modifiers: MOD_ALT,
                vk: VK_F10
            }
        );
        assert_eq!(
            screenshot,
            Hotkey {
                modifiers: MOD_ALT,
                vk: VK_F1
            }
        );
        assert_eq!(toggle, Hotkey::parse("Alt+F9").unwrap());
    }

    #[test]
    fn an_invalid_hotkey_is_a_config_error_that_names_its_key() {
        let mut config = Config::default();
        config.hotkeys.screenshot = "Alt+F99".into();
        match config.hotkeys() {
            Err(CoreError::Config(message)) => {
                assert!(message.contains("[hotkeys] screenshot"), "{message}");
                assert!(message.contains("F99"), "{message}");
            }
            other => panic!("{other:?}"),
        }
        let message = config_error("[hotkeys]\nclip = \"Alt+\"\n");
        assert!(message.contains("[hotkeys] clip"), "{message}");
    }

    #[test]
    fn a_hotkey_used_twice_is_a_config_error() {
        let mut config = Config::default();
        config.hotkeys.toggle_buffer = "alt+f10".into();
        match config.hotkeys() {
            Err(CoreError::Config(message)) => {
                assert!(message.contains("toggle_buffer"), "{message}");
                assert!(message.contains("clip"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }
}
