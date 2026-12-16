//! Settings files: `config.toml` (general settings and the default profile
//! `[profile]`) and one `profiles\<exe>.toml` per game, all in
//! `%APPDATA%\Captuwured`.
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

/// Where the settings files are. `dir` can be any folder (tests, a
/// `--config-dir` option); [`ConfigPaths::default_dir`] is the real one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigPaths {
    pub dir: PathBuf,
}

impl ConfigPaths {
    /// `%APPDATA%\Captuwured`.
    pub fn default_dir() -> Result<Self, CoreError> {
        let appdata = std::env::var_os("APPDATA").ok_or_else(|| {
            CoreError::Io(std::io::Error::new(
                ErrorKind::NotFound,
                "APPDATA is not set",
            ))
        })?;
        Ok(ConfigPaths {
            dir: PathBuf::from(appdata).join(crate::app_dirs::APP_DIR_NAME),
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
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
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
    pub share: ShareConfig,
    pub ui: UiConfig,
}

/// `[share]`: where shares go and how. Never a secret: the Fireshare token
/// and password, and the `.sxcu` header values, are in the Windows
/// Credential Manager.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShareConfig {
    /// `fireshare`, `discord` or `sxcu:<name>`, when the profile sets none.
    pub default_destination: String,
    /// The Fireshare server, `http(s)://…`.
    pub fireshare_url: Option<String>,
    pub fireshare_user: Option<String>,
    /// Discord's file size limit, in MiB.
    pub discord_limit_mib: u32,
    /// Upload cap while a game runs (`upload_when = "limited"`), in MB/s.
    #[serde(serialize_with = "serialize_short_f32")]
    pub upload_limit_mbps: f32,
    /// The `.sxcu` uploaders whose "public file" warning was accepted.
    pub public_ok: Vec<String>,
}

/// Discord's free file size limit, in MiB: "The default limit is 20 MiB for
/// all users" (docs.discord.com, Reference > Uploading Files, 2026-12-13).
pub const DISCORD_FREE_LIMIT_MIB: u32 = 20;

impl Default for ShareConfig {
    fn default() -> Self {
        ShareConfig {
            default_destination: "fireshare".into(),
            fireshare_url: None,
            fireshare_user: None,
            discord_limit_mib: DISCORD_FREE_LIMIT_MIB,
            upload_limit_mbps: 5.0,
            public_ok: Vec::new(),
        }
    }
}

impl ShareConfig {
    /// Checks the values: an `http(s)://` address with a host, a Discord
    /// limit of 1 to 2048 MiB, an upload cap of 0.1 to 1000 MB/s, a
    /// destination `fireshare`, `discord` or `sxcu:<name>`. The error names
    /// the key.
    pub fn validate(&self) -> Result<(), String> {
        profile::validate_destination("default_destination", &self.default_destination)?;
        if let Some(url) = &self.fireshare_url {
            check_fireshare_url(url)?;
        }
        if !(1..=2048).contains(&self.discord_limit_mib) {
            return Err(format!(
                "discord_limit_mib = {}: expected 1 to 2048",
                self.discord_limit_mib
            ));
        }
        if !(0.1..=1000.0).contains(&self.upload_limit_mbps) {
            return Err(format!(
                "upload_limit_mbps = {}: expected 0.1 to 1000",
                self.upload_limit_mbps
            ));
        }
        Ok(())
    }
}

/// Checks the Fireshare address: `http://` or `https://`, a host, no user
/// name or password (`user:pass@`), no whitespace. The error never quotes
/// the address: at most its scheme and host, since a mistyped one may hold
/// a secret (user info, query).
fn check_fireshare_url(url: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    let scheme = ["https://", "http://"]
        .into_iter()
        .find(|scheme| lower.starts_with(scheme));
    let Some(scheme) = scheme else {
        return Err("fireshare_url: expected an http:// or https:// address".into());
    };
    let rest = &url[scheme.len()..];
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let (user_info, host_port) = match authority.rsplit_once('@') {
        Some((user_info, host_port)) => (Some(user_info), host_port),
        None => (None, authority),
    };
    let host = host_port
        .rsplit_once(':')
        .map_or(host_port, |(host, _port)| host);
    let host_shown: String = host
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']'))
        .collect();
    let shown = format!("{scheme}{host_shown}");
    if user_info.is_some() {
        return Err(format!(
            "fireshare_url ({shown}): no user name or password in the address"
        ));
    }
    if url.chars().any(char::is_whitespace) {
        return Err(format!(
            "fireshare_url ({shown}): the address contains spaces"
        ));
    }
    if host.is_empty() {
        return Err(format!("fireshare_url ({shown}): the address has no host"));
    }
    Ok(())
}

