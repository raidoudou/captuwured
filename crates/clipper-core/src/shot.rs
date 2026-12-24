//! Taking a screenshot into the library: the one path shared by the engine
//! and the CLI. Hotsampling first when asked (a normal screenshot if it
//! fails), the HDR warning, the PNG saved under a free name, then the
//! clipboard copy.

use std::path::PathBuf;
use std::sync::Arc;

use crate::CoreError;
use crate::capture::CaptureTarget;
use crate::display::{HDR_WARNING, hdr_active};
use crate::hotsample::{HotsampleFailure, hotsample_or_before};
use crate::recorder::Recorder;
use crate::screenshot::{
    BgraImage, ScreenshotInfo, capture_once, copy_to_clipboard, encode_png, save_png,
};

/// How the warning ends of an enlarged screenshot that is a normal one.
pub const NOT_ENLARGED: &str = "; taking a normal screenshot instead";

/// Where a normal screenshot comes from.
pub enum ShotSource {
    /// The latest frame of the recorder of the game window `hwnd`; if it
    /// has none, a capture of that window.
    Recorder(Arc<Recorder>, isize),
    /// A capture of its own.
    Once(CaptureTarget),
}

impl ShotSource {
    fn take(&self) -> Result<BgraImage, CoreError> {
        match self {
            ShotSource::Recorder(recorder, hwnd) => recorder.screenshot().or_else(|e| {
                tracing::warn!("recorder screenshot failed ({e}); capturing the window");
                capture_once(CaptureTarget::Window(*hwnd))
            }),
            ShotSource::Once(target) => capture_once(*target),
        }
    }
}

/// A screenshot larger than the screen (see
/// [`crate::hotsample::hotsample_screenshot`]).
pub struct HotsampleRequest {
    pub hwnd: isize,
    pub factor: u32,
    /// The game's recorder, frozen meanwhile.
    pub recorder: Option<Arc<Recorder>>,
}

/// A screenshot to take.
pub struct ShotRequest {
    /// File-name prefix (the game, or [`crate::library::DESKTOP_NAME`]).
    pub name: String,
    /// Folder of the PNG, created if missing.
    pub dir: PathBuf,
    pub source: ShotSource,
    /// Tried first; on failure, a warning and a screenshot from `source`.
    pub hotsample: Option<HotsampleRequest>,
    /// The monitor shown, for the HDR warning.
    pub monitor: Option<usize>,
    /// Also copy the image to the clipboard.
    pub clipboard: bool,
}

/// A screenshot taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShotOutcome {
    pub info: ScreenshotInfo,
    /// Copied to the clipboard.
    pub clipboard: bool,
    /// Taken larger than the screen.
    pub hotsampled: bool,
}

/// Takes the screenshot `request` describes and saves it as a PNG. What
/// does not prevent the PNG (failed hotsampling, HDR, failed clipboard copy)
/// goes to `warn`, in English except [`HDR_WARNING`].
pub fn take_screenshot(
    request: &ShotRequest,
    warn: &mut dyn FnMut(String),
) -> Result<ShotOutcome, CoreError> {
    let mut hotsampled = false;
    let image = match &request.hotsample {
        Some(h) => match hotsample_or_before(h.hwnd, h.factor, h.recorder.as_deref()) {
            Ok(image) => {
                hotsampled = true;
                image
            }
            Err(HotsampleFailure { error, before }) => {
                warn(format!("{error}{NOT_ENLARGED}"));
                // The window as it was asked; else as it is now.
                match before {
                    Some(image) => image,
                    None => request.source.take()?,
                }
            }
        },
        None => request.source.take()?,
    };
    if request.monitor.and_then(hdr_active) == Some(true) {
        warn(HDR_WARNING.to_string());
    }
    let png = encode_png(&image)?;
    std::fs::create_dir_all(&request.dir)?;
    let info = save_png(&png, image.width, image.height, &request.dir, &request.name)?;
    let clipboard = request.clipboard
        && match copy_to_clipboard(&image, &png) {
            Ok(()) => true,
            Err(e) => {
                // The PNG is saved: only the copy is missing.
                warn(format!("screenshot not copied to the clipboard: {e}"));
                false
            }
        };
    Ok(ShotOutcome {
        info,
        clipboard,
        hotsampled,
    })
}
