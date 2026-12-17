//! The `.cwaddon` file: a ZIP archive with `addon.json`, the files the add-on
//! names, and `preview.png`.
//!
//! [`read_package`] is the one gate every add-on passes, from the store or
//! from a file: anything it does not expect is refused, whole.

use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

use sha2::{Digest, Sha256};

use crate::AddonError;
use crate::manifest::{Manifest, file_name_ok, parse_manifest};

/// Largest `.cwaddon`, packed and unpacked, in bytes.
pub const MAX_PACKAGE_BYTES: u64 = 5 * 1024 * 1024;
/// Most entries in the archive.
pub const MAX_ENTRIES: usize = 64;
/// Largest preview, in pixels.
pub const PREVIEW_MAX: (u32, u32) = (512, 320);
/// Largest language pack, in bytes.
pub const MAX_LANGUAGE_BYTES: u64 = 512 * 1024;
/// Largest stylesheet of a style, in bytes.
pub const MAX_STYLE_CSS_BYTES: usize = 512 * 1024;
/// The kinds of file a style may hold besides its stylesheet.
const STYLE_FILE_KINDS: [&str; 4] = [".woff2", ".png", ".webp", ".txt"];

/// An add-on read and checked: its manifest, the files it names, its preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub manifest: Manifest,
    pub files: BTreeMap<String, Vec<u8>>,
    pub preview: Option<Vec<u8>>,
}

fn too_large(what: &str, max: u64) -> AddonError {
    AddonError::TooLarge {
        what: what.into(),
        max,
    }
}

/// Reads and checks a `.cwaddon`.
pub fn read_package(bytes: &[u8]) -> Result<Package, AddonError> {
    if bytes.len() as u64 > MAX_PACKAGE_BYTES {
        return Err(too_large("the add-on", MAX_PACKAGE_BYTES));
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| AddonError::Io(format!("not an add-on archive: {e}")))?;
    if zip.len() > MAX_ENTRIES {
        return Err(too_large("the number of files", MAX_ENTRIES as u64));
    }
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let mut file = zip
            .by_index(i)
            .map_err(|e| AddonError::Io(format!("unreadable archive: {e}")))?;
        let name = file
            .name()
            .map_err(|e| AddonError::BadPath(format!("a file name: {e}")))?
            .into_owned();
        if file.is_dir() || file.is_symlink() || !file_name_ok(&name) {
            return Err(AddonError::BadPath(name));
        }
        if entries.keys().any(|k| k.eq_ignore_ascii_case(&name)) {
            return Err(AddonError::BadPath(format!("{name} (twice)")));
        }
        let left = MAX_PACKAGE_BYTES - total;
        let mut data = Vec::new();
        (&mut file)
            .take(left + 1)
            .read_to_end(&mut data)
            .map_err(|e| AddonError::Io(format!("unreadable archive: {e}")))?;
        total += data.len() as u64;
        if total > MAX_PACKAGE_BYTES {
            return Err(too_large("the unpacked add-on", MAX_PACKAGE_BYTES));
        }
        entries.insert(name, data);
    }
    let manifest_bytes = entries
        .remove("addon.json")
        .ok_or_else(|| AddonError::MissingFile("addon.json".into()))?;
    let text = String::from_utf8(manifest_bytes)
        .map_err(|_| AddonError::Json("addon.json is not UTF-8".into()))?;
    let manifest = parse_manifest(&text)?;
    let preview = entries.remove("preview.png");
    if let Some(png) = &preview {
        check_preview(png)?;
    }
    let mut files = BTreeMap::new();
    for name in manifest.named_files() {
        let data = entries
            .remove(name)
            .ok_or_else(|| AddonError::MissingFile(name.to_owned()))?;
        files.insert(name.to_owned(), data);
    }
    if let Some(extra) = entries.into_keys().next() {
        return Err(AddonError::UnexpectedFile(extra));
    }
    if let Some(spec) = &manifest.sharing {
        let text = std::str::from_utf8(&files[&spec.file])
            .map_err(|_| AddonError::Sxcu("not UTF-8".into()))?;
        clipper_upload::sxcu::parse_sxcu(text).map_err(|e| AddonError::Sxcu(e.to_string()))?;
    }
    if let Some(spec) = &manifest.language {
        let data = &files[&spec.file];
        if data.len() as u64 > MAX_LANGUAGE_BYTES {
            return Err(too_large(&spec.file, MAX_LANGUAGE_BYTES));
        }
        let value: serde_json::Value = serde_json::from_slice(data)
            .map_err(|e| AddonError::Json(format!("{}: {e}", spec.file)))?;
        let ok = value
            .as_object()
            .is_some_and(|o| o.values().all(serde_json::Value::is_string));
        if !ok {
            return Err(AddonError::Json(format!(
                "{}: an object of texts is expected",
                spec.file
            )));
        }
    }
    if let Some(spec) = &manifest.style {
        for file in &spec.files {
            let lower = file.to_ascii_lowercase();
            if !STYLE_FILE_KINDS.iter().any(|k| lower.ends_with(k)) {
                return Err(AddonError::BadStyleFile(file.clone()));
            }
        }
        let css = &files[&spec.css];
        if css.len() > MAX_STYLE_CSS_BYTES {
            return Err(too_large(&spec.css, MAX_STYLE_CSS_BYTES as u64));
        }
        let text = std::str::from_utf8(css)
            .map_err(|_| AddonError::Json(format!("{}: not UTF-8", spec.css)))?;
        let names: Vec<&str> = spec.files.iter().map(String::as_str).collect();
        crate::style_css::check_style_css(text, &names)?;
    }
    Ok(Package {
        manifest,
        files,
        preview,
    })
}

