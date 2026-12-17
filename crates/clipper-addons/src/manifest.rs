//! `addon.json`: what an add-on is, and the checks that need nothing else.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::AddonError;
use crate::theme_tokens::{REQUIRED_TOKENS, allowed_token, colour_ok};

/// Largest `addon.json` read, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;

/// What an add-on adds. `Tool` is reserved for a later project: refused for
/// now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AddonType {
    Theme,
    Sharing,
    Language,
    Style,
    Tool,
}

impl AddonType {
    /// Whether this version of the app installs add-ons of this type.
    pub fn is_supported(self) -> bool {
        matches!(
            self,
            AddonType::Theme | AddonType::Sharing | AddonType::Language | AddonType::Style
        )
    }
}

/// `major.minor.patch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl FromStr for Version {
    type Err = AddonError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || AddonError::BadVersion(s.to_owned());
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() != 3 {
            return Err(bad());
        }
        let n = |p: &str| {
            if p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()) {
                return Err(bad());
            }
            p.parse::<u32>().map_err(|_| bad())
        };
        Ok(Version {
            major: n(parts[0])?,
            minor: n(parts[1])?,
            patch: n(parts[2])?,
        })
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Serialize for Version {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// A mode of a theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Light,
    Dark,
}

/// The colours of a theme, per mode (one or both).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeSpec {
    pub modes: BTreeMap<Mode, BTreeMap<String, String>>,
}

/// A sharing destination: its ShareX `.sxcu` file in the archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharingSpec {
    pub file: String,
}

/// A language: its code and its pack file (the format of the app's language
/// packs) in the archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LanguageSpec {
    pub code: String,
    pub file: String,
}

/// The version of the style contract (the parts and shape tokens a style
/// may target, `addons/STYLES.md`) this app supports.
pub const STYLE_CONTRACT: u32 = 1;

/// A style (skin): its stylesheet, the files it uses (fonts, images,
/// licences), the contract it was made for, and maybe a matching theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StyleSpec {
    pub contract: u32,
    pub css: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeSpec>,
}

/// `addon.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_fr: Option<String>,
    pub r#type: AddonType,
    pub version: Version,
    pub min_app: Version,
    pub author: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_fr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sharing: Option<SharingSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<LanguageSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<StyleSpec>,
}

impl Manifest {
    /// The files of the archive this add-on names (besides `addon.json` and
    /// `preview.png`).
    pub fn named_files(&self) -> Vec<&str> {
        let mut files = Vec::new();
        if let Some(s) = &self.sharing {
            files.push(s.file.as_str());
        }
        if let Some(l) = &self.language {
            files.push(l.file.as_str());
        }
        if let Some(s) = &self.style {
            files.push(s.css.as_str());
            files.extend(s.files.iter().map(String::as_str));
        }
        files
    }
}

/// Whether `id` is a valid add-on id.
pub fn id_ok(id: &str) -> bool {
    (3..=48).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

/// A plain file name inside the archive: no folder, no `..`, not hidden.
pub fn file_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '\0'])
        && name.trim() == name
}

