//! The icons of the games' executables, for the tiles, the game pages and
//! the lists of programs: the icon of the .exe, 64 px, extracted on this
//! machine and kept in `%LOCALAPPDATA%\Raidtech Clipper\exe-icons` as
//! `<key>.png`. The key is the executable's file name, case ignored, in
//! hexadecimal. Served by the `thumb` protocol (`exe-icon/<key>-<mtime_ms>`).
//!
//! An icon is extracted when a game is detected (its process runs, its path
//! is known), when a profile is added from a file picker and for the list of
//! running programs. A process that cannot be opened (protected, run as
//! administrator) has no icon: the page shows initials.

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use serde::Serialize;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use windows::Win32::UI::Shell::SHDefExtractIconW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::{HSTRING, PCWSTR};

use crate::state::AppState;

/// Side of the icons, in pixels.
pub const ICON_SIZE: u32 = 64;

/// The icon of an executable, as the page addresses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExeIcon {
    pub key: String,
    /// Modification time of the file: a new icon is a new URL.
    pub mtime_ms: i64,
}

/// The key of `exe`: its file name (any folder dropped) in lower case,
/// UTF-8, in hexadecimal.
pub fn icon_key(exe: &str) -> String {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).trim();
    name.to_lowercase()
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `%LOCALAPPDATA%\Raidtech Clipper\exe-icons` (beside the editor's folder).
pub fn icons_dir(state: &AppState) -> PathBuf {
    state.editor_dir.with_file_name("exe-icons")
}

fn mtime_ms(path: &Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

/// The icon kept for `exe`, if any.
pub fn icon_of(dir: &Path, exe: &str) -> Option<ExeIcon> {
    let key = icon_key(exe);
    let mtime_ms = mtime_ms(&dir.join(format!("{key}.png")))?;
    Some(ExeIcon { key, mtime_ms })
}

/// The file of the icon `key` that is still `mtime_ms`; `None` when absent
/// or replaced since.
pub fn icon_file(dir: &Path, key: &str, mtime_ms: i64) -> Option<PathBuf> {
    // A key is hexadecimal: nothing else reaches the file system.
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let file = dir.join(format!("{key}.png"));
    (self::mtime_ms(&file)? == mtime_ms).then_some(file)
}

/// Extracts the icon of the executable `exe_path` into `dir`, unless it is
/// already there.
pub fn cache_icon(dir: &Path, exe_path: &Path) -> Result<ExeIcon, String> {
    let exe = exe_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{}: no file name", exe_path.display()))?;
    // The detection, « Jeux en cours » and « Ajouter un jeu » may ask for
    // the same icon at once: one at a time, the next finds it written
    // (never two writers on the same `.part`).
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _writing = WRITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(icon) = icon_of(dir, exe) {
        return Ok(icon);
    }
    if !exe_path.is_file() {
        return Err(format!("{}: not found", exe_path.display()));
    }
    let rgba = extract_rgba(exe_path)?;
    let png = encode_png(&rgba).map_err(|e| format!("{}: {e}", exe_path.display()))?;
    let key = icon_key(exe);
    let failed = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::fs::create_dir_all(dir).map_err(failed)?;
    let target = dir.join(format!("{key}.png"));
    // Written beside, then put in place: a reader never sees half a file.
    let part = dir.join(format!("{key}.png.part"));
    std::fs::write(&part, png)
        .and_then(|()| std::fs::rename(&part, &target))
        .map_err(|e| {
            let _ = std::fs::remove_file(&part);
            failed(e)
        })?;
    icon_of(dir, exe).ok_or_else(|| format!("{}: icon not written", target.display()))
}

/// The icon of the executable of process `pid`, named `exe`: the one kept,
/// else extracted from the process's file. `None` when there is none and
/// the process cannot be opened.
pub fn cache_icon_of_pid(dir: &Path, exe: &str, pid: u32) -> Option<ExeIcon> {
    if let Some(icon) = icon_of(dir, exe) {
        return Some(icon);
    }
    let path = clipper_core::game::process_path(pid)?;
    match cache_icon(dir, &path) {
        Ok(icon) => Some(icon),
        Err(e) => {
            tracing::debug!("no icon for {exe}: {e}");
            None
        }
    }
}

/// An icon's pixels: `ICON_SIZE` × `ICON_SIZE`, RGBA, top row first.
struct Rgba {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

fn encode_png(image: &Rgba) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&image.pixels)?;
    writer.finish()?;
    Ok(out)
}

/// The first icon of `path`, at [`ICON_SIZE`].
fn extract_rgba(path: &Path) -> Result<Rgba, String> {
    let wide = HSTRING::from(path.as_os_str());
    let mut icon = HICON::default();
    // SAFETY: `wide` is NUL-terminated and outlives the call; `icon` is a
    // valid out pointer. Low word of the size: the large icon's.
    let result = unsafe {
        SHDefExtractIconW(
            PCWSTR(wide.as_ptr()),
            0,
            0,
            Some(&raw mut icon),
            None,
            ICON_SIZE,
        )
    };
    if result.is_err() || icon.is_invalid() {
        return Err(format!("{}: no icon ({result:?})", path.display()));
    }
    let pixels = icon_pixels(icon);
    // SAFETY: the icon was created for us and is not used afterwards.
    let _ = unsafe { DestroyIcon(icon) };
    pixels.map_err(|e| format!("{}: {e}", path.display()))
}

/// Deletes a bitmap of an [`ICONINFO`] (it belongs to the caller).
fn delete_bitmap(bitmap: HBITMAP) {
    if !bitmap.is_invalid() {
        // SAFETY: the bitmap is ours and not used afterwards.
        let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
    }
}

/// The pixels of `icon`, alpha included.
fn icon_pixels(icon: HICON) -> Result<Rgba, String> {
    let mut info = ICONINFO::default();
    // SAFETY: `info` is a valid out pointer; its bitmaps are ours to delete.
    unsafe { GetIconInfo(icon, &mut info) }.map_err(|e| format!("GetIconInfo: {e}"))?;
    let pixels = if info.hbmColor.is_invalid() {
        Err("monochrome icon".to_string())
    } else {
        bitmap_pixels(info.hbmColor, info.hbmMask)
    };
    delete_bitmap(info.hbmColor);
    delete_bitmap(info.hbmMask);
    pixels
}

/// Reads `bitmap` as 32-bit BGRA rows, top row first. `None` on failure.
fn read_bgra(bitmap: HBITMAP, width: u32, height: u32) -> Option<Vec<u8>> {
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Negative: top-down rows.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: no window: the screen's DC, released below.
    let dc = unsafe { GetDC(None) };
    if dc.is_invalid() {
        return None;
    }
    // SAFETY: `bgra` holds `height` rows of `width` 32-bit pixels, the
    // layout `bmi` asks for.
    let lines = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            height,
            Some(bgra.as_mut_ptr().cast::<c_void>()),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    // SAFETY: the DC was got above, from no window.
    unsafe { ReleaseDC(None, dc) };
    (lines == height as i32).then_some(bgra)
}

/// The colour bitmap of an icon as RGBA. Without alpha (an old icon), the
/// mask says which pixels are transparent.
fn bitmap_pixels(color: HBITMAP, mask: HBITMAP) -> Result<Rgba, String> {
    let mut bitmap = BITMAP::default();
    // SAFETY: `bitmap` is a valid out buffer of the size given.
    let read = unsafe {
        GetObjectW(
            HGDIOBJ(color.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut bitmap).cast::<c_void>()),
        )
    };
    let (width, height) = (bitmap.bmWidth, bitmap.bmHeight);
    if read == 0 || width <= 0 || height <= 0 || width > 1024 || height > 1024 {
        return Err("unreadable icon bitmap".into());
    }
    let (width, height) = (width as u32, height as u32);
    let mut pixels = read_bgra(color, width, height).ok_or("GetDIBits failed")?;
    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    let mask = if has_alpha {
        None
    } else {
        read_bgra(mask, width, height)
    };
    for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        pixel.swap(0, 2);
        if !has_alpha {
            // A white mask pixel is transparent; no mask: all opaque.
            let transparent = mask.as_ref().is_some_and(|m| m[i * 4] != 0);
            pixel[3] = if transparent { 0 } else { 255 };
        }
    }
    Ok(Rgba {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notepad() -> PathBuf {
        let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        PathBuf::from(windir).join("System32").join("notepad.exe")
    }

    #[test]
    fn the_key_ignores_case_and_path() {
        assert_eq!(icon_key("C:\\Games\\Foo.EXE"), icon_key("foo.exe"));
        assert_eq!(icon_key("D:/x/Foo.exe"), icon_key("FOO.exe"));
        assert_ne!(icon_key("foo.exe"), icon_key("bar.exe"));
        assert!(
            icon_key("Étoile 2.exe")
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
        );
    }

    #[test]
    fn extracts_the_icon_of_notepad() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("exe-icons");
        let icon = cache_icon(&dir, &notepad()).unwrap();
        assert_eq!(icon.key, icon_key("notepad.exe"));
        let file = dir.join(format!("{}.png", icon.key));
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let reader = decoder.read_info().unwrap();
        let info = reader.info();
        assert_eq!((info.width, info.height), (ICON_SIZE, ICON_SIZE));
        // Kept: a second call extracts nothing.
        assert_eq!(cache_icon(&dir, &notepad()).unwrap(), icon);
        assert_eq!(icon_of(&dir, "NOTEPAD.EXE"), Some(icon.clone()));
        assert_eq!(icon_file(&dir, &icon.key, icon.mtime_ms), Some(file));
        assert_eq!(icon_file(&dir, &icon.key, icon.mtime_ms - 1), None);
        assert_eq!(icon_file(&dir, "zz/..", icon.mtime_ms), None);
        // No `.part` left behind.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn a_missing_exe_has_no_icon() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("exe-icons");
        assert!(cache_icon(&dir, &temp.path().join("missing.exe")).is_err());
        assert!(!dir.exists() || std::fs::read_dir(&dir).unwrap().count() == 0);
    }

    #[test]
    fn a_process_that_cannot_be_opened_has_no_icon() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(cache_icon_of_pid(temp.path(), "x.exe", 0), None);
    }
}
