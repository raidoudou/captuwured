//! Recording profiles: the built-in one, the default `[profile]` of
//! `config.toml` and one file per game in `profiles\`, each holding only what
//! it changes. [`resolve`] layers them: built-in ← `[profile]` ← game.

use std::fmt;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::de::{self, Deserializer, Unexpected, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

use super::{ConfigPaths, describe_toml_error};
use crate::CoreError;
use crate::game::lists::GameLists;
use crate::library::sanitize_name;
use crate::scale::output_size;
use crate::settings::{AudioSettings, Codec, Track, VideoSettings, default_bitrate_bps};

/// Smallest height a profile can ask the encoded video to be scaled to.
pub const MIN_OUTPUT_HEIGHT: u32 = 144;

/// Height of the encoded video. Written `native`, `720p`, `900p`, `1080p`,
/// `1440p` or `2160p` in the profiles. Never an enlargement: a height at or above
/// the captured one is the native size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Native,
    Height(u32),
}

/// The values a profile accepts for `resolution`.
const RESOLUTIONS: &[&str] = &["native", "720p", "900p", "1080p", "1440p", "2160p"];

impl Resolution {
    /// [`VideoSettings::output_height`] for this resolution.
    pub fn output_height(self) -> Option<u32> {
        match self {
            Resolution::Native => None,
            Resolution::Height(height) => Some(height),
        }
    }
}

impl<'de> Deserialize<'de> for Resolution {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        match text.as_str() {
            "native" => Ok(Resolution::Native),
            "720p" => Ok(Resolution::Height(720)),
            "900p" => Ok(Resolution::Height(900)),
            "1080p" => Ok(Resolution::Height(1080)),
            "1440p" => Ok(Resolution::Height(1440)),
            "2160p" => Ok(Resolution::Height(2160)),
            other => Err(de::Error::unknown_variant(other, RESOLUTIONS)),
        }
    }
}

impl Serialize for Resolution {
    /// `"native"` or `"<height>p"`, as read.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Resolution::Native => serializer.serialize_str("native"),
            Resolution::Height(height) => serializer.collect_str(&format_args!("{height}p")),
        }
    }
}

impl Serialize for Bitrate {
    /// `"auto"` or the number of Mbit/s, as read.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Bitrate::Auto => serializer.serialize_str("auto"),
            Bitrate::Mbps(mbps) => serializer.serialize_u64(*mbps),
        }
    }
}

/// Video bitrate. Written `"auto"` (follows the encoded size and the frame
/// rate) or a whole number of Mbit/s in the profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bitrate {
    Auto,
    Mbps(u64),
}

impl<'de> Deserialize<'de> for Bitrate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BitrateVisitor;

        impl Visitor<'_> for BitrateVisitor {
            type Value = Bitrate;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("\"auto\" or a whole number of Mbit/s")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Bitrate, E> {
                if v == "auto" {
                    Ok(Bitrate::Auto)
                } else {
                    Err(E::invalid_value(Unexpected::Str(v), &self))
                }
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Bitrate, E> {
                u64::try_from(v)
                    .map(Bitrate::Mbps)
                    .map_err(|_| E::invalid_value(Unexpected::Signed(v), &self))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Bitrate, E> {
                Ok(Bitrate::Mbps(v))
            }
        }

        deserializer.deserialize_any(BitrateVisitor)
    }
}

/// What a profile sets: `[profile]` of `config.toml`, or a game file. `None`:
/// inherited.
///
/// Read through [`OverridesFile`], which also takes the `hotsampling` switch
/// of older files (enlarged screenshots now have their own hotkey) and drops
/// it: it is never written again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(from = "OverridesFile")]
pub struct ProfileOverrides {
    /// Start the buffer when the game is detected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_buffer: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buffer_seconds: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolution: Option<Resolution>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitrate_mbps: Option<Bitrate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<Codec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracks: Option<Vec<Track>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<bool>,
    /// How much larger than the screen the enlarged screenshot hotkey takes
    /// the game (windowed or borderless only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotsampling_factor: Option<u32>,
    /// Share every saved clip automatically.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upload_auto: Option<bool>,
    /// Share every screenshot automatically.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upload_screenshots: Option<bool>,
    /// Where the automatic shares go (`fireshare`, `discord`, `sxcu:<name>`).
    /// Unset everywhere: `[share] default_destination`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_destination: Option<String>,
    /// How an upload behaves while the game runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upload_when: Option<UploadWhen>,
    /// Fireshare videos made public once sent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fireshare_public: Option<bool>,
    /// Share copies without the voice and the mic: the game track only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_strip_voice: Option<bool>,
}

/// [`ProfileOverrides`] as read: the same keys, and `hotsampling`, the
/// switch of older files, which is ignored.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OverridesFile {
    auto_buffer: Option<bool>,
    buffer_seconds: Option<u32>,
    resolution: Option<Resolution>,
    fps: Option<u32>,
    bitrate_mbps: Option<Bitrate>,
    codec: Option<Codec>,
    tracks: Option<Vec<Track>>,
    mic: Option<bool>,
    voice: Option<bool>,
    #[serde(rename = "hotsampling")]
    _hotsampling: Option<bool>,
    hotsampling_factor: Option<u32>,
    upload_auto: Option<bool>,
    upload_screenshots: Option<bool>,
    share_destination: Option<String>,
    upload_when: Option<UploadWhen>,
    fireshare_public: Option<bool>,
    share_strip_voice: Option<bool>,
}

impl From<OverridesFile> for ProfileOverrides {
    fn from(file: OverridesFile) -> Self {
        // No `..` on either side: the compiler catches a field missing here
        // or in `ProfileOverrides`.
        let OverridesFile {
            auto_buffer,
            buffer_seconds,
            resolution,
            fps,
            bitrate_mbps,
            codec,
            tracks,
            mic,
            voice,
            _hotsampling: _,
            hotsampling_factor,
            upload_auto,
            upload_screenshots,
            share_destination,
            upload_when,
            fireshare_public,
            share_strip_voice,
        } = file;
        ProfileOverrides {
            auto_buffer,
            buffer_seconds,
            resolution,
            fps,
            bitrate_mbps,
            codec,
            tracks,
            mic,
            voice,
            hotsampling_factor,
            upload_auto,
            upload_screenshots,
            share_destination,
            upload_when,
            fireshare_public,
            share_strip_voice,
        }
    }
}

