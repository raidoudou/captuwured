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
    // No longer settings (the enlarged screenshots have one hotkey per
    // factor): never in what is written, so an old file loses them at its
    // next save.
    "hotsampling",
    "hotsampling_factor",
    "upload_auto",
    "upload_screenshots",
    "share_destination",
    "upload_when",
    "fireshare_public",
    "share_strip_voice",
];

/// The keys of `config.toml` the app writes: `None` is the top level, then
/// one entry per table.
const CONFIG_KEYS: &[(Option<&str>, &[&str])] = &[
    (None, &["library_dir", "feedback_sound"]),
    (
        Some("hotkeys"),
        &[
            "clip",
            "screenshot",
            "toggle_buffer",
            "hotsample_x2",
            "hotsample_x3",
            "hotsample_x4",
            // No longer a setting (one hotkey per factor now): dropped at
            // the next save.
            "hotsample_screenshot",
        ],
    ),
    (Some("screenshots"), &["clipboard"]),
    (Some("detection"), &["exclude"]),
    (
        Some("audio"),
        &["input", "input_name", "output", "output_name"],
    ),
    (Some("profile"), PROFILE_KEYS),
    (
        Some("share"),
        &[
            "default_destination",
            "fireshare_url",
            "fireshare_user",
            "discord_limit_mib",
            "upload_limit_mbps",
            "public_ok",
            "youtube_channel",
            "youtube_visibility",
        ],
    ),
    (Some("ui"), &["theme", "style", "language", "anti_uwu", "onboarded"]),
    (Some("sessions"), &["play_time", "notify", "look", "recap_sound"]),
    (Some("cleaning"), &["duplicates", "poor", "old_months", "large_mb"]),
    (Some("remote"), &["enabled"]),
    (Some("addons"), &["check_updates", "catalogue", "last_check"]),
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
        let left_over = match table {
            None => merge_keys(doc.as_table_mut(), Some(fresh.as_table()), keys),
            Some(name) => merge_table(&mut doc, &fresh, name, keys),
        };
        carry_after_table(&mut doc, *table, left_over);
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
    if file.file_name().is_none() {
        return Err(CoreError::Config(format!(
            "{}: the profile has no file",
            profile.exe
        )));
    }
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
    for keys in [GAME_KEYS, PROFILE_KEYS] {
        let left_over = merge_keys(doc.as_table_mut(), Some(fresh.as_table()), keys);
        carry_after_table(&mut doc, None, left_over);
    }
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
/// Returns what [merge_keys] returns.
fn merge_table(doc: &mut DocumentMut, fresh: &DocumentMut, name: &str, keys: &[&str]) -> String {
    let source = fresh.get(name).and_then(Item::as_table_like);
    let has_values = source.is_some_and(|table| keys.iter().any(|key| table.contains_key(key)));
    let present = doc.get(name).is_some_and(|item| item.is_table_like());
    if !present {
        if !has_values {
            return String::new();
        }
        let mut table = Table::new();
        table.decor_mut().set_prefix("\n");
        doc.insert(name, Item::Table(table));
    }
    match doc.get_mut(name).and_then(Item::as_table_like_mut) {
        Some(target) => merge_keys(target, source, keys),
        None => String::new(),
    }
}

/// For each of `keys`: the value of `source` when it has one, else no key.
/// A value equal to the one already there is left as written; a different
/// one takes the place and the decoration (comments) of the old one; a new
/// key goes at the end of the table.
///
/// The lines above a removed key (comments, blank lines: its prefix) are not
/// its own, they are whatever stood between it and the previous key or
/// header. They move to the next key of the table; with none after it, they
/// are returned, for [`carry_after_table`].
fn merge_keys(target: &mut dyn TableLike, source: Option<&dyn TableLike>, keys: &[&str]) -> String {
    let mut left_over = String::new();
    for key in keys {
        let new = source
            .and_then(|table| table.get(key))
            .and_then(Item::as_value);
        let Some(new) = new else {
            if let Some(prefix) = remove_key(target, key) {
                left_over.insert_str(0, &prefix);
            }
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
    left_over
}

/// Removes `key` from `target` and puts its prefix in front of the next
/// key-value of the table. Returns the prefix when no key-value follows (and
/// it is not empty).
fn remove_key(target: &mut dyn TableLike, key: &str) -> Option<String> {
    let prefix = target
        .key(key)
        .and_then(|k| k.leaf_decor().prefix())
        .and_then(|p| p.as_str())
        .unwrap_or("")
        .to_string();
    let next = target
        .iter()
        .skip_while(|(k, _)| *k != key)
        .skip(1)
        .find(|(_, item)| item.is_value())
        .map(|(k, _)| k.to_string());
    target.remove(key)?;
    if prefix.is_empty() {
        return None;
    }
    match next.and_then(|next| target.key_mut(&next)) {
        Some(mut next) => {
            let decor = next.leaf_decor_mut();
            let joined = format!(
                "{prefix}{}",
                decor.prefix().and_then(|p| p.as_str()).unwrap_or("")
            );
            decor.set_prefix(joined);
            None
        }
        None => Some(prefix),
    }
}

/// Puts `text` (prefixes of removed keys, from [`merge_keys`]) where it
/// stood: in front of the first table header after the table `name` (`None`:
/// the top level), else at the end of the document.
fn carry_after_table(doc: &mut DocumentMut, name: Option<&str>, text: String) {
    fn headers(table: &Table, path: &mut Vec<String>, out: &mut Vec<(isize, Vec<String>)>) {
        for (key, item) in table.iter() {
            if let Item::Table(sub) = item {
                path.push(key.to_string());
                if !sub.is_implicit()
                    && !sub.is_dotted()
                    && let Some(position) = sub.position()
                {
                    out.push((position, path.clone()));
                }
                headers(sub, path, out);
                path.pop();
            }
        }
    }

    if text.is_empty() {
        return;
    }
    let after = match name {
        None => None,
        Some(name) => match doc
            .get(name)
            .and_then(Item::as_table)
            .and_then(Table::position)
        {
            Some(position) => Some(position),
            // Inline or dotted table, no header: keep the text at the end.
            None => Some(isize::MAX),
        },
    };
    let mut found = Vec::new();
    headers(doc.as_table(), &mut Vec::new(), &mut found);
    let next = found
        .into_iter()
        .filter(|(position, _)| after.is_none_or(|after| *position > after))
        .min_by_key(|(position, _)| *position);
    if let Some((_, path)) = next {
        let mut table = doc.as_table_mut();
        for key in &path {
            match table.get_mut(key) {
                Some(Item::Table(sub)) => table = sub,
                _ => return,
            }
        }
        let decor = table.decor_mut();
        let joined = format!(
            "{text}{}",
            decor.prefix().and_then(|p| p.as_str()).unwrap_or("")
        );
        decor.set_prefix(joined);
    } else {
        let joined = format!("{text}{}", doc.trailing().as_str().unwrap_or(""));
        doc.set_trailing(joined);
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
pub(crate) fn write_atomically(file: &Path, text: &str) -> Result<(), CoreError> {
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
        ProfileOverrides, Resolution, UploadWhen, add_game_profile, find_profile,
        load_game_profiles,
    };
    use crate::config::{DEFAULT_CONFIG, KeptVisibility, ShareConfig, Theme, load_config};
    use crate::settings::Codec;

    fn temp_paths() -> (tempfile::TempDir, ConfigPaths) {
        let temp = tempfile::tempdir().unwrap();
        let paths = ConfigPaths {
            dir: temp.path().join("Captuwured"),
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
        config.ui.theme = Theme::SystemDark;
        save_config(&paths, &config).unwrap();
        let text = read_config(&paths);
        assert_eq!(
            text,
            "# mes réglages\nfeedback_sound = false\n\n[hotkeys]\nclip = \"Alt+F10\"\n\
             screenshot = \"Alt+F1\"\ntoggle_buffer = \"Alt+F9\"\n\
             hotsample_x2 = \"Alt+F2\"\nhotsample_x3 = \"Alt+F3\"\n\
             hotsample_x4 = \"Alt+F5\"\n\n[screenshots]\n\
             clipboard = false\n\n[detection]\nexclude = []\n\n[profile]\nauto_buffer = true\n\
             buffer_seconds = 30\nresolution = \"native\"\nfps = 60\nbitrate_mbps = \"auto\"\n\
             codec = \"hevc\"\ntracks = [\"mix\", \"game\", \"voice\", \"mic\", \"gvm\"]\n\
             mic = true\nvoice = true\n\n\
             [share]\ndefault_destination = \"fireshare\"\ndiscord_limit_mib = 20\n\
             upload_limit_mbps = 5.0\npublic_ok = []\n\n\
             [ui]\ntheme = \"system-dark\"\nstyle = \"windows11\"\nlanguage = \"system\"\n\
             anti_uwu = false\nonboarded = false\n\n\
             [sessions]\nplay_time = true\nnotify = true\n\
             look = \"film\"\nrecap_sound = true\n\n\
             [cleaning]\nduplicates = true\npoor = true\nold_months = 12\nlarge_mb = 500\n\n\
             [remote]\nenabled = true\n\n\
             [addons]\ncheck_updates = true\n"
        );
        assert_eq!(load_config(&paths).unwrap().ui.theme, Theme::SystemDark);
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
    fn a_language_chosen_changes_its_line_only() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, DEFAULT_CONFIG);
        let mut config = Config::default();
        config.ui.language = "fr".into();
        save_config(&paths, &config).unwrap();
        let text = read_config(&paths);
        let changed = changed_lines(DEFAULT_CONFIG, &text);
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert!(
            changed[0].0.starts_with("language = \"system\""),
            "{changed:?}"
        );
        assert!(changed[0].1.starts_with("language = \"fr\""), "{changed:?}");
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
    fn removing_an_uncommented_library_dir_keeps_the_header() {
        let (_temp, paths) = temp_paths();
        let model = DEFAULT_CONFIG.replace("\r\n", "\n");
        let uncommented = model.replace("# library_dir = 'D:\\Clips'", "library_dir = 'D:\\Clips'");
        assert_ne!(uncommented, model);
        write_config(&paths, &uncommented);
        save_config(&paths, &Config::default()).unwrap();
        assert_eq!(
            read_config(&paths),
            uncommented.replace("library_dir = 'D:\\Clips'\n", "")
        );
        assert_eq!(load_config(&paths).unwrap(), Config::default());
    }

    #[test]
    fn the_comment_above_the_last_key_of_a_table_stays_before_the_next_header() {
        let (_temp, paths) = temp_paths();
        let model = DEFAULT_CONFIG.replace("\r\n", "\n");
        let share = "\n# Sharing. The token";
        let set = model.replace(
            share,
            &format!("\n# copies without voice\nshare_strip_voice = false\n{share}"),
        );
        assert_ne!(set, model);
        write_config(&paths, &set);
        save_config(&paths, &Config::default()).unwrap();
        assert_eq!(
            read_config(&paths),
            set.replace("share_strip_voice = false\n", "")
        );
        // [profile] last in the file: the comment stays at the end.
        let start = set.find(share).unwrap();
        let tables = set[start..].to_string();
        let last = set.replace(&tables, "").replace(
            "# Default profile",
            &format!("{}\n# Default profile", tables.trim()),
        );
        let last = format!("{last}# end of file\n");
        assert_ne!(last, set);
        assert!(
            last.contains("share_strip_voice = false\n# end of file\n"),
            "{last}"
        );
        write_config(&paths, &last);
        save_config(&paths, &Config::default()).unwrap();
        assert_eq!(
            read_config(&paths),
            last.replace("share_strip_voice = false\n", "")
        );
    }

    #[test]
    fn crlf_files_stay_crlf() {
        let (_temp, paths) = temp_paths();
        let crlf = DEFAULT_CONFIG.replace("\r\n", "\n").replace('\n', "\r\n");
        write_config(&paths, &crlf);
        let mut config = Config::default();
        config.ui.theme = Theme::SystemLight;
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
        config.hotkeys.hotsample_x3 = "Ctrl+Shift+F2".into();
        // An enlarged screenshot hotkey left empty stays empty.
        config.hotkeys.hotsample_x4 = String::new();
        config.screenshots.clipboard = true;
        config.detection.exclude = vec!["obs64.exe".into(), "Discord.exe".into()];
        config.profile.upload_auto = Some(true);
        config.profile.upload_screenshots = Some(true);
        config.profile.share_destination = Some("sxcu:catbox.moe".into());
        config.profile.upload_when = Some(UploadWhen::Now);
        config.profile.fireshare_public = Some(true);
        config.profile.share_strip_voice = Some(true);
        config.profile.resolution = Some(Resolution::Height(1080));
        config.share = ShareConfig {
            default_destination: "discord".into(),
            fireshare_url: Some("https://clips.example.com".into()),
            fireshare_user: Some("admin".into()),
            discord_limit_mib: 50,
            upload_limit_mbps: 2.5,
            public_ok: vec!["catbox.moe".into()],
            youtube_channel: Some("Ma chaîne".into()),
            youtube_visibility: Some(KeptVisibility::Private),
        };
        config.ui.theme = Theme::SystemLight;
        config.ui.language = "fr".into();
        save_config(&paths, &config).unwrap();
        assert_eq!(load_config(&paths).unwrap(), config);
        // Every key of a game file too.
        let file = add_game_profile(&paths, "Game.exe", None).unwrap();
        let profile = GameProfile {
            exe: "Game.exe".into(),
            name: Some("Le jeu".into()),
            overrides: config.profile.clone(),
            file,
        };
        save_game_profile(&profile).unwrap();
        assert_eq!(load_game_profiles(&paths).0, [profile]);
    }

    #[test]
    fn share_section_round_trips_and_keeps_comments() {
        let (_temp, paths) = temp_paths();
        write_config(&paths, DEFAULT_CONFIG);
        let mut config = Config::default();
        config.share.default_destination = "sxcu:catbox.moe".into();
        config.share.fireshare_url = Some("https://clips.example.com".into());
        config.share.fireshare_user = Some("admin".into());
        config.share.discord_limit_mib = 500;
        config.share.upload_limit_mbps = 5.1;
        config.share.public_ok = vec!["catbox.moe".into()];
        config.profile.upload_when = Some(UploadWhen::AfterGame);
        save_config(&paths, &config).unwrap();
        // LF only (the checkout may give the model CRLF line ends).
        let text = read_config(&paths).replace("\r\n", "\n");
        assert_eq!(load_config(&paths).unwrap(), config);
        assert!(
            text.contains("upload_limit_mbps = 5.1  # upload rate"),
            "{text}"
        );
        assert!(text.contains("discord_limit_mib = 500\n"), "{text}");
        assert!(text.contains("upload_when = \"after_game\"\n"), "{text}");
        // The comments of the model are all still there.
        for line in DEFAULT_CONFIG
            .lines()
            .filter(|l| l.trim_start().starts_with('#'))
        {
            assert!(text.contains(line), "{line:?} lost:\n{text}");
        }
        // Back to the defaults: the model again, byte for byte.
        save_config(&paths, &Config::default()).unwrap();
        assert_eq!(read_config(&paths), DEFAULT_CONFIG);
        // Values refused by the checks are not written.
        let mut bad = Config::default();
        bad.share.discord_limit_mib = 0;
        assert!(matches!(
            save_config(&paths, &bad),
            Err(CoreError::Config(m)) if m.contains("discord_limit_mib")
        ));
        assert_eq!(read_config(&paths), DEFAULT_CONFIG);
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
        profile.overrides.mic = Some(false);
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
    fn a_game_override_reset_to_inherited_keeps_the_comment_above_it() {
        let (_temp, paths) = temp_paths();
        let file = paths.profiles_dir().join("Game.toml");
        fs::create_dir_all(paths.profiles_dir()).unwrap();
        let original = "# Mon jeu\nexe = \"Game.exe\"\n\n# trop lourd en 4K\nfps = 30\n\
                        codec = \"h264\" # AMF plante en HEVC\n\n# essai du 12/12\nmic = false\n";
        fs::write(&file, original).unwrap();
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut profile = profiles[0].clone();
        // A key followed by another: its comment goes onto the next key.
        profile.overrides.fps = None;
        save_game_profile(&profile).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            original.replace("fps = 30\n", "")
        );
        // The last key: its comment stays at the end of the file.
        profile.overrides.mic = None;
        save_game_profile(&profile).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            original
                .replace("fps = 30\n", "")
                .replace("mic = false\n", "")
        );
        assert_eq!(load_game_profiles(&paths).0, [profile]);
    }

    #[test]
    fn the_old_hotsampling_keys_go_at_the_next_save() {
        // A game file of before one hotkey per factor.
        let (_temp, paths) = temp_paths();
        let file = paths.profiles_dir().join("Game.toml");
        fs::create_dir_all(paths.profiles_dir()).unwrap();
        let original = "exe = \"Game.exe\"\nhotsampling = true\nhotsampling_factor = 3\nfps = 30\n";
        fs::write(&file, original).unwrap();
        let (profiles, warnings) = load_game_profiles(&paths);
        assert!(warnings.is_empty(), "{warnings:?}");
        let mut profile = profiles[0].clone();
        profile.overrides.fps = Some(60);
        save_game_profile(&profile).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "exe = \"Game.exe\"\nfps = 60\n"
        );
        assert_eq!(load_game_profiles(&paths).0, [profile]);

        // And in config.toml: the old hotkey and the old factor.
        let old = "[hotkeys]\nclip = \"Alt+F10\"\nscreenshot = \"Alt+F1\"\n\
                   hotsample_screenshot = \"Ctrl+F7\" # enlarged\ntoggle_buffer = \"Alt+F9\"\n\n\
                   [profile]\nfps = 60\nhotsampling = true\nhotsampling_factor = 3\nmic = true\n";
        write_config(&paths, old);
        let config = load_config(&paths).unwrap();
        assert_eq!(config.hotkeys.hotsample_x2, "Alt+F2");
        assert_eq!(config.hotkeys.hotsample_x3, "Ctrl+F7");
        assert_eq!(config.hotkeys.hotsample_x4, "Alt+F5");
        save_config(&paths, &config).unwrap();
        let text = read_config(&paths);
        assert!(
            text.contains(
                "[hotkeys]\nclip = \"Alt+F10\"\nscreenshot = \"Alt+F1\"\n\
                 toggle_buffer = \"Alt+F9\"\nhotsample_x2 = \"Alt+F2\"\n\
                 hotsample_x3 = \"Ctrl+F7\"\nhotsample_x4 = \"Alt+F5\"\n\n\
                 [profile]\nfps = 60\nmic = true\n"
            ),
            "{text}"
        );
        assert!(!text.contains("hotsample_screenshot"), "{text}");
        assert!(!text.contains("hotsampling"), "{text}");
        assert_eq!(load_config(&paths).unwrap(), config);
    }

    #[test]
    fn a_game_profile_without_a_file_is_refused() {
        let profile = GameProfile {
            exe: "Game.exe".into(),
            name: None,
            overrides: ProfileOverrides::default(),
            file: PathBuf::new(),
        };
        assert!(matches!(
            save_game_profile(&profile),
            Err(CoreError::Config(_))
        ));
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
            fps: Some(0),
            ..ProfileOverrides::default()
        };
        let error = save_game_profile(&profile).unwrap_err();
        assert!(
            matches!(&error, CoreError::Config(m) if m.contains("fps")),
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