/// An `f32` written with its shortest decimal form (`5.1`, not the
/// `5.099999904632568` of its `f64` widening).
fn serialize_short_f32<S: serde::Serializer>(
    value: &f32,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let short: f64 = value.to_string().parse().unwrap_or(f64::from(*value));
    serializer.serialize_f64(short)
}

/// `[ui]`: how the windows look, and the language of the app.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    pub theme: Theme,
    /// [`LANGUAGE_SYSTEM`] (the language of Windows when the app has it,
    /// else English) or a language code (`en`, `fr`, a pack's). A code the
    /// app has no catalog for shows English: never an error.
    pub language: String,
}

/// The `language` that follows the display language of Windows.
pub const LANGUAGE_SYSTEM: &str = "system";

impl Default for UiConfig {
    fn default() -> Self {
        UiConfig {
            theme: Theme::default(),
            language: LANGUAGE_SYSTEM.into(),
        }
    }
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

/// `[hotkeys]`: the four combinations, in the form [`Hotkey::parse`] reads.
/// Read through [`HotkeyFile`]: settings written before the enlarged
/// screenshot hotkey existed get its default only when it is free.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(from = "HotkeyFile")]
pub struct HotkeyConfig {
    pub clip: String,
    /// A screenshot at the size of the screen.
    pub screenshot: String,
    /// A screenshot larger than the screen (hotsampling), at the factor of
    /// the game's profile; a normal one of the desktop. Empty: no hotkey
    /// (this one only may be left empty).
    pub hotsample_screenshot: String,
    pub toggle_buffer: String,
}

/// The default enlarged screenshot hotkey.
const DEFAULT_HOTSAMPLE_HOTKEY: &str = "Alt+F2";

/// [`HotkeyConfig`] as written: `hotsample_screenshot` may be missing.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct HotkeyFile {
    clip: String,
    screenshot: String,
    hotsample_screenshot: Option<String>,
    toggle_buffer: String,
}

impl Default for HotkeyFile {
    fn default() -> Self {
        let HotkeyConfig {
            clip,
            screenshot,
            hotsample_screenshot: _,
            toggle_buffer,
        } = HotkeyConfig::default();
        HotkeyFile {
            clip,
            screenshot,
            hotsample_screenshot: None,
            toggle_buffer,
        }
    }
}

impl From<HotkeyFile> for HotkeyConfig {
    fn from(file: HotkeyFile) -> Self {
        let hotsample_screenshot = match file.hotsample_screenshot {
            Some(text) => text,
            None => {
                let (text, warning) =
                    default_hotsample_hotkey(&file.clip, &file.screenshot, &file.toggle_buffer);
                if let Some(warning) = warning {
                    tracing::warn!("{warning}");
                }
                text
            }
        };
        HotkeyConfig {
            clip: file.clip,
            screenshot: file.screenshot,
            hotsample_screenshot,
            toggle_buffer: file.toggle_buffer,
        }
    }
}

/// The enlarged screenshot hotkey of settings that do not have one yet:
/// [`DEFAULT_HOTSAMPLE_HOTKEY`], or none (empty) when one of the other
/// hotkeys already uses it, with the warning that says so. A new key never
/// makes older settings unreadable.
pub(crate) fn default_hotsample_hotkey(
    clip: &str,
    screenshot: &str,
    toggle_buffer: &str,
) -> (String, Option<String>) {
    let default = Hotkey::parse(DEFAULT_HOTSAMPLE_HOTKEY).ok();
    let taken = [
        ("clip", clip),
        ("screenshot", screenshot),
        ("toggle_buffer", toggle_buffer),
    ]
    .into_iter()
    .find(|(_, text)| Hotkey::parse(text).ok() == default);
    match taken {
        Some((key, _)) => (
            String::new(),
            Some(format!(
                "config.toml: [hotkeys] {key} already uses {DEFAULT_HOTSAMPLE_HOTKEY}: \
                 the enlarged screenshot has no hotkey (set hotsample_screenshot to give it one)"
            )),
        ),
        None => (DEFAULT_HOTSAMPLE_HOTKEY.to_string(), None),
    }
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
            hotsample_screenshot: DEFAULT_HOTSAMPLE_HOTKEY.into(),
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
                hotsampling_factor: Some(2),
                upload_auto: None,
                upload_screenshots: None,
                share_destination: None,
                upload_when: None,
                fireshare_public: None,
                share_strip_voice: None,
            },
            share: ShareConfig::default(),
            ui: UiConfig::default(),
        }
    }
}

