//! Screenshots: one-shot capture of a monitor or a window, PNG encoding,
//! atomic saving into the library, clipboard copy.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, SYSTEMTIME};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11DeviceContext};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_DIB;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{PCWSTR, w};

use crate::CoreError;
use crate::capture::{CaptureSession, CaptureTarget, CapturedFrame};
use crate::d3d;
use crate::library::{local_now, media_file_name, reserve_path};
use crate::readback::StagedFrame;

/// A CPU image, BGRA 8 bits per channel, rows packed (no padding):
/// `data.len() == width × height × 4`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BgraImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// A screenshot written to disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotInfo {
    /// Actual path (may carry a ` (n)` suffix).
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}

/// Encodes `image` as a PNG, 8-bit RGB: alpha is dropped (a transparent
/// pixel keeps its colour). Fast compression: screenshots are saved while
/// playing.
pub fn encode_png(image: &BgraImage) -> Result<Vec<u8>, CoreError> {
    check_layout(image)?;
    let rgb: Vec<u8> = image
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[b, g, r, _]| [r, g, b])
        .collect();
    let mut png = Vec::with_capacity(rgb.len() / 2);
    let mut encoder = png::Encoder::new(&mut png, image.width, image.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let png_error = |e: png::EncodingError| CoreError::Screenshot(format!("PNG encoding: {e}"));
    let mut writer = encoder.write_header().map_err(png_error)?;
    writer.write_image_data(&rgb).map_err(png_error)?;
    writer.finish().map_err(png_error)?;
    Ok(png)
}

/// Writes `png` (a `width` × `height` image) to
/// `dir\<name_prefix> YYYY-MM-DD HH-MM-SS.png` (local time, ` (2)`… if the
/// name is taken), through a `.part` file renamed once complete. `dir` must
/// exist. On error no `.part` file is left behind.
pub fn save_png(
    png: &[u8],
    width: u32,
    height: u32,
    dir: &Path,
    name_prefix: &str,
) -> Result<ScreenshotInfo, CoreError> {
    save_png_at(png, width, height, dir, name_prefix, &local_now())
}

/// [`save_png`] dated `t`.
pub(crate) fn save_png_at(
    png: &[u8],
    width: u32,
    height: u32,
    dir: &Path,
    name_prefix: &str,
    t: &SYSTEMTIME,
) -> Result<ScreenshotInfo, CoreError> {
    let path = dir.join(media_file_name(name_prefix, t, "png"));
    let (final_path, part_path) = reserve_path(&path)?;
    let result = std::fs::write(&part_path, png)
        .and_then(|()| std::fs::rename(&part_path, &final_path))
        .map(|()| ScreenshotInfo {
            path: final_path,
            width,
            height,
            bytes: png.len() as u64,
        });
    if result.is_err() {
        let _ = std::fs::remove_file(&part_path);
    }
    Ok(result?)
}

/// Most frames per second a [`FrameGrabber`] asks Windows for.
const GRAB_FPS: u32 = 60;
/// How often [`FrameGrabber::grab`] looks for a new frame.
const GRAB_POLL: Duration = Duration::from_millis(5);
/// How long [`capture_once`] waits for a frame.
const CAPTURE_ONCE_TIMEOUT: Duration = Duration::from_secs(2);

/// A capture of a monitor or a window kept only to take images of it, on
/// its own D3D11 device, apart from any recorder. The cursor is never
/// drawn, on a monitor either.
pub struct FrameGrabber {
    // Field order is drop order: the capture goes before the device it uses.
    capture: CaptureSession,
    context: ID3D11DeviceContext,
    device: ID3D11Device,
}

impl FrameGrabber {
    /// Starts capturing `target`.
    pub fn start(target: CaptureTarget) -> Result<Self, CoreError> {
        let (device, context) = d3d::create_device()?;
        let capture = CaptureSession::start_with_cursor(target, &device, GRAB_FPS, false)?;
        Ok(Self {
            capture,
            context,
            device,
        })
    }

    /// Reads the first frame that is whole ([`CapturedFrame::complete`])
    /// and that `accept` validates, looking at the latest frame every 5 ms
    /// for at most `timeout`. `accept` may be asked about the same frame
    /// more than once.
    ///
    /// Fails with [`CoreError::TargetClosed`] if the target goes away, and
    /// with [`CoreError::Screenshot`] when the time is up: `no frame
    /// captured yet`, or `no complete frame` if frames came but none was
    /// whole and accepted.
    pub fn grab(
        &self,
        timeout: Duration,
        accept: impl FnMut(&CapturedFrame) -> bool,
    ) -> Result<BgraImage, CoreError> {
        match self.find(timeout, accept)? {
            Found::Frame(frame) => StagedFrame::stage(&self.device, &self.context, &frame)?.read(),
            Found::OnlyRefused => Err(CoreError::Screenshot(NO_COMPLETE_FRAME.into())),
            Found::Nothing => Err(CoreError::Screenshot(NO_FRAME.into())),
        }
    }

