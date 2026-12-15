//! Global hotkeys.
//!
//! A [`HotkeyListener`] owns a thread with a message loop. Two paths detect a
//! press, and each press sends its id on a channel once:
//! - `RegisterHotKey` (no window): reserves the combination, but many games
//!   (raw input with `RIDEV_NOHOTKEYS`, e.g. Star Citizen) turn it off while
//!   they are in the foreground;
//! - a low-level keyboard hook (`WH_KEYBOARD_LL`), which sees the keys
//!   whatever the foreground window does. It runs in our process only,
//!   nothing is injected into the game, and it lets every key through.
//!
//! When both paths see the same press, the `WM_HOTKEY` that follows the hook
//! is dropped.

use std::cell::RefCell;
use std::fmt;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    ERROR_HOTKEY_ALREADY_REGISTERED, HINSTANCE, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    self as kbd, HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, PeekMessageW,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_HOTKEY,
    WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_USER,
};

use crate::CoreError;

pub const MOD_ALT: u32 = kbd::MOD_ALT.0;
pub const MOD_CONTROL: u32 = kbd::MOD_CONTROL.0;
pub const MOD_SHIFT: u32 = kbd::MOD_SHIFT.0;
pub const MOD_WIN: u32 = kbd::MOD_WIN.0;
pub const VK_F1: u32 = kbd::VK_F1.0 as u32;
pub const VK_F10: u32 = kbd::VK_F10.0 as u32;
const VK_TAB: u32 = kbd::VK_TAB.0 as u32;
const VK_ESCAPE: u32 = kbd::VK_ESCAPE.0 as u32;

/// A key combination, as given to `RegisterHotKey`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    /// `MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN`
    pub modifiers: u32,
    /// Virtual-key code.
    pub vk: u32,
}

impl Hotkey {
    /// Parses `"Alt+F10"`, `"ctrl+shift+s"`, `"Alt+Num."`…: modifiers `alt`,
    /// `ctrl` (or `control`), `shift`, `win`, then one key: F1–F24, A–Z,
    /// 0–9, a name of [`KEY_NAMES`], or any virtual-key code as `VK0x6E`.
    /// Case-insensitive.
    pub fn parse(s: &str) -> Result<Hotkey, CoreError> {
        let invalid = |why: &str| CoreError::Hotkey(format!("invalid hotkey \"{s}\": {why}"));
        let mut modifiers = 0;
        let mut vk = None;
        for part in s.split('+').map(str::trim) {
            if part.is_empty() {
                return Err(invalid("empty key name"));
            }
            if vk.is_some() {
                return Err(invalid("the key must come last"));
            }
            let modifier = match part.to_ascii_lowercase().as_str() {
                "alt" => MOD_ALT,
                "ctrl" | "control" => MOD_CONTROL,
                "shift" => MOD_SHIFT,
                "win" => MOD_WIN,
                _ => 0,
            };
            if modifier == 0 {
                vk = Some(
                    parse_key(part).ok_or_else(|| invalid(&format!("unknown key \"{part}\"")))?,
                );
            } else if modifiers & modifier != 0 {
                return Err(invalid(&format!("\"{part}\" appears twice")));
            } else {
                modifiers |= modifier;
            }
        }
        let vk = vk.ok_or_else(|| invalid("no key (only modifiers)"))?;
        Ok(Hotkey { modifiers, vk })
    }

    /// Whether this combination lacks the Ctrl, Alt or Win every key but
    /// F1–F24 needs (Shift alone still types): pressed anywhere, it would
    /// trigger the hotkey and never reach the window. [`Hotkey::parse`]
    /// still reads it, so that older settings keep working (the engine warns,
    /// [`HOTKEY_ALONE`]); the settings window refuses to save a new one, as
    /// the picker (`app/src/lib/hotkey.ts`) does.
    pub fn needs_modifier(&self) -> bool {
        !is_function_key(self.vk) && self.modifiers & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0
    }
}

