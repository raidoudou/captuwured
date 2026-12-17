//! The icon of the app at the size and in the colours Windows shows it.
//!
//! Size: Tauri hands the notification area and the windows the largest image
//! of `icon.ico` (256 px), and Windows shrinks it to 16 or 24 px with a
//! coarse filter. `icons/sized/<theme>/` holds the mark drawn at each small
//! size (`docs/design/logo/make.py`); this picks the one that matches the
//! screen.
//!
//! Colours: the icon follows the theme of the app (`ui.theme`): the bare
//! mark in Mono (Système Clair), Mono inversé (Système Sombre), Rose poudre
//! (Captuwured Clair) or Rose poudre nuit (Captuwured Sombre). The windows
//! (title bar, taskbar button), the notification area and the shortcuts
//! (Start menu, desktop, taskbar pin: [`crate::shortcuts`]) take it when the
//! app starts and whenever its theme changes ([`follow`]). The icon of the
//! .exe and of the installer is fixed at build time: the Rose poudre mark on
//! its tile, `icon.ico`, used nowhere else.

use std::ffi::c_void;
use std::sync::Mutex;

use clipper_core::config::Theme;
use tauri::image::Image;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

use crate::state::AppState;

/// One image per theme, in the order of [`slot`].
type Set = [Image<'static>; 4];

/// The rendered sizes, smallest first.
static SIZED: [(u32, Set); 7] = [
    (
        16,
        [
            tauri::include_image!("icons/sized/system-light/16.png"),
            tauri::include_image!("icons/sized/system-dark/16.png"),
            tauri::include_image!("icons/sized/captuwured-light/16.png"),
            tauri::include_image!("icons/sized/captuwured-dark/16.png"),
        ],
    ),
    (
        20,
        [
            tauri::include_image!("icons/sized/system-light/20.png"),
            tauri::include_image!("icons/sized/system-dark/20.png"),
            tauri::include_image!("icons/sized/captuwured-light/20.png"),
            tauri::include_image!("icons/sized/captuwured-dark/20.png"),
        ],
    ),
    (
        24,
        [
            tauri::include_image!("icons/sized/system-light/24.png"),
            tauri::include_image!("icons/sized/system-dark/24.png"),
            tauri::include_image!("icons/sized/captuwured-light/24.png"),
            tauri::include_image!("icons/sized/captuwured-dark/24.png"),
        ],
    ),
    (
        32,
        [
            tauri::include_image!("icons/sized/system-light/32.png"),
            tauri::include_image!("icons/sized/system-dark/32.png"),
            tauri::include_image!("icons/sized/captuwured-light/32.png"),
            tauri::include_image!("icons/sized/captuwured-dark/32.png"),
        ],
    ),
    (
        40,
        [
            tauri::include_image!("icons/sized/system-light/40.png"),
            tauri::include_image!("icons/sized/system-dark/40.png"),
            tauri::include_image!("icons/sized/captuwured-light/40.png"),
            tauri::include_image!("icons/sized/captuwured-dark/40.png"),
        ],
    ),
    (
        48,
        [
            tauri::include_image!("icons/sized/system-light/48.png"),
            tauri::include_image!("icons/sized/system-dark/48.png"),
            tauri::include_image!("icons/sized/captuwured-light/48.png"),
            tauri::include_image!("icons/sized/captuwured-dark/48.png"),
        ],
    ),
    (
        64,
        [
            tauri::include_image!("icons/sized/system-light/64.png"),
            tauri::include_image!("icons/sized/system-dark/64.png"),
            tauri::include_image!("icons/sized/captuwured-light/64.png"),
            tauri::include_image!("icons/sized/captuwured-dark/64.png"),
        ],
    ),
];

/// The bare mark of each theme at every size, as an `.ico` (for the
/// shortcuts), with the name of its file; in the order of [`slot`].
pub(crate) static ICO: [(&str, &[u8]); 4] = [
    (
        "system-light.ico",
        include_bytes!("../icons/themes/system-light.ico"),
    ),
    (
        "system-dark.ico",
        include_bytes!("../icons/themes/system-dark.ico"),
    ),
    (
        "captuwured-light.ico",
        include_bytes!("../icons/themes/captuwured-light.ico"),
    ),
    (
        "captuwured-dark.ico",
        include_bytes!("../icons/themes/captuwured-dark.ico"),
    ),
];

/// Size of a notification-area icon at 100 %, in pixels.
const TRAY_PX: f64 = 16.0;
/// Size of a taskbar icon at 100 %, in pixels (Windows 11).
const TASKBAR_PX: f64 = 24.0;

/// The built-in theme whose icons are shown: `auto` (not chosen yet) is
/// the Captuwured theme of the mode of the Windows apps, as the pages show
/// it; an add-on theme takes the mono mark of its mode.
pub(crate) fn shown(theme: &Theme) -> Theme {
    theme.icon_theme(apps_are_dark())
}

/// The place of a theme in [`SIZED`] and [`ICO`].
pub(crate) fn slot(theme: &Theme) -> usize {
    match shown(theme) {
        Theme::SystemLight => 0,
        Theme::SystemDark => 1,
        Theme::CaptuwuredDark => 3,
        Theme::CaptuwuredLight | Theme::Auto | Theme::Addon { .. } => 2,
    }
}

/// The smallest rendered size at least `px` wide (the largest one past it),
/// in the colours of `theme`.
fn pick(px: f64, theme: &Theme) -> Image<'static> {
    let wanted = px.ceil() as u32;
    let (_, set) = SIZED
        .iter()
        .find(|(size, _)| *size >= wanted)
        .unwrap_or(&SIZED[SIZED.len() - 1]);
    set[slot(theme)].clone()
}