/// What an upload does while a game is detected. Written `limited`,
/// `after_game` or `now`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UploadWhen {
    /// At most `[share] upload_limit_mbps`.
    #[default]
    Limited,
    /// Waits for the game to end.
    AfterGame,
    /// Full speed.
    Now,
}

/// Checks a share destination: `fireshare`, `discord` or `sxcu:<name>`.
/// The name is a file name under `uploaders\`: not blank, no space around
/// it, no `/`, `\` or `..`. The error names `key`.
pub(crate) fn validate_destination(key: &str, destination: &str) -> Result<(), String> {
    let valid = match destination {
        "fireshare" | "discord" => true,
        other => other.strip_prefix("sxcu:").is_some_and(|name| {
            !name.is_empty()
                && name.trim() == name
                && !name.contains(['/', '\\'])
                && !name.contains("..")
        }),
    };
    if valid {
        Ok(())
    } else {
        Err(format!(
            "{key} = \"{destination}\": expected fireshare, discord or sxcu:<name>"
        ))
    }
}

impl ProfileOverrides {
    /// Checks the ranges: 1 to 3600 s of buffer, 1 to 240 fps, 1 to 1000
    /// Mbit/s, a hotsampling factor of 2 to 4, an output height of at least
    /// [`MIN_OUTPUT_HEIGHT`]. The error names the key.
    pub fn validate(&self) -> Result<(), String> {
        fn in_range(key: &str, value: Option<u64>, min: u64, max: u64) -> Result<(), String> {
            match value {
                Some(v) if !(min..=max).contains(&v) => {
                    Err(format!("{key} = {v}: expected {min} to {max}"))
                }
                _ => Ok(()),
            }
        }
        in_range(
            "buffer_seconds",
            self.buffer_seconds.map(u64::from),
            1,
            3600,
        )?;
        in_range("fps", self.fps.map(u64::from), 1, 240)?;
        if let Some(Bitrate::Mbps(mbps)) = self.bitrate_mbps {
            in_range("bitrate_mbps", Some(mbps), 1, 1000)?;
        }
        in_range(
            "hotsampling_factor",
            self.hotsampling_factor.map(u64::from),
            2,
            4,
        )?;
        if let Some(Resolution::Height(height)) = self.resolution
            && height < MIN_OUTPUT_HEIGHT
        {
            return Err(format!(
                "resolution = {height}p: the height must be at least {MIN_OUTPUT_HEIGHT}"
            ));
        }
        if let Some(destination) = &self.share_destination {
            validate_destination("share_destination", destination)?;
        }
        Ok(())
    }
}

/// A resolved profile: every value known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub auto_buffer: bool,
    pub buffer_seconds: u32,
    pub resolution: Resolution,
    pub fps: u32,
    pub bitrate_mbps: Bitrate,
    pub codec: Codec,
    pub tracks: Vec<Track>,
    pub mic: bool,
    pub voice: bool,
    pub hotsampling_factor: u32,
    pub upload_auto: bool,
    pub upload_screenshots: bool,
    /// `None`: `[share] default_destination`.
    pub share_destination: Option<String>,
    pub upload_when: UploadWhen,
    pub fireshare_public: bool,
    pub share_strip_voice: bool,
}

impl Profile {
    /// The values of the model's `[profile]`, used for any key it leaves
    /// out.
    pub fn builtin() -> Profile {
        Profile {
            auto_buffer: true,
            buffer_seconds: 120,
            resolution: Resolution::Native,
            fps: 60,
            bitrate_mbps: Bitrate::Auto,
            codec: Codec::Hevc,
            tracks: Track::ALL.to_vec(),
            mic: true,
            voice: true,
            hotsampling_factor: 2,
            upload_auto: false,
            upload_screenshots: false,
            share_destination: None,
            upload_when: UploadWhen::Limited,
            fireshare_public: false,
            share_strip_voice: false,
        }
    }

    /// Whether a recorder started with `other` would record the same way:
    /// same buffer length, video and audio settings. The other values
    /// (`auto_buffer`, hotsampling factor, sharing) are not a recorder's.
    pub fn same_recording(&self, other: &Profile) -> bool {
        // No `..`: a new field must be placed on one side or the other.
        let Profile {
            auto_buffer: _,
            buffer_seconds,
            resolution,
            fps,
            bitrate_mbps,
            codec,
            tracks,
            mic,
            voice,
            hotsampling_factor: _,
            upload_auto: _,
            upload_screenshots: _,
            share_destination: _,
            upload_when: _,
            fireshare_public: _,
            share_strip_voice: _,
        } = self;
        *buffer_seconds == other.buffer_seconds
            && *resolution == other.resolution
            && *fps == other.fps
            && *bitrate_mbps == other.bitrate_mbps
            && *codec == other.codec
            && *tracks == other.tracks
            && *mic == other.mic
            && *voice == other.voice
    }

    /// Replaces the values `overrides` sets.
    fn apply(&mut self, overrides: &ProfileOverrides) {
        // No `..`: a new field must be handled here.
        let ProfileOverrides {
            auto_buffer,
            buffer_seconds,
            resolution,
            fps,
            bitrate_mbps,
            codec,
            tracks,
            mic,
            voice,
            hotsampling_factor,
            upload_auto,
            upload_screenshots,
            share_destination,
            upload_when,
            fireshare_public,
            share_strip_voice,
        } = overrides;
        if let Some(v) = auto_buffer {
            self.auto_buffer = *v;
        }
        if let Some(v) = buffer_seconds {
            self.buffer_seconds = *v;
        }
        if let Some(v) = resolution {
            self.resolution = *v;
        }
        if let Some(v) = fps {
            self.fps = *v;
        }
        if let Some(v) = bitrate_mbps {
            self.bitrate_mbps = *v;
        }
        if let Some(v) = codec {
            self.codec = *v;
        }
        if let Some(v) = tracks {
            self.tracks = v.clone();
        }
        if let Some(v) = mic {
            self.mic = *v;
        }
        if let Some(v) = voice {
            self.voice = *v;
        }
        if let Some(v) = hotsampling_factor {
            self.hotsampling_factor = *v;
        }
        if let Some(v) = upload_auto {
            self.upload_auto = *v;
        }
        if let Some(v) = upload_screenshots {
            self.upload_screenshots = *v;
        }
        if let Some(v) = share_destination {
            self.share_destination = Some(v.clone());
        }
        if let Some(v) = upload_when {
            self.upload_when = *v;
        }
        if let Some(v) = fireshare_public {
            self.fireshare_public = *v;
        }
        if let Some(v) = share_strip_voice {
            self.share_strip_voice = *v;
        }
    }