fn check_preview(bytes: &[u8]) -> Result<(), AddonError> {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let reader = decoder
        .read_info()
        .map_err(|e| AddonError::Preview(format!("not a PNG: {e}")))?;
    let info = reader.info();
    if info.width > PREVIEW_MAX.0 || info.height > PREVIEW_MAX.1 {
        return Err(AddonError::Preview(format!(
            "{}×{}, at most {}×{}",
            info.width, info.height, PREVIEW_MAX.0, PREVIEW_MAX.1
        )));
    }
    Ok(())
}

/// The `min_app` of the add-on `bytes`, read before anything is checked: an
/// add-on made for a later Captuwured may use fields or tokens this one
/// refuses, and "needs Captuwured x.y" is then the true reason. `None` when
/// it cannot be read.
pub fn manifest_min_app(bytes: &[u8]) -> Option<crate::Version> {
    if bytes.len() as u64 > MAX_PACKAGE_BYTES {
        return None;
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let file = zip.by_name("addon.json").ok()?;
    let mut text = Vec::new();
    file.take(crate::manifest::MAX_MANIFEST_BYTES as u64 + 1)
        .read_to_end(&mut text)
        .ok()?;
    if text.len() > crate::manifest::MAX_MANIFEST_BYTES {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&text).ok()?;
    value.get("min_app")?.as_str()?.parse().ok()
}

/// Writes a `.cwaddon`: `addon.json` then `files`, deflated. The result is
/// not checked: [`read_package`] does that.
pub fn write_package(manifest_json: &str, files: &[(&str, &[u8])]) -> Result<Vec<u8>, AddonError> {
    let io = |e: zip::result::ZipError| AddonError::Io(e.to_string());
    let mut out = Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut out);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, data: &[u8]| -> Result<(), AddonError> {
        zip.start_file(name, options).map_err(io)?;
        zip.write_all(data)
            .map_err(|e| AddonError::Io(e.to_string()))
    };
    put("addon.json", manifest_json.as_bytes())?;
    for (name, data) in files {
        put(name, data)?;
    }
    zip.finish().map_err(io)?;
    Ok(out.into_inner())
}

