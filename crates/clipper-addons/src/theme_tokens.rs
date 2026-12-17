//! The colour tokens a theme add-on may set (those of `app/src/lib/theme.css`).
//!
//! A theme gives at least [`REQUIRED_TOKENS`] for each of its modes; the
//! other [`ALLOWED_TOKENS`] it leaves out come from the built-in Système
//! theme of the same mode. Shadows, the icon hues, the audio tracks and the
//! editor stage are never set by an add-on.

/// What every mode of a theme must give.
pub const REQUIRED_TOKENS: [&str; 13] = [
    "--mica",
    "--main",
    "--card",
    "--sub",
    "--dialog",
    "--tx",
    "--mut",
    "--dim",
    "--acc",
    "--on-acc",
    "--logo",
    "--logo-arc",
    "--logo-acc",
];

/// Every token a theme may set (kept in step with theme.css by a test).
pub const ALLOWED_TOKENS: [&str; 38] = [
    "--mica",
    "--main",
    "--card",
    "--sub",
    "--dialog",
    "--tx",
    "--mut",
    "--dim",
    "--acc",
    "--on-acc",
    "--logo",
    "--logo-arc",
    "--logo-acc",
    "--line",
    "--card-line",
    "--ok",
    "--ok-bg",
    "--danger",
    "--danger-bg",
    "--field",
    "--line-strong",
    "--hover",
    "--selected",
    "--ctl",
    "--ctl-hover",
    "--ctl-line",
    "--ctl-top",
    "--ctl-bottom",
    "--acc-bg",
    "--scrim",
    "--on-scrim",
    "--close-bg",
    "--on-close",
    "--menu",
    "--backdrop",
    "--title-bar",
    "--on-title-bar",
    "--desktop",
];

/// Whether a theme add-on may set `name`.
pub fn allowed_token(name: &str) -> bool {
    ALLOWED_TOKENS.contains(&name)
}

/// Whether `value` is a colour a theme may use: `#RGB`, `#RRGGBB`,
/// `#RRGGBBAA` or `rgba(r, g, b, a)` (0–255, alpha 0–1). Nothing else, so
/// that a value can never carry other CSS.
pub fn colour_ok(value: &str) -> bool {
    if let Some(hex) = value.strip_prefix('#') {
        return matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    let Some(inner) = value
        .strip_prefix("rgba(")
        .and_then(|v| v.strip_suffix(')'))
    else {
        return false;
    };
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        return false;
    }
    let channel =
        |p: &str| p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n <= 255);
    let alpha = |p: &str| {
        !p.is_empty()
            && p.chars().all(|c| c.is_ascii_digit() || c == '.')
            && p.parse::<f32>().is_ok_and(|a| (0.0..=1.0).contains(&a))
    };
    parts[..3].iter().all(|p| channel(p)) && alpha(parts[3])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `--name:` declared in the `system-light` block of theme.css.
    fn declared() -> Vec<String> {
        let css = include_str!("../../../app/src/lib/theme.css");
        let start = css.find(":root[data-theme=\"system-light\"]").unwrap();
        let block = &css[start..start + css[start..].find('}').unwrap()];
        block
            .lines()
            .filter_map(|l| l.trim().strip_prefix("--"))
            .filter_map(|l| l.split_once(':').map(|(n, _)| n))
            .filter(|n| {
                n.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            })
            .map(|n| format!("--{n}"))
            .collect()
    }

    fn excluded(name: &str) -> bool {
        name.starts_with("--shadow")
            || name.starts_with("--ic-")
            || name.starts_with("--trk-")
            || name == "--stage"
            || name == "--on-stage"
    }

    #[test]
    fn allowed_tokens_follow_theme_css() {
        let declared = declared();
        for name in ALLOWED_TOKENS {
            assert!(
                declared.iter().any(|d| d == name),
                "{name} not in theme.css"
            );
        }
        for name in &declared {
            assert!(
                allowed_token(name) || excluded(name),
                "{name} neither allowed nor excluded"
            );
        }
        for name in REQUIRED_TOKENS {
            assert!(allowed_token(name), "{name}");
        }
    }

    #[test]
    fn chrome_tokens_are_optional() {
        for name in ["--title-bar", "--on-title-bar", "--desktop"] {
            assert!(allowed_token(name), "{name}");
            assert!(!REQUIRED_TOKENS.contains(&name), "{name}");
        }
    }

    #[test]
    fn colour_values() {
        for ok in [
            "#fff",
            "#FFFFFF",
            "#FFFFFF80",
            "rgba(251,241,241,.0698)",
            "rgba(0, 0, 0, 0.5)",
        ] {
            assert!(colour_ok(ok), "{ok}");
        }
        for bad in [
            "red",
            "url(x)",
            "#GGG",
            "rgba(0,0,0)",
            "var(--acc)",
            "#fff;}body{",
            "rgb(1,2,3)",
            "#ffff",
            "rgba(256,0,0,1)",
            "rgba(0,0,0,2)",
            "",
        ] {
            assert!(!colour_ok(bad), "{bad}");
        }
    }
}