/// The theme of the app: that of its settings, `auto` when they cannot be
/// read (the pages show the same).
fn app_theme<R: Runtime>(app: &AppHandle<R>) -> Theme {
    app.try_state::<AppState>()
        .and_then(|state| {
            let config = state.config.lock().unwrap_or_else(|e| e.into_inner());
            config.as_ref().ok().map(|config| config.ui.theme.clone())
        })
        .unwrap_or_default()
}

/// The icon of the notification area, at the scale of the main screen.
pub fn tray<R: Runtime>(app: &AppHandle<R>) -> Image<'static> {
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map_or(1.0, |m| m.scale_factor());
    pick(TRAY_PX * scale, &app_theme(app))
}

/// The icon a window gets when it is created, before [`set_window_icon`]
/// knows its screen: the largest rendered mark. Asked before the settings
/// are read: the theme of a first launch.
pub fn default_window() -> Image<'static> {
    pick(f64::MAX, &Theme::Auto)
}

/// Gives a window the icon at the scale of its screen (title bar and
/// taskbar), in the theme of the app. A failure only leaves the previous
/// icon.
pub fn set_window_icon<R: Runtime>(window: &WebviewWindow<R>) {
    let scale = window.scale_factor().unwrap_or(1.0);
    if let Err(e) = window.set_icon(pick(TASKBAR_PX * scale, &app_theme(window.app_handle()))) {
        tracing::warn!("window icon not set: {e}");
    }
}

/// The theme the icons were last given, `None` before [`follow`] first ran.
static APPLIED: Mutex<Option<Theme>> = Mutex::new(None);

