//! `clipper-cli addon`: checks, packs and publishes add-ons, and makes theme
//! add-ons from the logo palettes.
//!
//! The add-ons live in `addons/<type>/<id>/` (an `addon.json`, the files it
//! names, an optional `preview.png`); `publish` packs every one of them into
//! a folder the store reads: the `.cwaddon` files, their previews, and
//! `catalogue.json` with its minisign signature.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Subcommand;
use clipper_addons::theme_tokens::REQUIRED_TOKENS;
use clipper_addons::{
    Catalogue, CatalogueEntry, Manifest, Version, parse_manifest, read_package, sha256_hex,
    write_package,
};
use serde::Deserialize;

#[derive(Subcommand)]
pub enum AddonCommand {
    /// Check an add-on folder or a .cwaddon file: prints OK <id> <version>,
    /// or what is wrong.
    Check {
        #[arg(value_name = "FOLDER|FILE")]
        path: PathBuf,
    },
    /// Pack an add-on folder into <id>-<version>.cwaddon.
    Pack {
        folder: PathBuf,
        /// Where the file is written [default: the current folder].
        #[arg(long, default_value = ".")]
        out: PathBuf,
    },
    /// Pack every add-on under ADDONS_ROOT and write the signed catalogue
    /// the store reads (asks for the key's password when it has one).
    Publish {
        #[arg(value_name = "ADDONS_ROOT")]
        root: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// The minisign secret key file.
        #[arg(long)]
        key: PathBuf,
    },
    /// Make the release key of the store (Ed25519, protected by a password
    /// asked on the console): <OUT>/captuwured-release.key, the secret half
    /// (keep it out of the repository), and <OUT>/captuwured-release.pub.
    /// Refuses to overwrite either.
    Keygen {
        #[arg(long)]
        out: PathBuf,
    },
    /// Write theme add-ons (themes/<id>/) from palettes of the logo
    /// (docs/design/palettes.json).
    ThemeFromPalette {
        palettes: PathBuf,
        /// The palettes to make themes of.
        #[arg(value_name = "PALETTE_ID")]
        ids: Vec<String>,
        /// Every palette of the file.
        #[arg(long, conflicts_with = "ids")]
        all: bool,
        #[arg(long)]
        out: PathBuf,
    },
}

pub fn run(command: AddonCommand) -> Result<(), String> {
    match command {
        AddonCommand::Check { path } => println!("{}", check(&path)?),
        AddonCommand::Pack { folder, out } => println!("{}", pack(&folder, &out)?.display()),
        AddonCommand::Publish { root, out, key } => {
            let key = fs::read_to_string(&key).map_err(|e| format!("{}: {e}", key.display()))?;
            let catalogue = publish(&root, &out, &key)?;
            println!(
                "{} add-ons published to {}",
                catalogue.addons.len(),
                out.display()
            );
        }
        AddonCommand::Keygen { out } => {
            let (secret, public) = keygen(&out, None)?;
            println!("secret key: {}", secret.display());
            println!("public key: {}", public.display());
        }
        AddonCommand::ThemeFromPalette {
            palettes,
            ids,
            all,
            out,
        } => {
            let text = fs::read_to_string(&palettes)
                .map_err(|e| format!("{}: {e}", palettes.display()))?;
            let file: PaletteFile =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", palettes.display()))?;
            let chosen: Vec<Palette> = if all {
                file.palettes
            } else {
                let unknown: Vec<&String> = ids
                    .iter()
                    .filter(|id| !file.palettes.iter().any(|p| &p.id == *id))
                    .collect();
                if !unknown.is_empty() || ids.is_empty() {
                    return Err(format!(
                        "unknown palettes: {unknown:?} (or none given; --all for every one)"
                    ));
                }
                file.palettes
                    .into_iter()
                    .filter(|p| ids.contains(&p.id))
                    .collect()
            };
            let min_app = env!("CARGO_PKG_VERSION")
                .parse()
                .map_err(|e| format!("{e}"))?;
            let (themes, skipped) = themes_from_palettes(&chosen, min_app);
            for message in &skipped {
                eprintln!("skipped: {message}");
            }
            for theme in &themes {
                let dir = out.join(&theme.id);
                let io = |e: std::io::Error| format!("{}: {e}", dir.display());
                fs::create_dir_all(&dir).map_err(io)?;
                let there = fs::read_to_string(dir.join("addon.json")).ok();
                let manifest = versioned(there.as_deref(), &theme.manifest);
                fs::write(dir.join("addon.json"), manifest).map_err(io)?;
                fs::write(dir.join("preview.png"), &theme.preview).map_err(io)?;
            }
            println!("{} themes written to {}", themes.len(), out.display());
        }
    }
    Ok(())
}