/// Start of the engine warning about a hotkey of the settings that
/// [`Hotkey::needs_modifier`]: followed by the combination as written.
pub const HOTKEY_ALONE: &str = "hotkey without Ctrl, Alt or Win, change it in the settings: ";

/// F1–F24: the only keys a hotkey may use without Ctrl, Alt or Win.
fn is_function_key(vk: u32) -> bool {
    (VK_F1..VK_F1 + 24).contains(&vk)
}

/// The keys other than letters, digits and F1–F24, by virtual-key code, with
/// the name [`Hotkey::parse`] reads and [`Hotkey`] writes. The `Oem…` keys
/// are the punctuation keys, whose code depends on the keyboard layout.
/// Kept in step with `app/src/lib/hotkey.ts`.
pub const KEY_NAMES: &[(u32, &str)] = &[
    (0x08, "Backspace"),
    (0x0D, "Enter"),
    (0x13, "Pause"),
    (0x14, "CapsLock"),
    (0x20, "Space"),
    (0x21, "PageUp"),
    (0x22, "PageDown"),
    (0x23, "End"),
    (0x24, "Home"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x2C, "PrintScreen"),
    (0x2D, "Insert"),
    (0x2E, "Delete"),
    (0x5D, "Menu"),
    (0x60, "Num0"),
    (0x61, "Num1"),
    (0x62, "Num2"),
    (0x63, "Num3"),
    (0x64, "Num4"),
    (0x65, "Num5"),
    (0x66, "Num6"),
    (0x67, "Num7"),
    (0x68, "Num8"),
    (0x69, "Num9"),
    (0x6A, "Num*"),
    (0x6B, "NumPlus"),
    (0x6D, "Num-"),
    (0x6E, "Num."),
    (0x6F, "Num/"),
    (0x90, "NumLock"),
    (0x91, "ScrollLock"),
    (0xAD, "VolumeMute"),
    (0xAE, "VolumeDown"),
    (0xAF, "VolumeUp"),
    (0xB0, "MediaNext"),
    (0xB1, "MediaPrevious"),
    (0xB2, "MediaStop"),
    (0xB3, "MediaPlayPause"),
    (0xBA, "Oem1"),
    (0xBB, "OemPlus"),
    (0xBC, "OemComma"),
    (0xBD, "OemMinus"),
    (0xBE, "OemPeriod"),
    (0xBF, "Oem2"),
    (0xC0, "Oem3"),
    (0xDB, "Oem4"),
    (0xDC, "Oem5"),
    (0xDD, "Oem6"),
    (0xDE, "Oem7"),
    (0xDF, "Oem8"),
    (0xE2, "Oem102"),
];

/// Key name → virtual-key code (see [`Hotkey::parse`]).
fn parse_key(key: &str) -> Option<u32> {
    let upper = key.to_ascii_uppercase();
    if let [c] = upper.as_bytes()
        && c.is_ascii_alphanumeric()
    {
        // The virtual-key codes of letters and digits are their ASCII codes.
        return Some(u32::from(*c));
    }
    if let Some(&(vk, _)) = KEY_NAMES.iter().find(|(_, n)| n.eq_ignore_ascii_case(key)) {
        return Some(vk);
    }
    if let Some(hex) = upper.strip_prefix("VK0X") {
        let vk = u32::from_str_radix(hex, 16).ok()?;
        return usable_code(vk).then_some(vk);
    }
    let n: u32 = upper.strip_prefix('F')?.parse().ok()?;
    (1..=24).contains(&n).then(|| VK_F1 + n - 1)
}