impl Config {
    /// The clip, screenshot, buffer toggle and enlarged screenshot hotkeys,
    /// in that order. The first three are always `Some`; the enlarged
    /// screenshot one is `None` when left empty (no hotkey). An invalid
    /// combination, or one used twice, is a [`CoreError::Config`] that names
    /// its key.
    pub fn hotkeys(&self) -> Result<[Option<Hotkey>; 4], CoreError> {
        let named = [
            ("clip", &self.hotkeys.clip),
            ("screenshot", &self.hotkeys.screenshot),
            ("toggle_buffer", &self.hotkeys.toggle_buffer),
            ("hotsample_screenshot", &self.hotkeys.hotsample_screenshot),
        ];
        let mut parsed: Vec<(&str, Hotkey)> = Vec::with_capacity(named.len());
        let mut set = [None; 4];
        for (i, (key, text)) in named.into_iter().enumerate() {
            if key == "hotsample_screenshot" && text.trim().is_empty() {
                continue;
            }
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
            set[i] = Some(hotkey);
        }
        Ok(set)
    }

    /// The hotkeys that are read but lack Ctrl, Alt or Win
    /// ([`Hotkey::needs_modifier`]), as written: older settings, or
    /// `config.toml` edited by hand. They still work; the engine warns
    /// ([`crate::hotkey::HOTKEY_ALONE`]) and the settings window refuses to
    /// save a new one.
    pub fn hotkeys_alone(&self) -> Vec<String> {
        [
            &self.hotkeys.clip,
            &self.hotkeys.screenshot,
            &self.hotkeys.toggle_buffer,
            &self.hotkeys.hotsample_screenshot,
        ]
        .into_iter()
        .filter(|text| Hotkey::parse(text).is_ok_and(|hotkey| hotkey.needs_modifier()))
        .cloned()
        .collect()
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
    config
        .share
        .validate()
        .map_err(|message| CoreError::Config(format!("{}: [share] {message}", file.display())))?;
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
            dir: temp.path().join("Captuwured"),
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
    fn the_language_follows_windows_unless_set() {
        assert_eq!(Config::default().ui.language, "system");
        assert!(
            DEFAULT_CONFIG
                .replace("\r\n", "\n")
                .contains("\nlanguage = \"system\"")
        );
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[ui]\ntheme = \"dark\"\n");
        assert_eq!(load_config(&paths).unwrap().ui.language, "system");
        // Any code is read: one without a catalog shows English.
        for code in ["fr", "en", "de"] {
            write_config(&paths, &format!("[ui]\nlanguage = \"{code}\"\n"));
            assert_eq!(load_config(&paths).unwrap().ui.language, code);
        }
        let json = serde_json::to_value(Config::default()).unwrap();
        assert_eq!(json["ui"]["language"], "system");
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
        config.profile.upload_when = Some(profile::UploadWhen::AfterGame);
        config.share.fireshare_url = Some("https://clips.example.com".into());
        config.share.upload_limit_mbps = 5.1;
        config.share.public_ok = vec!["catbox.moe".into()];
        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json["share"]["upload_limit_mbps"], 5.1);
        assert_eq!(json["profile"]["upload_when"], "after_game");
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
        assert_eq!(json["share"]["default_destination"], "fireshare");
        assert_eq!(json["share"]["upload_limit_mbps"], 5.0);
        // Unset profile keys are left out, not null.
        assert!(json["profile"].get("upload_auto").is_none(), "{json}");
        // The enlarged screenshots have their own hotkey: no profile switch.
        assert!(json["profile"].get("hotsampling").is_none(), "{json}");
        assert_eq!(json["profile"]["hotsampling_factor"], 2);
        assert_eq!(json["hotkeys"]["hotsample_screenshot"], "Alt+F2");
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
        assert!(real.dir.ends_with("Captuwured"), "{real:?}");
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
    fn upload_auto_is_read() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[profile]\nupload_auto = true\n");
        let config = load_config(&paths).unwrap();
        assert_eq!(config.profile.upload_auto, Some(true));
        assert!(profile::resolve(&config.profile, None).upload_auto);
        assert!(!profile::resolve(&Config::default().profile, None).upload_auto);
    }

    #[test]
    fn a_config_without_share_takes_the_defaults() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "feedback_sound = false\n");
        let share = load_config(&paths).unwrap().share;
        assert_eq!(share, ShareConfig::default());
        assert_eq!(share.default_destination, "fireshare");
        assert_eq!(share.fireshare_url, None);
        assert_eq!(share.fireshare_user, None);
        assert_eq!(share.discord_limit_mib, 20);
        assert_eq!(share.upload_limit_mbps, 5.0);
        assert!(share.public_ok.is_empty());
        // A whole number of Mo/s reads as well.
        write_config(&paths, "[share]\nupload_limit_mbps = 3\n");
        assert_eq!(load_config(&paths).unwrap().share.upload_limit_mbps, 3.0);
    }

    #[test]
    fn invalid_share_values_are_refused() {
        let invalid = [
            ("fireshare_url = \"fireshare.example.com\"", "fireshare_url"),
            (
                "fireshare_url = \"ftp://fireshare.example.com\"",
                "fireshare_url",
            ),
            ("fireshare_url = \"https://\"", "fireshare_url"),
            ("discord_limit_mib = 0", "discord_limit_mib"),
            ("discord_limit_mib = 2049", "discord_limit_mib"),
            ("upload_limit_mbps = 0.05", "upload_limit_mbps"),
            ("upload_limit_mbps = 1001", "upload_limit_mbps"),
            ("upload_limit_mbps = nan", "upload_limit_mbps"),
            ("default_destination = \"youtube\"", "default_destination"),
            ("default_destination = \"sxcu:\"", "default_destination"),
        ];
        for (line, key) in invalid {
            let message = config_error(&format!("[share]\n{line}\n"));
            assert!(message.contains("[share]"), "{line}: {message}");
            assert!(message.contains(key), "{line}: {message}");
        }
        for line in [
            "fireshare_url = \"https://admin:hunter2secret@clips.example.com/?k=v\"",
            "fireshare_url = \"https://hunter2secret@clips.example.com\"",
            "fireshare_url = \"https://clips.example.com/a b?hunter2secret\"",
            "fireshare_url = \" https://clips.example.com?token=hunter2secret\"",
            "fireshare_url = \"https://clips.example.com\\t?hunter2secret\"",
            "fireshare_url = \"clips.example.com?token=hunter2secret\"",
        ] {
            let message = config_error(&format!("[share]\n{line}\n"));
            assert!(message.contains("fireshare_url"), "{line}: {message}");
            assert!(!message.contains("hunter2secret"), "{line}: {message}");
            assert!(!message.contains("admin"), "{line}: {message}");
        }
        let message =
            config_error("[share]\nfireshare_url = \"https://u:p@clips.example.com:8443/x\"\n");
        assert!(message.contains("https://clips.example.com"), "{message}");
        let message = config_error("[share]\ntoken = \"x\"\n");
        assert!(
            message.contains("token") && message.contains("line 2"),
            "{message}"
        );
        let message = config_error("[profile]\nshare_destination = \"s3\"\n");
        assert!(message.contains("share_destination"), "{message}");

        let valid = [
            "fireshare_url = \"https://fireshare.example.com\"",
            "fireshare_url = \"HTTP://192.168.1.10:8080/\"",
            "discord_limit_mib = 1",
            "discord_limit_mib = 2048",
            "upload_limit_mbps = 0.1",
            "upload_limit_mbps = 1000",
            "default_destination = \"discord\"",
            "default_destination = \"sxcu:catbox.moe\"",
        ];
        for line in valid {
            let (_temp, paths) = temp_paths();
            write_config(&paths, &format!("[share]\n{line}\n"));
            assert!(load_config(&paths).is_ok(), "{line}");
        }
    }

    #[test]
    fn default_hotkeys() {
        let [clip, screenshot, toggle, hotsample] = Config::default().hotkeys().unwrap();
        assert_eq!(hotsample, Some(Hotkey::parse("Alt+F2").unwrap()));
        assert_eq!(
            clip,
            Some(Hotkey {
                modifiers: MOD_ALT,
                vk: VK_F10
            })
        );
        assert_eq!(
            screenshot,
            Some(Hotkey {
                modifiers: MOD_ALT,
                vk: VK_F1
            })
        );
        assert_eq!(toggle, Some(Hotkey::parse("Alt+F9").unwrap()));
    }

    #[test]
    fn a_default_alt_f2_taken_by_another_hotkey_is_left_out() {
        // Settings of before the enlarged screenshot: Alt+F2 already used.
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[hotkeys]\nscreenshot = \"alt+f2\"\n");
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample_screenshot, "");
        let [_, screenshot, _, hotsample] = config.hotkeys().unwrap();
        assert_eq!(screenshot, Some(Hotkey::parse("Alt+F2").unwrap()));
        assert_eq!(hotsample, None);
        // And it says so.
        let (text, warning) = default_hotsample_hotkey("Alt+F10", "alt+f2", "Alt+F9");
        assert_eq!(text, "");
        let warning = warning.unwrap();
        assert!(
            warning.contains("Alt+F2") && warning.contains("screenshot"),
            "{warning}"
        );
        assert_eq!(
            default_hotsample_hotkey("Alt+F10", "Alt+F1", "Alt+F9"),
            ("Alt+F2".to_string(), None)
        );
    }

    #[test]
    fn an_explicit_alt_f2_used_twice_is_still_an_error() {
        let message =
            config_error("[hotkeys]\nscreenshot = \"Alt+F2\"\nhotsample_screenshot = \"Alt+F2\"\n");
        assert!(message.contains("hotsample_screenshot"), "{message}");
    }

    #[test]
    fn an_empty_enlarged_screenshot_hotkey_is_no_hotkey() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[hotkeys]\nhotsample_screenshot = \"\"\n");
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample_screenshot, "");
        let set = config.hotkeys().unwrap();
        assert_eq!(set.iter().flatten().count(), 3);
        assert_eq!(set[3], None);
        assert!(config.hotkeys_alone().is_empty());
        // The other three still need a combination.
        let message = config_error("[hotkeys]\nclip = \"\"\n");
        assert!(message.contains("[hotkeys] clip"), "{message}");
        // An empty one never collides with another.
        let mut config = Config::default();
        config.hotkeys.hotsample_screenshot = " ".into();
        assert_eq!(config.hotkeys().unwrap()[3], None);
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
        // The enlarged screenshot hotkey too, against any of the others.
        let mut config = Config::default();
        config.hotkeys.hotsample_screenshot = "Alt+F1".into();
        match config.hotkeys() {
            Err(CoreError::Config(message)) => {
                assert!(message.contains("hotsample_screenshot"), "{message}");
                assert!(message.contains("screenshot hotkey"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn hotkeys_without_the_enlarged_screenshot_get_alt_f2() {
        let (_temp, paths) = temp_paths();
        write_config(
            &paths,
            "[hotkeys]\nclip = \"Ctrl+F10\"\nscreenshot = \"Alt+F1\"\ntoggle_buffer = \"Alt+F9\"\n",
        );
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample_screenshot, "Alt+F2");
        assert_eq!(config.hotkeys().unwrap().iter().flatten().count(), 4);
        assert_eq!(HotkeyConfig::default().hotsample_screenshot, "Alt+F2");
    }

    #[test]
    fn a_hotkey_without_ctrl_alt_or_win_still_loads_and_is_flagged() {
        let (_temp, paths) = temp_paths();
        write_config(
            &paths,
            "[hotkeys]\nclip = \"S\"\nscreenshot = \"Shift+S\"\ntoggle_buffer = \"F8\"\n\
             hotsample_screenshot = \"Shift+H\"\n",
        );
        let config = load_config(&paths).unwrap();
        assert!(config.hotkeys().is_ok());
        assert_eq!(config.hotkeys_alone(), ["S", "Shift+S", "Shift+H"]);
        assert!(Config::default().hotkeys_alone().is_empty());
        // Tab and Escape stay refused.
        write_config(&paths, "[hotkeys]\nclip = \"Ctrl+VK0x09\"\n");
        assert!(load_config(&paths).is_err());
    }
}