// ---- check, pack ----

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The add-on of `folder` packed in memory, then read back and checked as
/// the app reads it.
pub fn pack_folder(folder: &Path) -> Result<(Manifest, Vec<u8>), String> {
    let text = String::from_utf8(read(&folder.join("addon.json"))?)
        .map_err(|_| "addon.json: not UTF-8".to_string())?;
    let manifest = parse_manifest(&text).map_err(|e| e.to_string())?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for name in manifest.named_files() {
        files.push((name.to_owned(), read(&folder.join(name))?));
    }
    let preview = folder.join("preview.png");
    if preview.is_file() {
        files.push(("preview.png".into(), read(&preview)?));
    }
    let borrowed: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    let bytes = write_package(&text, &borrowed).map_err(|e| e.to_string())?;
    let package = read_package(&bytes).map_err(|e| e.to_string())?;
    Ok((package.manifest, bytes))
}

/// `OK <id> <version>` for a good add-on (a folder or a `.cwaddon`); what
/// is wrong otherwise.
pub fn check(path: &Path) -> Result<String, String> {
    let manifest = if path.is_dir() {
        pack_folder(path)?.0
    } else {
        read_package(&read(path)?)
            .map_err(|e| e.to_string())?
            .manifest
    };
    Ok(format!("OK {} {}", manifest.id, manifest.version))
}

fn file_name(manifest: &Manifest, extension: &str) -> String {
    format!("{}-{}.{extension}", manifest.id, manifest.version)
}

/// Packs `folder` into `out/<id>-<version>.cwaddon`.
pub fn pack(folder: &Path, out: &Path) -> Result<PathBuf, String> {
    let (manifest, bytes) = pack_folder(folder)?;
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let file = out.join(file_name(&manifest, "cwaddon"));
    fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

// ---- publish ----

/// The folders under `root` that hold an `addon.json`. Not those of
/// `fixtures` (test add-ons, never published), of a `catalogue*` output, or
/// hidden ones.
fn addon_folders(root: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    if root.join("addon.json").is_file() {
        found.push(root.to_owned());
        return Ok(());
    }
    let entries = fs::read_dir(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            name != "fixtures" && !name.starts_with("catalogue") && !name.starts_with('.')
        })
        .collect();
    dirs.sort();
    for dir in dirs {
        addon_folders(&dir, found)?;
    }
    Ok(())
}

/// The signature of `json` with the secret key `key` (the text of a
/// minisign key file): the development key as it is, a real one after its
/// password, asked on the console.
fn sign(json: &[u8], key: &str) -> Result<String, String> {
    if let Ok(signature) = clipper_addons::catalogue::sign(json, key, None) {
        return Ok(signature);
    }
    let error = |e: minisign::PError| format!("the key: {e}");
    let secret = minisign::SecretKeyBox::from_string(key)
        .map_err(error)?
        .into_secret_key(None)
        .map_err(error)?;
    let signature = minisign::sign(
        None,
        &secret,
        std::io::Cursor::new(json),
        Some("captuwured add-ons"),
        None,
    )
    .map_err(error)?;
    Ok(signature.into_string())
}

/// Writes a new Ed25519 key pair (the algorithm the app verifies) into
/// `out`: the secret half encrypted with `password`, asked on the console
/// when `None`. Never overwrites a key.
pub fn keygen(out: &Path, password: Option<String>) -> Result<(PathBuf, PathBuf), String> {
    let secret = out.join("captuwured-release.key");
    let public = out.join("captuwured-release.pub");
    for path in [&secret, &public] {
        if path.exists() {
            return Err(format!("{} exists: not overwritten", path.display()));
        }
    }
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let pair =
        minisign::KeyPair::generate_encrypted_keypair(minisign::KeyAlgorithm::Ed25519, password)
            .map_err(|e| format!("the key: {e}"))?;
    let error = |e: minisign::PError| format!("the key: {e}");
    let public_box = pair.pk.to_box().map_err(error)?.to_string();
    let secret_box = pair
        .sk
        .to_box(Some("captuwured release key"))
        .map_err(error)?
        .to_string();
    fs::write(&secret, secret_box).map_err(|e| format!("{}: {e}", secret.display()))?;
    fs::write(&public, public_box).map_err(|e| format!("{}: {e}", public.display()))?;
    Ok((secret, public))
}

