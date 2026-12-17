//! The icon of the app at the size and in the colour Windows shows it.
//!
//! Size: Tauri hands the notification area and the windows the largest image
//! of `icon.ico` (256 px), and Windows shrinks it to 16 or 24 px with a
//! coarse filter. `icons/sized/` holds the mark drawn at each small size
//! (`docs/design/logo/make.py`); this picks the one that matches the screen.
//!
//! Colour: the logo is one colour, dark on a light taskbar and white on a
//! dark one. The theme of the taskbar is the "Windows mode" of the colour
//! settings (`SystemUsesLightTheme`), not the mode of the apps; a thread
//! watches it and swaps the icons when it changes. The icon of the .exe
//! and of the installer (Start menu, Explorer) is fixed at build time: the
//! tile of `icon.ico`, used nowhere else.

use std::ffi::c_void;

use tauri::image::Image;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RRF_RT_REG_DWORD, RegCloseKey, RegGetValueW,
    RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::core::w;

/// The rendered sizes, smallest first: (size, on a light taskbar, on a dark one).
static SIZED: [(u32, Image<'static>, Image<'static>); 7] = [
    (16, tauri::include_image!("icons/sized/light/16.png"), tauri::include_image!("icons/sized/dark/16.png")),
    (20, tauri::include_image!("icons/sized/light/20.png"), tauri::include_image!("icons/sized/dark/20.png")),
    (24, tauri::include_image!("icons/sized/light/24.png"), tauri::include_image!("icons/sized/dark/24.png")),
    (32, tauri::include_image!("icons/sized/light/32.png"), tauri::include_image!("icons/sized/dark/32.png")),
    (40, tauri::include_image!("icons/sized/light/40.png"), tauri::include_image!("icons/sized/dark/40.png")),
    (48, tauri::include_image!("icons/sized/light/48.png"), tauri::include_image!("icons/sized/dark/48.png")),
    (64, tauri::include_image!("icons/sized/light/64.png"), tauri::include_image!("icons/sized/dark/64.png")),
];

/// Size of a notification-area icon at 100 %, in pixels.
const TRAY_PX: f64 = 16.0;
/// Size of a taskbar icon at 100 %, in pixels (Windows 11).
const TASKBAR_PX: f64 = 24.0;

/// The smallest rendered size at least `px` wide (the largest one past it),
/// for a light or a dark taskbar.
fn pick(px: f64, light: bool) -> Image<'static> {
    let wanted = px.ceil() as u32;
    let (_, on_light, on_dark) = SIZED
        .iter()
        .find(|(size, _, _)| *size >= wanted)
        .unwrap_or(&SIZED[SIZED.len() - 1]);
    if light { on_light } else { on_dark }.clone()
}

/// The icon of the notification area, at the scale of the main screen.
pub fn tray<R: Runtime>(app: &AppHandle<R>) -> Image<'static> {
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map_or(1.0, |m| m.scale_factor());
    pick(TRAY_PX * scale, taskbar_is_light())
}

/// The icon a window gets when it is created, before [`set_window_icon`]
/// knows its screen: the largest rendered mark, in the taskbar's ink.
pub fn default_window() -> Image<'static> {
    pick(f64::MAX, taskbar_is_light())
}

/// Gives a window the icon at the scale of its screen (title bar and
/// taskbar). A failure only leaves the previous icon.
pub fn set_window_icon<R: Runtime>(window: &WebviewWindow<R>) {
    let scale = window.scale_factor().unwrap_or(1.0);
    if let Err(e) = window.set_icon(pick(TASKBAR_PX * scale, taskbar_is_light())) {
        tracing::warn!("window icon not set: {e}");
    }
}

/// Sets every icon again: after a change of the taskbar's theme.
fn refresh<R: Runtime>(app: &AppHandle<R>) {
    if let Some(tray) = app.tray_by_id(crate::tray::TRAY_ID)
        && let Err(e) = tray.set_icon(Some(self::tray(app)))
    {
        tracing::warn!("tray icon not set: {e}");
    }
    for window in app.webview_windows().values() {
        set_window_icon(window);
    }
}

const PERSONALIZE: windows::core::PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");

/// Whether the taskbar is light ("Windows mode" of the colour settings).
/// Dark when the value cannot be read: the default of Windows 11.
pub fn taskbar_is_light() -> bool {
    personalize_flag(w!("SystemUsesLightTheme")) == Some(true)
}

/// Whether the apps are dark ("app mode" of the colour settings), what the
/// pages see as `prefers-color-scheme`. Light when the value cannot be read:
/// the default of Windows.
pub fn apps_are_dark() -> bool {
    personalize_flag(w!("AppsUseLightTheme")) == Some(false)
}

/// A DWORD of the `Personalize` key, as a flag; `None` when unreadable.
fn personalize_flag(name: windows::core::PCWSTR) -> Option<bool> {
    let mut value: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the value is a DWORD written into `value`, whose size is given.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PERSONALIZE,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast::<c_void>()),
            Some(&raw mut size),
        )
    };
    read.is_ok().then_some(value != 0)
}

/// Watches the theme of the taskbar for the life of the app, and swaps the
/// icons when it changes. Without the key, the icons stay as they are.
pub fn watch<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("taskbar-theme".into()).spawn(move || {
        let mut key = HKEY::default();
        // SAFETY: `key` receives the opened key, closed below.
        let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PERSONALIZE, None, KEY_NOTIFY, &raw mut key) };
        if opened.is_err() {
            tracing::warn!("taskbar theme not watched: {opened:?}");
            return;
        }
        let mut light = taskbar_is_light();
        loop {
            // SAFETY: `key` is open; the call blocks until a value of it changes.
            let changed = unsafe { RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false) };
            if changed.is_err() {
                tracing::warn!("taskbar theme no longer watched: {changed:?}");
                break;
            }
            let now = taskbar_is_light();
            if now != light {
                light = now;
                let handle = app.clone();
                if app.run_on_main_thread(move || refresh(&handle)).is_err() {
                    break;
                }
            }
        }
        // SAFETY: `key` was opened above and is not used past this point.
        unsafe {
            let _ = RegCloseKey(key);
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("taskbar theme not watched: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_smallest_size_that_covers_the_screen() {
        assert_eq!(pick(16.0, true).width(), 16);
        assert_eq!(pick(20.0, false).width(), 20);
        assert_eq!(pick(28.0, true).width(), 32);
        assert_eq!(pick(36.0, false).width(), 40);
        assert_eq!(pick(200.0, true).width(), 64);
    }

    #[test]
    fn every_rendered_image_has_its_size() {
        for (size, on_light, on_dark) in &SIZED {
            assert_eq!((on_light.width(), on_light.height()), (*size, *size));
            assert_eq!((on_dark.width(), on_dark.height()), (*size, *size));
        }
    }

    #[test]
    fn the_ink_follows_the_taskbar() {
        // Dark ink (#1B1B1B) on a light taskbar, white on a dark one: the
        // most opaque pixel of each tells its colour.
        let ink = |image: Image<'static>| {
            let rgba = image.rgba();
            let i = (0..rgba.len() / 4).max_by_key(|i| rgba[i * 4 + 3]).unwrap();
            [rgba[i * 4], rgba[i * 4 + 1], rgba[i * 4 + 2]]
        };
        assert_eq!(ink(pick(32.0, true)), [0x1B, 0x1B, 0x1B]);
        assert_eq!(ink(pick(32.0, false)), [0xFF, 0xFF, 0xFF]);
    }
}