/// Gives every icon the theme of the app: the notification area, the
/// windows and the shortcuts. Called when the app starts and after the
/// settings are saved, reset or reloaded; does nothing while the theme
/// shown is the one already given.
pub fn follow(app: &AppHandle) {
    let theme = shown(&app_theme(app));
    {
        let mut applied = APPLIED.lock().unwrap_or_else(|e| e.into_inner());
        if applied.as_ref() == Some(&theme) {
            return;
        }
        *applied = Some(theme.clone());
    }
    tracing::info!("icons in the theme {theme:?}");
    if let Some(tray) = app.tray_by_id(crate::tray::TRAY_ID)
        && let Err(e) = tray.set_icon(Some(self::tray(app)))
    {
        tracing::warn!("tray icon not set: {e}");
    }
    for window in app.webview_windows().values() {
        set_window_icon(window);
    }
    let dir = app
        .state::<AppState>()
        .editor_dir
        .with_file_name(crate::shortcuts::ICONS_DIR);
    crate::shortcuts::follow(theme, dir);
}

const PERSONALIZE: windows::core::PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");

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

#[cfg(test)]
mod tests {
    use super::*;

    /// The colour of the most opaque pixel of the left half of an image:
    /// the colour of the mark's left half (--logo).
    fn left_ink(image: Image<'static>) -> [u8; 3] {
        let (w, rgba) = (image.width() as usize, image.rgba());
        let i = (0..rgba.len() / 4)
            .filter(|i| i % w < w / 3)
            .max_by_key(|i| rgba[i * 4 + 3])
            .unwrap();
        [rgba[i * 4], rgba[i * 4 + 1], rgba[i * 4 + 2]]
    }

    #[test]
    fn picks_the_smallest_size_that_covers_the_screen() {
        assert_eq!(pick(16.0, &Theme::SystemLight).width(), 16);
        assert_eq!(pick(20.0, &Theme::SystemDark).width(), 20);
        assert_eq!(pick(28.0, &Theme::CaptuwuredLight).width(), 32);
        assert_eq!(pick(36.0, &Theme::CaptuwuredDark).width(), 40);
        assert_eq!(pick(200.0, &Theme::SystemLight).width(), 64);
    }

    #[test]
    fn every_rendered_image_has_its_size() {
        for (size, set) in &SIZED {
            for image in set {
                assert_eq!((image.width(), image.height()), (*size, *size));
            }
        }
    }

    #[test]
    fn the_colours_follow_the_theme_of_the_app() {
        // --logo of each theme (theme.css): the left half of the mark.
        assert_eq!(
            left_ink(pick(64.0, &Theme::SystemLight)),
            [0x1B, 0x1B, 0x1B]
        );
        assert_eq!(left_ink(pick(64.0, &Theme::SystemDark)), [0xFF, 0xFF, 0xFF]);
        assert_eq!(
            left_ink(pick(64.0, &Theme::CaptuwuredLight)),
            [0x40, 0x26, 0x2A]
        );
        assert_eq!(
            left_ink(pick(64.0, &Theme::CaptuwuredDark)),
            [0xFB, 0xF1, 0xF1]
        );
    }

    #[test]
    fn auto_is_shown_as_a_captuwured_theme() {
        assert!(matches!(
            shown(&Theme::Auto),
            Theme::CaptuwuredLight | Theme::CaptuwuredDark
        ));
        assert_eq!(shown(&Theme::SystemDark), Theme::SystemDark);
    }

    #[test]
    fn icons_of_addon_theme_are_system_icons() {
        let dark = Theme::Addon {
            id: "theme-sauge".into(),
            dark: true,
        };
        let light = Theme::Addon {
            id: "theme-sauge".into(),
            dark: false,
        };
        assert_eq!(slot(&dark), 1);
        assert_eq!(slot(&light), 0);
        assert_eq!(left_ink(pick(64.0, &dark)), [0xFF, 0xFF, 0xFF]);
    }

    #[test]
    fn every_ico_is_a_windows_icon() {
        for (name, bytes) in &ICO {
            // ICONDIR: reserved 0, type 1 (icon), then the count of images.
            assert_eq!(&bytes[..4], &[0, 0, 1, 0], "{name}");
            assert_eq!(
                u16::from_le_bytes([bytes[4], bytes[5]]),
                8,
                "{name}: 7 small sizes and 256"
            );
        }
    }
}
