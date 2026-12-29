//! Translations of what the app shows itself (tray menu, toasts, native
//! dialogs, errors sent to the windows), and the catalogs the front gets.
//!
//! One catalog per language, `app/locales/<code>.json`: a flat JSON object
//! of dotted keys, plus `"_language"` (its native name) and `"_code"`.
//! English (`en.json`) is the source and the fallback: a key a language
//! lacks shows its English text. English and French are built in; a
//! language pack, `%APPDATA%\Captuwured\languages\<code>.json` (same
//! format), adds a language or overrides keys of French (never English:
//! `en.json` is refused, a regional English is `en-GB.json`). Its file name
//! must be a BCP 47 tag (`de`, `pt-BR`, `zh-Hant`), its size at most
//! [`PACK_MAX_BYTES`]. A broken pack, or a key of one that does not match
//! English, is logged and left out: the app never stops for it.
//!
//! Known gap: in Rust, plurals and number formatting know French and
//! English only; a pack of another language gets the English rules here
//! (« 1 » singular, `1,234.5`), while the front uses `Intl` for it.
//!
//! # How to add a string
//!
//! 1. Add the key to `app/locales/en.json` (English, sentence case) and to
//!    `app/locales/fr.json` (French). Keys: `<area>.<part>.<item>`, lower
//!    snake case segments: `tray.open_library`,
//!    `settings.general.theme.title`, `toast.clip_saved`, `error.export.disk_full`.
//! 2. Parameters are written `{name}` in the text and given by name:
//!    `tr("tray.save_clip", &[("hotkey", &hotkeys.clip)])`. Every language
//!    must use the same parameters as English (a test checks it).
//! 3. A text that depends on a number has two keys, `<key>.one` and
//!    `<key>.other`, and is read with
//!    `tr_count("common.clip_count", n, &[])`: `{count}` is the number,
//!    written as the language writes it. English uses `.one` for 1 only,
//!    French for 0 and 1.
//! 4. A decimal number inside a text: [`number`] (`1.5` in English, `1,5`
//!    in French), then pass it as a parameter.
//!
//! A key used with a literal in `tr("…")` / `tr_count("…")` must exist in
//! `en.json`: a test reads the sources and fails otherwise.
//!
//! The language in use is global ([`set_language`], [`apply`]); [`tr`]
//! reads it from any thread. In this crate's unit tests it is per thread
//! (each test starts in English and may switch freely; a thread the test
//! spawns does not see the test's language and speaks English), and the
//! Windows language is taken to be `en-US`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

use clipper_core::config::LANGUAGE_SYSTEM;
use serde::Serialize;
use serde_json::Value;

/// Event sent to every window when the language changes; payload
/// [`LanguageView`].
pub const LANGUAGE_CHANGED: &str = "language-changed";

/// The folder of the language packs, in the settings folder.
pub const PACKS_DIR: &str = "languages";

/// The largest language pack read (the full English catalog is a small
/// fraction of it): a bigger file is refused.
pub const PACK_MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The source language, and the fallback of every other.
pub const ENGLISH: &str = "en";

/// The catalogs built in, English first.
const BUILTIN: [(&str, &str); 2] = [
    ("en", include_str!("../../locales/en.json")),
    ("fr", include_str!("../../locales/fr.json")),
];

/// The plural categories a pack may add to a key whose `.other` English
/// has (only `one` and `other` are chosen in Rust; the front follows
/// `Intl.PluralRules`).
const PLURAL_CATEGORIES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

/// The name of the app as the catalogs write it, and with « Anti-UwU »
/// (`[ui] anti_uwu`).
const NAME: &str = "Captuwured";
const ANTI_UWU_NAME: &str = "CaptUuURed";

/// Named parameters of a text: `&[("hotkey", &"Alt+F10"), ("count", &3)]`.
pub type Params<'a> = [(&'a str, &'a dyn Display)];

/// A language of the Settings list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LanguageChoice {
    /// `en`, `fr`, a pack's code.
    pub code: String,
    /// Its own name (`English`, `Français`).
    pub name: String,
}

/// What the front needs to translate: `language_get`, and the payload of
/// [`LANGUAGE_CHANGED`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LanguageView {
    /// The language in use.
    pub code: String,
    /// The language `system` stands for now (for « System (English) »).
    pub system: String,
    /// English, French, then the packs.
    pub languages: Vec<LanguageChoice>,
    /// The texts of `code` (without the `_` keys).
    pub catalog: BTreeMap<String, String>,
    /// The English texts, for the keys `catalog` lacks.
    pub fallback: BTreeMap<String, String>,
    /// « Anti-UwU »: the texts already have the other name, the front
    /// draws it in the logo.
    pub anti_uwu: bool,
}

/// One language: its texts by key.
#[derive(Debug, Clone)]
struct Catalog {
    code: String,
    name: String,
    entries: HashMap<String, String>,
}

/// Every language the app has: English first, French, then the packs.
#[derive(Debug, Clone)]
pub struct Catalogs {
    languages: Vec<Catalog>,
    /// The codes of the language add-ons left out because a hand pack has
    /// the same language.
    hidden: Vec<String>,
}

/// The texts of one language, English behind them.
#[derive(Debug, Clone)]
pub struct Translator {
    code: String,
    anti_uwu: bool,
    own: Arc<HashMap<String, String>>,
    english: Arc<HashMap<String, String>>,
}

/// The text of a pack file, refused past [`PACK_MAX_BYTES`].
fn read_pack(file: &Path) -> Result<String, String> {
    match std::fs::metadata(file) {
        Ok(meta) if meta.len() > PACK_MAX_BYTES => Err(format!(
            "{} bytes, more than the {PACK_MAX_BYTES} a pack may have",
            meta.len()
        )),
        _ => std::fs::read_to_string(file).map_err(|e| e.to_string()),
    }
}

impl Catalog {
    /// Reads a catalog file. `Err`: not a JSON object. The values that are
    /// not text are left out, with why.
    fn parse(text: &str) -> Result<(Catalog, Vec<String>), String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let object: serde_json::Map<String, Value> =
            serde_json::from_str(text).map_err(|e| format!("not a JSON object: {e}"))?;
        let mut catalog = Catalog {
            code: String::new(),
            name: String::new(),
            entries: HashMap::with_capacity(object.len()),
        };
        let mut left_out = Vec::new();
        for (key, value) in object {
            let Value::String(text) = value else {
                left_out.push(format!("{key}: not a text"));
                continue;
            };
            match key.as_str() {
                "_code" => catalog.code = text,
                "_language" => catalog.name = text,
                // Room for more metadata.
                _ if key.starts_with('_') => {}
                _ => {
                    catalog.entries.insert(key, text);
                }
            }
        }
        Ok((catalog, left_out))
    }
}

