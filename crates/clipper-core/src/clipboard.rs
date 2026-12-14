//! The Windows clipboard: text (a share link), files (the Discord copy of a
//! clip, pasted as an attachment) and images (screenshots).
//!
//! Every copy works from any thread: a message-only window is created for the
//! duration of the call to own the clipboard (with no owner,
//! `SetClipboardData` fails after `EmptyClipboard`). The data stays on the
//! clipboard after the window is gone.

use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{PCWSTR, w};

use crate::CoreError;
use crate::screenshot::{BgraImage, check_layout, dib_bytes};

/// Attempts at opening the clipboard while another program holds it.
const CLIPBOARD_ATTEMPTS: u32 = 5;
/// Wait between two attempts.
pub(crate) const CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(20);

/// Size of `DROPFILES`: `pFiles` (u32), `pt` (two i32), `fNC` and `fWide` (BOOL).
const DROPFILES_LEN: usize = 20;
/// `DROPEFFECT_COPY`: the files are copied by a paste, never moved.
const DROPEFFECT_COPY: u32 = 1;

fn clipboard_error(what: &str, e: windows::core::Error) -> CoreError {
    CoreError::Clipboard(format!("{what}: {e}"))
}

/// Puts `text` on the clipboard as `CF_UNICODETEXT`.
pub fn copy_text(text: &str) -> Result<(), CoreError> {
    if text.contains('\0') {
        // What follows would be dropped by every program that pastes it.
        return Err(CoreError::Clipboard("text with a NUL character".into()));
    }
    let wide: Vec<u8> = text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    put(&[(CF_UNICODETEXT.0 as u32, "text", &wide)])
}

/// Puts the files `paths` (absolute) on the clipboard, as Explorer does for
/// "Copy": a `CF_HDROP` list plus `Preferred DropEffect` = copy. A paste in
/// Explorer copies them, a paste in a chat app attaches them.
pub fn copy_files(paths: &[PathBuf]) -> Result<(), CoreError> {
    let drop_list = drop_list_bytes(paths)?;
    // SAFETY: no precondition (static string).
    let effect_format = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
    if effect_format == 0 {
        return Err(clipboard_error(
            "cannot register the drop effect format",
            windows::core::Error::from_thread(),
        ));
    }
    put(&[
        (CF_HDROP.0 as u32, "file list", &drop_list),
        (effect_format, "drop effect", &DROPEFFECT_COPY.to_le_bytes()),
    ])
}

/// Puts an image on the clipboard twice: as a 24-bit `CF_DIB` (what every
/// program pastes) and as the `png` bytes under the registered `"PNG"` format
/// (what browsers and chat apps prefer, lossless).
pub fn copy_image(image: &BgraImage, png: &[u8]) -> Result<(), CoreError> {
    check_layout(image)?;
    let dib = dib_bytes(image);
    // SAFETY: no precondition (static string).
    let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    if png_format == 0 {
        return Err(clipboard_error(
            "cannot register the PNG format",
            windows::core::Error::from_thread(),
        ));
    }
    put(&[(CF_DIB.0 as u32, "DIB", &dib), (png_format, "PNG", png)])
}

/// `paths` as the memory block of a `CF_HDROP`: a `DROPFILES` header
/// (`fWide = TRUE`), then every path in UTF-16 ended by a NUL, then one more
/// NUL.
fn drop_list_bytes(paths: &[PathBuf]) -> Result<Vec<u8>, CoreError> {
    if paths.is_empty() {
        return Err(CoreError::Clipboard("no file to copy".into()));
    }
    let mut block = Vec::with_capacity(DROPFILES_LEN + paths.len() * 2 * 128);
    block.extend_from_slice(&(DROPFILES_LEN as u32).to_le_bytes()); // pFiles
    block.extend_from_slice(&[0; 8]); // pt: unused outside a drag and drop
    block.extend_from_slice(&0u32.to_le_bytes()); // fNC
    block.extend_from_slice(&1u32.to_le_bytes()); // fWide
    for path in paths {
        let wide = shell_path(path)?;
        block.extend(wide.into_iter().flat_map(u16::to_le_bytes));
        block.extend_from_slice(&[0, 0]);
    }
    block.extend_from_slice(&[0, 0]);
    Ok(block)
}

