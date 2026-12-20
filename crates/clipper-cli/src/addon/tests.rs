use std::fs;
use std::path::{Path, PathBuf};

use clipper_addons::catalogue::DEV_SECRET_KEY;
use clipper_addons::theme_tokens::{REQUIRED_TOKENS, colour_ok};
use clipper_addons::{AddonType, DEV_PUBLIC_KEY, parse_manifest, read_package, verify_catalogue};

use super::*;

fn palette(id: &str, name: &str, scheme: &str, ground: &str, main: &str, accent: &str) -> Palette {
    Palette {
        id: id.into(),
        name: name.into(),
        scheme: scheme.into(),
        ground: ground.into(),
        main: main.into(),
        support: "#9AA0A8".into(),
        accent: accent.into(),
    }
}

fn rec() -> Palette {
    palette("rec", "Rec", "light", "#FFFFFF", "#111111", "#E5322D")
}

/// The Discord add-on of the repository.
fn discord() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../addons/sharing/discord-webhook")
}

fn write_theme(root: &Path, theme: &ThemeAddon) -> PathBuf {
    let dir = root.join("themes").join(&theme.id);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("addon.json"), &theme.manifest).unwrap();
    fs::write(dir.join("preview.png"), &theme.preview).unwrap();
    dir
}

#[test]
fn pack_then_check() {
    let (manifest, bytes) = pack_folder(&discord()).unwrap();
    assert_eq!(manifest.id, "discord-webhook");
    let package = read_package(&bytes).unwrap();
    assert_eq!(package.manifest, manifest);

    // A file packed and written: `check` reads it back.
    let out = tempfile::tempdir().unwrap();
    let file = pack(&discord(), out.path()).unwrap();
    assert_eq!(file.file_name().unwrap(), "discord-webhook-1.0.0.cwaddon");
    assert_eq!(check(&file).unwrap(), "OK discord-webhook 1.0.0");
    assert_eq!(check(&discord()).unwrap(), "OK discord-webhook 1.0.0");

    // A folder whose add-on is wrong: its problem, not OK.
    let bad = tempfile::tempdir().unwrap();
    fs::write(
        bad.path().join("addon.json"),
        fs::read_to_string(discord().join("addon.json"))
            .unwrap()
            .replace("\"1.0.0\"", "\"1.0\""),
    )
    .unwrap();
    assert!(check(bad.path()).unwrap_err().contains("1.0"));
}

#[test]
fn keygen_makes_a_key_the_app_verifies() {
    let keys = tempfile::tempdir().unwrap();
    let (secret, public) = keygen(keys.path(), Some("pass".into())).unwrap();
    // Never over an existing key.
    assert!(
        keygen(keys.path(), Some("other".into()))
            .unwrap_err()
            .contains("not overwritten")
    );

    // A catalogue signed with it checks against its public half.
    let root = tempfile::tempdir().unwrap();
    let sharing = root.path().join("sharing/discord-webhook");
    fs::create_dir_all(&sharing).unwrap();
    for entry in fs::read_dir(discord()).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), sharing.join(entry.file_name())).unwrap();
    }
    let out = root.path().join("out");
    publish(root.path(), &out, DEV_SECRET_KEY).unwrap();
    let json = fs::read(out.join("catalogue.json")).unwrap();
    let sk = minisign::SecretKeyBox::from_string(&fs::read_to_string(&secret).unwrap())
        .unwrap()
        .into_secret_key(Some("pass".into()))
        .unwrap();
    let sig = minisign::sign(None, &sk, std::io::Cursor::new(&json), None, None)
        .unwrap()
        .into_string();
    let pk = fs::read_to_string(&public).unwrap();
    let read = verify_catalogue(&json, &sig, &pk).unwrap();
    assert_eq!(read.addons.len(), 1);
    // The development key does not vouch for it.
    assert!(verify_catalogue(&json, &sig, DEV_PUBLIC_KEY).is_err());
}