impl Catalogs {
    /// English and French.
    pub fn builtin() -> Self {
        let languages = BUILTIN
            .iter()
            .map(|(code, text)| {
                let catalog = match Catalog::parse(text) {
                    Ok((catalog, _)) => catalog,
                    // Checked by the tests: never at run time.
                    Err(e) => {
                        tracing::error!("built-in catalog {code}: {e}");
                        Catalog {
                            code: String::new(),
                            name: String::new(),
                            entries: HashMap::new(),
                        }
                    }
                };
                Catalog {
                    code: (*code).into(),
                    name: if catalog.name.is_empty() {
                        (*code).into()
                    } else {
                        catalog.name
                    },
                    entries: catalog.entries,
                }
            })
            .collect();
        Catalogs {
            languages,
            hidden: Vec::new(),
        }
    }

    /// The codes of the language add-ons hidden by a hand pack.
    pub fn hidden(&self) -> &[String] {
        &self.hidden
    }

    /// English and French, the hand packs of `packs_dir`
    /// ([`Catalogs::load_hand_packs`]), then the packs of the language
    /// add-ons `addon_packs` (code, file). An add-on only adds a language:
    /// one for English or French is refused, one whose language a hand pack
    /// has is hidden by it. Both go to the log.
    pub fn load(packs_dir: &Path, addon_packs: &[(String, PathBuf)]) -> Self {
        let mut catalogs = Catalogs::load_hand_packs(packs_dir);
        let hand: BTreeSet<String> = catalogs.languages[BUILTIN.len()..]
            .iter()
            .map(|language| language.code.to_ascii_lowercase())
            .collect();
        for (code, file) in addon_packs {
            let Some(canonical) = canonical_code(code) else {
                tracing::warn!(
                    "language add-on {}: \"{code}\" is not a language tag",
                    file.display()
                );
                continue;
            };
            if BUILTIN
                .iter()
                .any(|(builtin, _)| builtin.eq_ignore_ascii_case(&canonical))
            {
                tracing::warn!(
                    "language add-on {}: {canonical} is built in, an add-on only adds a language",
                    file.display()
                );
                continue;
            }
            if hand.contains(&canonical.to_ascii_lowercase()) {
                tracing::info!(
                    "language add-on {}: hidden by languages\\{canonical}.json",
                    file.display()
                );
                catalogs.hidden.push(canonical);
                continue;
            }
            match read_pack(file).and_then(|text| catalogs.add_pack(&canonical, &text)) {
                Ok(left_out) => {
                    tracing::info!("language add-on {} loaded", file.display());
                    for why in left_out {
                        tracing::warn!("language add-on {}: left out: {why}", file.display());
                    }
                }
                Err(why) => tracing::warn!("language add-on {} ignored: {why}", file.display()),
            }
        }
        catalogs
    }

    /// English and French, then every `<code>.json` of `packs_dir` (by
    /// file name). A pack that cannot be read is left out, a key of one
    /// that does not match English too; both go to the log.
    fn load_hand_packs(packs_dir: &Path) -> Self {
        let mut catalogs = Catalogs::builtin();
        let mut files: Vec<_> = match std::fs::read_dir(packs_dir) {
            Ok(entries) => entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
                })
                .collect(),
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!("language packs not read ({}): {e}", packs_dir.display());
                }
                return catalogs;
            }
        };
        files.sort();
        for file in files {
            let code = file
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            let added = read_pack(&file).and_then(|text| catalogs.add_pack(&code, &text));
            match added {
                Ok(left_out) => {
                    tracing::info!("language pack {} loaded", file.display());
                    for why in left_out {
                        tracing::warn!("language pack {}: left out: {why}", file.display());
                    }
                }
                Err(why) => tracing::warn!("language pack {} ignored: {why}", file.display()),
            }
        }
        catalogs
    }

    /// Adds the pack `text` of the file `<file_code>.json`: a new language,
    /// or keys over those of French or of another pack. `Err`: the whole
    /// pack is refused (why): its name is not a BCP 47 language tag, or it
    /// is `en` (English is built in, the source of every other: a variant
    /// is a pack of its own, `en-GB`). `Ok`: what was left out of it. The
    /// code is kept in its canonical case (`pt-BR`, `zh-Hant`).
    pub fn add_pack(&mut self, file_code: &str, text: &str) -> Result<Vec<String>, String> {
        let Some(file_code) = canonical_code(file_code) else {
            return Err(format!(
                "\"{file_code}\" is not a language tag (fr, pt-BR, zh-Hant…)"
            ));
        };
        let file_code = file_code.as_str();
        if file_code == ENGLISH {
            return Err(
                "English is built in and cannot be replaced: name a regional variant \
                 en-GB.json, en-AU.json…"
                    .into(),
            );
        }
        let (pack, mut left_out) = Catalog::parse(text)?;
        if !pack.code.is_empty() && !pack.code.eq_ignore_ascii_case(file_code) {
            return Err(format!(
                "its _code \"{}\" is not its file name \"{file_code}\"",
                pack.code
            ));
        }
        let english = &self.languages[0].entries;
        let mut entries = HashMap::with_capacity(pack.entries.len());
        for (key, text) in pack.entries {
            let source = english.get(&key).or_else(|| {
                // A plural category English does not use (`few`, `many`…).
                let (base, category) = key.rsplit_once('.')?;
                PLURAL_CATEGORIES
                    .contains(&category)
                    .then(|| english.get(&format!("{base}.other")))
                    .flatten()
            });
            match source {
                None => left_out.push(format!("{key}: no such key in English")),
                Some(source) if params_of(source) != params_of(&text) => left_out.push(format!(
                    "{key}: parameters {:?} instead of {:?}",
                    params_of(&text),
                    params_of(source)
                )),
                Some(_) => {
                    entries.insert(key, text);
                }
            }
        }
        match self.find(file_code) {
            Some(i) => {
                tracing::info!("language pack {file_code}: over the texts already there");
                let language = &mut self.languages[i];
                language.entries.extend(entries);
                if !pack.name.is_empty() {
                    language.name = pack.name;
                }
            }
            None => self.languages.push(Catalog {
                code: file_code.into(),
                name: if pack.name.is_empty() {
                    file_code.into()
                } else {
                    pack.name
                },
                entries,
            }),
        }
        Ok(left_out)
    }

    /// The index of the catalog of `code`, whatever its case.
    fn find(&self, code: &str) -> Option<usize> {
        self.languages
            .iter()
            .position(|language| language.code.eq_ignore_ascii_case(code))
    }

    /// The catalog for the language tag `tag`: its own (`pt-BR`), else that
    /// of its first part (`fr-CA` → `fr`).
    fn matching(&self, tag: &str) -> Option<usize> {
        let tag = tag.trim();
        if !is_language_code(&tag.replace('_', "-")) {
            return None;
        }
        self.find(tag)
            .or_else(|| self.find(tag.split(['-', '_']).next().unwrap_or(tag)))
    }

    /// The code a `language` setting stands for: `system` (or empty) is the
    /// Windows display language `windows` when there is a catalog for it
    /// (`fr-CA` → `fr`), a code is itself (`fr-FR` → `fr`), and anything
    /// without a catalog is English.
    pub fn resolve(&self, setting: &str, windows: Option<&str>) -> String {
        let setting = setting.trim();
        let found = if setting.is_empty() || setting.eq_ignore_ascii_case(LANGUAGE_SYSTEM) {
            windows.and_then(|tag| self.matching(tag))
        } else {
            self.matching(setting)
        };
        found.map_or_else(|| ENGLISH.into(), |i| self.languages[i].code.clone())
    }

    /// English, French, then the packs.
    pub fn choices(&self) -> Vec<LanguageChoice> {
        self.languages
            .iter()
            .map(|language| LanguageChoice {
                code: language.code.clone(),
                name: language.name.clone(),
            })
            .collect()
    }

    /// The text of `key` (without parameters filled) in every language that
    /// has it, English first, each once.
    pub fn every_text(&self, key: &str) -> Vec<String> {
        let mut texts: Vec<String> = Vec::new();
        for language in &self.languages {
            if let Some(text) = language.entries.get(key)
                && !texts.contains(text)
            {
                texts.push(text.clone());
            }
        }
        texts
    }

    /// The texts of `code` (English when there is no such catalog).
    pub fn translator(&self, code: &str) -> Translator {
        let english = &self.languages[0];
        let language = self.find(code).map_or(english, |i| &self.languages[i]);
        Translator {
            code: language.code.clone(),
            anti_uwu: false,
            own: Arc::new(language.entries.clone()),
            english: Arc::new(english.entries.clone()),
        }
    }
}