/// `path` in UTF-16 as the shell and the other programs expect it: absolute,
/// without the `\\?\` prefix `std::fs::canonicalize` adds (programs that read
/// a drop list rarely accept it).
fn shell_path(path: &Path) -> Result<Vec<u16>, CoreError> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    let verbatim: Vec<u16> = r"\\?\".encode_utf16().collect();
    let verbatim_unc: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
    let wide = if let Some(rest) = wide.strip_prefix(verbatim_unc.as_slice()) {
        r"\\".encode_utf16().chain(rest.iter().copied()).collect()
    } else if let Some(rest) = wide.strip_prefix(verbatim.as_slice()) {
        rest.to_vec()
    } else {
        wide
    };
    if !path.is_absolute() || wide.is_empty() || wide.contains(&0) {
        return Err(CoreError::Clipboard(format!(
            "not an absolute path: {}",
            path.display()
        )));
    }
    Ok(wide)
}

/// Replaces the content of the clipboard by `formats`: (format, name for the
/// errors, bytes of the memory block).
fn put(formats: &[(u32, &str, &[u8])]) -> Result<(), CoreError> {
    let owner = MessageWindow::create().map_err(|e| clipboard_error("no owner window", e))?;
    let _clipboard = OpenedClipboard::open(owner.0).map_err(|e| clipboard_error("busy", e))?;
    // SAFETY: the clipboard is open by this thread.
    unsafe { EmptyClipboard() }.map_err(|e| clipboard_error("cannot empty it", e))?;
    for &(format, name, bytes) in formats {
        set_clipboard_data(format, bytes).map_err(|e| clipboard_error(name, e))?;
    }
    Ok(())
}

/// A message-only window, destroyed on drop (on the thread that created it).
struct MessageWindow(HWND);

impl MessageWindow {
    fn create() -> windows::core::Result<Self> {
        // SAFETY: "STATIC" is a system class; HWND_MESSAGE makes the window
        // message-only (never shown, no input).
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }?;
        Ok(Self(hwnd))
    }
}

