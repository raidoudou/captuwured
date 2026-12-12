//! Writing the settings back: `config.toml` and the game files of
//! `profiles\`, edited in place with `toml_edit` so that the comments, the
//! layout and the keys the app does not manage stay as the user left them.
//!
//! Only the managed keys change: a value that differs replaces the old one
//! and keeps its decoration (end-of-line comment included), a `None` removes
//! the key, a missing table is created. The text obtained is read back the
//! normal way before anything is written, then written to `<file>.part` and
//! renamed over the file, so that a crash never leaves a half-written file.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

use super::profile::{GameProfile, ProfileOverrides, parse_game_file};
use super::{Config, ConfigPaths, DEFAULT_CONFIG, parse_config, strip_bom};
use crate::CoreError;

/// The keys of a profile, in `[profile]` and in the game files.
const PROFILE_KEYS: &[&str] = &[
    "auto_buffer",
    "buffer_seconds",
    "resolution",
    "fps",
    "bitrate_mbps",
    "codec",
    "tracks",
    "mic",
    "voice",
    "hotsampling",
    "hotsampling_factor",
    "upload_auto",
];

/// The keys of `config.toml` the app writes: `None` is the top level, then
/// one entry per table.
const CONFIG_KEYS: &[(Option<&str>, &[&str])] = &[
    (None, &["library_dir", "feedback_sound"]),
    (Some("hotkeys"), &["clip", "screenshot", "toggle_buffer"]),
    (Some("screenshots"), &["clipboard"]),
    (Some("detection"), &["exclude"]),
    (Some("profile"), PROFILE_KEYS),
    (Some("ui"), &["theme"]),
];

/// The top-level keys of a game file the app writes.
const GAME_KEYS: &[&str] = &["exe", "name"];

/// Writes `config` to `config.toml`, starting from its current text (the
/// model [`DEFAULT_CONFIG`] when the file is missing). Refused, and nothing
/// written, when the result would not load as `config` again
/// ([`super::load_config`]'s checks: ranges, hotkeys).
pub fn save_config(paths: &ConfigPaths, config: &Config) -> Result<(), CoreError> {
    let file = paths.config_file();
    let current = read_or(&file, DEFAULT_CONFIG)?;
    let mut doc = parse_document(&file, &current)?;
    let fresh = serialized(&file, config)?;
    for (table, keys) in CONFIG_KEYS {
        match table {
            None => merge_keys(doc.as_table_mut(), Some(fresh.as_table()), keys),
            Some(name) => merge_table(&mut doc, &fresh, name, keys),
        }
    }
    let text = finish(&current, &doc);
    let written = parse_config(&file, &text)?;
    if written != *config {
        return Err(CoreError::Config(format!(
            "{}: the settings would not read back as saved",
            file.display()
        )));
    }
    fs::create_dir_all(&paths.dir)?;
    write_atomically(&file, &text)
}

/// Writes `profile` to `profile.file`: `exe`, `name` and the overrides,
/// starting from the file's current text. Refused, and nothing written,
/// when the result would not load as this profile again
/// ([`super::profile::load_game_profiles`]'s checks).
pub fn save_game_profile(profile: &GameProfile) -> Result<(), CoreError> {
    #[derive(Serialize)]
    struct Written<'a> {
        exe: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<&'a str>,
        #[serde(flatten)]
        overrides: &'a ProfileOverrides,
    }

    let file = &profile.file;
    let current = read_or(file, "")?;
    let mut doc = parse_document(file, &current)?;
    let fresh = serialized(
        file,
        &Written {
            exe: &profile.exe,
            name: profile.name.as_deref(),
            overrides: &profile.overrides,
        },
    )?;
    merge_keys(doc.as_table_mut(), Some(fresh.as_table()), GAME_KEYS);
    merge_keys(doc.as_table_mut(), Some(fresh.as_table()), PROFILE_KEYS);
    let text = finish(&current, &doc);
    let (written, _) = parse_game_file(file, &text).map_err(CoreError::Config)?;
    if written.name != profile.name || written.overrides != profile.overrides {
        return Err(CoreError::Config(format!(
            "{}: the profile would not read back as saved",
            file.display()
        )));
    }
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    write_atomically(file, &text)
}