/// Whether `code` is a BCP 47 language tag the app can use (see
/// [`canonical_code`]).
fn is_language_code(code: &str) -> bool {
    canonical_code(code).is_some()
}

/// `code` in the canonical case of BCP 47 (`pt-BR`, `zh-Hant-TW`), or
/// `None` when it is not a tag of the shape language (2-3 letters),
/// then an optional script (4 letters), region (2 letters or 3 digits),
/// and variants (5-8 letters or digits, or a digit and 3 more), none
/// twice. What `Intl` of the front accepts, so a pack never breaks it.
fn canonical_code(code: &str) -> Option<String> {
    let mut parts = code.split('-');
    let language = parts.next()?;
    if !(2..=3).contains(&language.len()) || !language.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut out = language.to_ascii_lowercase();
    // 0: a script may come, 1: a region may come, 2: variants only.
    let mut stage = 0;
    let mut variants: Vec<String> = Vec::new();
    for part in parts {
        let letters = part.chars().all(|c| c.is_ascii_alphabetic());
        let digits = part.chars().all(|c| c.is_ascii_digit());
        let alnum = part.chars().all(|c| c.is_ascii_alphanumeric());
        out.push('-');
        if stage == 0 && part.len() == 4 && letters {
            out.push_str(&part[..1].to_ascii_uppercase());
            out.push_str(&part[1..].to_ascii_lowercase());
            stage = 1;
        } else if stage <= 1 && ((part.len() == 2 && letters) || (part.len() == 3 && digits)) {
            out.push_str(&part.to_ascii_uppercase());
            stage = 2;
        } else if alnum
            && ((5..=8).contains(&part.len())
                || (part.len() == 4 && part.starts_with(|c: char| c.is_ascii_digit())))
        {
            let variant = part.to_ascii_lowercase();
            if variants.contains(&variant) {
                return None;
            }
            out.push_str(&variant);
            variants.push(variant);
            stage = 2;
        } else {
            return None;
        }
    }
    Some(out)
}

/// The parameters `{name}` of a text.
fn params_of(text: &str) -> BTreeSet<&str> {
    let mut params = BTreeSet::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        rest = &rest[open + 1..];
        match rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            Some(end) if end > 0 && rest[end..].starts_with('}') => {
                params.insert(&rest[..end]);
                rest = &rest[end + 1..];
            }
            _ => {}
        }
    }
    params
}