impl Drop for MessageWindow {
    fn drop(&mut self) {
        // SAFETY: the window was created by this thread (the guard is not Send).
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// The clipboard opened by this thread, closed on drop.
struct OpenedClipboard;

impl OpenedClipboard {
    /// Opens the clipboard for `owner`, retrying while another program has it.
    fn open(owner: HWND) -> windows::core::Result<Self> {
        let mut attempt = 1;
        loop {
            // SAFETY: `owner` is a live window of this thread.
            match unsafe { OpenClipboard(Some(owner)) } {
                Ok(()) => return Ok(Self),
                Err(e) if attempt >= CLIPBOARD_ATTEMPTS => return Err(e),
                Err(_) => {
                    attempt += 1;
                    std::thread::sleep(CLIPBOARD_RETRY_DELAY);
                }
            }
        }
    }
}

impl Drop for OpenedClipboard {
    fn drop(&mut self) {
        // SAFETY: the clipboard is open by this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Copies `bytes` into a movable global block and hands it to the clipboard
/// (open, emptied by this thread), which then owns it.
fn set_clipboard_data(format: u32, bytes: &[u8]) -> windows::core::Result<()> {
    // SAFETY: plain allocation.
    let block: HGLOBAL = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }?;
    // SAFETY: `block` is a live movable block of `bytes.len()` bytes; it is
    // locked while written, and freed here unless the clipboard took it.
    unsafe {
        let ptr = GlobalLock(block).cast::<u8>();
        if ptr.is_null() {
            let error = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(block));
            return Err(error);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        // Fails with "no error" once the lock count is back to 0.
        let _ = GlobalUnlock(block);
        if let Err(e) = SetClipboardData(format, Some(HANDLE(block.0))) {
            let _ = GlobalFree(Some(block));
            return Err(e);
        }
    }
    Ok(())
}

/// Helpers of the tests that read the real clipboard back.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::{Mutex, MutexGuard};

    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    use super::CLIPBOARD_RETRY_DELAY;

    static LOCK: Mutex<()> = Mutex::new(());

    /// There is one clipboard: the tests that write it run one at a time.
    pub(crate) fn lock() -> MutexGuard<'static, ()> {
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The clipboard opened for reading, closed on drop (a failed assertion
    /// included).
    pub(crate) struct Reading;

    impl Reading {
        pub(crate) fn open() -> Self {
            // Clipboard listeners (history, cloud sync…) open it right after
            // a change: retry like the copies do.
            let mut attempts = 0;
            // SAFETY: no precondition; closed by the drop.
            while let Err(e) = unsafe { OpenClipboard(None) } {
                attempts += 1;
                assert!(attempts < 50, "cannot open the clipboard: {e}");
                std::thread::sleep(CLIPBOARD_RETRY_DELAY);
            }
            Self
        }

        /// The handle of `format`, owned by the clipboard.
        pub(crate) fn handle(&self, format: u32) -> HANDLE {
            // SAFETY: the clipboard is open by this thread.
            unsafe { GetClipboardData(format) }.expect("format on the clipboard")
        }

        /// A copy of the memory block of `format`.
        pub(crate) fn bytes(&self, format: u32) -> Vec<u8> {
            let global = HGLOBAL(self.handle(format).0);
            // SAFETY: a clipboard handle of a memory format is a global
            // block, valid while the clipboard is open; it is read within
            // its size, locked.
            unsafe {
                let len = GlobalSize(global);
                let ptr = GlobalLock(global) as *const u8;
                assert!(!ptr.is_null());
                let bytes = std::slice::from_raw_parts(ptr, len).to_vec();
                let _ = GlobalUnlock(global);
                bytes
            }
        }
    }

    impl Drop for Reading {
        fn drop(&mut self) {
            // SAFETY: the clipboard is open by this thread.
            let _ = unsafe { CloseClipboard() };
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

    use super::testing::Reading;
    use super::*;

    fn utf16(bytes: &[u8]) -> Vec<u16> {
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect()
    }

    #[test]
    fn the_drop_list_is_a_wide_dropfiles_block() {
        let block =
            drop_list_bytes(&[PathBuf::from(r"C:\a é.mp4"), PathBuf::from(r"D:\b")]).unwrap();
        let u32_at = |i: usize| u32::from_le_bytes(block[i..i + 4].try_into().unwrap());
        assert_eq!(u32_at(0), 20); // pFiles
        assert_eq!(&block[4..12], [0; 8]); // pt
        assert_eq!(u32_at(12), 0); // fNC
        assert_eq!(u32_at(16), 1); // fWide
        let expected: Vec<u16> = "C:\\a é.mp4\0D:\\b\0\0".encode_utf16().collect();
        assert_eq!(utf16(&block[20..]), expected);
        assert_eq!(block.len(), 20 + expected.len() * 2);
    }

    #[test]
    fn the_drop_list_drops_the_verbatim_prefix() {
        let block = drop_list_bytes(&[
            PathBuf::from(r"\\?\C:\Clips\a.mp4"),
            PathBuf::from(r"\\?\UNC\nas\clips\b.mp4"),
        ])
        .unwrap();
        let expected: Vec<u16> = "C:\\Clips\\a.mp4\0\\\\nas\\clips\\b.mp4\0\0"
            .encode_utf16()
            .collect();
        assert_eq!(utf16(&block[20..]), expected);
    }

    #[test]
    fn the_drop_list_refuses_no_file_and_relative_paths() {
        assert!(matches!(drop_list_bytes(&[]), Err(CoreError::Clipboard(_))));
        assert!(matches!(
            drop_list_bytes(&[PathBuf::from("clip.mp4")]),
            Err(CoreError::Clipboard(_))
        ));
    }

    #[test]
    fn text_with_a_nul_is_refused() {
        // Refused before the clipboard is touched.
        assert!(matches!(copy_text("a\0b"), Err(CoreError::Clipboard(_))));
    }

    #[test]
    #[ignore = "needs desktop"]
    fn copy_text_round_trips() {
        let _lock = testing::lock();
        let text = "https://clips.example/w/abc?é=1 🎬";
        copy_text(text).unwrap();

        let clipboard = Reading::open();
        let wide = utf16(&clipboard.bytes(CF_UNICODETEXT.0 as u32));
        let end = wide.iter().position(|&c| c == 0).expect("NUL terminated");
        assert_eq!(String::from_utf16(&wide[..end]).unwrap(), text);
    }

    #[test]
    #[ignore = "needs desktop"]
    fn copy_files_puts_a_drop_list() {
        let _lock = testing::lock();
        let dir = tempfile::tempdir().unwrap();
        let paths = [dir.path().join("Clip é.mp4"), dir.path().join("b.png")];
        copy_files(&paths).unwrap();

        let clipboard = Reading::open();
        let hdrop = HDROP(clipboard.handle(CF_HDROP.0 as u32).0);
        // SAFETY: `hdrop` is the drop list of the clipboard, open by this thread.
        let read: Vec<PathBuf> = unsafe {
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            (0..count)
                .map(|i| {
                    let mut name = vec![0u16; DragQueryFileW(hdrop, i, None) as usize + 1];
                    let len = DragQueryFileW(hdrop, i, Some(&mut name)) as usize;
                    PathBuf::from(String::from_utf16(&name[..len]).unwrap())
                })
                .collect()
        };
        assert_eq!(read, paths);

        // SAFETY: no precondition (static string).
        let effect_format = unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) };
        assert_eq!(clipboard.bytes(effect_format)[..4], 1u32.to_le_bytes());
    }
}