    /// The encoding settings for a capture of `captured` pixels. With an
    /// automatic bitrate, `bitrate_bps` is the estimate for the encoded size
    /// (the encoder computes its own, [`crate::settings::encoder_settings`]).
    pub fn video_settings(&self, captured: (u32, u32)) -> VideoSettings {
        let mut settings = VideoSettings::default_for(captured.0, captured.1);
        settings.codec = self.codec;
        settings.fps = self.fps;
        settings.buffer_seconds = self.buffer_seconds;
        settings.output_height = self.resolution.output_height();
        match self.bitrate_mbps {
            Bitrate::Auto => {
                let (width, height) = output_size(captured, settings.output_height);
                settings.auto_bitrate = true;
                settings.bitrate_bps = default_bitrate_bps(width, height, self.fps);
            }
            Bitrate::Mbps(mbps) => {
                settings.auto_bitrate = false;
                settings.bitrate_bps = mbps * 1_000_000;
            }
        }
        settings
    }

    /// The audio settings, for the game process `game_pid` (`None`: taken
    /// from the captured window).
    pub fn audio_settings(&self, game_pid: Option<u32>) -> AudioSettings {
        AudioSettings::with_tracks(&self.tracks, self.mic, self.voice, game_pid)
    }
}

/// The profile of a game: built-in ← `default` (`[profile]`) ← `game`.
pub fn resolve(default: &ProfileOverrides, game: Option<&ProfileOverrides>) -> Profile {
    let mut profile = Profile::builtin();
    profile.apply(default);
    if let Some(game) = game {
        profile.apply(game);
    }
    profile
}

/// A game file as written: `exe`, `name` and the profile keys.
/// `#[serde(flatten)]` cannot be combined with `deny_unknown_fields`, hence
/// the repeated fields; [`GameFile::into_parts`] keeps them in step with
/// [`OverridesFile`] (`hotsampling` included: read, then dropped).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GameFile {
    exe: String,
    name: Option<String>,
    auto_buffer: Option<bool>,
    buffer_seconds: Option<u32>,
    resolution: Option<Resolution>,
    fps: Option<u32>,
    bitrate_mbps: Option<Bitrate>,
    codec: Option<Codec>,
    tracks: Option<Vec<Track>>,
    mic: Option<bool>,
    voice: Option<bool>,
    hotsampling: Option<bool>,
    hotsampling_factor: Option<u32>,
    upload_auto: Option<bool>,
    upload_screenshots: Option<bool>,
    share_destination: Option<String>,
    upload_when: Option<UploadWhen>,
    fireshare_public: Option<bool>,
    share_strip_voice: Option<bool>,
}

impl GameFile {
    fn into_parts(self) -> (String, Option<String>, ProfileOverrides) {
        // No `..` on either side: the compiler catches a field missing here
        // or in `OverridesFile`.
        let GameFile {
            exe,
            name,
            auto_buffer,
            buffer_seconds,
            resolution,
            fps,
            bitrate_mbps,
            codec,
            tracks,
            mic,
            voice,
            hotsampling,
            hotsampling_factor,
            upload_auto,
            upload_screenshots,
            share_destination,
            upload_when,
            fireshare_public,
            share_strip_voice,
        } = self;
        let overrides = OverridesFile {
            auto_buffer,
            buffer_seconds,
            resolution,
            fps,
            bitrate_mbps,
            codec,
            tracks,
            mic,
            voice,
            _hotsampling: hotsampling,
            hotsampling_factor,
            upload_auto,
            upload_screenshots,
            share_destination,
            upload_when,
            fireshare_public,
            share_strip_voice,
        };
        (exe, name, overrides.into())
    }
}

/// What [`add_game_profile`] writes.
#[derive(Serialize)]
struct NewGameFile<'a> {
    exe: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
}

/// A game file of `profiles\`. Its JSON form (IPC) carries `file`, but a
/// `file` sent in is ignored: the app finds the file from `exe`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GameProfile {
    /// Executable name, e.g. `StarCitizen.exe`.
    pub exe: String,
    /// Name of the game's folder in the library (`None`: from the built-in
    /// list, or the executable).
    pub name: Option<String>,
    pub overrides: ProfileOverrides,
    /// The file it was read from.
    #[serde(skip_deserializing)]
    pub file: PathBuf,
}

/// Reads every `profiles\*.toml`, in file name order. An invalid file is
/// skipped with a warning that names it; a second file for the same `exe`
/// too (the first one wins). No folder: no profiles.
pub fn load_game_profiles(paths: &ConfigPaths) -> (Vec<GameProfile>, Vec<String>) {
    let dir = paths.profiles_dir();
    let mut warnings = Vec::new();
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return (Vec::new(), warnings),
        Err(e) => {
            warnings.push(format!("{}: {e}", dir.display()));
            return (Vec::new(), warnings);
        }
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
        })
        .collect();
    files.sort_by_key(|path| path.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    let mut profiles: Vec<GameProfile> = Vec::new();
    for file in files {
        match read_game_file(&file) {
            Ok((profile, warning)) => match find_profile(&profiles, &profile.exe) {
                Some(first) => warnings.push(format!(
                    "{}: {} already has a profile in {}; this file is ignored",
                    file.display(),
                    profile.exe,
                    first.file.display()
                )),
                None => {
                    warnings.extend(warning);
                    profiles.push(profile);
                }
            },
            Err(warning) => warnings.push(format!("{warning}; this profile is ignored")),
        }
    }
    (profiles, warnings)
}

/// One game file, with a warning when its `exe` carries a folder (only the
/// file name is used); or the warning that says why it cannot be used.
fn read_game_file(file: &Path) -> Result<(GameProfile, Option<String>), String> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    parse_game_file(file, super::strip_bom(&text))
}