/// The manifest `made` of a theme, to write where the manifest `there` is
/// (if any): at the version there when nothing else changed, else at the
/// version after it, so that `publish` takes it and the app offers it.
pub fn versioned(there: Option<&str>, made: &str) -> String {
    let Some(old) = there.and_then(|text| parse_manifest(text).ok()) else {
        return made.to_owned();
    };
    let Ok(new) = parse_manifest(made) else {
        return made.to_owned();
    };
    let at = |version: &Version| {
        made.replacen(
            &format!("\"version\": \"{}\"", new.version),
            &format!("\"version\": \"{version}\""),
            1,
        )
    };
    let same = at(&old.version);
    // Line ends aside: a checkout may have turned them into CRLF.
    if same.replace("\r\n", "\n") == there.unwrap_or_default().replace("\r\n", "\n") {
        return same;
    }
    at(&Version {
        patch: old.version.patch + 1,
        ..old.version
    })
}

/// The add-ons of the catalogue already in `out`: none when there is none
/// (read loosely, unsigned: only to compare).
fn published(out: &Path) -> Vec<CatalogueEntry> {
    fs::read(out.join("catalogue.json"))
        .ok()
        .and_then(|json| serde_json::from_slice::<Catalogue>(&json).ok())
        .map(|catalogue| catalogue.addons)
        .unwrap_or_default()
}