/// Whether a virtual-key code given as `VK0x…` can be a hotkey: not a mouse
/// button, a modifier, Tab or Escape (they leave and cancel the picker), a
/// reserved or unassigned code, the IME's `VK_PROCESSKEY` (0xE5, keyCode
/// 229 in a page) or `VK_PACKET` (0xE7), nor out of range. Kept in step
/// with `keyName` of `app/src/lib/hotkey.ts`.
fn usable_code(vk: u32) -> bool {
    const RESERVED: &[(u32, u32)] = &[
        (0x0A, 0x0B),
        (0x0E, 0x0F),
        (0x3A, 0x40),
        (0x5E, 0x5E),
        (0x88, 0x8F),
        (0x97, 0x9F),
        (0xB8, 0xB9),
        // 0xC1 and 0xC2 are keys of Brazilian keyboards (ABNT_C1, ABNT_C2).
        (0xC3, 0xDA),
        (0xE0, 0xE0),
        (0xE5, 0xE5),
        (0xE7, 0xE8),
        // VK_NONAME.
        (0xFC, 0xFC),
    ];
    (0x08..=0xFE).contains(&vk)
        && modifier_of(vk) == 0
        && vk != VK_TAB
        && vk != VK_ESCAPE
        && !RESERVED.iter().any(|&(lo, hi)| (lo..=hi).contains(&vk))
}

impl fmt::Display for Hotkey {
    /// `Ctrl+Shift+S`, the form [`Hotkey::parse`] reads.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (flag, name) in [
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
            (MOD_WIN, "Win"),
        ] {
            if self.modifiers & flag != 0 {
                write!(f, "{name}+")?;
            }
        }
        match self.vk {
            vk if is_function_key(vk) => write!(f, "F{}", vk - VK_F1 + 1),
            vk => match char::from_u32(vk) {
                Some(c) if c.is_ascii_uppercase() || c.is_ascii_digit() => write!(f, "{c}"),
                _ => match KEY_NAMES.iter().find(|(v, _)| *v == vk) {
                    Some((_, name)) => f.write_str(name),
                    None => write!(f, "VK0x{vk:02X}"),
                },
            },
        }
    }
}

/// Listens for global hotkeys until dropped.
pub struct HotkeyListener {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl HotkeyListener {
    /// Registers `hotkeys` (without auto-repeat) on a dedicated thread. Each
    /// press sends its id on the returned channel. Fails, with nothing left
    /// registered, if one of them cannot be registered (e.g. another
    /// application already uses it).
    pub fn spawn(hotkeys: Vec<(u32, Hotkey)>) -> Result<(Self, Receiver<u32>), CoreError> {
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let (press_tx, press_rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("clipper-hotkeys".into())
            .spawn(move || {
                // SAFETY: no precondition.
                let thread_id = unsafe { GetCurrentThreadId() };
                // Creates this thread's message queue, so that the WM_QUIT
                // posted by `drop` cannot be lost.
                let mut msg = MSG::default();
                // SAFETY: `msg` is a valid MSG.
                let _ = unsafe { PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE) };

                let registered = match register_all(&hotkeys) {
                    Ok(ids) => ids,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                HOOK.with_borrow_mut(|hook| {
                    *hook = Some(HookContext {
                        tracker: KeyTracker::new(hotkeys.clone()),
                        presses: press_tx.clone(),
                        last_hook_press: Vec::new(),
                    })
                });
                let keyboard_hook = install_keyboard_hook();
                let _ = ready_tx.send(Ok(thread_id));

                // GetMessageW returns 0 on WM_QUIT and -1 on error. The
                // keyboard hook is called from inside GetMessageW.
                // SAFETY: `msg` is a valid MSG.
                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                    if msg.message == WM_HOTKEY {
                        let id = msg.wParam.0 as u32;
                        if !HOOK.with_borrow(|hook| {
                            hook.as_ref().is_some_and(|h| h.hook_pressed_recently(id))
                        }) {
                            let _ = press_tx.send(id);
                        }
                    }
                }
                if let Some(keyboard_hook) = keyboard_hook {
                    // SAFETY: installed by this thread, not yet removed.
                    let _ = unsafe { UnhookWindowsHookEx(keyboard_hook) };
                }
                HOOK.with_borrow_mut(|hook| *hook = None);
                unregister_all(&registered);
            })?;
        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok((
                HotkeyListener {
                    thread_id,
                    thread: Some(thread),
                },
                press_rx,
            )),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(CoreError::Hotkey("the hotkey thread panicked".into()))
            }
        }
    }
}

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        // SAFETY: no precondition; the thread's queue exists (see `spawn`).
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Registers every hotkey for the current thread; on failure, unregisters
/// those already registered.
fn register_all(hotkeys: &[(u32, Hotkey)]) -> Result<Vec<i32>, CoreError> {
    let mut registered = Vec::with_capacity(hotkeys.len());
    for &(id, hotkey) in hotkeys {
        let result = i32::try_from(id)
            .map_err(|_| CoreError::Hotkey(format!("hotkey id {id} is out of range")))
            .and_then(|id| {
                let modifiers = HOT_KEY_MODIFIERS(hotkey.modifiers) | kbd::MOD_NOREPEAT;
                // SAFETY: no window: the hotkey is bound to this thread.
                unsafe { RegisterHotKey(None, id, modifiers, hotkey.vk) }
                    .map(|()| id)
                    .map_err(|e| {
                        if e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() {
                            CoreError::Hotkey(format!(
                                "hotkey {hotkey} is already registered by another application"
                            ))
                        } else {
                            CoreError::Hotkey(format!("cannot register hotkey {hotkey}: {e}"))
                        }
                    })
            });
        match result {
            Ok(id) => registered.push(id),
            Err(e) => {
                unregister_all(&registered);
                return Err(e);
            }
        }
    }
    Ok(registered)
}