    /// Like [`grab`](Self::grab), but only queues the GPU copy of the frame
    /// (no wait): the pixels are read later, with [`StagedFrame::read`].
    /// `Ok(None)` when the time is up without a whole, accepted frame.
    pub fn stage(
        &self,
        timeout: Duration,
        accept: impl FnMut(&CapturedFrame) -> bool,
    ) -> Result<Option<StagedFrame>, CoreError> {
        match self.find(timeout, accept)? {
            Found::Frame(frame) => {
                StagedFrame::stage(&self.device, &self.context, &frame).map(Some)
            }
            Found::OnlyRefused | Found::Nothing => Ok(None),
        }
    }

    /// Waits like [`grab`](Self::grab) for a whole frame that `accept`
    /// validates, without reading it. Returns whether it came in time.
    pub fn wait(
        &self,
        timeout: Duration,
        accept: impl FnMut(&CapturedFrame) -> bool,
    ) -> Result<bool, CoreError> {
        Ok(matches!(self.find(timeout, accept)?, Found::Frame(_)))
    }

    fn find(
        &self,
        timeout: Duration,
        mut accept: impl FnMut(&CapturedFrame) -> bool,
    ) -> Result<Found, CoreError> {
        let deadline = Instant::now() + timeout;
        let mut seen = false;
        loop {
            if self.capture.is_closed() {
                return Err(CoreError::TargetClosed);
            }
            if let Some(e) = self.capture.error() {
                return Err(e);
            }
            if let Some(frame) = self.capture.latest() {
                seen = true;
                if frame.complete && accept(&frame) {
                    return Ok(Found::Frame(frame));
                }
            }
            if Instant::now() >= deadline {
                return Ok(if seen {
                    Found::OnlyRefused
                } else {
                    Found::Nothing
                });
            }
            std::thread::sleep(GRAB_POLL);
        }
    }
}

/// What a [`FrameGrabber`] found in the time it was given.
enum Found {
    /// A whole frame, accepted.
    Frame(CapturedFrame),
    /// Frames, but none whole and accepted.
    OnlyRefused,
    /// No frame at all.
    Nothing,
}

/// What a screenshot fails with when no frame was captured in time.
pub(crate) const NO_FRAME: &str = "no frame captured yet";
/// What a screenshot fails with when the only frames captured in time were
/// partial (the target was just enlarged) or refused.
pub(crate) const NO_COMPLETE_FRAME: &str = "no complete frame";

/// Takes one image of `target` as it is now, without the cursor: starts a
/// capture, reads its first whole frame (waiting at most 2 s) and stops.
pub fn capture_once(target: CaptureTarget) -> Result<BgraImage, CoreError> {
    FrameGrabber::start(target)?.grab(CAPTURE_ONCE_TIMEOUT, |_| true)
}

/// Attempts at opening the clipboard while another program holds it.
const CLIPBOARD_ATTEMPTS: u32 = 5;
/// Wait between two attempts.
const CLIPBOARD_RETRY_DELAY: Duration = Duration::from_millis(20);

/// Puts the screenshot on the clipboard twice: as a 24-bit `CF_DIB` (what
/// every program pastes) and as the `png` bytes under the registered `"PNG"`
/// format (what browsers and chat apps prefer, lossless).
///
/// Works from any thread: a message-only window is created for the duration
/// of the call to own the clipboard (with no owner, `SetClipboardData` fails
/// after `EmptyClipboard`). The data stays on the clipboard after the window
/// is gone.
pub fn copy_to_clipboard(image: &BgraImage, png: &[u8]) -> Result<(), CoreError> {
    check_layout(image)?;
    let dib = dib_bytes(image);
    let clipboard_error = |what: &str, e: windows::core::Error| {
        CoreError::Screenshot(format!("clipboard: {what}: {e}"))
    };
    // SAFETY: no precondition (static string).
    let png_format = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    if png_format == 0 {
        return Err(clipboard_error(
            "cannot register the PNG format",
            windows::core::Error::from_thread(),
        ));
    }

    let owner = MessageWindow::create().map_err(|e| clipboard_error("no owner window", e))?;
    let _clipboard = OpenedClipboard::open(owner.0).map_err(|e| clipboard_error("busy", e))?;
    // SAFETY: the clipboard is open by this thread.
    unsafe { EmptyClipboard() }.map_err(|e| clipboard_error("cannot empty it", e))?;
    set_clipboard_data(CF_DIB.0 as u32, &dib).map_err(|e| clipboard_error("DIB", e))?;
    set_clipboard_data(png_format, png).map_err(|e| clipboard_error("PNG", e))?;
    Ok(())
}