/// Packs every add-on under `root` into `out` and writes the catalogue,
/// signed with `key`.
pub fn publish(root: &Path, out: &Path, key: &str) -> Result<Catalogue, String> {
    let mut folders = Vec::new();
    addon_folders(root, &mut folders)?;
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let before = published(out);
    let mut addons: Vec<CatalogueEntry> = Vec::new();
    for folder in &folders {
        let (manifest, bytes) =
            pack_folder(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        if addons.iter().any(|a| a.id == manifest.id) {
            return Err(format!(
                "{}: the id {} is used twice",
                folder.display(),
                manifest.id
            ));
        }
        let sha256 = sha256_hex(&bytes);
        // Changed under a version already published: the app would never
        // offer it, as it believes it has that version.
        if let Some(old) = before
            .iter()
            .find(|a| a.id == manifest.id && a.version == manifest.version)
            && old.sha256 != sha256
        {
            return Err(format!(
                "{}: {} {} changed since it was published: give it a new version",
                folder.display(),
                manifest.id,
                manifest.version
            ));
        }
        let write = |name: &str, data: &[u8]| {
            fs::write(out.join(name), data).map_err(|e| format!("{name}: {e}"))
        };
        let file = file_name(&manifest, "cwaddon");
        write(&file, &bytes)?;
        let preview = match fs::read(folder.join("preview.png")) {
            Ok(png) => {
                let name = file_name(&manifest, "png");
                write(&name, &png)?;
                Some(name)
            }
            Err(_) => None,
        };
        addons.push(CatalogueEntry {
            id: manifest.id,
            name: manifest.name,
            name_fr: manifest.name_fr,
            r#type: manifest.r#type,
            version: manifest.version,
            min_app: manifest.min_app,
            size: bytes.len() as u64,
            sha256,
            file,
            preview,
            author: manifest.author,
            description: manifest.description,
            description_fr: manifest.description_fr,
        });
    }
    addons.sort_by(|a, b| (a.r#type, &a.id).cmp(&(b.r#type, &b.id)));
    let catalogue = Catalogue { version: 1, addons };
    let json = serde_json::to_string_pretty(&catalogue).map_err(|e| e.to_string())? + "\n";
    let signature = sign(json.as_bytes(), key)?;
    fs::write(out.join("catalogue.json"), &json).map_err(|e| format!("catalogue.json: {e}"))?;
    fs::write(out.join("catalogue.json.minisig"), signature)
        .map_err(|e| format!("catalogue.json.minisig: {e}"))?;
    Ok(catalogue)
}

// ---- themes from the palettes ----

#[derive(Deserialize)]
struct PaletteFile {
    palettes: Vec<Palette>,
}

/// A palette of `docs/design/palettes.json` (other fields ignored).
#[derive(Debug, Clone, Deserialize)]
pub struct Palette {
    pub id: String,
    pub name: String,
    /// `light` or `dark`.
    pub scheme: String,
    pub ground: String,
    pub main: String,
    pub support: String,
    pub accent: String,
}

/// A theme add-on made: its id, its `addon.json`, its `preview.png`.
pub struct ThemeAddon {
    pub id: String,
    pub manifest: String,
    pub preview: Vec<u8>,
}

type Rgb = [f64; 3];

fn parse_hex(hex: &str) -> Option<Rgb> {
    let hex = hex.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(f64::from);
    Some([channel(0)?, channel(2)?, channel(4)?])
}

fn to_hex(c: Rgb) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        c[0].round() as u8,
        c[1].round() as u8,
        c[2].round() as u8
    )
}

/// `a` moved toward `b` by `t` (0: `a`, 1: `b`).
fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// The WCAG contrast ratio of two colours.
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let luminance = |c: Rgb| {
        let lin = |v: f64| {
            let v = v / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    };
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

const WHITE: Rgb = [255.0; 3];
const BLACK: Rgb = [0.0; 3];

/// The colours of a theme mode from `palette`, or why it is not made.
fn mode_tokens(palette: &Palette) -> Result<BTreeMap<String, String>, String> {
    let colour = |name: &str, value: &str| {
        parse_hex(value).ok_or_else(|| format!("{}: {name} \"{value}\" is not #RRGGBB", palette.id))
    };
    let ground = colour("ground", &palette.ground)?;
    let main = colour("main", &palette.main)?;
    let support = colour("support", &palette.support)?;
    let accent = colour("accent", &palette.accent)?;
    let accent_contrast = contrast(accent, ground);
    if accent_contrast < 3.0 {
        return Err(format!(
            "{}: its accent has a contrast of {accent_contrast:.1} on its ground (3.0 at least)",
            palette.id
        ));
    }
    let dark = palette.scheme == "dark";
    // The surfaces step away from the ground: toward white in light (as the
    // Windows cards are), lifted a little in dark.
    let [main_bg, card, sub, dialog] = if dark {
        [0.03, 0.07, 0.05, 0.10].map(|t| mix(ground, WHITE, t))
    } else {
        [
            mix(ground, WHITE, 0.5),
            mix(ground, WHITE, 0.8),
            mix(ground, BLACK, 0.03),
            mix(ground, WHITE, 0.9),
        ]
    };
    // The ground when it reads well on the accent, else the more readable
    // of the ground and the main text.
    let on_acc =
        if contrast(accent, ground) >= 4.5 || contrast(accent, ground) >= contrast(accent, main) {
            ground
        } else {
            main
        };
    let tokens = [
        ("--mica", ground),
        ("--main", main_bg),
        ("--card", card),
        ("--sub", sub),
        ("--dialog", dialog),
        ("--tx", main),
        ("--mut", mix(main, ground, 0.25)),
        ("--dim", mix(main, ground, 0.45)),
        ("--acc", accent),
        ("--on-acc", on_acc),
        ("--logo", main),
        ("--logo-arc", support),
        ("--logo-acc", accent),
    ];
    debug_assert_eq!(tokens.len(), REQUIRED_TOKENS.len());
    Ok(tokens
        .into_iter()
        .map(|(name, value)| (name.to_owned(), to_hex(value)))
        .collect())
}

/// The first word of a palette's name: « Fluent » and « Fluent sombre »
/// share it.
fn stem(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

/// The theme add-ons of `palettes`, and the palettes skipped with why. Two
/// palettes of one name stem, one light and one dark, make one theme of two
/// modes (named by the stem, its id from the light one); any other palette
/// makes a theme of its one mode.
pub fn themes_from_palettes(
    palettes: &[Palette],
    min_app: Version,
) -> (Vec<ThemeAddon>, Vec<String>) {
    let mut themes = Vec::new();
    let mut skipped = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for palette in palettes {
        if done.contains(&palette.id.as_str()) {
            continue;
        }
        let same: Vec<&Palette> = palettes
            .iter()
            .filter(|p| stem(&p.name) == stem(&palette.name))
            .collect();
        let light: Vec<&&Palette> = same.iter().filter(|p| p.scheme != "dark").collect();
        let dark: Vec<&&Palette> = same.iter().filter(|p| p.scheme == "dark").collect();
        let family: Vec<&Palette> = if same.len() == 2 && light.len() == 1 && dark.len() == 1 {
            vec![light[0], dark[0]]
        } else {
            vec![palette]
        };
        done.extend(family.iter().map(|p| p.id.as_str()));
        let mut modes = BTreeMap::new();
        for p in &family {
            match mode_tokens(p) {
                Ok(tokens) => {
                    let mode = if p.scheme == "dark" { "dark" } else { "light" };
                    modes.insert(mode, tokens);
                }
                Err(why) => skipped.push(why),
            }
        }
        if modes.is_empty() {
            continue;
        }
        let first = family[0];
        let (id, name) = if family.len() == 2 {
            (format!("theme-{}", first.id), stem(&first.name).to_owned())
        } else {
            (format!("theme-{}", first.id), first.name.clone())
        };
        let manifest = serde_json::json!({
            "id": id,
            "name": name,
            "type": "theme",
            "version": "1.0.0",
            "min_app": min_app.to_string(),
            "author": "Raidtech",
            "description": format!("The colours of the {name} palette of the logo."),
            "description_fr": format!("Les couleurs de la palette {name} du logo."),
            "theme": { "modes": modes },
        });
        // Light first, as the grid of Settings shows them.
        let preview = draw_preview(
            &["light", "dark"]
                .iter()
                .filter_map(|m| modes.get(m))
                .collect::<Vec<_>>(),
        );
        themes.push(ThemeAddon {
            id,
            manifest: serde_json::to_string_pretty(&manifest).expect("JSON") + "\n",
            preview,
        });
    }
    (themes, skipped)
}

// ---- the preview ----

const PREVIEW_W: usize = 512;
const PREVIEW_H: usize = 320;

/// A picture of the app in each mode, side by side: the column with its
/// selected entry, the page and its cards.
fn draw_preview(modes: &[&BTreeMap<String, String>]) -> Vec<u8> {
    let mut pixels = vec![0u8; PREVIEW_W * PREVIEW_H * 4];
    let mut fill = |x0: usize, y0: usize, w: usize, h: usize, c: Rgb| {
        for y in y0..(y0 + h).min(PREVIEW_H) {
            for x in x0..(x0 + w).min(PREVIEW_W) {
                let i = (y * PREVIEW_W + x) * 4;
                pixels[i..i + 4].copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, 255]);
            }
        }
    };
    let width = PREVIEW_W / modes.len();
    for (n, tokens) in modes.iter().enumerate() {
        let c = |name: &str| parse_hex(&tokens[name]).unwrap_or(WHITE);
        let x = n * width;
        fill(x, 0, width, PREVIEW_H, c("--mica"));
        let side = width / 4;
        for (row, colour) in [c("--acc"), c("--mut"), c("--mut"), c("--mut")]
            .into_iter()
            .enumerate()
        {
            fill(x + 14, 28 + row * 22, side - 28, 6, colour);
        }
        let (px, py) = (x + side, 16);
        let (pw, ph) = (width - side, PREVIEW_H - py);
        fill(px, py, pw, ph, c("--main"));
        fill(px + 16, py + 18, pw / 3, 10, c("--tx"));
        let cols = 3;
        let gap = 10;
        let card_w = (pw - 32 - gap * (cols - 1)) / cols;
        let card_h = 64;
        for i in 0..6 {
            let colour = if i == 0 { c("--acc") } else { c("--card") };
            let cx = px + 16 + (i % cols) * (card_w + gap);
            let cy = py + 48 + (i / cols) * (card_h + gap);
            fill(cx, cy, card_w, card_h, colour);
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, PREVIEW_W as u32, PREVIEW_H as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("PNG header");
    writer.write_image_data(&pixels).expect("PNG data");
    writer.finish().expect("PNG end");
    out
}

#[cfg(test)]
mod tests;