#[test]
fn publish_writes_signed_catalogue() {
    let root = tempfile::tempdir().unwrap();
    let theme = &themes_from_palettes(&[rec()], "0.1.0".parse().unwrap()).0[0];
    write_theme(root.path(), theme);
    let sharing = root.path().join("sharing/discord-webhook");
    fs::create_dir_all(&sharing).unwrap();
    for entry in fs::read_dir(discord()).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), sharing.join(entry.file_name())).unwrap();
    }
    // A fixture is never published.
    fs::create_dir_all(root.path().join("fixtures/x")).unwrap();
    fs::copy(
        discord().join("addon.json"),
        root.path().join("fixtures/x/addon.json"),
    )
    .unwrap();

    let out = root.path().join("catalogue-dev");
    let catalogue = publish(root.path(), &out, DEV_SECRET_KEY).unwrap();

    let json = fs::read(out.join("catalogue.json")).unwrap();
    let sig = fs::read_to_string(out.join("catalogue.json.minisig")).unwrap();
    let read = verify_catalogue(&json, &sig, DEV_PUBLIC_KEY).unwrap();
    assert_eq!(read, catalogue);
    // Sorted by type, then id.
    let ids: Vec<(AddonType, &str)> = read
        .addons
        .iter()
        .map(|e| (e.r#type, e.id.as_str()))
        .collect();
    assert_eq!(
        ids,
        [
            (AddonType::Theme, "theme-rec"),
            (AddonType::Sharing, "discord-webhook")
        ]
    );
    for entry in &read.addons {
        let bytes = fs::read(out.join(&entry.file)).unwrap();
        assert_eq!(entry.size, bytes.len() as u64);
        assert_eq!(entry.sha256, clipper_addons::sha256_hex(&bytes));
    }
    assert_eq!(
        read.addons[0].preview.as_deref(),
        Some("theme-rec-1.0.0.png")
    );
    assert!(out.join("theme-rec-1.0.0.png").is_file());
    assert_eq!(read.addons[1].preview, None);
}

#[test]
fn theme_from_palette_tokens() {
    let (themes, skipped) = themes_from_palettes(&[rec()], "0.1.0".parse().unwrap());
    assert!(skipped.is_empty());
    let theme = &themes[0];
    assert_eq!(theme.id, "theme-rec");
    let manifest = parse_manifest(&theme.manifest).unwrap();
    assert_eq!(manifest.name, "Rec");
    let spec = manifest.theme.unwrap();
    let light = &spec.modes[&clipper_addons::Mode::Light];
    assert!(!spec.modes.contains_key(&clipper_addons::Mode::Dark));
    assert_eq!(light["--acc"], "#E5322D");
    assert_eq!(light["--mica"], "#FFFFFF");
    assert_eq!(light["--tx"], "#111111");
    for token in REQUIRED_TOKENS {
        assert!(colour_ok(&light[token]), "{token}: {}", light[token]);
    }
    // The preview: a PNG of 512 × 320.
    let decoder = png::Decoder::new(std::io::Cursor::new(&theme.preview));
    let info = decoder.read_info().unwrap();
    assert_eq!((info.info().width, info.info().height), (512, 320));
}

#[test]
fn palettes_of_one_name_and_both_schemes_make_one_theme() {
    let fluent = palette("fluent", "Fluent", "light", "#EEF5FC", "#0B2545", "#005FB8");
    let dark = palette(
        "fluent-sombre",
        "Fluent sombre",
        "dark",
        "#0B1220",
        "#FFFFFF",
        "#60CDFF",
    );
    let neon = palette(
        "neon-cyan",
        "Néon cyan",
        "dark",
        "#0A0A12",
        "#FFFFFF",
        "#00E5FF",
    );
    let rose = palette(
        "neon-rose",
        "Néon rose",
        "dark",
        "#0A0A12",
        "#FFFFFF",
        "#FF4FD8",
    );
    let (themes, _) = themes_from_palettes(&[fluent, dark, neon, rose], "0.1.0".parse().unwrap());
    let ids: Vec<&str> = themes.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["theme-fluent", "theme-neon-cyan", "theme-neon-rose"]);
    let manifest = parse_manifest(&themes[0].manifest).unwrap();
    assert_eq!(manifest.name, "Fluent");
    assert_eq!(manifest.theme.unwrap().modes.len(), 2);
}

#[test]
fn low_contrast_palette_is_skipped() {
    let pale = palette("pale", "Pâle", "light", "#FFFFFF", "#111111", "#FFE066");
    let (themes, skipped) = themes_from_palettes(&[pale, rec()], "0.1.0".parse().unwrap());
    assert_eq!(themes.len(), 1);
    assert_eq!(skipped.len(), 1);
    assert!(skipped[0].contains("pale"), "{}", skipped[0]);
}

#[test]
fn publish_refuses_a_change_without_a_new_version() {
    let root = tempfile::tempdir().unwrap();
    let theme = &themes_from_palettes(&[rec()], "0.1.0".parse().unwrap()).0[0];
    let dir = write_theme(root.path(), theme);
    let out = root.path().join("catalogue-dev");
    publish(root.path(), &out, DEV_SECRET_KEY).unwrap();
    // Published again unchanged: fine.
    publish(root.path(), &out, DEV_SECRET_KEY).unwrap();
    // Changed, same version: refused, so that no one keeps the old one
    // believing it is the latest.
    let changed = theme.manifest.replace("#E5322D", "#E5322E");
    fs::write(dir.join("addon.json"), &changed).unwrap();
    let error = publish(root.path(), &out, DEV_SECRET_KEY).unwrap_err();
    assert!(
        error.contains("theme-rec") && error.contains("version"),
        "{error}"
    );
    // With a new version: published.
    fs::write(
        dir.join("addon.json"),
        changed.replace("\"1.0.0\"", "\"1.0.1\""),
    )
    .unwrap();
    publish(root.path(), &out, DEV_SECRET_KEY).unwrap();
}

#[test]
fn the_text_on_the_accent_is_the_more_readable_of_ground_and_main() {
    // A mid accent: the white ground reads better on it than the grey text.
    let p = palette("mid", "Mid", "light", "#FFFFFF", "#777777", "#E5322D");
    let (themes, _) = themes_from_palettes(&[p], "0.1.0".parse().unwrap());
    let manifest = parse_manifest(&themes[0].manifest).unwrap();
    let light = &manifest.theme.unwrap().modes[&clipper_addons::Mode::Light];
    assert_eq!(light["--on-acc"], "#FFFFFF");
}

#[test]
fn a_theme_made_again_keeps_its_version_unless_it_changed() {
    let theme = &themes_from_palettes(&[rec()], "0.1.0".parse().unwrap()).0[0];
    // New: as made.
    assert_eq!(versioned(None, &theme.manifest), theme.manifest);
    // The same as the one there, at 1.2.0: kept at 1.2.0.
    let there = theme.manifest.replace("\"1.0.0\"", "\"1.2.0\"");
    assert_eq!(versioned(Some(&there), &theme.manifest), there);
    // Checked out with CRLF: still the same.
    let crlf = there.replace('\n', "\r\n");
    assert!(versioned(Some(&crlf), &theme.manifest).contains("\"1.2.0\""));
    // Changed: the version after the one there.
    let changed = theme.manifest.replace("#E5322D", "#E5322E");
    let made = versioned(Some(&there), &changed);
    assert_eq!(parse_manifest(&made).unwrap().version.to_string(), "1.2.1");
    assert!(made.contains("#E5322E"));
}