/// `text` with its parameters replaced by their values, in one pass (a
/// value is never read for parameters). A parameter without a value stays
/// as written.
fn fill(text: &str, params: &Params) -> String {
    if params.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let name_end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(after.len());
        let name = &after[..name_end];
        let value = (name_end > 0 && after[name_end..].starts_with('}'))
            .then(|| params.iter().find(|(n, _)| *n == name))
            .flatten();
        match value {
            Some((_, value)) => {
                out.push_str(&value.to_string());
                rest = &after[name_end + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The first part of a language tag, in lower case: `fr` of `fr-CA`.
fn primary(code: &str) -> String {
    code.split(['-', '_'])
        .next()
        .unwrap_or(code)
        .to_ascii_lowercase()
}

impl Translator {
    pub fn code(&self) -> &str {
        &self.code
    }

    /// These texts with the name of « Anti-UwU » when it is on. In the
    /// texts, not in what fills them: a path keeps its folder.
    fn named(mut self, anti_uwu: bool) -> Self {
        if anti_uwu {
            for texts in [&mut self.own, &mut self.english] {
                for text in Arc::make_mut(texts).values_mut() {
                    if text.contains(NAME) {
                        *text = text.replace(NAME, ANTI_UWU_NAME);
                    }
                }
            }
        }
        self.anti_uwu = anti_uwu;
        self
    }

    /// The text of `key` with `params` in it; English when this language
    /// lacks it, and the key itself when English does too (logged).
    pub fn text(&self, key: &str, params: &Params) -> String {
        match self.own.get(key).or_else(|| self.english.get(key)) {
            Some(text) => fill(text, params),
            None => {
                tracing::warn!("no text for the key {key}");
                key.to_string()
            }
        }
    }

    /// The plural category of `n`: French says « 0 clip », English
    /// « 0 clips ».
    fn category(&self, n: u64) -> &'static str {
        let one = match primary(&self.code).as_str() {
            "fr" => n <= 1,
            _ => n == 1,
        };
        if one { "one" } else { "other" }
    }

    /// The text of `key.one` or `key.other` for `n`, `{count}` being `n`
    /// written as the language writes numbers.
    pub fn count(&self, key: &str, n: u64, params: &Params) -> String {
        let chosen = format!("{key}.{}", self.category(n));
        let other = format!("{key}.other");
        let text = [&self.own, &self.english]
            .into_iter()
            .find_map(|texts| texts.get(&chosen).or_else(|| texts.get(&other)));
        let Some(text) = text else {
            tracing::warn!("no text for the key {key}.other");
            return chosen;
        };
        let count = self.number(n as f64, 0);
        let mut all: Vec<(&str, &dyn Display)> = vec![("count", &count)];
        all.extend_from_slice(params);
        fill(text, &all)
    }

    /// `value` with `decimals` digits, as this language writes it:
    /// `1,234.5` in English, `1 234,5` in French (narrow no-break space).
    pub fn number(&self, value: f64, decimals: usize) -> String {
        let (group, decimal) = match primary(&self.code).as_str() {
            "fr" => ("\u{202f}", ","),
            _ => (",", "."),
        };
        let fixed = format!("{:.decimals$}", value.abs());
        let (int, frac) = fixed.split_once('.').unwrap_or((&fixed, ""));
        let mut out = String::with_capacity(fixed.len() + 8);
        if value < 0.0 && fixed.chars().any(|c| c.is_ascii_digit() && c != '0') {
            out.push('-');
        }
        for (i, digit) in int.chars().enumerate() {
            if i > 0 && (int.len() - i) % 3 == 0 {
                out.push_str(group);
            }
            out.push(digit);
        }
        if !frac.is_empty() {
            out.push_str(decimal);
            out.push_str(frac);
        }
        out
    }

    /// What the front needs, `system` being the language that stands for.
    fn view(&self, catalogs: &Catalogs, system: String) -> LanguageView {
        let sorted = |texts: &HashMap<String, String>| {
            texts
                .iter()
                .map(|(key, text)| (key.clone(), text.clone()))
                .collect()
        };
        LanguageView {
            code: self.code.clone(),
            system,
            languages: catalogs.choices(),
            catalog: sorted(&self.own),
            fallback: sorted(&self.english),
            anti_uwu: self.anti_uwu,
        }
    }
}

// The app's languages and the one in use.

/// `None` until [`init`]: the built-in languages. Not used by the tests
/// (`TEST_CATALOGS`).
#[cfg_attr(test, allow(dead_code))]
static CATALOGS: RwLock<Option<Arc<Catalogs>>> = RwLock::new(None);

/// The built-in languages, made once.
fn builtin_catalogs() -> Arc<Catalogs> {
    static BUILTIN_CATALOGS: OnceLock<Arc<Catalogs>> = OnceLock::new();
    BUILTIN_CATALOGS
        .get_or_init(|| Arc::new(Catalogs::builtin()))
        .clone()
}

/// `None` until a language is set: English. Not used by the tests
/// (`TEST_CURRENT`).
#[cfg_attr(test, allow(dead_code))]
static CURRENT: RwLock<Option<Arc<Translator>>> = RwLock::new(None);

#[cfg(test)]
thread_local! {
    /// The language of a test: one per thread, so tests never see each
    /// other's.
    static TEST_CURRENT: std::cell::RefCell<Option<Arc<Translator>>> =
        const { std::cell::RefCell::new(None) };
    /// The languages of a test, as [`TEST_CURRENT`].
    static TEST_CATALOGS: std::cell::RefCell<Option<Arc<Catalogs>>> =
        const { std::cell::RefCell::new(None) };
}

/// Reads the language packs of `packs_dir` (`%APPDATA%\Captuwured\languages`)
/// and of the language add-ons `addon_packs` (code, file): at start-up,
/// before anything is translated.
pub fn init(packs_dir: &Path, addon_packs: &[(String, PathBuf)]) {
    set_catalogs(Arc::new(Catalogs::load(packs_dir, addon_packs)));
}

/// Reads the languages again (a language add-on installed, updated or
/// removed), without a restart. The language in use stays when it still
/// exists, with its new texts; otherwise it is English. Sends nothing: the
/// caller sends [`LANGUAGE_CHANGED`] with [`view`].
pub fn reload(packs_dir: &Path, addon_packs: &[(String, PathBuf)]) {
    let catalogs = Arc::new(Catalogs::load(packs_dir, addon_packs));
    let Translator { code, anti_uwu, .. } = (*current()).clone();
    let kept = catalogs.find(&code).map_or_else(
        || ENGLISH.to_owned(),
        |i| catalogs.languages[i].code.clone(),
    );
    let translator = Arc::new(catalogs.translator(&kept).named(anti_uwu));
    set_catalogs(catalogs);
    replace_current(translator);
    tracing::info!("languages read again; language: {kept}");
}

/// The codes of the language add-ons hidden by a hand pack of the same
/// language.
pub fn hidden_addon_languages() -> Vec<String> {
    catalogs().hidden.clone()
}

#[cfg(test)]
fn catalogs() -> Arc<Catalogs> {
    TEST_CATALOGS
        .with_borrow(Clone::clone)
        .unwrap_or_else(builtin_catalogs)
}

#[cfg(not(test))]
fn catalogs() -> Arc<Catalogs> {
    CATALOGS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(builtin_catalogs)
}

#[cfg(test)]
fn set_catalogs(catalogs: Arc<Catalogs>) {
    TEST_CATALOGS.with_borrow_mut(|set| *set = Some(catalogs));
}

#[cfg(not(test))]
fn set_catalogs(catalogs: Arc<Catalogs>) {
    *CATALOGS.write().unwrap_or_else(|e| e.into_inner()) = Some(catalogs);
}

/// Puts `translator` in use, even when its language already is (new texts).
#[cfg(test)]
fn replace_current(translator: Arc<Translator>) {
    TEST_CURRENT.with_borrow_mut(|current| *current = Some(translator));
}

#[cfg(not(test))]
fn replace_current(translator: Arc<Translator>) {
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(translator);
}

#[cfg(test)]
fn current() -> Arc<Translator> {
    TEST_CURRENT
        .with_borrow(Clone::clone)
        .unwrap_or_else(|| Arc::new(catalogs().translator(ENGLISH)))
}

#[cfg(not(test))]
fn current() -> Arc<Translator> {
    let set = CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone();
    set.unwrap_or_else(|| {
        let english = Arc::new(catalogs().translator(ENGLISH));
        *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(english.clone());
        english
    })
}

/// Whether `translator` speaks as the one in use (`None`: English).
fn same_as(current: Option<&Arc<Translator>>, translator: &Translator) -> bool {
    current.map_or((ENGLISH, false), |c| (c.code.as_str(), c.anti_uwu))
        == (translator.code.as_str(), translator.anti_uwu)
}

/// Puts `translator` in use unless its language (and name of the app)
/// already is: whether it changed. The check and the change are one step.
#[cfg(test)]
fn swap(translator: Arc<Translator>) -> bool {
    TEST_CURRENT.with_borrow_mut(|current| {
        let same = same_as(current.as_ref(), &translator);
        if !same {
            *current = Some(translator);
        }
        !same
    })
}

/// Puts `translator` in use unless its language (and name of the app)
/// already is: whether it changed. The check and the change are one step, under the write lock:
/// two callers at once never both report a change, nor lose one.
#[cfg(not(test))]
fn swap(translator: Arc<Translator>) -> bool {
    let mut current = CURRENT.write().unwrap_or_else(|e| e.into_inner());
    let same = same_as(current.as_ref(), &translator);
    if !same {
        *current = Some(translator);
    }
    !same
}
/// The text of `key` in the language in use, with `params` in it:
/// `tr("tray.save_clip", &[("hotkey", &"Alt+F10")])`. English when the
/// language lacks the key; the key itself when English does too.
pub fn tr(key: &str, params: &Params) -> String {
    current().text(key, params)
}

/// The text of `key.one` or `key.other` for `n`, in the language in use;
/// `{count}` is `n` as the language writes numbers:
/// `tr_count("common.clip_count", 2, &[])` → `2 clips`.
pub fn tr_count(key: &str, n: u64, params: &Params) -> String {
    current().count(key, n, params)
}

/// The text of `key` in every language the app has, English first: to
/// recognise a text written earlier, maybe in another language (a note
/// kept in a share, a preset name sent back by a window).
pub fn every_text(key: &str) -> Vec<String> {
    catalogs().every_text(key)
}

/// `value` with `decimals` digits, as the language in use writes it.
pub fn number(value: f64, decimals: usize) -> String {
    current().number(value, decimals)
}

/// The day of `taken_at` (`YYYY-MM-DD…`) as the language in use writes it:
/// `December 23, 2026`, `23 décembre 2026`. The words are those of Windows,
/// their order the one of `common.long_date`. What is no date is given back.
pub fn long_date(taken_at: &str) -> String {
    use ::windows::Win32::Foundation::SYSTEMTIME;
    use ::windows::Win32::Globalization::{ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx};
    use ::windows::core::{HSTRING, PCWSTR};

    let day = taken_at.get(..10).unwrap_or(taken_at);
    let parts: Vec<u16> = day
        .split('-')
        .filter_map(|part| part.parse().ok())
        .collect();
    let [year, month, day_of_month] = parts[..] else {
        return day.to_owned();
    };
    let date = SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDay: day_of_month,
        ..SYSTEMTIME::default()
    };
    let mut buf = [0u16; 128];
    // SAFETY: the date and the strings outlive the call, which writes at most
    // the length of the buffer.
    let written = unsafe {
        GetDateFormatEx(
            &HSTRING::from(language()),
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&date),
            &HSTRING::from(tr("common.long_date", &[])),
            Some(&mut buf),
            PCWSTR::null(),
        )
    };
    match usize::try_from(written) {
        // The final zero is counted.
        Ok(n) if n > 1 => String::from_utf16_lossy(&buf[..n - 1]),
        _ => day.to_owned(),
    }
}

/// The name of the app, as it calls itself now.
pub fn app_name() -> &'static str {
    if current().anti_uwu { ANTI_UWU_NAME } else { NAME }
}

