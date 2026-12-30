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
use crate::audio::devices::AudioDevice;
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
/// key falls back to [`profile::Profile::builtin`] (same values). Read
/// through [`ConfigFile`], which carries older settings over.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(from = "ConfigFile")]
pub struct Config {
    /// Root of the clips and screenshots. `None`:
    /// [`crate::library::default_library_dir`].
    pub library_dir: Option<PathBuf>,
    /// A short sound when a clip or a screenshot is saved, or fails.
    pub feedback_sound: bool,
    pub hotkeys: HotkeyConfig,
    pub screenshots: ScreenshotConfig,
    pub detection: DetectionConfig,
    pub audio: AudioConfig,
    /// The default profile, inherited by every game.
    pub profile: ProfileOverrides,
    pub share: ShareConfig,
    pub ui: UiConfig,
    pub sessions: SessionsConfig,
    pub cleaning: CleaningConfig,
    pub remote: RemoteConfig,
    pub addons: AddonsConfig,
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
    /// The name of the YouTube channel connected, once a video was sent.
    pub youtube_channel: Option<String>,
    /// Who could see the last video sent to YouTube; `None`: unlisted.
    pub youtube_visibility: Option<KeptVisibility>,
}

/// A visibility on YouTube that is proposed again. Public is not one:
/// publishing is always a choice of the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeptVisibility {
    Unlisted,
    Private,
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
            youtube_channel: None,
            youtube_visibility: None,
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
    /// The style (skin) of the windows: Windows 11, built in, or a style
    /// add-on.
    pub style: Style,
    /// [`LANGUAGE_SYSTEM`] (the language of Windows when the app has it,
    /// else English) or a language code (`en`, `fr`, a pack's). A code the
    /// app has no catalog for shows English: never an error.
    pub language: String,
    /// The app is called CaptuuuRed wherever it shows its name.
    pub anti_uwu: bool,
    /// The welcome screens were seen (or skipped). The model says `false`:
    /// a new install shows them; a file without the key (written by 0.1.x)
    /// is that of someone who knows the app already.
    #[serde(default = "already_onboarded")]
    pub onboarded: bool,
}

/// `onboarded` of a file that leaves it out.
fn already_onboarded() -> bool {
    true
}

/// The `language` that follows the display language of Windows.
pub const LANGUAGE_SYSTEM: &str = "system";

impl Default for UiConfig {
    fn default() -> Self {
        UiConfig {
            theme: Theme::default(),
            style: Style::default(),
            language: LANGUAGE_SYSTEM.into(),
            anti_uwu: false,
            onboarded: false,
        }
    }
}

/// The theme of the windows, one of the four the app ships: the look of
/// Windows 11 (`system-light`, `system-dark`) or the colours of the app
/// (`captuwured-light`, `captuwured-dark`). `auto`, the model's value, is
/// « not chosen yet »: at its first launch the app replaces it once with
/// the Captuwured theme matching the mode of Windows ([`settle_theme`]);
/// it does not follow Windows afterwards.
///
/// The values of older settings are read: `system` as `auto`, `light` and
/// `dark` as the Windows 11 themes.
///
/// An installed theme add-on is `addon:<id>:light` or `addon:<id>:dark`
/// ([`Theme::Addon`]); whether it is still installed is checked at start
/// ([`settle_addon_theme`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Auto,
    SystemLight,
    SystemDark,
    CaptuwuredLight,
    CaptuwuredDark,
    Addon {
        id: String,
        dark: bool,
    },
}

/// An add-on id as `clipper-addons` checks it: lower-case letters, digits
/// and `-`, 3 to 48 characters, not at an end.
fn addon_id_ok(id: &str) -> bool {
    (3..=48).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

impl Theme {
    /// The theme of a first launch: Captuwured, light or dark as Windows.
    pub fn first_launch(windows_dark: bool) -> Theme {
        if windows_dark {
            Theme::CaptuwuredDark
        } else {
            Theme::CaptuwuredLight
        }
    }

    /// Whether the theme shown is dark (`auto`: the first launch one).
    pub fn is_dark(&self, windows_dark: bool) -> bool {
        match self {
            Theme::Auto => windows_dark,
            Theme::SystemLight | Theme::CaptuwuredLight => false,
            Theme::SystemDark | Theme::CaptuwuredDark => true,
            Theme::Addon { dark, .. } => *dark,
        }
    }

    /// The built-in theme whose icons (tray, taskbar, shortcuts) go with
    /// this one: an add-on theme takes the mono mark of its mode.
    pub fn icon_theme(&self, windows_dark: bool) -> Theme {
        match self {
            Theme::Auto => Theme::first_launch(windows_dark),
            Theme::Addon { dark: true, .. } => Theme::SystemDark,
            Theme::Addon { dark: false, .. } => Theme::SystemLight,
            builtin => builtin.clone(),
        }
    }

    /// As written in `config.toml`.
    pub fn as_setting(&self) -> String {
        match self {
            Theme::Auto => "auto".into(),
            Theme::SystemLight => "system-light".into(),
            Theme::SystemDark => "system-dark".into(),
            Theme::CaptuwuredLight => "captuwured-light".into(),
            Theme::CaptuwuredDark => "captuwured-dark".into(),
            Theme::Addon { id, dark } => {
                format!("addon:{id}:{}", if *dark { "dark" } else { "light" })
            }
        }
    }

    /// Reads a setting (with the names of older settings).
    pub fn from_setting(text: &str) -> Option<Theme> {
        Some(match text {
            "auto" | "system" => Theme::Auto,
            "system-light" | "light" => Theme::SystemLight,
            "system-dark" | "dark" => Theme::SystemDark,
            "captuwured-light" => Theme::CaptuwuredLight,
            "captuwured-dark" => Theme::CaptuwuredDark,
            other => {
                let rest = other.strip_prefix("addon:")?;
                let (id, mode) = rest.rsplit_once(':')?;
                let dark = match mode {
                    "light" => false,
                    "dark" => true,
                    _ => return None,
                };
                if !addon_id_ok(id) {
                    return None;
                }
                Theme::Addon { id: id.to_owned(), dark }
            }
        })
    }
}

impl Serialize for Theme {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.as_setting())
    }
}