fn unregister_all(ids: &[i32]) {
    for &id in ids {
        // SAFETY: `id` was registered by this thread.
        let _ = unsafe { UnregisterHotKey(None, id) };
    }
}

/// A `WM_HOTKEY` this soon after the hook saw the same hotkey is the same
/// press, seen twice.
const DUPLICATE_WINDOW: Duration = Duration::from_millis(500);

/// State of the keyboard hook, owned by the listener thread (the hook is
/// called on the thread that installed it).
struct HookContext {
    tracker: KeyTracker,
    presses: Sender<u32>,
    /// When the hook last sent each hotkey id.
    last_hook_press: Vec<(u32, Instant)>,
}

impl HookContext {
    fn hook_pressed_recently(&self, id: u32) -> bool {
        self.last_hook_press
            .iter()
            .any(|&(i, at)| i == id && at.elapsed() < DUPLICATE_WINDOW)
    }
}

thread_local! {
    static HOOK: RefCell<Option<HookContext>> = const { RefCell::new(None) };
}

/// Installs the low-level keyboard hook for the current thread's
/// [`HOOK`]. On failure, logs it and returns `None`: `RegisterHotKey` alone
/// still works outside games that turn it off.
fn install_keyboard_hook() -> Option<windows::Win32::UI::WindowsAndMessaging::HHOOK> {
    // SAFETY: no precondition; `None` names the executable's own module.
    let module = unsafe { GetModuleHandleW(None) }.ok()?;
    // SAFETY: `keyboard_hook` has the HOOKPROC signature; thread id 0 with
    // WH_KEYBOARD_LL means a global hook called on this thread, which runs a
    // message loop until the hook is removed.
    match unsafe {
        SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(keyboard_hook),
            Some(HINSTANCE(module.0)),
            0,
        )
    } {
        Ok(hook) => Some(hook),
        Err(e) => {
            tracing::warn!(
                "cannot install the keyboard hook ({e}); hotkeys may not work in some games"
            );
            None
        }
    }
}

/// Low-level keyboard hook: feeds every key event to the [`KeyTracker`],
/// sends the hotkeys it completes, and always passes the event on. Must
/// return quickly: Windows drops hooks that are too slow.
unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points to a KBDLLHOOKSTRUCT.
        let vk = unsafe { (*(lparam.0 as *const KBDLLHOOKSTRUCT)).vkCode };
        let message = wparam.0 as u32;
        let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        if down || message == WM_KEYUP || message == WM_SYSKEYUP {
            HOOK.with(|hook| {
                // `try_borrow_mut`: never panic inside a Windows callback.
                if let Ok(mut hook) = hook.try_borrow_mut()
                    && let Some(ctx) = hook.as_mut()
                {
                    for id in ctx.tracker.on_key(vk, down) {
                        let _ = ctx.presses.send(id);
                        ctx.last_hook_press.retain(|&(i, _)| i != id);
                        ctx.last_hook_press.push((id, Instant::now()));
                    }
                }
            });
        }
    }
    // SAFETY: forwards the hook's own arguments.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Turns raw key events into hotkey presses: tracks held keys, ignores