/// The code of the language in use.
pub fn language() -> String {
    current().code.clone()
}

/// Sets the language in use to `code` (English when the app has no such
/// catalog). Whether it changed: the check and the change are atomic, so
/// of two callers switching to the same language only one is told it
/// changed. Callers that send [`LANGUAGE_CHANGED`] after it (the settings
/// commands) hold `AppState::saving`, so the events go out in the order of
/// the changes. The name of the app stays.
#[cfg(test)]
pub fn set_language(code: &str) -> bool {
    speak(code, current().anti_uwu)
}

/// Puts the language `code` in use, with the name `anti_uwu` asks for.
fn speak(code: &str, anti_uwu: bool) -> bool {
    let translator = Arc::new(catalogs().translator(code).named(anti_uwu));
    let code = translator.code.clone();
    let changed = swap(translator);
    if changed {
        tracing::info!("language: {code}, anti-uwu: {anti_uwu}");
    }
    changed
}

/// The code the `language` setting stands for now (see
/// [`Catalogs::resolve`]).
pub fn resolve(setting: &str) -> String {
    catalogs().resolve(setting, system_language().as_deref())
}

/// Sets the language in use from the `language` setting, and the name of
/// the app from `anti_uwu`. Whether either changed: then the app sends [`LANGUAGE_CHANGED`] and rebuilds the tray
/// menu.
pub fn apply(setting: &str, anti_uwu: bool) -> bool {
    speak(&resolve(setting), anti_uwu)
}

/// What the front needs to translate, in the language in use.
pub fn view() -> LanguageView {
    current().view(&catalogs(), resolve(LANGUAGE_SYSTEM))
}

/// The display language of Windows; `en-US` in the tests, whatever the
/// machine says.
#[cfg(test)]
fn system_language() -> Option<String> {
    Some("en-US".into())
}

/// The display language of Windows.
#[cfg(not(test))]
fn system_language() -> Option<String> {
    windows_ui_language()
}