impl<'de> Deserialize<'de> for Theme {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Theme::from_setting(&text).ok_or_else(|| {
            serde::de::Error::custom(format!(
                "unknown theme \"{text}\" (system-light, system-dark, captuwured-light, \
                 captuwured-dark, auto, or addon:<id>:light|dark)"
            ))
        })
    }
}

/// The style of the windows: `windows11` (built in, the default) or a style
/// add-on, `addon:<id>`. Any other text reads as `windows11`: a style can
/// never keep the settings from loading.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Windows11,
    Addon { id: String },
}

impl Style {
    /// As written in `config.toml`.
    pub fn as_setting(&self) -> String {
        match self {
            Style::Windows11 => "windows11".into(),
            Style::Addon { id } => format!("addon:{id}"),
        }
    }

    /// Reads a setting; anything unknown is Windows 11.
    pub fn from_setting(text: &str) -> Style {
        match text.strip_prefix("addon:") {
            Some(id) if addon_id_ok(id) => Style::Addon { id: id.to_owned() },
            _ => Style::Windows11,
        }
    }
}

impl Serialize for Style {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.as_setting())
    }
}

impl<'de> Deserialize<'de> for Style {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Style::from_setting(&String::deserialize(d)?))
    }
}

/// `config` with its style still usable: a style add-on that `installed`
/// no longer knows (`None`), or made for another contract than `contract`,
/// becomes Windows 11, written to `config.toml`; its id is returned for the
/// notice. Anything else is returned as it is, nothing written.
pub fn settle_addon_style(
    paths: &ConfigPaths,
    config: Config,
    installed: &dyn Fn(&str) -> Option<u32>,
    contract: u32,
) -> Result<(Config, Option<String>), CoreError> {
    let Style::Addon { id } = &config.ui.style else {
        return Ok((config, None));
    };
    if installed(id) == Some(contract) {
        return Ok((config, None));
    }
    let dropped = id.clone();
    let mut chosen = config;
    chosen.ui.style = Style::Windows11;
    edit::save_config(paths, &chosen)?;
    Ok((chosen, Some(dropped)))
}

/// `[sessions]`: the evenings of play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SessionsConfig {
    /// Record when games run (in the library index, never sent anywhere).
    pub play_time: bool,
    /// Announce the session a little after the game, when it holds media.
    pub notify: bool,
    /// How its timeline is drawn, and what is made of it to share.
    pub look: SessionLook,
    /// Whether the video of a session has the sound of its clips.
    pub recap_sound: bool,
}

/// How a session is told (`app/src/sessions/looks`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionLook {
    #[default]
    Film,
    Skyline,
    Polaroids,
}

impl Default for SessionsConfig {
    fn default() -> Self {
        SessionsConfig { play_time: true, notify: true, look: SessionLook::Film, recap_sound: true }
    }
}

/// `[cleaning]`: what the cleaning assistant proposes to remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct CleaningConfig {
    /// The same file twice, clips of the same moment, screenshots alike.
    pub duplicates: bool,
    /// Tiny, very short, or without a picture.
    pub poor: bool,
    /// Taken more than this many months ago; 0: age does not count.
    pub old_months: u32,
    /// This many MB (10^6 bytes) or more; 0: size does not count.
    pub large_mb: u32,
}

impl Default for CleaningConfig {
    fn default() -> Self {
        CleaningConfig { duplicates: true, poor: true, old_months: 12, large_mb: 500 }
    }
}

/// `[remote]`: the link of the other devices of this PC (the Captuwured
/// Edge of a Xeneon).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RemoteConfig {
    /// They may ask for clips and screenshots, and see the latest captures.
    pub enabled: bool,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        RemoteConfig { enabled: true }
    }
}

/// `[audio]`: the audio devices chosen, by the endpoint ID Windows gives
/// them. None: the default ones of Windows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioConfig {
    /// The microphone recorded.
    pub input: Option<String>,
    /// Its name when it was chosen, shown while it is not plugged in.
    pub input_name: Option<String>,
    /// Where the app plays the sound of the clips. The recordings do not
    /// depend on it: they hear every output.
    pub output: Option<String>,
    /// As `input_name`.
    pub output_name: Option<String>,
}

impl AudioConfig {
    /// The microphone chosen; its ID stands for a name that is not there.
    pub fn input_device(&self) -> Option<AudioDevice> {
        let id = self.input.clone().filter(|id| !id.is_empty())?;
        Some(AudioDevice {
            name: self.input_name.clone().unwrap_or_else(|| id.clone()),
            id,
        })
    }
}

/// `[addons]`: the store of add-ons.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AddonsConfig {
    /// Look for updates of the installed add-ons, once a day at most, at
    /// start. Off: the app only goes online when the store is opened.
    pub check_updates: bool,
    /// A folder holding a catalogue, read instead of the online one (tests
    /// of the store before it is published). Not shown in the settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalogue: Option<PathBuf>,
    /// The local date (`YYYY-MM-DD`) of the last update check.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_check: Option<String>,
}

impl Default for AddonsConfig {
    fn default() -> Self {
        AddonsConfig { check_updates: true, catalogue: None, last_check: None }
    }
}

/// `config` with its theme still installed: an add-on theme whose add-on
/// `installed` no longer knows becomes the theme of a first launch, written
/// to `config.toml`; the `bool` says so. Anything else is returned as it is.
pub fn settle_addon_theme(
    paths: &ConfigPaths,
    config: Config,
    installed: &dyn Fn(&str) -> bool,
    windows_dark: bool,
) -> Result<(Config, bool), CoreError> {
    let Theme::Addon { id, .. } = &config.ui.theme else {
        return Ok((config, false));
    };
    if installed(id) {
        return Ok((config, false));
    }
    let mut chosen = config;
    chosen.ui.theme = Theme::first_launch(windows_dark);
    edit::save_config(paths, &chosen)?;
    Ok((chosen, true))
}