/// The game profile `text` of `file` holds, checked as
/// [`load_game_profiles`] checks it.
pub(super) fn parse_game_file(
    file: &Path,
    text: &str,
) -> Result<(GameProfile, Option<String>), String> {
    let game: GameFile = toml::from_str(text).map_err(|e| describe_toml_error(file, text, &e))?;
    let (exe, name, overrides) = game.into_parts();
    let written = exe.trim();
    if written.is_empty() {
        return Err(format!("{}: exe is empty", file.display()));
    }
    let exe = exe_file_name(written);
    if exe.is_empty() {
        return Err(format!(
            "{}: exe = \"{written}\" has no file name",
            file.display()
        ));
    }
    let warning = (exe != written).then(|| {
        format!(
            "{}: exe = \"{written}\" contains a folder; only the file name {exe} is used",
            file.display()
        )
    });
    overrides
        .validate()
        .map_err(|message| format!("{}: {message}", file.display()))?;
    let profile = GameProfile {
        exe: exe.to_string(),
        name,
        overrides,
        file: file.to_path_buf(),
    };
    Ok((profile, warning))
}

/// The file name of `exe`: what follows its last `\` or `/` (all of it
/// without one), trimmed.
fn exe_file_name(exe: &str) -> &str {
    exe.rsplit(['\\', '/']).next().unwrap_or(exe).trim()
}

/// The profile of `exe`, case-insensitive.
pub fn find_profile<'a>(profiles: &'a [GameProfile], exe: &str) -> Option<&'a GameProfile> {
    let exe = exe.to_lowercase();
    profiles.iter().find(|p| p.exe.to_lowercase() == exe)
}

/// The profile of the game whose library folder is `game`, case-insensitive.
/// A profile's folder is its display name ([`GameLists::display_name`]: its
/// `name`, else the built-in name, else the executable without `.exe`) made
/// a file name ([`sanitize_name`]). Failing that, a profile also matches
/// the folder it had before it was named (built-in name) and its executable
/// stem. Its own folder wins over an older one.
pub fn find_profile_by_game<'a>(
    profiles: &'a [GameProfile],
    game: &str,
) -> Option<&'a GameProfile> {
    if game.trim().is_empty() {
        return None;
    }
    let wanted = sanitize_name(game).to_lowercase();
    let folder = |name: &str| sanitize_name(name).to_lowercase();
    let unnamed = GameLists::default();
    let unnamed_folder = |p: &GameProfile| folder(&unnamed.display_name(&p.exe));
    profiles
        .iter()
        .find(|p| match &p.name {
            Some(name) => folder(name) == wanted,
            None => unnamed_folder(p) == wanted,
        })
        .or_else(|| {
            profiles.iter().find(|p| {
                let stem = Path::new(p.exe.trim())
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or(&p.exe);
                unnamed_folder(p) == wanted || folder(stem) == wanted
            })
        })
}

/// Creates `profiles\<exe without .exe>.toml` with `exe` and `name`. A path
/// (from a file picker) is reduced to its file name. Refused when `exe`
/// already has a profile, or the file exists.
pub fn add_game_profile(
    paths: &ConfigPaths,
    exe: &str,
    name: Option<&str>,
) -> Result<PathBuf, CoreError> {
    let exe = exe_file_name(exe);
    if exe.is_empty() {
        return Err(CoreError::Config("the executable name is empty".into()));
    }
    let (profiles, _) = load_game_profiles(paths);
    if let Some(existing) = find_profile(&profiles, exe) {
        return Err(CoreError::Config(format!(
            "{exe} already has a profile: {}",
            existing.file.display()
        )));
    }
    let stem = match exe
        .len()
        .checked_sub(4)
        .and_then(|i| exe.get(i..).map(|ext| (i, ext)))
    {
        Some((i, ext)) if ext.eq_ignore_ascii_case(".exe") => &exe[..i],
        _ => exe,
    };
    let dir = paths.profiles_dir();
    fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{}.toml", sanitize_name(stem)));
    let content = toml::to_string(&NewGameFile { exe, name })
        .map_err(|e| CoreError::Config(format!("{}: {e}", file.display())))?;
    let mut out = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
    {
        Ok(out) => out,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            return Err(CoreError::Config(format!(
                "{} already exists",
                file.display()
            )));
        }
        Err(e) => return Err(e.into()),
    };
    out.write_all(content.as_bytes())?;
    Ok(file)
}