/// The text of `file` without a byte order mark, or `missing` when there is
/// no such file.
fn read_or(file: &Path, missing: &str) -> Result<String, CoreError> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(strip_bom(&text).to_string()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(missing.to_string()),
        Err(e) => Err(CoreError::Config(format!("{}: {e}", file.display()))),
    }
}

fn parse_document(file: &Path, text: &str) -> Result<DocumentMut, CoreError> {
    text.parse::<DocumentMut>()
        .map_err(|e| CoreError::Config(format!("{}: {}", file.display(), e.to_string().trim_end())))
}

/// `value` written as TOML by `toml`, then parsed: where the new values are
/// taken from (a `None` is no key at all).
fn serialized<T: Serialize>(file: &Path, value: &T) -> Result<DocumentMut, CoreError> {
    let text = toml::to_string(value)
        .map_err(|e| CoreError::Config(format!("{}: {e}", file.display())))?;
    parse_document(file, &text)
}

/// [`merge_keys`] on the table `name`, created (after the others) when it is
/// missing and there is something to put in it.
fn merge_table(doc: &mut DocumentMut, fresh: &DocumentMut, name: &str, keys: &[&str]) {
    let source = fresh.get(name).and_then(Item::as_table_like);
    let has_values = source.is_some_and(|table| keys.iter().any(|key| table.contains_key(key)));
    let present = doc.get(name).is_some_and(|item| item.is_table_like());
    if !present {
        if !has_values {
            return;
        }
        let mut table = Table::new();
        table.decor_mut().set_prefix("\n");
        doc.insert(name, Item::Table(table));
    }
    if let Some(target) = doc.get_mut(name).and_then(Item::as_table_like_mut) {
        merge_keys(target, source, keys);
    }
}

/// For each of `keys`: the value of `source` when it has one, else no key.
/// A value equal to the one already there is left as written; a different
/// one takes the place and the decoration (comments) of the old one; a new
/// key goes at the end of the table.
fn merge_keys(target: &mut dyn TableLike, source: Option<&dyn TableLike>, keys: &[&str]) {
    for key in keys {
        let new = source
            .and_then(|table| table.get(key))
            .and_then(Item::as_value);
        let Some(new) = new else {
            target.remove(key);
            continue;
        };
        let mut new = new.clone();
        new.decor_mut().clear();
        match target.get_mut(key).and_then(Item::as_value_mut) {
            Some(old) if same_value(old, &new) => {}
            Some(old) => {
                *new.decor_mut() = old.decor().clone();
                *old = new;
            }
            None => {
                target.insert(key, Item::Value(new));
            }
        }
    }
}