/// `config` with its theme chosen: when it is [`Theme::Auto`], the one of
/// [`Theme::first_launch`], written to `config.toml` so that it stays.
/// Anything else is returned as it is, nothing written. Refused (and
/// nothing written) as [`edit::save_config`] refuses.
pub fn settle_theme(
    paths: &ConfigPaths,
    config: Config,
    windows_dark: bool,
) -> Result<Config, CoreError> {
    if config.ui.theme != Theme::Auto {
        return Ok(config);
    }
    let mut chosen = config;
    chosen.ui.theme = Theme::first_launch(windows_dark);
    edit::save_config(paths, &chosen)?;
    Ok(chosen)
}

/// `[hotkeys]`: the six combinations, in the form [`Hotkey::parse`] reads.
/// Inside a [`Config`], read through [`HotkeyFile`]: older settings (one
/// enlarged screenshot hotkey, or none) are carried over
/// ([`HotkeyFile::resolve`]).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct HotkeyConfig {
    pub clip: String,
    /// A screenshot at the size of the screen.
    pub screenshot: String,
    pub toggle_buffer: String,
    /// A screenshot twice as large as the screen (hotsampling); a normal one
    /// of the desktop. Empty: no hotkey (the three enlarged ones only may be
    /// left empty).
    pub hotsample_x2: String,
    /// Three times as large.
    pub hotsample_x3: String,
    /// Four times as large.
    pub hotsample_x4: String,
}

/// The enlarged screenshot hotkeys: key, factor and default combination.
/// Alt+F4 is skipped: held as a global hotkey, it would no longer close
/// windows anywhere.
pub const HOTSAMPLE_KEYS: [(&str, u32, &str); 3] = [
    ("hotsample_x2", 2, "Alt+F2"),
    ("hotsample_x3", 3, "Alt+F3"),
    ("hotsample_x4", 4, "Alt+F5"),
];

impl HotkeyConfig {
    /// The enlarged screenshot hotkeys, ×2, ×3 then ×4, as written.
    pub fn hotsample(&self) -> [&String; 3] {
        [&self.hotsample_x2, &self.hotsample_x3, &self.hotsample_x4]
    }

    /// The six hotkeys with their key, in [`Config::hotkeys`] order.
    fn named(&self) -> [(&'static str, &String); 6] {
        [
            ("clip", &self.clip),
            ("screenshot", &self.screenshot),
            ("toggle_buffer", &self.toggle_buffer),
            (HOTSAMPLE_KEYS[0].0, &self.hotsample_x2),
            (HOTSAMPLE_KEYS[1].0, &self.hotsample_x3),
            (HOTSAMPLE_KEYS[2].0, &self.hotsample_x4),
        ]
    }
}

/// [`HotkeyConfig`] as written in `config.toml`: the enlarged screenshot
/// hotkeys may be missing, and older settings hold `hotsample_screenshot`
/// (one hotkey, at the factor of the profile) instead.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct HotkeyFile {
    clip: String,
    screenshot: String,
    toggle_buffer: String,
    hotsample_x2: Option<String>,
    hotsample_x3: Option<String>,
    hotsample_x4: Option<String>,
    /// No longer a setting: carried over to the key of its factor.
    hotsample_screenshot: Option<String>,
}

impl Default for HotkeyFile {
    fn default() -> Self {
        let HotkeyConfig {
            clip,
            screenshot,
            toggle_buffer,
            ..
        } = HotkeyConfig::default();
        HotkeyFile {
            clip,
            screenshot,
            toggle_buffer,
            hotsample_x2: None,
            hotsample_x3: None,
            hotsample_x4: None,
            hotsample_screenshot: None,
        }
    }
}

impl HotkeyFile {
    /// The hotkeys these settings hold, with the warnings of what was carried
    /// over. `old_factor` is the `hotsampling_factor` of older settings'
    /// `[profile]` (2 when missing or out of range): an old
    /// `hotsample_screenshot` becomes the hotkey of that factor, unless that
    /// one is set too. Each enlarged screenshot hotkey still missing gets its
    /// default when no other hotkey uses that combination, else none
    /// (empty), with a warning that says so. Older settings are never
    /// refused for it.
    fn resolve(self, old_factor: Option<u32>) -> (HotkeyConfig, Vec<String>) {
        let mut slots = [self.hotsample_x2, self.hotsample_x3, self.hotsample_x4];
        if let Some(old) = self.hotsample_screenshot {
            let factor = old_factor.filter(|f| (2..=4).contains(f)).unwrap_or(2);
            let slot = &mut slots[factor as usize - 2];
            if slot.is_none() {
                *slot = Some(old);
            }
        }
        let mut warnings = Vec::new();
        for i in 0..slots.len() {
            if slots[i].is_some() {
                continue;
            }
            let (key, _, default) = HOTSAMPLE_KEYS[i];
            let wanted = Hotkey::parse(default).ok();
            let others = [
                ("clip", Some(&self.clip)),
                ("screenshot", Some(&self.screenshot)),
                ("toggle_buffer", Some(&self.toggle_buffer)),
                (HOTSAMPLE_KEYS[0].0, slots[0].as_ref()),
                (HOTSAMPLE_KEYS[1].0, slots[1].as_ref()),
                (HOTSAMPLE_KEYS[2].0, slots[2].as_ref()),
            ];
            let taken = others.into_iter().find_map(|(other, text)| {
                text.filter(|text| Hotkey::parse(text).ok() == wanted)
                    .map(|_| other)
            });
            slots[i] = Some(match taken {
                Some(other) => {
                    warnings.push(format!(
                        "config.toml: [hotkeys] {other} already uses {default}: \
                         {key} has no hotkey (set it to give it one)"
                    ));
                    String::new()
                }
                None => default.to_string(),
            });
        }
        let [x2, x3, x4] = slots.map(Option::unwrap_or_default);
        let hotkeys = HotkeyConfig {
            clip: self.clip,
            screenshot: self.screenshot,
            toggle_buffer: self.toggle_buffer,
            hotsample_x2: x2,
            hotsample_x3: x3,
            hotsample_x4: x4,
        };
        (hotkeys, warnings)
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
            toggle_buffer: "Alt+F9".into(),
            hotsample_x2: HOTSAMPLE_KEYS[0].2.into(),
            hotsample_x3: HOTSAMPLE_KEYS[1].2.into(),
            hotsample_x4: HOTSAMPLE_KEYS[2].2.into(),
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
            audio: AudioConfig::default(),
            profile: ProfileOverrides {
                auto_buffer: Some(true),
                buffer_seconds: Some(30),
                resolution: Some(Resolution::Native),
                fps: Some(60),
                bitrate_mbps: Some(Bitrate::Auto),
                codec: Some(Codec::Hevc),
                tracks: Some(Track::ALL.to_vec()),
                mic: Some(true),
                voice: Some(true),
                upload_auto: None,
                upload_screenshots: None,
                share_destination: None,
                upload_when: None,
                fireshare_public: None,
                share_strip_voice: None,
            },
            share: ShareConfig::default(),
            ui: UiConfig::default(),
            sessions: SessionsConfig::default(),
            cleaning: CleaningConfig::default(),
            remote: RemoteConfig::default(),
            addons: AddonsConfig::default(),
        }
    }
}

