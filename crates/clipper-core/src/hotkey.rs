//! Global hotkeys (RegisterHotKey).
//!
//! A [`HotkeyListener`] owns a thread with a message loop: the hotkeys are
//! registered on that thread (no window), and each press sends its id on a
//! channel.

use std::fmt;
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    self as kbd, HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT, WM_USER,
};

use crate::CoreError;

pub const MOD_ALT: u32 = kbd::MOD_ALT.0;
pub const MOD_CONTROL: u32 = kbd::MOD_CONTROL.0;
pub const MOD_SHIFT: u32 = kbd::MOD_SHIFT.0;
pub const MOD_WIN: u32 = kbd::MOD_WIN.0;
pub const VK_F1: u32 = kbd::VK_F1.0 as u32;
pub const VK_F10: u32 = kbd::VK_F10.0 as u32;

/// A key combination, as given to `RegisterHotKey`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    /// `MOD_ALT | MOD_CONTROL | MOD_SHIFT | MOD_WIN`
    pub modifiers: u32,
    /// Virtual-key code.
    pub vk: u32,
}

impl Hotkey {
    /// Parses `"Alt+F10"`, `"ctrl+shift+s"`…: modifiers `alt`, `ctrl` (or
    /// `control`), `shift`, `win`, then one key among F1–F24, A–Z and 0–9.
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
}

/// F1–F24, A–Z, 0–9 → virtual-key code.
fn parse_key(key: &str) -> Option<u32> {
    let upper = key.to_ascii_uppercase();
    if let [c] = upper.as_bytes()
        && c.is_ascii_alphanumeric()
    {
        // The virtual-key codes of letters and digits are their ASCII codes.
        return Some(u32::from(*c));
    }
    let n: u32 = upper.strip_prefix('F')?.parse().ok()?;
    (1..=24).contains(&n).then(|| VK_F1 + n - 1)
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
            vk if (VK_F1..VK_F1 + 24).contains(&vk) => write!(f, "F{}", vk - VK_F1 + 1),
            vk => match char::from_u32(vk) {
                Some(c) if c.is_ascii_alphanumeric() => write!(f, "{c}"),
                _ => write!(f, "VK 0x{vk:02X}"),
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
                let _ = ready_tx.send(Ok(thread_id));

                // GetMessageW returns 0 on WM_QUIT and -1 on error.
                // SAFETY: `msg` is a valid MSG.
                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                    if msg.message == WM_HOTKEY {
                        let _ = press_tx.send(msg.wParam.0 as u32);
                    }
                }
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
        for bad in ["F0", "F25", "Alt", "Alt+Alt+F1", "F1+Alt", "Alt+Space", ""] {
            assert!(Hotkey::parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn displays_in_parseable_form() {
        let key = Hotkey::parse("shift+ctrl+f5").unwrap();
        assert_eq!(key.to_string(), "Ctrl+Shift+F5");
        assert_eq!(Hotkey::parse(&key.to_string()).unwrap(), key);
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