/// Whether `a` and `b` are the same TOML value, however written (quotes,
/// spacing, comments inside an array).
fn same_value(a: &Value, b: &Value) -> bool {
    fn read(value: &Value) -> Option<toml::Table> {
        let mut value = value.clone();
        value.decor_mut().clear();
        toml::from_str(&format!("v = {value}\n")).ok()
    }
    match (read(a), read(b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The text of `doc`, with the line ends of `original` (CRLF when it has
/// any, as Notepad writes).
fn finish(original: &str, doc: &DocumentMut) -> String {
    let text = doc.to_string();
    if original.contains("\r\n") {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text
    }
}

/// Writes `text` to `<file>.part`, flushed to disk, then renames it over
/// `file`: a crash leaves the old file or the new one, never half of one.
/// The `.part` is removed when anything fails.
fn write_atomically(file: &Path, text: &str) -> Result<(), CoreError> {
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    let part: PathBuf = file.with_file_name(name);
    let result = (|| {
        let mut out = fs::File::create(&part)?;
        out.write_all(text.as_bytes())?;
        out.sync_all()?;
        drop(out);
        fs::rename(&part, file)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    Ok(result?)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;
    use crate::config::profile::{
        ProfileOverrides, Resolution, add_game_profile, find_profile, load_game_profiles,
    };
    use crate::config::{DEFAULT_CONFIG, Theme, load_config};
    use crate::settings::Codec;

    fn temp_paths() -> (tempfile::TempDir, ConfigPaths) {
        let temp = tempfile::tempdir().unwrap();
        let paths = ConfigPaths {
            dir: temp.path().join("Raidtech Clipper"),
        };
        (temp, paths)
    }

    fn write_config(paths: &ConfigPaths, text: &str) {
        fs::create_dir_all(&paths.dir).unwrap();
        fs::write(paths.config_file(), text).unwrap();
    }

    fn read_config(paths: &ConfigPaths) -> String {
        fs::read_to_string(paths.config_file()).unwrap()
    }

    /// The lines of `before` and `after` that differ, as (before, after);
    /// both texts must have the same number of lines.
    fn changed_lines<'a>(before: &'a str, after: &'a str) -> Vec<(&'a str, &'a str)> {
        let before_lines: Vec<&str> = before.lines().collect();
        let after_lines: Vec<&str> = after.lines().collect();
        assert_eq!(before_lines.len(), after_lines.len(), "{after}");
        before_lines
            .into_iter()
            .zip(after_lines)
            .filter(|(b, a)| b != a)
            .collect()
    }

    fn no_part_files(dir: &Path) {
        let parts: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "part"))
            .collect();
        assert!(parts.is_empty(), "{parts:?}");
    }

    #[test]
    fn the_default_config_in_an_empty_folder_is_the_model() {
        let (_temp, paths) = temp_paths();
        save_config(&paths, &Config::default()).unwrap();
        assert_eq!(read_config(&paths), DEFAULT_CONFIG);
        no_part_files(&paths.dir);
    }

    #[test]
    fn saving_the_model_unchanged_keeps_it_byte_for_byte() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, DEFAULT_CONFIG);
        save_config(&paths, &Config::default()).unwrap();
        assert_eq!(read_config(&paths), DEFAULT_CONFIG);
    }

    #[test]
    fn a_theme_is_added_to_a_file_without_ui() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, "# mes réglages\nfeedback_sound = false\n");
        let mut config = load_config(&paths).unwrap();
        config.ui.theme = Theme::Dark;
        save_config(&paths, &config).unwrap();
        let text = read_config(&paths);
        assert_eq!(
            text,
            "# mes réglages\nfeedback_sound = false\n\n[hotkeys]\nclip = \"Alt+F10\"\n\
             screenshot = \"Alt+F1\"\ntoggle_buffer = \"Alt+F9\"\n\n[screenshots]\n\
             clipboard = false\n\n[detection]\nexclude = []\n\n[profile]\nauto_buffer = true\n\
             buffer_seconds = 120\nresolution = \"native\"\nfps = 60\nbitrate_mbps = \"auto\"\n\
             codec = \"hevc\"\ntracks = [\"mix\", \"game\", \"voice\", \"mic\", \"gvm\"]\n\
             mic = true\nvoice = true\nhotsampling = false\nhotsampling_factor = 2\n\n\
             [ui]\ntheme = \"dark\"\n"
        );
        assert_eq!(load_config(&paths).unwrap().ui.theme, Theme::Dark);
        assert_eq!(load_config(&paths).unwrap(), config);
    }

    #[test]
    fn only_the_changed_lines_change() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, DEFAULT_CONFIG);
        let mut config = Config::default();
        config.profile.fps = Some(120);
        config.hotkeys.clip = "Ctrl+F10".into();
        save_config(&paths, &config).unwrap();
        let text = read_config(&paths);
        assert_eq!(
            changed_lines(DEFAULT_CONFIG, &text),
            [
                ("clip = \"Alt+F10\"", "clip = \"Ctrl+F10\""),
                ("fps = 60", "fps = 120"),
            ]
        );
        assert!(
            text.contains("codec = \"hevc\"           # hevc, h264, av1"),
            "{text}"
        );
        assert_eq!(load_config(&paths).unwrap(), config);
    }

    #[test]
    fn a_changed_value_keeps_its_end_of_line_comment() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, DEFAULT_CONFIG);
        let mut config = Config::default();
        config.profile.codec = Some(Codec::H264);
        save_config(&paths, &config).unwrap();
        let text = read_config(&paths);
        assert_eq!(
            changed_lines(DEFAULT_CONFIG, &text),
            [(
                "codec = \"hevc\"           # hevc, h264, av1",
                "codec = \"h264\"           # hevc, h264, av1"
            )]
        );
    }

    #[test]
    fn library_dir_is_added_then_removed_and_its_comment_stays() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, DEFAULT_CONFIG);
        let mut config = Config {
            library_dir: Some(PathBuf::from(r"D:\Clips")),
            ..Config::default()
        };
        save_config(&paths, &config).unwrap();
        let text = read_config(&paths);
        assert!(text.contains("# library_dir = 'D:\\Clips'"), "{text}");
        assert_eq!(load_config(&paths).unwrap(), config);
        assert!(
            text.replace("\r\n", "\n")
                .contains("feedback_sound = true\nlibrary_dir = 'D:\\Clips'\n"),
            "{text}"
        );

        config.library_dir = None;
        save_config(&paths, &config).unwrap();
        let text = read_config(&paths);
        assert!(text.contains("# library_dir = 'D:\\Clips'"), "{text}");
        assert!(
            !text.lines().any(|line| line.starts_with("library_dir")),
            "{text}"
        );
        assert_eq!(text, DEFAULT_CONFIG);
    }

    #[test]
    fn an_invalid_config_is_not_written() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, DEFAULT_CONFIG);
        let mut config = Config::default();
        config.profile.fps = Some(0);
        let error = save_config(&paths, &config).unwrap_err();
        assert!(
            matches!(&error, CoreError::Config(m) if m.contains("fps")),
            "{error:?}"
        );
        assert_eq!(read_config(&paths), DEFAULT_CONFIG);
        no_part_files(&paths.dir);

        let mut config = Config::default();
        config.hotkeys.screenshot = "Alt+F10".into();
        assert!(matches!(
            save_config(&paths, &config),
            Err(CoreError::Config(_))
        ));
        assert_eq!(read_config(&paths), DEFAULT_CONFIG);
        no_part_files(&paths.dir);
    }

    #[test]
    fn a_comment_written_by_hand_in_profile_survives() {
        let (_temp, paths) = temp_paths();
        // LF only (the checkout may give the model CRLF line ends).
        let text = DEFAULT_CONFIG.replace("\r\n", "\n").replace(
            "fps = 60",
            "# 144 Hz plus tard, quand l'écran sera là\nfps = 60",
        );
        write_config(&paths, &text);
        let mut config = Config::default();
        config.profile.fps = Some(144);
        config.profile.mic = None;
        save_config(&paths, &config).unwrap();
        let written = read_config(&paths);
        assert!(
            written.contains("# 144 Hz plus tard, quand l'écran sera là\nfps = 144"),
            "{written}"
        );
        assert!(!written.contains("mic = "), "{written}");
        assert_eq!(load_config(&paths).unwrap(), config);
    }

    #[test]
    fn crlf_files_stay_crlf() {
        let (_temp, paths) = temp_paths();
        let crlf = DEFAULT_CONFIG.replace("\r\n", "\n").replace('\n', "\r\n");
        write_config(&paths, &crlf);
        let mut config = Config::default();
        config.ui.theme = Theme::Light;
        config.library_dir = Some(PathBuf::from(r"D:\Clips"));
        save_config(&paths, &config).unwrap();
        let text = read_config(&paths);
        assert_eq!(
            text.matches('\n').count(),
            text.matches("\r\n").count(),
            "{text:?}"
        );
        assert_eq!(load_config(&paths).unwrap(), config);
    }

    #[test]
    fn every_config_key_is_managed() {
        // A config with every optional value set: saving it on the model
        // then loading it gives it back, so no key is forgotten.
        let (_temp, paths) = temp_paths();
        let mut config = Config {
            library_dir: Some(PathBuf::from(r"E:\Vidéos")),
            ..Config::default()
        };
        config.feedback_sound = false;
        config.hotkeys.toggle_buffer = "Ctrl+Shift+F9".into();
        config.screenshots.clipboard = true;
        config.detection.exclude = vec!["obs64.exe".into(), "Discord.exe".into()];
        config.profile.upload_auto = Some(true);
        config.profile.resolution = Some(Resolution::Height(1080));
        config.ui.theme = Theme::Light;
        save_config(&paths, &config).unwrap();
        assert_eq!(load_config(&paths).unwrap(), config);
    }

    #[test]
    fn a_game_profile_keeps_its_comments() {
        let (_temp, paths) = temp_paths();
        let file = add_game_profile(&paths, "StarCitizen.exe", Some("Star Citizen")).unwrap();
        let original = format!(
            "# Star Citizen : réglages à part\n{}codec = \"hevc\"   # le H.264 saccade\nfps = 30\n",
            fs::read_to_string(&file).unwrap()
        );
        fs::write(&file, &original).unwrap();
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut profile = find_profile(&profiles, "StarCitizen.exe").unwrap().clone();
        profile.overrides.codec = Some(Codec::H264);
        profile.overrides.fps = None;
        profile.overrides.hotsampling = Some(true);
        save_game_profile(&profile).unwrap();

        let text = fs::read_to_string(&file).unwrap();
        assert!(
            text.starts_with("# Star Citizen : réglages à part\n"),
            "{text}"
        );
        assert!(
            text.contains("codec = \"h264\"   # le H.264 saccade"),
            "{text}"
        );
        assert!(!text.contains("fps"), "{text}");
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(profiles, [profile]);
        no_part_files(&paths.profiles_dir());
    }

    #[test]
    fn a_game_profile_name_is_set_and_removed() {
        let (_temp, paths) = temp_paths();
        let file = add_game_profile(&paths, "Game.exe", None).unwrap();
        let (profiles, _) = load_game_profiles(&paths);
        let mut profile = profiles[0].clone();
        profile.name = Some("Mon jeu".into());
        save_game_profile(&profile).unwrap();
        assert_eq!(load_game_profiles(&paths).0, [profile.clone()]);
        profile.name = None;
        save_game_profile(&profile).unwrap();
        assert!(!fs::read_to_string(&file).unwrap().contains("name"));
        assert_eq!(load_game_profiles(&paths).0, [profile]);
    }

    #[test]
    fn an_invalid_game_profile_is_not_written() {
        let (_temp, paths) = temp_paths();
        let file = add_game_profile(&paths, "Game.exe", None).unwrap();
        let before = fs::read_to_string(&file).unwrap();
        let (profiles, _) = load_game_profiles(&paths);
        let mut profile = profiles[0].clone();
        profile.overrides = ProfileOverrides {
            hotsampling_factor: Some(9),
            ..ProfileOverrides::default()
        };
        let error = save_game_profile(&profile).unwrap_err();
        assert!(
            matches!(&error, CoreError::Config(m) if m.contains("hotsampling_factor")),
            "{error:?}"
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
        no_part_files(&paths.profiles_dir());

        profile.overrides = ProfileOverrides::default();
        profile.exe = "  ".into();
        assert!(matches!(
            save_game_profile(&profile),
            Err(CoreError::Config(_))
        ));
        assert_eq!(fs::read_to_string(&file).unwrap(), before);
    }
}