impl Config {
    /// The clip, screenshot, buffer toggle and enlarged screenshot ×2, ×3
    /// and ×4 hotkeys, in that order. The first three are always `Some`; an
    /// enlarged screenshot one is `None` when left empty (no hotkey). An
    /// invalid combination, or one used twice, is a [`CoreError::Config`]
    /// that names its key.
    pub fn hotkeys(&self) -> Result<[Option<Hotkey>; 6], CoreError> {
        let named = self.hotkeys.named();
        let mut parsed: Vec<(&str, Hotkey)> = Vec::with_capacity(named.len());
        let mut set = [None; 6];
        for (i, (key, text)) in named.into_iter().enumerate() {
            if i >= 3 && text.trim().is_empty() {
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
        self.hotkeys
            .named()
            .into_iter()
            .map(|(_, text)| text)
            .filter(|text| Hotkey::parse(text).is_ok_and(|hotkey| hotkey.needs_modifier()))
            .cloned()
            .collect()
    }
}

/// [`Config`] as read: the hotkeys through [`HotkeyFile`], and the profile
/// with the `hotsampling_factor` older settings may hold, which places
/// their enlarged screenshot hotkey.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ConfigFile {
    library_dir: Option<PathBuf>,
    feedback_sound: bool,
    hotkeys: HotkeyFile,
    screenshots: ScreenshotConfig,
    detection: DetectionConfig,
    audio: AudioConfig,
    /// `None`: no `[profile]`, the model's.
    profile: Option<profile::OverridesFile>,
    share: ShareConfig,
    ui: UiConfig,
    sessions: SessionsConfig,
    cleaning: CleaningConfig,
    remote: RemoteConfig,
    addons: AddonsConfig,
}

impl Default for ConfigFile {
    fn default() -> Self {
        let Config {
            library_dir,
            feedback_sound,
            hotkeys: _,
            screenshots,
            detection,
            audio,
            profile: _,
            share,
            ui,
            sessions,
            cleaning,
            remote,
            addons,
        } = Config::default();
        ConfigFile {
            library_dir,
            feedback_sound,
            hotkeys: HotkeyFile::default(),
            screenshots,
            detection,
            audio,
            profile: None,
            share,
            ui,
            sessions,
            cleaning,
            remote,
            addons,
        }
    }
}

impl From<ConfigFile> for Config {
    fn from(file: ConfigFile) -> Self {
        let (profile, old_factor) = match file.profile {
            Some(profile) => profile.into_parts(),
            None => (Config::default().profile, None),
        };
        let (hotkeys, warnings) = file.hotkeys.resolve(old_factor);
        for warning in warnings {
            tracing::warn!("{warning}");
        }
        Config {
            library_dir: file.library_dir,
            feedback_sound: file.feedback_sound,
            hotkeys,
            screenshots: file.screenshots,
            detection: file.detection,
            audio: file.audio,
            profile,
            share: file.share,
            ui: file.ui,
            sessions: file.sessions,
            cleaning: file.cleaning,
            remote: file.remote,
            addons: file.addons,
        }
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
        assert_eq!(default.ui.theme, Theme::Auto);
        assert!(
            DEFAULT_CONFIG
                .replace("\r\n", "\n")
                .contains("\n[ui]\ntheme = \"auto\"")
        );
    }

    #[test]
    fn a_new_install_shows_the_welcome_and_a_file_of_0_1_does_not() {
        let (_temp, paths) = temp_paths();
        // No file yet: the model.
        assert!(!load_config(&paths).unwrap().ui.onboarded);
        // A file of 0.1.x: `[ui]` without the key.
        write_config(&paths, "[ui]\ntheme = \"captuwured-dark\"\nlanguage = \"fr\"\n");
        assert!(load_config(&paths).unwrap().ui.onboarded);
        // Seen, then written: it stays.
        let mut config = Config::default();
        config.ui.onboarded = true;
        let (_temp, paths) = temp_paths();
        edit::save_config(&paths, &config).unwrap();
        assert!(load_config(&paths).unwrap().ui.onboarded);
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(text.contains("onboarded = true"), "{text}");
    }