/// Gives a detected game its profile: creates `profiles\<exe>.toml` holding
/// only `exe` and the `name()` found for it, if any, when `profiles` has
/// none for it, so the game follows the default profile until the user
/// changes something. `Ok(true)`: the file
/// was created; `Ok(false)`: the game already had a profile.
pub fn ensure_game_profile(
    paths: &ConfigPaths,
    profiles: &[GameProfile],
    exe: &str,
    name: impl FnOnce() -> Option<String>,
) -> Result<bool, CoreError> {
    if find_profile(profiles, exe_file_name(exe)).is_some() {
        return Ok(false);
    }
    // Asked only now: it may read the executable's file.
    let name = name();
    match add_game_profile(paths, exe, name.as_deref()) {
        Ok(_) => Ok(true),
        Err(CoreError::Config(message)) => Err(CoreError::Config(message)),
        Err(e) => Err(CoreError::Config(format!(
            "cannot create the profile of {exe} in {}: {e}",
            paths.profiles_dir().display()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overrides(text: &str) -> Result<ProfileOverrides, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    fn temp_paths() -> (tempfile::TempDir, ConfigPaths) {
        let temp = tempfile::tempdir().unwrap();
        let paths = ConfigPaths {
            dir: temp.path().to_path_buf(),
        };
        (temp, paths)
    }

    fn write_profile(paths: &ConfigPaths, file: &str, text: &str) {
        fs::create_dir_all(paths.profiles_dir()).unwrap();
        fs::write(paths.profiles_dir().join(file), text).unwrap();
    }

    #[test]
    fn builtin_values() {
        assert_eq!(
            Profile::builtin(),
            Profile {
                auto_buffer: true,
                buffer_seconds: 120,
                resolution: Resolution::Native,
                fps: 60,
                bitrate_mbps: Bitrate::Auto,
                codec: Codec::Hevc,
                tracks: Track::ALL.to_vec(),
                mic: true,
                voice: true,
                hotsampling_factor: 2,
                upload_auto: false,
                upload_screenshots: false,
                share_destination: None,
                upload_when: UploadWhen::Limited,
                fireshare_public: false,
                share_strip_voice: false,
            }
        );
        // The model's [profile] gives the same profile.
        assert_eq!(
            resolve(&super::super::Config::default().profile, None),
            Profile::builtin()
        );
    }

    #[test]
    fn profiles_inherit_builtin_then_default_then_game() {
        let default = overrides("fps = 120\nbuffer_seconds = 60").unwrap();
        let game = overrides("codec = \"av1\"\nbuffer_seconds = 30").unwrap();
        let profile = resolve(&default, Some(&game));
        assert_eq!(
            profile,
            Profile {
                fps: 120,
                codec: Codec::Av1,
                buffer_seconds: 30,
                ..Profile::builtin()
            }
        );
        assert_eq!(
            resolve(&default, None),
            Profile {
                fps: 120,
                buffer_seconds: 60,
                ..Profile::builtin()
            }
        );
    }

    #[test]
    fn every_key_overrides() {
        let game = overrides(
            "auto_buffer = false\nbuffer_seconds = 30\nresolution = \"1440p\"\nfps = 144\n\
             bitrate_mbps = 80\ncodec = \"h264\"\ntracks = [\"gvm\", \"mix\"]\nmic = false\n\
             voice = false\nhotsampling_factor = 4\nupload_auto = true\n\
             upload_screenshots = true\nshare_destination = \"discord\"\nupload_when = \"now\"\n\
             fireshare_public = true\nshare_strip_voice = true\n",
        )
        .unwrap();
        assert_eq!(
            resolve(&ProfileOverrides::default(), Some(&game)),
            Profile {
                auto_buffer: false,
                buffer_seconds: 30,
                resolution: Resolution::Height(1440),
                fps: 144,
                bitrate_mbps: Bitrate::Mbps(80),
                codec: Codec::H264,
                tracks: vec![Track::GameVoiceMic, Track::Mix],
                mic: false,
                voice: false,
                hotsampling_factor: 4,
                upload_auto: true,
                upload_screenshots: true,
                share_destination: Some("discord".into()),
                upload_when: UploadWhen::Now,
                fireshare_public: true,
                share_strip_voice: true,
            }
        );
    }

    #[test]
    fn the_old_hotsampling_switch_is_read_and_ignored() {
        // Before the enlarged screenshot hotkey, a profile switched them on.
        for text in [
            "hotsampling = true\nhotsampling_factor = 3\n",
            "hotsampling = false\nhotsampling_factor = 3\n",
        ] {
            let read = overrides(text).unwrap();
            assert_eq!(
                read,
                ProfileOverrides {
                    hotsampling_factor: Some(3),
                    ..ProfileOverrides::default()
                },
                "{text}"
            );
            // Never written again.
            let written = toml::to_string(&read).unwrap();
            assert!(!written.contains("hotsampling ="), "{written}");
            assert!(written.contains("hotsampling_factor = 3"), "{written}");
            let json = serde_json::to_value(&read).unwrap();
            assert!(json.get("hotsampling").is_none(), "{json}");
        }
        // Still a boolean: anything else is a mistake worth telling.
        assert!(overrides("hotsampling = 2").is_err());
        // In a game file too.
        let (_temp, paths) = temp_paths();
        write_profile(
            &paths,
            "Game.toml",
            "exe = \"Game.exe\"\nhotsampling = true\nhotsampling_factor = 4\nfps = 30\n",
        );
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            profiles[0].overrides,
            ProfileOverrides {
                hotsampling_factor: Some(4),
                fps: Some(30),
                ..ProfileOverrides::default()
            }
        );
    }

    #[test]
    fn profile_share_keys_inherit() {
        let builtin = Profile::builtin();
        assert!(!builtin.upload_auto && !builtin.upload_screenshots);
        assert_eq!(builtin.share_destination, None);
        assert_eq!(builtin.upload_when, UploadWhen::Limited);
        assert!(!builtin.fireshare_public && !builtin.share_strip_voice);

        let default = overrides(
            "upload_auto = true\nshare_destination = \"discord\"\nupload_when = \"after_game\"\n\
             fireshare_public = true\n",
        )
        .unwrap();
        let game = overrides(
            "upload_screenshots = true\nshare_destination = \"sxcu:catbox.moe\"\n\
             upload_when = \"now\"\nshare_strip_voice = true\n",
        )
        .unwrap();
        assert_eq!(
            resolve(&default, None),
            Profile {
                upload_auto: true,
                share_destination: Some("discord".into()),
                upload_when: UploadWhen::AfterGame,
                fireshare_public: true,
                ..Profile::builtin()
            }
        );
        assert_eq!(
            resolve(&default, Some(&game)),
            Profile {
                upload_auto: true,
                upload_screenshots: true,
                share_destination: Some("sxcu:catbox.moe".into()),
                upload_when: UploadWhen::Now,
                fireshare_public: true,
                share_strip_voice: true,
                ..Profile::builtin()
            }
        );
        // A game file with the share keys loads.
        let (_temp, paths) = temp_paths();
        write_profile(
            &paths,
            "g.toml",
            "exe = \"g.exe\"\nupload_auto = true\nupload_when = \"after_game\"\n\
             share_destination = \"fireshare\"\n",
        );
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profiles[0].overrides.upload_auto, Some(true));
        assert_eq!(
            profiles[0].overrides.upload_when,
            Some(UploadWhen::AfterGame)
        );
        // Unknown values are refused.
        assert!(
            overrides("upload_when = \"later\"")
                .unwrap_err()
                .contains("after_game")
        );
        let error = overrides("share_destination = \"youtube\"")
            .unwrap()
            .validate()
            .unwrap_err();
        assert!(error.contains("share_destination"), "{error}");
        for bad in ["", "sxcu:", "sxcu:  ", "Discord"] {
            let profile = ProfileOverrides {
                share_destination: Some(bad.into()),
                ..ProfileOverrides::default()
            };
            assert!(profile.validate().is_err(), "{bad:?}");
        }
        // JSON (IPC): snake_case.
        let json = serde_json::to_value(&game).unwrap();
        assert_eq!(json["upload_when"], "now");
    }

    #[test]
    fn find_profile_by_game_matches_name_or_exe() {
        let (_temp, paths) = temp_paths();
        write_profile(
            &paths,
            "sc.toml",
            "exe = \"StarCitizen.exe\"\nname = \"Star Citizen\"\n",
        );
        write_profile(&paths, "elden.toml", "exe = \"eldenring.exe\"\n");
        let (profiles, _) = load_game_profiles(&paths);
        let exe = |game: &str| find_profile_by_game(&profiles, game).map(|p| p.exe.as_str());
        assert_eq!(exe("Star Citizen"), Some("StarCitizen.exe"));
        assert_eq!(exe("star citizen"), Some("StarCitizen.exe"));
        assert_eq!(exe("EldenRing"), Some("eldenring.exe"));
        assert_eq!(exe("eldenring"), Some("eldenring.exe"));
        // A named profile also matches its exe stem (folders from before it
        // was named).
        assert_eq!(exe("StarCitizen"), Some("StarCitizen.exe"));
        assert_eq!(exe("eldenring.exe"), None);
        assert_eq!(exe("Other"), None);
        assert_eq!(exe(""), None);
    }

    #[test]
    fn find_profile_by_game_follows_the_library_folder_names() {
        let (_temp, paths) = temp_paths();
        // No name: the built-in name is the folder.
        write_profile(&paths, "sc.toml", "exe = \"StarCitizen.exe\"\n");
        write_profile(&paths, "hd.toml", "exe = \"HELLDIVERS2.exe\"\n");
        // A name with characters Windows refuses: the sanitized folder.
        write_profile(
            &paths,
            "w.toml",
            "exe = \"witcher3.exe\"\nname = \"The Witcher 3: Wild Hunt\"\n",
        );
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        let exe = |game: &str| find_profile_by_game(&profiles, game).map(|p| p.exe.as_str());
        assert_eq!(exe("Star Citizen"), Some("StarCitizen.exe"));
        assert_eq!(exe("StarCitizen"), Some("StarCitizen.exe"));
        assert_eq!(exe("Helldivers 2"), Some("HELLDIVERS2.exe"));
        assert_eq!(exe("The Witcher 3 Wild Hunt"), Some("witcher3.exe"));
        assert_eq!(exe("the witcher 3 wild hunt"), Some("witcher3.exe"));
        assert_eq!(exe("The Witcher 3: Wild Hunt"), Some("witcher3.exe"));
        assert_eq!(exe("witcher3"), Some("witcher3.exe"));
        assert_eq!(exe("Jeu"), None);
    }

    #[test]
    fn an_sxcu_destination_is_a_plain_file_name() {
        for good in [
            "fireshare",
            "discord",
            "sxcu:catbox.moe",
            "sxcu:Mon uploader",
        ] {
            assert_eq!(validate_destination("d", good), Ok(()), "{good}");
        }
        for bad in [
            "sxcu:../evil",
            "sxcu:..",
            "sxcu:a/b",
            "sxcu:a\\b",
            "sxcu: catbox.moe",
            "sxcu:catbox.moe ",
            "sxcu:",
            "sxcu:   ",
            "sxcu:a..b",
        ] {
            let error = validate_destination("share_destination", bad).unwrap_err();
            assert!(error.contains("share_destination"), "{bad}: {error}");
        }
    }

    #[test]
    fn bitrate_is_auto_or_a_number() {
        assert_eq!(
            overrides("bitrate_mbps = \"auto\"").unwrap().bitrate_mbps,
            Some(Bitrate::Auto)
        );
        assert_eq!(
            overrides("bitrate_mbps = 40").unwrap().bitrate_mbps,
            Some(Bitrate::Mbps(40))
        );
        for bad in ["\"fast\"", "-5", "4.5"] {
            let error = overrides(&format!("bitrate_mbps = {bad}")).unwrap_err();
            assert!(error.contains("auto"), "{bad}: {error}");
        }
    }

    #[test]
    fn an_unknown_resolution_lists_the_allowed_ones() {
        assert_eq!(
            overrides("resolution = \"1080p\"").unwrap().resolution,
            Some(Resolution::Height(1080))
        );
        let error = overrides("resolution = \"999p\"").unwrap_err();
        for allowed in RESOLUTIONS {
            assert!(error.contains(allowed), "{error}");
        }
        assert!(error.contains("999p"), "{error}");
    }

    #[test]
    fn nine_hundred_p_is_read_and_written() {
        let resolution = overrides("resolution = \"900p\"").unwrap().resolution;
        assert_eq!(resolution, Some(Resolution::Height(900)));
        assert_eq!(
            serde_json::to_value(resolution.unwrap()).unwrap(),
            serde_json::json!("900p")
        );
    }

    #[test]
    fn unknown_codecs_and_tracks_are_refused() {
        assert!(overrides("codec = \"vp9\"").unwrap_err().contains("hevc"));
        let error = overrides("tracks = [\"mix\", \"music\"]").unwrap_err();
        assert!(error.contains("gvm"), "{error}");
    }

    #[test]
    fn validation_checks_the_ranges() {
        assert_eq!(super::super::Config::default().profile.validate(), Ok(()));
        let valid = [
            "buffer_seconds = 1",
            "buffer_seconds = 3600",
            "fps = 1",
            "fps = 240",
            "bitrate_mbps = 1",
            "bitrate_mbps = 1000",
            "hotsampling_factor = 2",
            "hotsampling_factor = 4",
            "resolution = \"720p\"",
        ];
        for text in valid {
            assert_eq!(overrides(text).unwrap().validate(), Ok(()), "{text}");
        }
        let invalid = [
            ("buffer_seconds = 0", "buffer_seconds"),
            ("buffer_seconds = 3601", "buffer_seconds"),
            ("fps = 0", "fps"),
            ("fps = 241", "fps"),
            ("bitrate_mbps = 0", "bitrate_mbps"),
            ("bitrate_mbps = 1001", "bitrate_mbps"),
            ("hotsampling_factor = 1", "hotsampling_factor"),
            ("hotsampling_factor = 5", "hotsampling_factor"),
        ];
        for (text, key) in invalid {
            let error = overrides(text).unwrap().validate().unwrap_err();
            assert!(error.contains(key), "{text}: {error}");
        }
    }

    #[test]
    fn a_too_small_output_height_is_refused() {
        for height in [0, 1, 2, MIN_OUTPUT_HEIGHT - 1] {
            let profile = ProfileOverrides {
                resolution: Some(Resolution::Height(height)),
                ..ProfileOverrides::default()
            };
            let error = profile.validate().unwrap_err();
            assert!(error.contains("resolution"), "{height}: {error}");
        }
        let smallest = ProfileOverrides {
            resolution: Some(Resolution::Height(MIN_OUTPUT_HEIGHT)),
            ..ProfileOverrides::default()
        };
        assert_eq!(smallest.validate(), Ok(()));
    }

    #[test]
    fn video_settings_follow_the_profile() {
        let native = Profile::builtin().video_settings((3440, 1440));
        assert_eq!(
            native,
            VideoSettings {
                codec: Codec::Hevc,
                fps: 60,
                bitrate_bps: 50_000_000,
                auto_bitrate: true,
                output_height: None,
                keyframe_interval_s: 1,
                buffer_seconds: 120,
            }
        );
        let profile = Profile {
            resolution: Resolution::Height(720),
            fps: 120,
            bitrate_mbps: Bitrate::Mbps(40),
            codec: Codec::Av1,
            buffer_seconds: 30,
            ..Profile::builtin()
        };
        let s = profile.video_settings((3440, 1440));
        assert_eq!(
            (
                s.codec,
                s.fps,
                s.bitrate_bps,
                s.auto_bitrate,
                s.output_height,
                s.buffer_seconds
            ),
            (Codec::Av1, 120, 40_000_000, false, Some(720), 30)
        );
        // Automatic bitrate: estimated for the encoded size.
        let auto_720 = Profile {
            resolution: Resolution::Height(720),
            ..Profile::builtin()
        }
        .video_settings((3440, 1440));
        assert!(auto_720.auto_bitrate);
        assert_eq!(auto_720.bitrate_bps, default_bitrate_bps(1720, 720, 60));
    }

    #[test]
    fn audio_settings_follow_the_profile() {
        let profile = Profile {
            mic: false,
            ..Profile::builtin()
        };
        let audio = profile.audio_settings(Some(42));
        assert!(!audio.tracks.contains(&Track::Mic), "{audio:?}");
        assert!(!audio.mic && audio.voice);
        assert_eq!(audio.game_pid, Some(42));
        assert_eq!(
            Profile::builtin().audio_settings(None),
            AudioSettings::default()
        );
    }

    #[test]
    fn same_recording_compares_what_the_recorder_uses() {
        let base = Profile::builtin();
        assert!(base.same_recording(&base.clone()));
        let recorded = [
            Profile {
                buffer_seconds: 30,
                ..base.clone()
            },
            Profile {
                resolution: Resolution::Height(720),
                ..base.clone()
            },
            Profile {
                fps: 30,
                ..base.clone()
            },
            Profile {
                bitrate_mbps: Bitrate::Mbps(40),
                ..base.clone()
            },
            Profile {
                codec: Codec::H264,
                ..base.clone()
            },
            Profile {
                tracks: vec![Track::Mix],
                ..base.clone()
            },
            Profile {
                mic: false,
                ..base.clone()
            },
            Profile {
                voice: false,
                ..base.clone()
            },
        ];
        for other in recorded {
            assert!(!base.same_recording(&other), "{other:?}");
        }
        // What a running recorder does not use.
        let other = Profile {
            auto_buffer: false,
            hotsampling_factor: 4,
            upload_auto: true,
            upload_screenshots: true,
            share_destination: Some("discord".into()),
            upload_when: UploadWhen::Now,
            fireshare_public: true,
            share_strip_voice: true,
            ..base.clone()
        };
        assert!(base.same_recording(&other));
    }

    #[test]
    fn a_game_profile_json_carries_its_file_but_ignores_one_sent_in() {
        let profile = GameProfile {
            exe: "StarCitizen.exe".into(),
            name: Some("Star Citizen".into()),
            overrides: overrides("fps = 144\nresolution = \"1440p\"\nbitrate_mbps = 80").unwrap(),
            file: PathBuf::from(r"C:\cfg\profiles\StarCitizen.toml"),
        };
        let json = serde_json::to_value(&profile).unwrap();
        assert_eq!(json["file"], r"C:\cfg\profiles\StarCitizen.toml");
        assert_eq!(json["overrides"]["resolution"], "1440p");
        assert_eq!(json["overrides"]["bitrate_mbps"], 80);
        assert!(json["overrides"].get("codec").is_none(), "{json}");
        let back: GameProfile = serde_json::from_value(json).unwrap();
        assert_eq!(
            back,
            GameProfile {
                file: PathBuf::new(),
                ..profile
            }
        );
    }

    #[test]
    fn no_profiles_folder_means_no_profiles() {
        let (_temp, paths) = temp_paths();
        assert_eq!(load_game_profiles(&paths), (Vec::new(), Vec::new()));
    }

    #[test]
    fn an_invalid_game_file_is_skipped_with_a_warning() {
        let (_temp, paths) = temp_paths();
        write_profile(&paths, "typo.toml", "exe = \"typo.exe\"\nfsp = 60\n");
        write_profile(&paths, "zero.toml", "exe = \"zero.exe\"\nfps = 0\n");
        write_profile(&paths, "noexe.toml", "fps = 30\n");
        write_profile(
            &paths,
            "good.toml",
            "exe = \"good.exe\"\nname = \"Good\"\nfps = 30\n",
        );
        write_profile(&paths, "notes.txt", "not a profile");
        let (profiles, warnings) = load_game_profiles(&paths);
        assert_eq!(
            profiles,
            [GameProfile {
                exe: "good.exe".into(),
                name: Some("Good".into()),
                overrides: ProfileOverrides {
                    fps: Some(30),
                    ..ProfileOverrides::default()
                },
                file: paths.profiles_dir().join("good.toml"),
            }]
        );
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        let typo = warnings.iter().find(|w| w.contains("typo.toml")).unwrap();
        assert!(typo.contains("fsp") && typo.contains("line 2"), "{typo}");
        let zero = warnings.iter().find(|w| w.contains("zero.toml")).unwrap();
        assert!(zero.contains("fps"), "{zero}");
        let noexe = warnings.iter().find(|w| w.contains("noexe.toml")).unwrap();
        assert!(noexe.contains("exe"), "{noexe}");
    }

    #[test]
    fn the_first_file_wins_for_a_game_with_two() {
        let (_temp, paths) = temp_paths();
        write_profile(&paths, "b.toml", "exe = \"starcitizen.exe\"\nfps = 30\n");
        write_profile(&paths, "a.toml", "exe = \"StarCitizen.exe\"\nfps = 144\n");
        let (profiles, warnings) = load_game_profiles(&paths);
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].overrides.fps, Some(144));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("b.toml"), "{}", warnings[0]);
        assert!(warnings[0].contains("a.toml"), "{}", warnings[0]);
    }

    #[test]
    fn profiles_are_found_whatever_the_case() {
        let (_temp, paths) = temp_paths();
        write_profile(&paths, "sc.toml", "exe = \"StarCitizen.exe\"\n");
        let (profiles, _) = load_game_profiles(&paths);
        let found = find_profile(&profiles, "starcitizen.EXE").unwrap();
        assert_eq!(found.exe, "StarCitizen.exe");
        assert!(find_profile(&profiles, "other.exe").is_none());
    }

    #[test]
    fn an_exe_with_a_folder_keeps_only_the_file_name() {
        let (_temp, paths) = temp_paths();
        write_profile(
            &paths,
            "sc.toml",
            "exe = 'C:\\Games\\StarCitizen.exe'\nfps = 30\n",
        );
        write_profile(&paths, "slash.toml", "exe = \"D:/Other/Other.exe\"\n");
        let (profiles, warnings) = load_game_profiles(&paths);
        assert_eq!(profiles.len(), 2, "{warnings:?}");
        let sc = find_profile(&profiles, "StarCitizen.exe").unwrap();
        assert_eq!(sc.exe, "StarCitizen.exe");
        assert_eq!(sc.overrides.fps, Some(30));
        assert!(find_profile(&profiles, "Other.exe").is_some());
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        let file = paths.profiles_dir().join("sc.toml");
        assert_eq!(
            warnings[0],
            format!(
                "{}: exe = \"C:\\Games\\StarCitizen.exe\" contains a folder; \
                 only the file name StarCitizen.exe is used",
                file.display()
            )
        );
        assert!(
            warnings[1].contains("slash.toml") && warnings[1].contains("Other.exe"),
            "{}",
            warnings[1]
        );
    }

    #[test]
    fn an_exe_that_is_only_a_folder_is_refused() {
        let (_temp, paths) = temp_paths();
        write_profile(&paths, "dir.toml", "exe = 'C:\\Games\\'\n");
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(profiles.is_empty());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("dir.toml"), "{}", warnings[0]);
    }

    #[test]
    fn adding_a_profile_from_a_path_keeps_the_file_name() {
        let (_temp, paths) = temp_paths();
        let file = add_game_profile(&paths, r"D:\SC\StarCitizen.exe", None).unwrap();
        assert_eq!(file, paths.profiles_dir().join("StarCitizen.toml"));
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.contains("exe = \"StarCitizen.exe\""), "{text}");
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profiles[0].exe, "StarCitizen.exe");
        // Same game, other folder: already has a profile.
        assert!(matches!(
            add_game_profile(&paths, "E:/Copy/starcitizen.exe", None),
            Err(CoreError::Config(_))
        ));
        assert!(matches!(
            add_game_profile(&paths, r"D:\SC\", None),
            Err(CoreError::Config(_))
        ));
    }

    #[test]
    fn ensure_creates_an_empty_profile() {
        let (_temp, paths) = temp_paths();
        assert!(matches!(
            ensure_game_profile(&paths, &[], "Risk of Rain 2.exe", || None),
            Ok(true)
        ));
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].exe, "Risk of Rain 2.exe");
        assert_eq!(profiles[0].name, None);
        assert_eq!(profiles[0].overrides, ProfileOverrides::default());
    }

    #[test]
    fn ensure_keeps_an_existing_profile() {
        let (_temp, paths) = temp_paths();
        write_profile(&paths, "game.toml", "exe = \"Game.exe\"\nfps = 30\n");
        let file = paths.profiles_dir().join("game.toml");
        let before = fs::read(&file).unwrap();
        let (profiles, _) = load_game_profiles(&paths);
        assert!(matches!(
            ensure_game_profile(&paths, &profiles, "GAME.EXE", || panic!("name asked")),
            Ok(false)
        ));
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(fs::read_dir(paths.profiles_dir()).unwrap().count(), 1);
    }

    #[test]
    fn ensure_writes_the_name_found() {
        let (_temp, paths) = temp_paths();
        assert!(matches!(
            ensure_game_profile(&paths, &[], "starwarsbattlefront.exe", || Some(
                "STAR WARS Battlefront".into()
            )),
            Ok(true)
        ));
        let (profiles, _) = load_game_profiles(&paths);
        assert_eq!(profiles[0].name.as_deref(), Some("STAR WARS Battlefront"));
        assert_eq!(
            profiles[0].file.file_name().unwrap(),
            "starwarsbattlefront.toml"
        );
    }
    #[test]
    fn ensure_reports_a_folder_it_cannot_write() {
        let (_temp, paths) = temp_paths();
        // `profiles` is a file: no folder can be made there.
        fs::write(paths.profiles_dir(), "not a folder").unwrap();
        assert!(matches!(
            ensure_game_profile(&paths, &[], "Game.exe", || None),
            Err(CoreError::Config(_))
        ));
    }

    #[test]
    fn a_game_profile_is_added_once() {
        let (_temp, paths) = temp_paths();
        let file = add_game_profile(&paths, "StarCitizen.exe", Some("Star \"Citizen\"")).unwrap();
        assert_eq!(file, paths.profiles_dir().join("StarCitizen.toml"));
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            profiles,
            [GameProfile {
                exe: "StarCitizen.exe".into(),
                name: Some("Star \"Citizen\"".into()),
                overrides: ProfileOverrides::default(),
                file: file.clone(),
            }]
        );
        assert!(matches!(
            add_game_profile(&paths, "starcitizen.exe", None),
            Err(CoreError::Config(_))
        ));
        let other = add_game_profile(&paths, "Other", None).unwrap();
        assert_eq!(other, paths.profiles_dir().join("Other.toml"));
        let (profiles, _) = load_game_profiles(&paths);
        assert_eq!(find_profile(&profiles, "other").unwrap().name, None);
        assert!(matches!(
            add_game_profile(&paths, "  ", None),
            Err(CoreError::Config(_))
        ));
    }
}