/// The display language of the Windows user (`fr-FR`, `en-US`), from
/// `GetUserDefaultUILanguage`.
pub fn windows_ui_language() -> Option<String> {
    use ::windows::Win32::Globalization::{
        GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES,
    };
    // LOCALE_NAME_MAX_LENGTH.
    let mut name = [0u16; 85];
    // SAFETY: no argument; then a buffer that outlives the call, its length
    // given by the slice.
    let length = unsafe {
        let langid = GetUserDefaultUILanguage();
        LCIDToLocaleName(
            u32::from(langid),
            Some(&mut name),
            LOCALE_ALLOW_NEUTRAL_NAMES,
        )
    };
    // The length counts the final NUL; 0 is a failure.
    let length = usize::try_from(length).ok().filter(|&n| n > 1)?;
    Some(String::from_utf16_lossy(&name[..length - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en() -> Translator {
        Catalogs::builtin().translator("en")
    }

    fn fr() -> Translator {
        Catalogs::builtin().translator("fr")
    }

    fn catalog_json(code: &str) -> serde_json::Map<String, Value> {
        let text = BUILTIN.iter().find(|(c, _)| *c == code).unwrap().1;
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn every_text_gives_a_key_in_each_language_english_first() {
        let catalogs = Catalogs::builtin();
        assert_eq!(
            catalogs.every_text("share.stayed_private"),
            ["the video stayed private", "la vidéo est restée privée"]
        );
        // The same text in two languages: once.
        assert_eq!(catalogs.every_text("preset.original"), ["Original"]);
        assert!(catalogs.every_text("no.such.key").is_empty());
    }

    #[test]
    fn system_follows_a_french_windows_and_english_otherwise() {
        let catalogs = Catalogs::builtin();
        for windows in ["fr-FR", "fr-CA", "fr-BE", "fr", "FR-fr"] {
            assert_eq!(catalogs.resolve("system", Some(windows)), "fr", "{windows}");
        }
        for windows in ["en-US", "en-GB", "de-DE", "ja-JP", "frr-DE", ""] {
            assert_eq!(catalogs.resolve("system", Some(windows)), "en", "{windows}");
        }
        assert_eq!(catalogs.resolve("system", None), "en");
        assert_eq!(catalogs.resolve("", Some("fr-FR")), "fr");
    }

    #[test]
    fn an_explicit_language_wins_over_windows_and_an_unknown_one_is_english() {
        let catalogs = Catalogs::builtin();
        assert_eq!(catalogs.resolve("fr", Some("en-US")), "fr");
        assert_eq!(catalogs.resolve("en", Some("fr-FR")), "en");
        assert_eq!(catalogs.resolve("FR", None), "fr");
        assert_eq!(catalogs.resolve("fr-CA", None), "fr");
        for unknown in ["de", "xx", "klingon", "fr_FR!", "f"] {
            assert_eq!(catalogs.resolve(unknown, Some("fr-FR")), "en", "{unknown}");
        }
    }

    #[test]
    fn texts_take_their_parameters() {
        assert_eq!(
            en().text("tray.save_clip", &[("hotkey", &"Alt+F10")]),
            "Save clip (Alt+F10)"
        );
        assert_eq!(
            fr().text("tray.save_clip", &[("hotkey", &"Alt+F10")]),
            "Enregistrer un clip (Alt+F10)"
        );
        // A parameter not given stays as written; one not used is ignored;
        // a value is never read again for parameters.
        assert_eq!(en().text("tray.save_clip", &[]), "Save clip ({hotkey})");
        assert_eq!(
            en().text("tray.save_clip", &[("hotkey", &"{hotkey}"), ("x", &1)]),
            "Save clip ({hotkey})"
        );
    }

    #[test]
    fn a_key_missing_in_a_language_falls_back_to_english() {
        let mut catalogs = Catalogs::builtin();
        catalogs.languages[1].entries.remove("tray.quit");
        assert_eq!(catalogs.translator("fr").text("tray.quit", &[]), "Quit");
        // Missing in English too: the key, never a panic.
        assert_eq!(fr().text("no.such.key", &[]), "no.such.key");
        // A language without a catalog is English.
        assert_eq!(catalogs.translator("de").code(), "en");
        assert_eq!(catalogs.translator("de").text("tray.quit", &[]), "Quit");
    }

    #[test]
    fn plurals_follow_each_language() {
        let clips = |t: &Translator, n| t.count("common.clip_count", n, &[]);
        assert_eq!(clips(&en(), 0), "0 clips");
        assert_eq!(clips(&en(), 1), "1 clip");
        assert_eq!(clips(&en(), 2), "2 clips");
        assert_eq!(clips(&fr(), 0), "0 clip");
        assert_eq!(clips(&fr(), 1), "1 clip");
        assert_eq!(clips(&fr(), 2), "2 clips");
        // The count is written as the language writes numbers.
        assert_eq!(clips(&en(), 1234), "1,234 clips");
        assert_eq!(clips(&fr(), 1234), "1\u{202f}234 clips");
    }

    #[test]
    fn numbers_are_written_as_each_language_does() {
        assert_eq!(en().number(1.5, 1), "1.5");
        assert_eq!(fr().number(1.5, 1), "1,5");
        assert_eq!(en().number(1234567.891, 2), "1,234,567.89");
        assert_eq!(fr().number(1234567.891, 2), "1\u{202f}234\u{202f}567,89");
        assert_eq!(en().number(999.0, 0), "999");
        assert_eq!(en().number(-1234.0, 0), "-1,234");
        assert_eq!(fr().number(0.25, 2), "0,25");
    }

    #[test]
    fn a_pack_adds_a_language_after_the_built_in_ones() {
        let mut catalogs = Catalogs::builtin();
        let left_out = catalogs
            .add_pack(
                "de",
                r#"{"_language": "Deutsch", "_code": "de", "tray.quit": "Beenden",
                    "tray.save_clip": "Clip speichern ({hotkey})"}"#,
            )
            .unwrap();
        assert!(left_out.is_empty(), "{left_out:?}");
        assert_eq!(
            catalogs.choices(),
            [
                LanguageChoice {
                    code: "en".into(),
                    name: "English".into()
                },
                LanguageChoice {
                    code: "fr".into(),
                    name: "Français".into()
                },
                LanguageChoice {
                    code: "de".into(),
                    name: "Deutsch".into()
                },
            ]
        );
        let de = catalogs.translator("de");
        assert_eq!(de.text("tray.quit", &[]), "Beenden");
        // What the pack lacks is English.
        assert_eq!(de.text("tray.settings", &[]), "Settings…");
        assert_eq!(catalogs.resolve("system", Some("de-AT")), "de");
        assert_eq!(catalogs.resolve("de", None), "de");
    }

    #[test]
    fn a_pack_overrides_keys_of_a_built_in_language() {
        let mut catalogs = Catalogs::builtin();
        catalogs
            .add_pack("fr", r#"{"_code": "fr", "tray.quit": "Fermer"}"#)
            .unwrap();
        let fr = catalogs.translator("fr");
        assert_eq!(fr.text("tray.quit", &[]), "Fermer");
        assert_eq!(fr.text("tray.settings", &[]), "Réglages…");
        assert_eq!(catalogs.choices().len(), 2);
        assert_eq!(catalogs.choices()[1].name, "Français");
    }

    #[test]
    fn a_broken_pack_is_refused_whole() {
        let mut catalogs = Catalogs::builtin();
        for (code, text) in [
            ("de", "{ not json"),
            ("de", "[1, 2]"),
            ("de", r#"{"_code": "it", "tray.quit": "Esci"}"#),
            ("not a code", r#"{"tray.quit": "x"}"#),
            ("", r#"{"tray.quit": "x"}"#),
        ] {
            assert!(catalogs.add_pack(code, text).is_err(), "{code}: {text}");
        }
        assert_eq!(catalogs.choices().len(), 2);
    }

    #[test]
    fn only_well_formed_language_tags_are_pack_codes() {
        for good in [
            "de",
            "gsw",
            "pt-BR",
            "es-419",
            "zh-Hant",
            "zh-Hant-TW",
            "sl-rozaj",
            "de-1996",
            "ca-ES-valencia",
        ] {
            assert!(is_language_code(good), "{good}");
        }
        for bad in [
            "de-ab1",
            "de-x1",
            "d",
            "deutsch",
            "de-",
            "de--DE",
            "de-DE-DE",
            "de-Latn-Latn",
            "sl-rozaj-rozaj",
            "de-abcdefghi",
            "12",
            "de_DE",
            "",
        ] {
            assert!(!is_language_code(bad), "{bad}");
            let mut catalogs = Catalogs::builtin();
            assert!(
                catalogs.add_pack(bad, r#"{"tray.quit": "x"}"#).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_pack_code_is_written_in_its_canonical_case() {
        let mut catalogs = Catalogs::builtin();
        catalogs
            .add_pack("PT-br", r#"{"_language": "Português", "_code": "pt-br"}"#)
            .unwrap();
        catalogs
            .add_pack("ZH-hant-tw", r#"{"_language": "中文"}"#)
            .unwrap();
        // The same language again, another case: merged, not listed twice.
        catalogs
            .add_pack("pt-BR", r#"{"tray.quit": "Sair"}"#)
            .unwrap();
        let codes: Vec<String> = catalogs.choices().into_iter().map(|c| c.code).collect();
        assert_eq!(codes, ["en", "fr", "pt-BR", "zh-Hant-TW"]);
        assert_eq!(catalogs.resolve("pt-br", None), "pt-BR");
        assert_eq!(catalogs.translator("PT-BR").text("tray.quit", &[]), "Sair");
    }

    #[test]
    fn english_cannot_be_replaced_by_a_pack_but_french_can_be_amended() {
        let mut catalogs = Catalogs::builtin();
        let refused = catalogs
            .add_pack("en", r#"{"tray.quit": "Exit"}"#)
            .unwrap_err();
        assert!(refused.contains("en-GB"), "{refused}");
        assert!(catalogs.add_pack("EN", r#"{"tray.quit": "Exit"}"#).is_err());
        assert_eq!(catalogs.translator("en").text("tray.quit", &[]), "Quit");
        // A regional English is a language of its own.
        catalogs
            .add_pack(
                "en-GB",
                r#"{"_language": "English (UK)", "tray.quit": "Quit"}"#,
            )
            .unwrap();
        assert_eq!(catalogs.choices().len(), 3);
        assert!(
            catalogs
                .add_pack("fr", r#"{"tray.quit": "Fermer"}"#)
                .is_ok()
        );
    }

    #[test]
    fn a_pack_too_large_is_ignored() {
        let temp = tempfile::tempdir().unwrap();
        let big = format!(
            "{{\"_language\": \"Deutsch\", \"tray.quit\": \"Beenden\"{}}}",
            " ".repeat(PACK_MAX_BYTES as usize)
        );
        std::fs::write(temp.path().join("de.json"), big).unwrap();
        std::fs::write(temp.path().join("es.json"), r#"{"_language": "Español"}"#).unwrap();
        let codes: Vec<String> = Catalogs::load(temp.path(), &[])
            .choices()
            .into_iter()
            .map(|c| c.code)
            .collect();
        assert_eq!(codes, ["en", "fr", "es"]);
    }

    #[test]
    fn keys_of_a_pack_that_do_not_match_english_are_left_out() {
        let mut catalogs = Catalogs::builtin();
        let left_out = catalogs
            .add_pack(
                "de",
                r#"{"_language": "Deutsch",
                    "tray.quit": "Beenden",
                    "tray.save_clip": "Clip speichern ({taste})",
                    "tray.screenshot": 42,
                    "no.such.key": "x",
                    "common.clip_count.few": "{count} Clips",
                    "common.clip_count.one": "{count} Clip"}"#,
            )
            .unwrap();
        assert_eq!(left_out.len(), 3, "{left_out:?}");
        assert!(left_out.iter().any(|w| w.contains("tray.save_clip")));
        assert!(left_out.iter().any(|w| w.contains("tray.screenshot")));
        assert!(left_out.iter().any(|w| w.contains("no.such.key")));
        let de = catalogs.translator("de");
        assert_eq!(de.text("tray.quit", &[]), "Beenden");
        // English for what was left out.
        assert_eq!(
            de.text("tray.save_clip", &[("hotkey", &"F1")]),
            "Save clip (F1)"
        );
        assert_eq!(de.count("common.clip_count", 1, &[]), "1 Clip");
    }

    #[test]
    fn packs_are_read_from_their_folder_and_broken_ones_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("de.json"), r#"{"_language": "Deutsch"}"#).unwrap();
        std::fs::write(dir.join("it.json"), "{ broken").unwrap();
        std::fs::write(dir.join("readme.txt"), "not a pack").unwrap();
        std::fs::write(
            dir.join("es.JSON"),
            "\u{feff}{\"_language\": \"Español\", \"tray.quit\": \"Salir\"}",
        )
        .unwrap();
        let catalogs = Catalogs::load(dir, &[]);
        let codes: Vec<String> = catalogs.choices().into_iter().map(|c| c.code).collect();
        assert_eq!(codes, ["en", "fr", "de", "es"]);
        assert_eq!(catalogs.translator("es").text("tray.quit", &[]), "Salir");
        // No folder: the built-in languages.
        assert_eq!(Catalogs::load(&dir.join("missing"), &[]).choices().len(), 2);
    }

    /// A language add-on's pack, written in its own folder.
    fn addon_pack(root: &Path, code: &str, text: &str) -> (String, PathBuf) {
        let dir = root.join(format!("language-{code}"));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{code}.json"));
        std::fs::write(&file, text).unwrap();
        (code.to_owned(), file)
    }

    fn codes(catalogs: &Catalogs) -> Vec<String> {
        catalogs.choices().into_iter().map(|c| c.code).collect()
    }

    #[test]
    fn addon_language_is_added() {
        let temp = tempfile::tempdir().unwrap();
        let packs = temp.path().join("languages");
        let de = addon_pack(
            temp.path(),
            "de",
            r#"{"_language": "Deutsch", "tray.quit": "Beenden"}"#,
        );
        let catalogs = Catalogs::load(&packs, &[de]);
        assert_eq!(codes(&catalogs), ["en", "fr", "de"]);
        assert_eq!(catalogs.translator("de").text("tray.quit", &[]), "Beenden");
        assert!(catalogs.hidden().is_empty());
    }

    #[test]
    fn hand_pack_wins_over_addon() {
        let temp = tempfile::tempdir().unwrap();
        let packs = temp.path().join("languages");
        std::fs::create_dir_all(&packs).unwrap();
        std::fs::write(
            packs.join("de.json"),
            r#"{"_language": "Deutsch", "tray.quit": "Ende"}"#,
        )
        .unwrap();
        let de = addon_pack(
            temp.path(),
            "de",
            r#"{"_language": "Deutsch", "tray.quit": "Beenden", "tray.screenshot": "Bildschirmfoto"}"#,
        );
        let catalogs = Catalogs::load(&packs, &[de]);
        assert_eq!(codes(&catalogs), ["en", "fr", "de"]);
        let translator = catalogs.translator("de");
        assert_eq!(translator.text("tray.quit", &[]), "Ende");
        // Nothing of the add-on: not even the keys the hand pack lacks.
        assert_ne!(translator.text("tray.screenshot", &[]), "Bildschirmfoto");
        assert_eq!(catalogs.hidden(), ["de"]);
    }

    #[test]
    fn addon_cannot_amend_french() {
        let temp = tempfile::tempdir().unwrap();
        let packs = temp.path().join("languages");
        let fr = addon_pack(temp.path(), "fr", r#"{"tray.quit": "Sortir"}"#);
        let fr_ca = addon_pack(temp.path(), "FR", r#"{"tray.quit": "Sortir"}"#);
        let en = addon_pack(temp.path(), "en", r#"{"tray.quit": "Leave"}"#);
        let catalogs = Catalogs::load(&packs, &[fr, fr_ca, en]);
        assert_eq!(codes(&catalogs), ["en", "fr"]);
        assert_eq!(catalogs.translator("fr").text("tray.quit", &[]), "Quitter");
        assert_eq!(catalogs.translator("en").text("tray.quit", &[]), "Quit");
    }

    #[test]
    fn reload_keeps_current_language() {
        let temp = tempfile::tempdir().unwrap();
        let packs = temp.path().join("languages");
        let de = addon_pack(
            temp.path(),
            "de",
            r#"{"_language": "Deutsch", "tray.quit": "Beenden"}"#,
        );
        reload(&packs, std::slice::from_ref(&de));
        assert!(set_language("de"));
        assert_eq!(tr("tray.quit", &[]), "Beenden");
        // An update of the add-on: same language, new texts.
        std::fs::write(
            &de.1,
            r#"{"_language": "Deutsch", "tray.quit": "Schließen"}"#,
        )
        .unwrap();
        reload(&packs, std::slice::from_ref(&de));
        assert_eq!(language(), "de");
        assert_eq!(tr("tray.quit", &[]), "Schließen");
        assert_eq!(view().languages.len(), 3);
    }

    #[test]
    fn reload_drops_removed_language_to_english() {
        let temp = tempfile::tempdir().unwrap();
        let packs = temp.path().join("languages");
        let de = addon_pack(
            temp.path(),
            "de",
            r#"{"_language": "Deutsch", "tray.quit": "Beenden"}"#,
        );
        reload(&packs, &[de]);
        assert!(set_language("de"));
        reload(&packs, &[]);
        assert_eq!(language(), "en");
        assert_eq!(tr("tray.quit", &[]), "Quit");
        assert_eq!(view().languages.len(), 2);
        assert!(hidden_addon_languages().is_empty());
    }

    #[test]
    fn the_built_in_catalogs_agree() {
        let en = catalog_json("en");
        for (code, _) in BUILTIN {
            let catalog = catalog_json(code);
            assert_eq!(catalog["_code"], code, "{code}");
            assert!(catalog["_language"].is_string(), "{code}");
            for (key, text) in &catalog {
                let text = text.as_str().unwrap_or_else(|| panic!("{code}: {key}"));
                if key.starts_with('_') {
                    continue;
                }
                let english = en
                    .get(key)
                    .and_then(Value::as_str)
                    .unwrap_or_else(|| panic!("{code}: {key} is not in en.json"));
                assert_eq!(params_of(text), params_of(english), "{code}: {key}");
                if let Some(base) = key.strip_suffix(".one") {
                    assert!(
                        en.contains_key(&format!("{base}.other")),
                        "{key} without .other"
                    );
                }
            }
        }
        // The built-in catalogs read as they are, nothing left out.
        let catalogs = Catalogs::builtin();
        assert_eq!(catalogs.languages[0].entries.len(), en.len() - 2);
    }

    #[test]
    fn every_key_the_rust_code_uses_is_in_english() {
        let en = catalog_json("en");
        let mut missing = Vec::new();
        let mut files = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut used = 0;
        while let Some(path) = files.pop() {
            if path.is_dir() {
                files.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "rs") || path.ends_with("i18n.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for key in literal_keys(&text) {
                used += 1;
                if !en.contains_key(key) && !en.contains_key(&format!("{key}.other")) {
                    missing.push(format!("{}: {key}", path.display()));
                }
            }
        }
        assert!(used > 0, "no tr(\"…\") found: the scan is broken");
        assert!(missing.is_empty(), "keys not in en.json: {missing:?}");
    }

    /// The keys given as literals to `tr("…")` and `tr_count("…")`.
    fn literal_keys(text: &str) -> Vec<&str> {
        let mut keys = Vec::new();
        for call in ["tr(\"", "tr_count(\""] {
            for (at, _) in text.match_indices(call) {
                let before = text[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = &text[at + call.len()..];
                if let Some(end) = rest.find('"') {
                    keys.push(&rest[..end]);
                }
            }
        }
        keys
    }

    #[test]
    fn the_language_in_use_switches_and_says_whether_it_changed() {
        assert_eq!(language(), "en");
        assert_eq!(tr("tray.quit", &[]), "Quit");
        assert!(set_language("fr"));
        assert!(!set_language("fr"));
        assert_eq!(language(), "fr");
        assert_eq!(tr("tray.quit", &[]), "Quitter");
        assert_eq!(tr_count("common.clip_count", 0, &[]), "0 clip");
        assert_eq!(number(2.5, 1), "2,5");
        // An unknown code is English.
        assert!(set_language("xx"));
        assert_eq!(language(), "en");
        // `system` is English in the tests (Windows taken as en-US).
        assert!(apply("fr", false));
        assert!(apply(LANGUAGE_SYSTEM, false));
        assert_eq!(language(), "en");
    }

    #[test]
    fn anti_uwu_renames_the_app_in_the_texts_only() {
        assert_eq!(app_name(), "Captuwured");
        assert!(!view().anti_uwu);
        assert!(apply("fr", true));
        assert!(!apply("fr", true), "already so");
        assert_eq!(app_name(), "CaptUuURed");
        assert_eq!(tr("toast.error_title", &[]), "CaptUuURed : erreur");
        // What fills a text is left alone: a folder keeps its name.
        let folder = r"C:\Captuwured";
        assert_eq!(
            tr("tray.tooltip.stopped_because", &[("error", &folder)]),
            r"CaptUuURed — moteur arrêté : C:\Captuwured"
        );
        let shown = view();
        assert!(shown.anti_uwu);
        for texts in [&shown.catalog, &shown.fallback] {
            assert!(texts.values().all(|text| !text.contains("Captuwured")));
        }
        // It stays with another language, or with the languages read again.
        assert!(set_language("en"));
        reload(Path::new("no such folder"), &[]);
        assert_eq!(tr("toast.error_title", &[]), "CaptUuURed: error");
        assert!(apply("en", false));
        assert_eq!(tr("toast.error_title", &[]), "Captuwured: error");
    }

    #[test]
    fn the_view_carries_the_catalog_and_english_behind_it() {
        set_language("fr");
        let view = view();
        assert_eq!(view.code, "fr");
        assert_eq!(view.system, "en");
        assert_eq!(view.languages.len(), 2);
        assert_eq!(view.catalog["tray.quit"], "Quitter");
        assert_eq!(view.fallback["tray.quit"], "Quit");
        assert!(!view.catalog.keys().any(|key| key.starts_with('_')));
    }

    #[test]
    fn the_windows_display_language_is_read() {
        let tag = windows_ui_language().expect("a display language");
        assert!(
            tag.len() >= 2 && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
            "{tag}"
        );
    }
}