/// A language tag: `ll` or `lll`, then subtags of 2 to 8 letters or digits.
fn language_code_ok(code: &str) -> bool {
    let mut parts = code.split('-');
    let first = parts.next().unwrap_or_default();
    (2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|p| (2..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// Reads and checks `addon.json`: everything that needs no other file.
pub fn parse_manifest(text: &str) -> Result<Manifest, AddonError> {
    if text.len() > MAX_MANIFEST_BYTES {
        return Err(AddonError::TooLarge {
            what: "addon.json".into(),
            max: MAX_MANIFEST_BYTES as u64,
        });
    }
    let m: Manifest = serde_json::from_str(text).map_err(|e| {
        // A bad version or type is reported as such, not as JSON.
        let msg = e.to_string();
        AddonError::Json(msg)
    })?;
    if !id_ok(&m.id) {
        return Err(AddonError::BadId(m.id));
    }
    if !m.r#type.is_supported() {
        return Err(AddonError::TypeReserved(m.r#type));
    }
    let wants = |present: bool, field: &str| {
        if present {
            Ok(())
        } else {
            Err(AddonError::Json(format!(
                "a {:?} add-on needs \"{field}\" and nothing else",
                m.r#type
            )))
        }
    };
    let specs = [
        m.theme.is_some(),
        m.sharing.is_some(),
        m.language.is_some(),
        m.style.is_some(),
    ];
    if specs.iter().filter(|s| **s).count() != 1 {
        return Err(AddonError::Json(
            "exactly one of \"theme\", \"sharing\", \"language\", \"style\" is expected".into(),
        ));
    }
    match m.r#type {
        AddonType::Theme => {
            wants(m.theme.is_some(), "theme")?;
            check_theme(m.theme.as_ref().expect("checked"))?;
        }
        AddonType::Sharing => {
            wants(m.sharing.is_some(), "sharing")?;
            let file = &m.sharing.as_ref().expect("checked").file;
            if !file_name_ok(file) || !file.to_ascii_lowercase().ends_with(".sxcu") {
                return Err(AddonError::BadPath(file.clone()));
            }
        }
        AddonType::Language => {
            wants(m.language.is_some(), "language")?;
            let spec = m.language.as_ref().expect("checked");
            if !language_code_ok(&spec.code) {
                return Err(AddonError::Json(format!(
                    "\"{}\" is not a language tag",
                    spec.code
                )));
            }
            if spec.code.eq_ignore_ascii_case("en") || spec.code.eq_ignore_ascii_case("fr") {
                return Err(AddonError::LanguageNotAllowed(spec.code.clone()));
            }
            if !file_name_ok(&spec.file) || !spec.file.to_ascii_lowercase().ends_with(".json") {
                return Err(AddonError::BadPath(spec.file.clone()));
            }
        }
        AddonType::Style => {
            wants(m.style.is_some(), "style")?;
            let spec = m.style.as_ref().expect("checked");
            if !file_name_ok(&spec.css) || !spec.css.to_ascii_lowercase().ends_with(".css") {
                return Err(AddonError::BadPath(spec.css.clone()));
            }
            for file in &spec.files {
                if !file_name_ok(file) || file.eq_ignore_ascii_case(&spec.css) {
                    return Err(AddonError::BadPath(file.clone()));
                }
            }
            if let Some(theme) = &spec.theme {
                check_theme(theme)?;
            }
        }
        AddonType::Tool => unreachable!("refused above"),
    }
    Ok(m)
}

fn check_theme(spec: &ThemeSpec) -> Result<(), AddonError> {
    if spec.modes.is_empty() {
        return Err(AddonError::Json(
            "a theme needs a light or a dark mode".into(),
        ));
    }
    for (mode, tokens) in &spec.modes {
        for (token, value) in tokens {
            if !allowed_token(token) {
                return Err(AddonError::TokenNotAllowed(token.clone()));
            }
            if !colour_ok(value) {
                return Err(AddonError::BadColour {
                    token: token.clone(),
                    value: value.clone(),
                });
            }
        }
        for token in REQUIRED_TOKENS {
            if !tokens.contains_key(token) {
                return Err(AddonError::MissingToken {
                    mode: *mode,
                    token: token.into(),
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::AddonError;

    fn core(dark: bool) -> String {
        let (bg, tx) = if dark {
            ("#2A1A1D", "#FBF1F1")
        } else {
            ("#F3EEE3", "#2E3A2A")
        };
        crate::theme_tokens::REQUIRED_TOKENS
            .iter()
            .map(|t| {
                let v = match *t {
                    "--mica" | "--main" | "--on-acc" => bg,
                    "--tx" | "--logo" => tx,
                    _ => "#6B8F5E",
                };
                format!("\"{t}\": \"{v}\"")
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(crate) fn sample_theme() -> String {
        format!(
            r#"{{"id": "theme-sauge", "name": "Sage", "name_fr": "Sauge", "type": "theme",
               "version": "1.0.0", "min_app": "0.1.0", "author": "Raidtech",
               "description": "Green and calm.",
               "theme": {{"modes": {{"light": {{{}}}, "dark": {{{}}}}}}}}}"#,
            core(false),
            core(true)
        )
    }

    fn sample_with_type(kind: &str) -> String {
        format!(
            r#"{{"id": "x-addon", "name": "X", "type": "{kind}", "version": "1.0.0",
               "min_app": "0.1.0", "author": "A", "description": "D"}}"#
        )
    }

    fn with_token(token: &str, value: &str) -> String {
        sample_theme().replacen(
            "\"--mica\"",
            &format!("\"{token}\": \"{value}\", \"--mica\""),
            1,
        )
    }

    pub(crate) fn language_with(code: &str) -> String {
        format!(
            r#"{{"id": "language-x", "name": "Lang", "type": "language", "version": "1.0.0",
               "min_app": "0.1.0", "author": "A", "description": "D",
               "language": {{"code": "{code}", "file": "{code}.json"}}}}"#
        )
    }

    pub(crate) fn sample_sharing() -> String {
        r#"{"id": "discord-webhook", "name": "Discord webhook", "type": "sharing", "version": "1.0.0",
            "min_app": "0.1.0", "author": "Raidtech", "description": "D",
            "sharing": {"file": "Discord webhook.sxcu"}}"#
            .to_owned()
    }

    #[test]
    fn id_rules() {
        assert!(
            parse_manifest(&sample_theme()).is_ok(),
            "{:?}",
            parse_manifest(&sample_theme())
        );
        for bad in [
            "Theme_Sauge",
            "ab",
            "-theme",
            "theme-",
            "théme",
            &"a".repeat(49),
        ] {
            let text = sample_theme().replace("theme-sauge", bad);
            assert!(
                matches!(parse_manifest(&text), Err(AddonError::BadId(_))),
                "{bad}"
            );
        }
    }

    pub(crate) fn sample_style(extra: &str) -> String {
        format!(
            r#"{{"id": "style-retro95", "name": "Retro 95", "type": "style", "version": "1.0.0",
               "min_app": "0.1.0", "author": "Raidtech", "description": "D",
               "style": {{"contract": 1, "css": "style.css", "files": ["a.woff2", "b.png"]{extra}}}}}"#
        )
    }

    #[test]
    fn style_manifest_parses() {
        let m = parse_manifest(&sample_style("")).unwrap();
        let spec = m.style.as_ref().unwrap();
        assert_eq!(spec.contract, 1);
        assert_eq!(spec.css, "style.css");
        assert!(spec.theme.is_none());
        assert_eq!(m.named_files(), vec!["style.css", "a.woff2", "b.png"]);
    }

    #[test]
    fn style_with_matching_theme_parses() {
        let theme = format!(
            r#", "theme": {{"modes": {{"light": {{{}}}}}}}"#,
            core(false)
        );
        let m = parse_manifest(&sample_style(&theme)).unwrap();
        assert!(m.style.unwrap().theme.is_some());
        let bad = sample_style(r#", "theme": {"modes": {"light": {"--mica": "red"}}}"#);
        assert!(parse_manifest(&bad).is_err());
    }

    #[test]
    fn style_needs_css() {
        let text = sample_style("").replace(r#""css": "style.css", "#, "");
        assert!(matches!(parse_manifest(&text), Err(AddonError::Json(_))));
        let text = sample_style("").replace("style.css", "../style.css");
        assert!(parse_manifest(&text).is_err());
    }

    #[test]
    fn style_and_theme_blocks_are_exclusive() {
        let text = sample_style("").replacen(
            "\"style\":",
            &format!(
                r#""theme": {{"modes": {{"light": {{{}}}}}}}, "style":"#,
                core(false)
            ),
            1,
        );
        assert!(matches!(parse_manifest(&text), Err(AddonError::Json(_))));
    }

    #[test]
    fn tool_stays_reserved() {
        assert!(matches!(
            parse_manifest(&sample_with_type("tool")),
            Err(AddonError::TypeReserved(AddonType::Tool))
        ));
    }

    #[test]
    fn theme_needs_the_core_tokens() {
        let text = sample_theme();
        let dark_at = text.find("\"dark\"").unwrap();
        let (head, tail) = text.split_at(dark_at);
        let tail = tail.replacen("\"--acc\": \"#6B8F5E\", ", "", 1);
        let r = parse_manifest(&format!("{head}{tail}"));
        assert_eq!(
            r,
            Err(AddonError::MissingToken {
                mode: Mode::Dark,
                token: "--acc".into()
            })
        );
    }

    #[test]
    fn theme_refuses_shadows_icons_and_unknown() {
        for t in [
            "--shadow",
            "--shadow-menu",
            "--ic-blue-a",
            "--trk-mix",
            "--stage",
            "--on-stage",
            "--font",
        ] {
            assert!(
                matches!(
                    parse_manifest(&with_token(t, "#000000")),
                    Err(AddonError::TokenNotAllowed(_))
                ),
                "{t}"
            );
        }
        assert!(matches!(
            parse_manifest(&with_token("--line", "url(x)")),
            Err(AddonError::BadColour { .. })
        ));
        assert!(parse_manifest(&with_token("--line", "rgba(0,0,0,.05)")).is_ok());
    }

    #[test]
    fn language_add_on_cannot_be_en_or_fr() {
        for code in ["en", "fr", "FR", "En"] {
            assert!(
                matches!(
                    parse_manifest(&language_with(code)),
                    Err(AddonError::LanguageNotAllowed(_))
                ),
                "{code}"
            );
        }
        assert!(parse_manifest(&language_with("de")).is_ok());
        assert!(parse_manifest(&language_with("fr-CA")).is_ok());
    }

    #[test]
    fn spec_must_match_type() {
        let text = sample_sharing().replace("\"type\": \"sharing\"", "\"type\": \"theme\"");
        assert!(matches!(parse_manifest(&text), Err(AddonError::Json(_))));
        let text = sample_theme().replacen("\"author\"", "\"extra\": 1, \"author\"", 1);
        assert!(matches!(parse_manifest(&text), Err(AddonError::Json(_))));
    }

    #[test]
    fn sharing_file_must_be_sxcu() {
        assert!(parse_manifest(&sample_sharing()).is_ok());
        let text = sample_sharing().replace("Discord webhook.sxcu", "../x.sxcu");
        assert!(parse_manifest(&text).is_err());
        let text = sample_sharing().replace("Discord webhook.sxcu", "x.json");
        assert!(parse_manifest(&text).is_err());
    }

    #[test]
    fn version_order() {
        let v = |s: &str| s.parse::<Version>().unwrap();
        assert!(v("1.10.0") > v("1.9.3"));
        assert_eq!(v("2.0.1").to_string(), "2.0.1");
        for bad in ["1.0", "1.0.0.0", "a.b.c", "1.0.-1", ""] {
            assert!(bad.parse::<Version>().is_err(), "{bad}");
        }
    }
}