/// Checks that `data` holds exactly `width × height` BGRA pixels, at least one.
fn check_layout(image: &BgraImage) -> Result<(), CoreError> {
    if image.width == 0 || image.height == 0 {
        return Err(CoreError::Screenshot(format!(
            "empty image ({}x{})",
            image.width, image.height
        )));
    }
    // DIB sizes are i32: no screen comes near.
    let fits = i32::try_from(image.width).is_ok() && i32::try_from(image.height).is_ok();
    let expected = (image.width as usize)
        .checked_mul(image.height as usize)
        .and_then(|n| n.checked_mul(4));
    if !fits || expected != Some(image.data.len()) {
        return Err(CoreError::Screenshot(format!(
            "{}x{} image with {} bytes of BGRA data",
            image.width,
            image.height,
            image.data.len()
        )));
    }
    Ok(())
}

/// Size of `BITMAPINFOHEADER`.
const DIB_HEADER_LEN: usize = 40;

/// `image` (already checked) as a packed DIB: a `BITMAPINFOHEADER`
/// (24 bits, `BI_RGB`, positive height = bottom-up), then the BGR rows from
/// the bottom one up, each padded to a multiple of 4 bytes.
fn dib_bytes(image: &BgraImage) -> Vec<u8> {
    let (width, height) = (image.width as usize, image.height as usize);
    let stride = (width * 3 + 3) & !3;
    let pixels_len = stride * height;
    let mut dib = Vec::with_capacity(DIB_HEADER_LEN + pixels_len);
    dib.extend_from_slice(&(DIB_HEADER_LEN as u32).to_le_bytes()); // biSize
    dib.extend_from_slice(&(image.width as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&(image.height as i32).to_le_bytes()); // biHeight
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&24u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    dib.extend_from_slice(&(pixels_len as u32).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant
    let padding = stride - width * 3;
    for row in image.data.chunks_exact(width * 4).rev() {
        for &[b, g, r, _] in row.as_chunks::<4>().0 {
            dib.extend_from_slice(&[b, g, r]);
        }
        dib.extend(std::iter::repeat_n(0, padding));
    }
    dib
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

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// 3×2 BGRA image; the last pixel is fully transparent.
    fn sample() -> BgraImage {
        #[rustfmt::skip]
        let data = vec![
            // B, G, R, A
            0, 0, 255, 255,    0, 255, 0, 255,    255, 0, 0, 255,
            10, 20, 30, 255,   200, 100, 50, 128, 1, 2, 3, 0,
        ];
        BgraImage {
            width: 3,
            height: 2,
            data,
        }
    }

    fn decode(png: &[u8]) -> (png::OutputInfo, Vec<u8>) {
        let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        buf.truncate(info.buffer_size());
        (info, buf)
    }

    #[test]
    fn png_is_8_bit_rgb_with_the_same_colours() {
        let png = encode_png(&sample()).unwrap();
        let (info, rgb) = decode(&png);
        assert_eq!((info.width, info.height), (3, 2));
        assert_eq!(info.color_type, png::ColorType::Rgb);
        assert_eq!(info.bit_depth, png::BitDepth::Eight);
        #[rustfmt::skip]
        assert_eq!(rgb, [
            255, 0, 0,   0, 255, 0,     0, 0, 255,
            30, 20, 10,  50, 100, 200,  3, 2, 1, // alpha 0 keeps its colour
        ]);
    }

    #[test]
    fn png_rejects_data_of_the_wrong_length() {
        let mut image = sample();
        image.data.pop();
        assert!(matches!(encode_png(&image), Err(CoreError::Screenshot(_))));
        let empty = BgraImage {
            width: 0,
            height: 0,
            data: Vec::new(),
        };
        assert!(matches!(encode_png(&empty), Err(CoreError::Screenshot(_))));
    }

    fn march_7() -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: 2026,
            wMonth: 3,
            wDay: 7,
            wHour: 9,
            wMinute: 4,
            wSecond: 5,
            ..Default::default()
        }
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn two_screenshots_in_the_same_second_get_distinct_names() {
        let dir = tempfile::tempdir().unwrap();
        let png = encode_png(&sample()).unwrap();
        let first = save_png_at(&png, 3, 2, dir.path(), "Star Citizen", &march_7()).unwrap();
        let second = save_png_at(&png, 3, 2, dir.path(), "Star Citizen", &march_7()).unwrap();
        assert_eq!(
            first,
            ScreenshotInfo {
                path: dir.path().join("Star Citizen 2026-03-07 09-04-05.png"),
                width: 3,
                height: 2,
                bytes: png.len() as u64,
            }
        );
        assert!(second.path.to_string_lossy().ends_with(" (2).png"));
        assert_eq!(std::fs::read(&second.path).unwrap(), png);
        assert_eq!(
            files_in(dir.path()),
            [
                "Star Citizen 2026-03-07 09-04-05 (2).png",
                "Star Citizen 2026-03-07 09-04-05.png"
            ]
        );
    }

    #[test]
    fn save_png_uses_the_current_time() {
        let dir = tempfile::tempdir().unwrap();
        let png = encode_png(&sample()).unwrap();
        let before = local_now().wYear;
        let info = save_png(&png, 3, 2, dir.path(), "Bureau").unwrap();
        let after = local_now().wYear;
        let name = info
            .path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        // Either year: the save may straddle New Year.
        assert!(
            [before, after]
                .iter()
                .any(|year| name.starts_with(&format!("Bureau {year}-"))),
            "{name}"
        );
        assert!(name.ends_with(".png"), "{name}");
    }

    #[test]
    fn a_missing_folder_fails_without_leaving_a_part_file() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let png = encode_png(&sample()).unwrap();
        assert!(save_png_at(&png, 3, 2, &missing, "Jeu", &march_7()).is_err());
        assert!(files_in(dir.path()).is_empty());
    }

    #[test]
    fn the_dib_is_24_bit_bottom_up_with_aligned_rows() {
        let dib = dib_bytes(&sample());
        let u32_at = |i: usize| u32::from_le_bytes(dib[i..i + 4].try_into().unwrap());
        let u16_at = |i: usize| u16::from_le_bytes(dib[i..i + 2].try_into().unwrap());
        assert_eq!(u32_at(0), 40); // biSize
        assert_eq!(u32_at(4), 3); // biWidth
        assert_eq!(u32_at(8), 2); // biHeight > 0: bottom-up
        assert_eq!(u16_at(12), 1); // biPlanes
        assert_eq!(u16_at(14), 24); // biBitCount
        assert_eq!(u32_at(16), 0); // BI_RGB
        // 3 px × 3 bytes = 9, padded to 12.
        assert_eq!(u32_at(20), 24); // biSizeImage
        assert_eq!(dib.len(), 40 + 24);
        #[rustfmt::skip]
        assert_eq!(&dib[40..], [
            // bottom row first, BGR
            10, 20, 30,  200, 100, 50,  1, 2, 3,   0, 0, 0,
            0, 0, 255,   0, 255, 0,     255, 0, 0, 0, 0, 0,
        ]);
    }

    #[test]
    #[ignore = "needs desktop"]
    fn clipboard_holds_dib_and_png() {
        use windows::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
            RegisterClipboardFormatW,
        };
        use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        use windows::Win32::System::Ole::CF_DIB;
        use windows::core::w;

        let image = sample();
        let png = encode_png(&image).unwrap();
        copy_to_clipboard(&image, &png).unwrap();

        // SAFETY: plain clipboard calls; the clipboard is closed before returning.
        unsafe {
            let png_format = RegisterClipboardFormatW(w!("PNG"));
            assert_ne!(png_format, 0);
            IsClipboardFormatAvailable(CF_DIB.0 as u32).expect("CF_DIB present");
            IsClipboardFormatAvailable(png_format).expect("PNG present");
            // Clipboard listeners (history, cloud sync…) open it right
            // after a change: retry like `copy_to_clipboard` does.
            let mut attempts = 0;
            while let Err(e) = OpenClipboard(None) {
                attempts += 1;
                assert!(attempts < 50, "cannot open the clipboard: {e}");
                std::thread::sleep(CLIPBOARD_RETRY_DELAY);
            }
            let handle = GetClipboardData(CF_DIB.0 as u32).unwrap();
            let global = windows::Win32::Foundation::HGLOBAL(handle.0);
            let header = GlobalLock(global) as *const u8;
            assert!(!header.is_null());
            let header = std::slice::from_raw_parts(header, 12);
            let width = i32::from_le_bytes(header[4..8].try_into().unwrap());
            let height = i32::from_le_bytes(header[8..12].try_into().unwrap());
            let _ = GlobalUnlock(global);
            CloseClipboard().unwrap();
            assert_eq!((width, height), (3, 2));
        }
    }
}