    #[test]
    fn a_config_without_ui_has_no_theme_chosen() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "feedback_sound = false\n");
        assert_eq!(load_config(&paths).unwrap().ui.theme, Theme::Auto);
        write_config(&paths, "[ui]\ntheme = \"captuwured-dark\"\n");
        assert_eq!(load_config(&paths).unwrap().ui.theme, Theme::CaptuwuredDark);
    }

    #[test]
    fn the_themes_of_older_settings_are_read() {
        let (_temp, paths) = temp_paths();
        for (old, theme) in [
            ("system", Theme::Auto),
            ("light", Theme::SystemLight),
            ("dark", Theme::SystemDark),
        ] {
            write_config(&paths, &format!("[ui]\ntheme = \"{old}\"\n"));
            assert_eq!(load_config(&paths).unwrap().ui.theme, theme, "{old}");
        }
    }

    #[test]
    fn the_first_launch_takes_the_captuwured_theme_of_windows_and_keeps_it() {
        let (_temp, paths) = temp_paths();
        let fresh = load_config(&paths).unwrap();
        assert_eq!(fresh.ui.theme, Theme::Auto);
        let settled = settle_theme(&paths, fresh, true).unwrap();
        assert_eq!(settled.ui.theme, Theme::CaptuwuredDark);
        // Written: Windows turning light later changes nothing.
        let read = load_config(&paths).unwrap();
        assert_eq!(read, settled);
        assert_eq!(
            settle_theme(&paths, read, false).unwrap().ui.theme,
            Theme::CaptuwuredDark
        );
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(text.contains("theme = \"captuwured-dark\""), "{text}");

        let (_temp, paths) = temp_paths();
        write_config(&paths, "[ui]\ntheme = \"system\"\n");
        let old = load_config(&paths).unwrap();
        assert_eq!(
            settle_theme(&paths, old, false).unwrap().ui.theme,
            Theme::CaptuwuredLight
        );
        assert_eq!(
            load_config(&paths).unwrap().ui.theme,
            Theme::CaptuwuredLight
        );
    }

    #[test]
    fn the_audio_devices_are_those_of_windows_until_chosen() {
        let (_temp, paths) = temp_paths();
        // A file of an earlier version.
        write_config(&paths, "[ui]\nonboarded = true\n");
        let mut config = load_config(&paths).unwrap();
        assert_eq!(config.audio, AudioConfig::default());
        assert_eq!(config.audio.input_device(), None);

        config.audio.input = Some("{0.0.1.00000000}.{yeti}".into());
        config.audio.input_name = Some("Microphone (Yeti \"GX\")".into());
        config.audio.output = Some("{0.0.0.00000000}.{a50}".into());
        config.audio.output_name = Some("Écouteurs (A50)".into());
        edit::save_config(&paths, &config).unwrap();
        assert_eq!(load_config(&paths).unwrap(), config);
        assert_eq!(
            config.audio.input_device(),
            Some(AudioDevice {
                id: "{0.0.1.00000000}.{yeti}".into(),
                name: "Microphone (Yeti \"GX\")".into(),
            })
        );

        // Back to those of Windows: nothing is left in the file.
        config.audio = AudioConfig::default();
        edit::save_config(&paths, &config).unwrap();
        assert_eq!(load_config(&paths).unwrap(), config);
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(!text.contains("yeti") && !text.contains("a50"), "{text}");
    }

    #[test]
    fn a_microphone_written_by_hand_needs_no_name() {
        let audio = |input: &str| AudioConfig {
            input: Some(input.into()),
            ..AudioConfig::default()
        };
        assert_eq!(audio("").input_device(), None);
        assert_eq!(audio("{mic}").input_device().unwrap().name, "{mic}");
    }

    #[test]
    fn the_remote_is_on_until_turned_off() {
        let (_temp, paths) = temp_paths();
        // A file of an earlier version.
        write_config(&paths, "[ui]\nonboarded = true\n");
        let mut config = load_config(&paths).unwrap();
        assert!(config.remote.enabled);
        config.remote.enabled = false;
        edit::save_config(&paths, &config).unwrap();
        assert_eq!(load_config(&paths).unwrap(), config);
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(text.contains("[remote]\nenabled = false\n"), "{text}");
    }

    #[test]
    fn the_cleaning_rules_round_trip() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[cleaning]\nold_months = 0\n");
        let mut config = load_config(&paths).unwrap();
        assert_eq!(config.cleaning, CleaningConfig { old_months: 0, ..CleaningConfig::default() });
        config.cleaning.large_mb = 2000;
        edit::save_config(&paths, &config).unwrap();
        assert_eq!(load_config(&paths).unwrap(), config);
    }

    #[test]
    fn addon_theme_round_trips() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[ui]\ntheme = \"addon:theme-sauge:dark\"\n");
        let config = load_config(&paths).unwrap();
        let sauge = Theme::Addon { id: "theme-sauge".into(), dark: true };
        assert_eq!(config.ui.theme, sauge);
        assert!(config.ui.theme.is_dark(false));
        assert_eq!(config.ui.theme.icon_theme(false), Theme::SystemDark);
        let light = Theme::Addon { id: "theme-sauge".into(), dark: false };
        assert_eq!(light.icon_theme(true), Theme::SystemLight);
        let mut written = config.clone();
        written.ui.theme = light.clone();
        edit::save_config(&paths, &written).unwrap();
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(text.contains("theme = \"addon:theme-sauge:light\""), "{text}");
        assert_eq!(load_config(&paths).unwrap().ui.theme, light);
    }

    #[test]
    fn bad_addon_theme_is_an_error() {
        let (_temp, paths) = temp_paths();
        for bad in ["addon:Bad Id:dark", "addon:theme-x:dim", "addon:theme-x", "addon::dark", "nope"] {
            write_config(&paths, &format!("[ui]\ntheme = \"{bad}\"\n"));
            assert!(load_config(&paths).is_err(), "{bad}");
        }
    }

    #[test]
    fn removed_addon_theme_falls_back() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[ui]\ntheme = \"addon:theme-sauge:dark\"\n");
        let config = load_config(&paths).unwrap();
        let (kept, fell) = settle_addon_theme(&paths, config.clone(), &|id| id == "theme-sauge", false).unwrap();
        assert_eq!((kept, fell), (config.clone(), false));
        let (settled, fell) = settle_addon_theme(&paths, config, &|_| false, true).unwrap();
        assert!(fell);
        assert_eq!(settled.ui.theme, Theme::CaptuwuredDark);
        assert_eq!(load_config(&paths).unwrap().ui.theme, Theme::CaptuwuredDark);
        // A built-in theme is never touched.
        let (same, fell) = settle_addon_theme(&paths, settled.clone(), &|_| false, false).unwrap();
        assert_eq!((same, fell), (settled, false));
    }

    #[test]
    fn style_defaults_to_windows11() {
        let (_temp, paths) = temp_paths();
        assert_eq!(load_config(&paths).unwrap().ui.style, Style::Windows11);
    }

    #[test]
    fn style_round_trips() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[ui]\nstyle = \"addon:style-retro95\"\n");
        let config = load_config(&paths).unwrap();
        let retro = Style::Addon { id: "style-retro95".into() };
        assert_eq!(config.ui.style, retro);
        let mut written = config.clone();
        written.ui.style = Style::Windows11;
        edit::save_config(&paths, &written).unwrap();
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(text.contains("style = \"windows11\""), "{text}");
        written.ui.style = retro.clone();
        edit::save_config(&paths, &written).unwrap();
        assert_eq!(load_config(&paths).unwrap().ui.style, retro);
    }

    #[test]
    fn bad_style_reads_as_windows11() {
        let (_temp, paths) = temp_paths();
        for bad in ["addon:Bad Id", "addon:", "aero", "addon:style-x:dark"] {
            write_config(&paths, &format!("[ui]\nstyle = \"{bad}\"\n"));
            assert_eq!(load_config(&paths).unwrap().ui.style, Style::Windows11, "{bad}");
        }
    }

    #[test]
    fn settle_style_missing_falls_back() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[ui]\nstyle = \"addon:style-retro95\"\n");
        let config = load_config(&paths).unwrap();
        let (settled, dropped) = settle_addon_style(&paths, config, &|_| None, 1).unwrap();
        assert_eq!(dropped.as_deref(), Some("style-retro95"));
        assert_eq!(settled.ui.style, Style::Windows11);
        assert_eq!(load_config(&paths).unwrap().ui.style, Style::Windows11);
    }

    #[test]
    fn settle_style_wrong_contract_falls_back() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[ui]\nstyle = \"addon:style-retro95\"\n");
        let config = load_config(&paths).unwrap();
        let (settled, dropped) = settle_addon_style(&paths, config, &|_| Some(2), 1).unwrap();
        assert_eq!(dropped.as_deref(), Some("style-retro95"));
        assert_eq!(settled.ui.style, Style::Windows11);
    }

    #[test]
    fn settle_style_installed_keeps() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[ui]\nstyle = \"addon:style-retro95\"\n");
        let config = load_config(&paths).unwrap();
        let installed = |id: &str| (id == "style-retro95").then_some(1);
        let (kept, dropped) = settle_addon_style(&paths, config.clone(), &installed, 1).unwrap();
        assert_eq!((kept, dropped), (config, None));
    }

    #[test]
    fn anti_uwu_is_off_until_asked_for() {
        let (_temp, paths) = temp_paths();
        assert!(!load_config(&paths).unwrap().ui.anti_uwu);
        // A file of an earlier version.
        write_config(&paths, "[ui]\nlanguage = \"fr\"\n");
        let mut config = load_config(&paths).unwrap();
        assert!(!config.ui.anti_uwu);
        config.ui.anti_uwu = true;
        edit::save_config(&paths, &config).unwrap();
        assert_eq!(load_config(&paths).unwrap(), config);
    }

    #[test]
    fn the_sessions_settings_are_on_by_default() {
        let (_temp, paths) = temp_paths();
        let config = load_config(&paths).unwrap();
        assert_eq!(
            config.sessions,
            SessionsConfig { play_time: true, notify: true, look: SessionLook::Film, recap_sound: true }
        );
        // A file of an earlier version, then one that sets a key.
        write_config(&paths, "[ui]\nonboarded = true\n");
        assert_eq!(load_config(&paths).unwrap().sessions, SessionsConfig::default());
        write_config(&paths, "[sessions]\nplay_time = false\n");
        let mut config = load_config(&paths).unwrap();
        assert_eq!(config.sessions, SessionsConfig { play_time: false, ..SessionsConfig::default() });
        config.sessions.notify = false;
        config.sessions.look = SessionLook::Polaroids;
        config.sessions.recap_sound = false;
        edit::save_config(&paths, &config).unwrap();
        assert_eq!(load_config(&paths).unwrap(), config);
        let text = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(text.contains("look = \"polaroids\"\nrecap_sound = false\n"), "{text}");
    }

    #[test]
    fn an_unknown_look_of_the_sessions_is_refused_with_its_line() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[sessions]\nlook = \"cinema\"\n");
        let error = load_config(&paths).unwrap_err().to_string();
        assert!(error.contains("line 2") && error.contains("cinema"), "{error}");
    }

    #[test]
    fn addons_section_defaults() {
        let (_temp, paths) = temp_paths();
        let config = load_config(&paths).unwrap();
        assert!(config.addons.check_updates);
        assert_eq!(config.addons.catalogue, None);
        assert_eq!(config.addons.last_check, None);
        write_config(&paths, "[addons]\ncheck_updates = false\ncatalogue = 'X:\\cat'\nlast_check = \"2026-12-17\"\n");
        let config = load_config(&paths).unwrap();
        assert!(!config.addons.check_updates);
        assert_eq!(config.addons.catalogue, Some(PathBuf::from("X:\\cat")));
        assert_eq!(config.addons.last_check.as_deref(), Some("2026-12-17"));
        // Written back, kept.
        let mut written = config;
        written.addons.last_check = Some("2026-12-18".into());
        written.addons.check_updates = true;
        edit::save_config(&paths, &written).unwrap();
        assert_eq!(load_config(&paths).unwrap(), written);
        let (_temp, paths) = temp_paths();
        let mut fresh = load_config(&paths).unwrap();
        fresh.addons.last_check = Some("2026-12-18".into());
        edit::save_config(&paths, &fresh).unwrap();
        assert_eq!(load_config(&paths).unwrap(), fresh);
    }

    #[test]
    fn a_chosen_theme_is_left_alone() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[ui]\ntheme = \"system-light\"\n");
        let config = load_config(&paths).unwrap();
        assert_eq!(settle_theme(&paths, config.clone(), true).unwrap(), config);
        assert_eq!(
            std::fs::read_to_string(paths.config_file()).unwrap(),
            "[ui]\ntheme = \"system-light\"\n"
        );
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
        for allowed in [
            "system-light",
            "system-dark",
            "captuwured-light",
            "captuwured-dark",
        ] {
            assert!(message.contains(allowed), "{message}");
        }
    }

    #[test]
    fn config_survives_a_json_round_trip() {
        let mut config = Config {
            library_dir: Some(PathBuf::from(r"D:\Clips")),
            ..Config::default()
        };
        config.ui.theme = Theme::CaptuwuredLight;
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
        assert_eq!(json["ui"]["theme"], "auto");
        assert_eq!(json["share"]["default_destination"], "fireshare");
        assert_eq!(json["share"]["upload_limit_mbps"], 5.0);
        // Unset profile keys are left out, not null.
        assert!(json["profile"].get("upload_auto").is_none(), "{json}");
        // One enlarged screenshot hotkey per factor: no profile setting.
        assert!(json["profile"].get("hotsampling").is_none(), "{json}");
        assert!(
            json["profile"].get("hotsampling_factor").is_none(),
            "{json}"
        );
        assert!(
            json["hotkeys"].get("hotsample_screenshot").is_none(),
            "{json}"
        );
        assert_eq!(json["hotkeys"]["hotsample_x2"], "Alt+F2");
        assert_eq!(json["hotkeys"]["hotsample_x3"], "Alt+F3");
        assert_eq!(json["hotkeys"]["hotsample_x4"], "Alt+F5");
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
        assert_eq!((share.youtube_channel, share.youtube_visibility), (None, None));
        // Never kept: publishing is a choice of the moment.
        assert!(config_error("[share]\nyoutube_visibility = \"public\"\n").contains("public"));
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
        let key = |text: &str| Some(Hotkey::parse(text).unwrap());
        let [clip, screenshot, toggle, x2, x3, x4] = Config::default().hotkeys().unwrap();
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
        assert_eq!(toggle, key("Alt+F9"));
        // Alt+F4 is skipped: it closes windows.
        assert_eq!([x2, x3, x4], [key("Alt+F2"), key("Alt+F3"), key("Alt+F5")]);
        let factors: Vec<u32> = HOTSAMPLE_KEYS.iter().map(|(_, f, _)| *f).collect();
        assert_eq!(factors, [2, 3, 4]);
    }

    /// The hotkeys `text` holds, and the warnings of what was carried over.
    fn resolved(text: &str, old_factor: Option<u32>) -> (HotkeyConfig, Vec<String>) {
        let file: HotkeyFile = toml::from_str(text).unwrap();
        file.resolve(old_factor)
    }

    #[test]
    fn settings_without_enlarged_screenshot_hotkeys_get_the_three_defaults() {
        let (_temp, paths) = temp_paths();
        write_config(
            &paths,
            "[hotkeys]\nclip = \"Ctrl+F10\"\nscreenshot = \"Alt+F1\"\ntoggle_buffer = \"Alt+F9\"\n",
        );
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample(), ["Alt+F2", "Alt+F3", "Alt+F5"]);
        assert_eq!(config.hotkeys().unwrap().iter().flatten().count(), 6);
        // No [hotkeys] at all, or no file: the same.
        write_config(&paths, "feedback_sound = true\n");
        assert_eq!(
            load_config(&paths).unwrap().hotkeys,
            HotkeyConfig::default()
        );
        let (hotkeys, warnings) = resolved("", None);
        assert_eq!(hotkeys, HotkeyConfig::default());
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn the_old_enlarged_screenshot_hotkey_goes_to_the_old_factor() {
        // Settings of one enlarged screenshot hotkey, at factor 3.
        let (_temp, paths) = temp_paths();
        write_config(
            &paths,
            "[hotkeys]\nhotsample_screenshot = \"Ctrl+F7\"\n[profile]\nhotsampling_factor = 3\n",
        );
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample(), ["Alt+F2", "Ctrl+F7", "Alt+F5"]);
        // The factor is no longer a setting.
        assert_eq!(config.profile, profile::ProfileOverrides::default());
        // No factor: the old default, 2. Out of range: 2 too.
        for factor in [None, Some(2), Some(9)] {
            let (hotkeys, warnings) = resolved("hotsample_screenshot = \"Ctrl+F7\"\n", factor);
            assert_eq!(
                hotkeys.hotsample(),
                ["Ctrl+F7", "Alt+F3", "Alt+F5"],
                "{factor:?}"
            );
            assert!(warnings.is_empty(), "{warnings:?}");
        }
        let (hotkeys, _) = resolved("hotsample_screenshot = \"Ctrl+F7\"\n", Some(4));
        assert_eq!(hotkeys.hotsample(), ["Alt+F2", "Alt+F3", "Ctrl+F7"]);
        // A [profile] without the factor: 2.
        write_config(
            &paths,
            "[hotkeys]\nhotsample_screenshot = \"Ctrl+F7\"\n[profile]\nfps = 30\n",
        );
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample(), ["Ctrl+F7", "Alt+F3", "Alt+F5"]);
    }

    #[test]
    fn an_old_hotkey_on_a_default_leaves_that_factor_without_one() {
        // The old hotkey on Alt+F3, factor 2: x2 takes it, x3 has none.
        let (_temp, paths) = temp_paths();
        write_config(&paths, "[hotkeys]\nhotsample_screenshot = \"alt+f3\"\n");
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample(), ["alt+f3", "", "Alt+F5"]);
        assert!(config.hotkeys().is_ok());
        // And it says so, naming the keys.
        let (_, warnings) = resolved("hotsample_screenshot = \"alt+f3\"\n", Some(2));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        let warning = &warnings[0];
        assert!(
            warning.contains("hotsample_x2")
                && warning.contains("Alt+F3")
                && warning.contains("hotsample_x3"),
            "{warning}"
        );
        // A default taken by another hotkey: the same.
        let (hotkeys, warnings) = resolved("screenshot = \"alt+f2\"\n", None);
        assert_eq!(hotkeys.hotsample(), ["", "Alt+F3", "Alt+F5"]);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("screenshot") && warnings[0].contains("hotsample_x2"),
            "{warnings:?}"
        );
        // One of the new keys set by hand counts too.
        let (hotkeys, warnings) = resolved("hotsample_x4 = \"Alt+F3\"\n", None);
        assert_eq!(hotkeys.hotsample(), ["Alt+F2", "", "Alt+F3"]);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
    }

    #[test]
    fn an_empty_old_hotkey_keeps_its_factor_empty() {
        let (_temp, paths) = temp_paths();
        write_config(
            &paths,
            "[hotkeys]\nhotsample_screenshot = \"\"\n[profile]\nhotsampling_factor = 4\n",
        );
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample(), ["Alt+F2", "Alt+F3", ""]);
        assert_eq!(config.hotkeys().unwrap()[5], None);
        // A new key set wins over the old one.
        let (hotkeys, _) = resolved(
            "hotsample_screenshot = \"Ctrl+F7\"\nhotsample_x2 = \"Ctrl+F8\"\n",
            Some(2),
        );
        assert_eq!(hotkeys.hotsample(), ["Ctrl+F8", "Alt+F3", "Alt+F5"]);
    }

    #[test]
    fn an_explicit_enlarged_hotkey_used_twice_is_still_an_error() {
        let message =
            config_error("[hotkeys]\nscreenshot = \"Alt+F2\"\nhotsample_x2 = \"Alt+F2\"\n");
        assert!(message.contains("hotsample_x2"), "{message}");
        let message =
            config_error("[hotkeys]\nhotsample_x2 = \"Ctrl+F2\"\nhotsample_x4 = \"ctrl+f2\"\n");
        assert!(
            message.contains("hotsample_x4") && message.contains("hotsample_x2"),
            "{message}"
        );
    }

    #[test]
    fn empty_enlarged_screenshot_hotkeys_are_no_hotkeys() {
        let (_temp, paths) = temp_paths();
        write_config(
            &paths,
            "[hotkeys]\nhotsample_x2 = \"\"\nhotsample_x3 = \"\"\nhotsample_x4 = \"\"\n",
        );
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample(), ["", "", ""]);
        let set = config.hotkeys().unwrap();
        assert_eq!(set.iter().flatten().count(), 3);
        assert_eq!(set[3..], [None, None, None]);
        assert!(config.hotkeys_alone().is_empty());
        // The other three still need a combination.
        let message = config_error("[hotkeys]\nclip = \"\"\n");
        assert!(message.contains("[hotkeys] clip"), "{message}");
        // An empty one never collides with another.
        let mut config = Config::default();
        config.hotkeys.hotsample_x3 = " ".into();
        config.hotkeys.hotsample_x4 = String::new();
        let set = config.hotkeys().unwrap();
        assert_eq!(
            set[3..],
            [Some(Hotkey::parse("Alt+F2").unwrap()), None, None]
        );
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
        for key in ["hotsample_x2", "hotsample_x3", "hotsample_x4"] {
            let message = config_error(&format!("[hotkeys]\n{key} = \"Alt+F99\"\n"));
            assert!(message.contains(&format!("[hotkeys] {key}")), "{message}");
        }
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
        // Each enlarged screenshot hotkey too, against any of the others.
        for key in ["hotsample_x2", "hotsample_x3", "hotsample_x4"] {
            let mut config = Config::default();
            match key {
                "hotsample_x2" => config.hotkeys.hotsample_x2 = "Alt+F1".into(),
                "hotsample_x3" => config.hotkeys.hotsample_x3 = "Alt+F1".into(),
                _ => config.hotkeys.hotsample_x4 = "Alt+F1".into(),
            }
            match config.hotkeys() {
                Err(CoreError::Config(message)) => {
                    assert!(message.contains(key), "{message}");
                    assert!(message.contains("screenshot hotkey"), "{message}");
                }
                other => panic!("{key}: {other:?}"),
            }
        }
        let mut config = Config::default();
        config.hotkeys.hotsample_x4 = "Alt+F3".into();
        match config.hotkeys() {
            Err(CoreError::Config(message)) => {
                assert!(message.contains("[hotkeys] hotsample_x4"), "{message}");
                assert!(message.contains("hotsample_x3 hotkey"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_hotkey_without_ctrl_alt_or_win_still_loads_and_is_flagged() {
        let (_temp, paths) = temp_paths();
        write_config(
            &paths,
            "[hotkeys]\nclip = \"S\"\nscreenshot = \"Shift+S\"\ntoggle_buffer = \"F8\"\n\
             hotsample_x2 = \"Shift+H\"\nhotsample_x3 = \"Shift+J\"\nhotsample_x4 = \"Shift+K\"\n",
        );
        let config = load_config(&paths).unwrap();
        assert!(config.hotkeys().is_ok());
        assert_eq!(
            config.hotkeys_alone(),
            ["S", "Shift+S", "Shift+H", "Shift+J", "Shift+K"]
        );
        assert!(Config::default().hotkeys_alone().is_empty());
        // Tab and Escape stay refused.
        write_config(&paths, "[hotkeys]\nclip = \"Ctrl+VK0x09\"\n");
        assert!(load_config(&paths).is_err());
    }
}