/// auto-repeat, and fires a hotkey when its key goes down while exactly its
/// modifiers are held (left or right).
struct KeyTracker {
    hotkeys: Vec<(u32, Hotkey)>,
    held: Vec<u32>,
}

impl KeyTracker {
    fn new(hotkeys: Vec<(u32, Hotkey)>) -> KeyTracker {
        KeyTracker {
            hotkeys,
            held: Vec::new(),
        }
    }

    /// Returns the ids of the hotkeys this event completes.
    fn on_key(&mut self, vk: u32, down: bool) -> Vec<u32> {
        if !down {
            self.held.retain(|&k| k != vk);
            return Vec::new();
        }
        if self.held.contains(&vk) {
            return Vec::new(); // auto-repeat
        }
        self.held.push(vk);
        if modifier_of(vk) != 0 {
            return Vec::new();
        }
        let modifiers = self.held.iter().fold(0, |m, &k| m | modifier_of(k));
        self.hotkeys
            .iter()
            .filter(|(_, h)| h.vk == vk && h.modifiers == modifiers)
            .map(|&(id, _)| id)
            .collect()
    }
}

/// The `MOD_*` flag of a modifier key (generic, left or right), else 0.
fn modifier_of(vk: u32) -> u32 {
    match vk {
        0x12 | 0xA4 | 0xA5 => MOD_ALT,     // VK_MENU, VK_LMENU, VK_RMENU
        0x11 | 0xA2 | 0xA3 => MOD_CONTROL, // VK_CONTROL, VK_LCONTROL, VK_RCONTROL
        0x10 | 0xA0 | 0xA1 => MOD_SHIFT,   // VK_SHIFT, VK_LSHIFT, VK_RSHIFT
        0x5B | 0x5C => MOD_WIN,            // VK_LWIN, VK_RWIN
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_clip_key() {
        assert_eq!(
            Hotkey::parse("Alt+F10").unwrap(),
            Hotkey {
                modifiers: MOD_ALT,
                vk: VK_F10
            }
        );
    }

    #[test]
    fn parses_combos_case_insensitive() {
        assert_eq!(
            Hotkey::parse("ctrl+shift+s").unwrap().modifiers,
            MOD_CONTROL | MOD_SHIFT
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(Hotkey::parse("Alt+").is_err());
        assert!(Hotkey::parse("Banana").is_err());
    }

    #[test]
    fn parses_every_key_family() {
        assert_eq!(Hotkey::parse("win+f24").unwrap().vk, VK_F1 + 23);
        assert_eq!(Hotkey::parse("Control+Z").unwrap().vk, u32::from(b'Z'));
        assert_eq!(Hotkey::parse("Alt+7").unwrap().vk, u32::from(b'7'));
        for bad in [
            "F0",
            "F25",
            "Alt",
            "Alt+Alt+F1",
            "F1+Alt",
            "Alt+Spacebar",
            "",
            "VK0x01",
            "VK0xA4",
            "VK0x1FF",
            "Alt+Tab",
        ] {
            assert!(Hotkey::parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn parses_any_key() {
        let alt_decimal = Hotkey::parse("Alt+Num.").unwrap();
        assert_eq!(
            alt_decimal,
            Hotkey {
                modifiers: MOD_ALT,
                vk: 0x6E
            }
        );
        assert_eq!(Hotkey::parse("alt+num.").unwrap(), alt_decimal);
        assert_eq!(Hotkey::parse("Ctrl+Num0").unwrap().vk, 0x60);
        assert_eq!(Hotkey::parse("Ctrl+Space").unwrap().vk, 0x20);
        assert_eq!(Hotkey::parse("ctrl+pageup").unwrap().vk, 0x21);
        assert_eq!(Hotkey::parse("Ctrl+VK0x7c").unwrap().vk, 0x7C);
        // Every named key, and a code without a name, round-trip.
        for &(vk, _) in KEY_NAMES {
            let key = Hotkey {
                modifiers: MOD_ALT,
                vk,
            };
            assert_eq!(Hotkey::parse(&key.to_string()).unwrap(), key, "{key}");
        }
        let unnamed = Hotkey {
            modifiers: MOD_CONTROL,
            vk: 0xE9,
        };
        assert_eq!(unnamed.to_string(), "Ctrl+VK0xE9");
        assert_eq!(Hotkey::parse(&unnamed.to_string()).unwrap(), unnamed);
        assert_eq!(
            Hotkey {
                modifiers: 0,
                vk: 0x61
            }
            .to_string(),
            "Num1"
        );
    }

    #[test]
    fn only_f1_to_f24_go_without_ctrl_alt_or_win() {
        for alone in ["F1", "f24", "Shift+F5", "F13"] {
            assert!(!Hotkey::parse(alone).unwrap().needs_modifier(), "{alone:?}");
        }
        for bad in [
            "PageUp",
            "S",
            "7",
            "Num0",
            "Space",
            "Shift+PageUp",
            "Shift+S",
            "Pause",
            "VK0xE9",
        ] {
            // Read (older settings keep working), but flagged.
            assert!(Hotkey::parse(bad).unwrap().needs_modifier(), "{bad:?}");
        }
        for good in [
            "Ctrl+PageUp",
            "Alt+S",
            "Win+Num0",
            "Ctrl+Shift+Space",
            "Alt+Pause",
        ] {
            assert!(!Hotkey::parse(good).unwrap().needs_modifier(), "{good:?}");
        }
    }

    #[test]
    fn tab_escape_and_reserved_codes_are_refused_even_as_codes() {
        for bad in [
            "Ctrl+VK0x09",
            "Alt+VK0x1B",
            "Ctrl+vk0x1b",
            "Alt+Tab",
            "Alt+Escape",
            // keyCode 229 of an IME, VK_PACKET, reserved and unassigned codes.
            "Ctrl+VK0xE5",
            "Ctrl+VK0xE7",
            "Ctrl+VK0x0A",
            "Ctrl+VK0x3A",
            "Ctrl+VK0x88",
            "Ctrl+VK0xC3",
            "Ctrl+VK0xFC",
            "Ctrl+VK0xDA",
            "Ctrl+VK0xE0",
            "Ctrl+VK0xFF",
        ] {
            assert!(Hotkey::parse(bad).is_err(), "{bad:?} should be rejected");
        }
        for good in [0x0C, 0x92, 0xC1, 0xC2, 0xDB, 0xE9, 0xFE] {
            let text = format!("Ctrl+VK0x{good:02X}");
            assert_eq!(Hotkey::parse(&text).unwrap().vk, good, "{text}");
        }
    }

    #[test]
    fn hotkeys_of_older_settings_still_parse() {
        // F-keys alone, letters and digits with a modifier (the picker), and
        // by hand a letter alone or with Shift only: all read; the last
        // ones are flagged for the engine's warning.
        for old in [
            "Alt+F10",
            "Alt+F9",
            "F8",
            "Ctrl+Alt+S",
            "Alt+1",
            "Win+Shift+Z",
        ] {
            assert!(!Hotkey::parse(old).unwrap().needs_modifier(), "{old:?}");
        }
        for alone in ["S", "7", "Shift+S"] {
            assert!(Hotkey::parse(alone).unwrap().needs_modifier(), "{alone:?}");
        }
    }
    #[test]
    fn displays_in_parseable_form() {
        let key = Hotkey::parse("shift+ctrl+f5").unwrap();
        assert_eq!(key.to_string(), "Ctrl+Shift+F5");
        assert_eq!(Hotkey::parse(&key.to_string()).unwrap(), key);
    }

    const LALT: u32 = 0xA4;
    const RALT: u32 = 0xA5;
    const LCTRL: u32 = 0xA2;
    const LSHIFT: u32 = 0xA0;
    const RSHIFT: u32 = 0xA1;

    fn alt_f10_tracker() -> KeyTracker {
        KeyTracker::new(vec![(1, Hotkey::parse("Alt+F10").unwrap())])
    }

    #[test]
    fn tracker_fires_once_per_press_ignoring_repeat() {
        let mut t = alt_f10_tracker();
        assert!(t.on_key(LALT, true).is_empty());
        assert_eq!(t.on_key(VK_F10, true), vec![1]);
        assert!(
            t.on_key(VK_F10, true).is_empty(),
            "auto-repeat must not fire"
        );
        assert!(t.on_key(VK_F10, false).is_empty());
        assert_eq!(
            t.on_key(VK_F10, true),
            vec![1],
            "second press, Alt still held"
        );
    }

    #[test]
    fn tracker_accepts_right_alt_and_needs_exact_modifiers() {
        let mut t = alt_f10_tracker();
        t.on_key(RALT, true);
        assert_eq!(t.on_key(VK_F10, true), vec![1]);
        t.on_key(VK_F10, false);
        t.on_key(LCTRL, true);
        assert!(
            t.on_key(VK_F10, true).is_empty(),
            "Ctrl+Alt+F10 is another hotkey"
        );
        t.on_key(VK_F10, false);
        t.on_key(LCTRL, false);
        t.on_key(RALT, false);
        assert!(t.on_key(VK_F10, true).is_empty(), "F10 alone");
    }

    #[test]
    fn tracker_keeps_a_modifier_while_its_other_side_is_held() {
        let mut t = KeyTracker::new(vec![(7, Hotkey::parse("Shift+F5").unwrap())]);
        t.on_key(LSHIFT, true);
        t.on_key(RSHIFT, true);
        t.on_key(LSHIFT, false);
        assert_eq!(t.on_key(VK_F1 + 4, true), vec![7]);
    }

    /// Sends real key presses: run on an interactive desktop, with no game
    /// in the foreground.
    #[test]
    #[ignore = "needs an interactive desktop; sends key presses"]
    fn synthetic_press_is_received_exactly_once() {
        use std::mem::size_of;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
            SendInput, VIRTUAL_KEY,
        };
        fn key(vk: u32, up: bool) -> INPUT {
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(vk as u16),
                        wScan: 0,
                        dwFlags: if up {
                            KEYEVENTF_KEYUP
                        } else {
                            KEYBD_EVENT_FLAGS(0)
                        },
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        }
        // Unlikely to be used by anything else, and without Win (whose
        // release could open the Start menu).
        let hotkey = Hotkey::parse("Ctrl+Alt+Shift+F22").unwrap();
        let (_listener, presses) = HotkeyListener::spawn(vec![(3, hotkey)]).unwrap();
        let f22 = VK_F1 + 21;
        let inputs = [
            key(LCTRL, false),
            key(LALT, false),
            key(LSHIFT, false),
            key(f22, false),
            key(f22, true),
            key(LSHIFT, true),
            key(LALT, true),
            key(LCTRL, true),
        ];
        // SAFETY: valid INPUT array and size.
        let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        assert_eq!(sent as usize, inputs.len());
        assert_eq!(presses.recv_timeout(Duration::from_secs(2)), Ok(3));
        assert!(
            presses.recv_timeout(Duration::from_millis(800)).is_err(),
            "the same press was delivered twice"
        );
    }

    #[test]
    fn second_registration_of_a_hotkey_fails_clearly() {
        // An unlikely combination, so the test does not clash with the user's.
        let key = Hotkey::parse("Ctrl+Alt+Shift+Win+F23").unwrap();
        let (_first, _presses) = HotkeyListener::spawn(vec![(1, key)]).unwrap();
        let err = HotkeyListener::spawn(vec![(1, key)]).err().unwrap();
        assert!(
            err.to_string().contains("Ctrl+Alt+Shift+Win+F23")
                && err.to_string().contains("already registered"),
            "unexpected error: {err}"
        );
    }
}