/// The SHA-256 of `bytes`, in lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::AddonError;
    use crate::manifest::tests::{language_with, sample_sharing, sample_theme};

    pub(crate) const SXCU: &str = r#"{"Version": "17.0.0", "Name": "Discord webhook", "DestinationType": "FileUploader",
        "RequestMethod": "POST", "RequestURL": "https://example.com/upload", "Body": "MultipartFormData",
        "FileFormName": "file", "URL": "{json:url}"}"#;

    pub(crate) fn png_of(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgb);
        let mut writer = enc.write_header().unwrap();
        writer
            .write_image_data(&vec![0u8; (w * h * 3) as usize])
            .unwrap();
        drop(writer);
        out
    }

    pub(crate) fn theme_package() -> Vec<u8> {
        write_package(&sample_theme(), &[("preview.png", &png_of(64, 40))]).unwrap()
    }

    #[test]
    fn round_trip_package() {
        let p = read_package(&theme_package()).unwrap();
        assert_eq!(p.manifest.id, "theme-sauge");
        assert!(p.preview.is_some());
        let sharing = write_package(
            &sample_sharing(),
            &[("Discord webhook.sxcu", SXCU.as_bytes())],
        )
        .unwrap();
        let p = read_package(&sharing).unwrap();
        assert!(p.files.contains_key("Discord webhook.sxcu"));
        assert!(p.preview.is_none());
    }

    /// A zip written by hand, to hold names `write_package` refuses.
    fn raw_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut out);
        for (name, data) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            std::io::Write::write_all(&mut zip, data).unwrap();
        }
        zip.finish().unwrap();
        out.into_inner()
    }

    #[test]
    fn refuses_dot_dot_and_absolute() {
        let manifest = sample_theme();
        for bad in [
            "../evil.txt",
            "/abs.txt",
            "C:/x.txt",
            "dir\\x.txt",
            "sub/x.txt",
        ] {
            let z = raw_zip(&[("addon.json", manifest.as_bytes()), (bad, b"x")]);
            assert!(
                matches!(read_package(&z), Err(AddonError::BadPath(_))),
                "{bad}: {:?}",
                read_package(&z).err()
            );
        }
    }

    #[test]
    fn refuses_extra_file() {
        let z = raw_zip(&[
            ("addon.json", sample_theme().as_bytes()),
            ("notes.txt", b"x"),
        ]);
        assert_eq!(
            read_package(&z).err(),
            Some(AddonError::UnexpectedFile("notes.txt".into()))
        );
    }

    #[test]
    fn refuses_duplicate_names() {
        let z = raw_zip(&[
            ("addon.json", sample_theme().as_bytes()),
            ("ADDON.json", sample_theme().as_bytes()),
        ]);
        assert!(read_package(&z).is_err());
    }

    #[test]
    fn refuses_too_many_entries() {
        let names: Vec<String> = (0..65).map(|i| format!("f{i}.txt")).collect();
        let mut entries: Vec<(&str, &[u8])> =
            names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
        let manifest = sample_theme();
        entries.insert(0, ("addon.json", manifest.as_bytes()));
        let z = raw_zip(&entries);
        assert!(matches!(read_package(&z), Err(AddonError::TooLarge { .. })));
    }

    #[test]
    fn refuses_unpacked_over_5mb() {
        let zeros = vec![0u8; 6 * 1024 * 1024];
        let z = raw_zip(&[
            ("addon.json", sample_theme().as_bytes()),
            ("preview.png", &zeros),
        ]);
        assert!(z.len() < 1024 * 1024, "the bomb compresses");
        assert!(matches!(read_package(&z), Err(AddonError::TooLarge { .. })));
    }

    #[test]
    fn missing_manifest() {
        let z = raw_zip(&[("preview.png", &png_of(4, 4))]);
        assert_eq!(
            read_package(&z).err(),
            Some(AddonError::MissingFile("addon.json".into()))
        );
    }

    #[test]
    fn preview_too_big() {
        let z = write_package(&sample_theme(), &[("preview.png", &png_of(513, 320))]);
        let z = z.unwrap();
        assert!(matches!(read_package(&z), Err(AddonError::Preview(_))));
        let z = write_package(&sample_theme(), &[("preview.png", b"not a png")]).unwrap();
        assert!(matches!(read_package(&z), Err(AddonError::Preview(_))));
    }

    #[test]
    fn sharing_needs_valid_sxcu() {
        let z = write_package(&sample_sharing(), &[]).unwrap();
        assert_eq!(
            read_package(&z).err(),
            Some(AddonError::MissingFile("Discord webhook.sxcu".into()))
        );
        let z = write_package(
            &sample_sharing(),
            &[("Discord webhook.sxcu", b"{\"Name\": \"x\"}")],
        )
        .unwrap();
        assert!(matches!(read_package(&z), Err(AddonError::Sxcu(_))));
    }

    #[test]
    fn language_file_must_be_an_object_of_strings() {
        let ok = write_package(
            &language_with("de"),
            &[("de.json", br#"{"app.title": "Captuwured"}"#)],
        )
        .unwrap();
        assert!(read_package(&ok).is_ok());
        let bad =
            write_package(&language_with("de"), &[("de.json", br#"{"app.title": 3}"#)]).unwrap();
        assert!(matches!(read_package(&bad), Err(AddonError::Json(_))));
    }

    fn style_package(names: &[&str], css: &[u8]) -> Vec<u8> {
        let list = names
            .iter()
            .map(|n| format!("\"{n}\""))
            .collect::<Vec<_>>()
            .join(", ");
        let manifest =
            crate::manifest::tests::sample_style("").replace("\"a.woff2\", \"b.png\"", &list);
        let mut files: Vec<(&str, &[u8])> = vec![("style.css", css)];
        for n in names {
            files.push((n, b"x"));
        }
        write_package(&manifest, &files).unwrap()
    }

    #[test]
    fn style_package_accepts_fonts_and_images() {
        let z = style_package(&["a.woff2", "b.png", "c.webp", "OFL.txt"], b"");
        let p = read_package(&z).unwrap();
        assert_eq!(p.files.len(), 5);
    }

    #[test]
    fn style_package_refuses_svg() {
        let z = style_package(&["a.svg"], b"");
        assert_eq!(
            read_package(&z).err(),
            Some(AddonError::BadStyleFile("a.svg".into()))
        );
    }

    #[test]
    fn style_package_with_bad_css_is_refused() {
        let z = style_package(&["a.png"], b"a { color: #f00 }");
        assert!(matches!(
            read_package(&z),
            Err(AddonError::StyleCss(
                crate::style_css::StyleCssError::Colour { .. }
            ))
        ));
        let ok = style_package(&["a.png"], b"a { background: url(a.png) }");
        assert!(read_package(&ok).is_ok());
    }

    #[test]
    fn style_css_over_limit_is_refused() {
        let css = vec![b' '; MAX_STYLE_CSS_BYTES + 1];
        let z = style_package(&[], &css);
        assert!(matches!(read_package(&z), Err(AddonError::TooLarge { .. })));
    }

    #[test]
    fn sha256_of_abc() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
