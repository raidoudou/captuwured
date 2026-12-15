//! Hotsampling: a screenshot larger than the screen. The game window is
//! enlarged for a moment, so that the game renders at 2 to 4 times its
//! size, one image is captured, and the window gets its size back.
//!
//! Nothing is done inside the game: its window is resized from here with
//! `SetWindowPos`, as a window manager would, and captured like any window.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, IsIconic, IsWindow, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
    SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos,
};

use crate::CoreError;
use crate::capture::CaptureTarget;
use crate::display;
use crate::recorder::{CaptureSize, FreezeGuard, Recorder};
use crate::screenshot::{BgraImage, FrameGrabber};

/// Largest side of a D3D11 texture, so of a captured frame.
pub const MAX_FRAME_SIDE: u32 = 16_384;

/// How long the first frame of the window may take, before the
/// enlargement.
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(2);
/// How long the enlarged window has to deliver its frames. Measured on
/// test windows: the first whole frame comes 30 to 50 ms after
/// `SetWindowPos`, 140 to 330 ms at 13 760 × 5 760; a game also has to
/// recreate its render targets. STAR WARS Battlefront took about 1 s at
/// ×2, more than 3 s at ×3: given its size back before it was done, it
/// crashed creating them.
const ENLARGED_TIMEOUT: Duration = Duration::from_secs(6);
/// How long the window has to take the size it is given (test windows take
/// it in 2 ms) before it is said not to follow.
const FOLLOW_TIMEOUT: Duration = Duration::from_secs(1);
/// Whole frames of the enlarged size to wait for: the image is the last of
/// them. The first one may still show what the game rendered at its
/// previous size, stretched.
const ENLARGED_FRAMES: u32 = 2;
/// How long the window has to be back to its size, capture included.
const RESTORE_TIMEOUT: Duration = Duration::from_secs(2);
/// Added to the recorder's freeze limit: the longest wait for it to be
/// unfrozen without emptying its buffer.
const RECORDER_WAIT_MARGIN: Duration = Duration::from_secs(2);
/// How often the size of the window and the recorder's capture are looked
/// at.
const POLL: Duration = Duration::from_millis(5);
/// How often the size of the window is looked at while frames are awaited.
const FRAME_WAIT_SLICE: Duration = Duration::from_millis(50);

fn hotsample_err(message: impl Into<String>) -> CoreError {
    CoreError::Hotsample(message.into())
}

/// The client size to give a window whose client area is `client`, to
/// render it `factor` times larger. The factor is lowered to the largest
/// one whose image still fits in a D3D11 texture ([`MAX_FRAME_SIDE`] per
/// side); fails if that leaves less than 2.
pub fn target_client_size(client: (u32, u32), factor: u32) -> Result<(u32, u32), CoreError> {
    target_size_within(client, factor, (MAX_FRAME_SIDE, MAX_FRAME_SIDE))
}

/// [`target_client_size`] for a client area that may grow to `limit`.
fn target_size_within(
    client: (u32, u32),
    factor: u32,
    limit: (u32, u32),
) -> Result<(u32, u32), CoreError> {
    if factor < 2 {
        return Err(hotsample_err(format!(
            "the factor must be at least 2 (got {factor})"
        )));
    }
    if client.0 == 0 || client.1 == 0 {
        return Err(hotsample_err(format!(
            "the window has no client area ({}x{})",
            client.0, client.1
        )));
    }
    let factor = factor.min(limit.0 / client.0).min(limit.1 / client.1);
    if factor < 2 {
        return Err(hotsample_err(format!(
            "a {}x{} window cannot be enlarged: images are limited to {MAX_FRAME_SIDE} px per side",
            client.0, client.1
        )));
    }
    Ok((client.0 * factor, client.1 * factor))
}

/// The outer size to give `window` (its current rectangle), whose client
/// area is `client`, for a client area of `target_client`: the borders and
/// the title bar keep their size.
pub fn outer_size(window: RECT, client: (u32, u32), target_client: (u32, u32)) -> (i32, i32) {
    let grown = |outer: i32, client: u32, target: u32| {
        let outer = i64::from(outer) + i64::from(target) - i64::from(client);
        outer.clamp(0, i64::from(i32::MAX)) as i32
    };
    (
        grown(window.right - window.left, client.0, target_client.0),
        grown(window.bottom - window.top, client.1, target_client.1),
    )
}

/// Takes a screenshot of the window `hwnd` rendered `factor` times larger
/// (2 to 4; lowered if the image would not fit in a texture, see
/// [`target_client_size`]): the window is enlarged where it is, beyond the
/// screen, captured once the game has followed, and given back its size
/// and position, whatever happens. The image is what a normal capture of
/// the window shows (title bar and borders included, if it has any),
/// without the cursor.
///
/// `recorder` is the recorder of that game, if one runs: its video is
/// frozen meanwhile ([`Recorder::freeze`]), so that the replay buffer
/// survives the change of size. Clips show a still image for that time,
/// about 100 ms plus what the game needs to change size twice.
///
/// Fails with [`CoreError::Hotsample`], and the window is restored:
/// - `the window is minimized`;
/// - `game runs as administrator: hotsampling is not possible` (Windows
///   does not let this process move the window);
/// - `the game did not follow the window size (got WxH)`: after 1 s the
///   client area is `WxH`, not the size asked for;
/// - `no frame at WxH within 6 s`: the window has the size, but the game
///   presented nothing at it;
/// - `the game kept rendering at …`: it presented, but only at the size it
///   had (see [`drawn_in`]);
///
/// - `the recorder cannot be frozen` (a freeze guard was never dropped):
///   the window is not touched;
///
/// with [`CoreError::TargetClosed`] if the window goes away, or with a
/// capture error. The caller can then take a normal screenshot.
///
/// The recorder is unfrozen only once its own capture is back to its size
/// (or it stopped, as it does when the window closes: its buffer is then
/// whole). A game that takes long to give the window its size back keeps
/// this call waiting, up to the 15 s a freeze may last.
pub fn hotsample_screenshot(
    hwnd: isize,
    factor: u32,
    recorder: Option<&Recorder>,
) -> Result<BgraImage, CoreError> {
    hotsample(hwnd, factor, recorder, &mut None)
}

/// A hotsampling that failed, with the window as it was captured before
/// it was enlarged, if it was.
#[derive(Debug)]
pub struct HotsampleFailure {
    pub error: CoreError,
    /// The window at its size, when the screenshot was asked: the normal
    /// screenshot to take instead. A capture made after the failure may
    /// show the game still changing size (a game slow to follow renders
    /// its large image squeezed into the window given back its size).
    pub before: Option<BgraImage>,
}

/// [`hotsample_screenshot`], which on failure also gives the window as it
/// was before the enlargement.
pub fn hotsample_or_before(
    hwnd: isize,
    factor: u32,
    recorder: Option<&Recorder>,
) -> Result<BgraImage, HotsampleFailure> {
    let mut before = None;
    hotsample(hwnd, factor, recorder, &mut before)
        .map_err(|error| HotsampleFailure { error, before })
}

fn hotsample(
    hwnd: isize,
    factor: u32,
    recorder: Option<&Recorder>,
    before: &mut Option<BgraImage>,
) -> Result<BgraImage, CoreError> {
    // Sizes are physical pixels, like the capture's.
    display::init_dpi_awareness();
    let window = HWND(hwnd as *mut c_void);
    // SAFETY: both accept any value.
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        return Err(CoreError::TargetClosed);
    }
    // SAFETY: as above.
    if unsafe { IsIconic(window) }.as_bool() {
        return Err(hotsample_err("the window is minimized"));
    }

    // Started before the enlargement: no capture has to start, and none to
    // stop, while the game renders the large image.
    let grabber = FrameGrabber::start(CaptureTarget::Window(hwnd))?;
    let mut frame = (0, 0);
    let first_frame = grabber.stage(FIRST_FRAME_TIMEOUT, |f| {
        frame = (f.width, f.height);
        true
    })?;
    let Some(first_frame) = first_frame else {
        return Err(hotsample_err("the window shows nothing to capture"));
    };
    // Read now: the screenshot to fall back on, the window as it was asked.
    *before = Some(first_frame.read()?);
    let rect = window_rect(window)?;
    let client = client_size(window)?;
    // What is captured besides the client area (title bar, borders) keeps
    // its size, and has to fit in the frame too.
    let frame_extra = (
        frame.0.saturating_sub(client.0),
        frame.1.saturating_sub(client.1),
    );
    let limit = (
        MAX_FRAME_SIDE.saturating_sub(frame_extra.0),
        MAX_FRAME_SIDE.saturating_sub(frame_extra.1),
    );
    let target_client = target_size_within(client, factor, limit)?;
    let target_frame = (
        frame.0 + target_client.0 - client.0,
        frame.1 + target_client.1 - client.1,
    );
    let outer = outer_size(rect, client, target_client);

    let recorder = recorder.map(|recorder| (recorder, recorder.capture_size()));
    let freeze = recorder.map(|(recorder, _)| recorder.freeze());
    if let Some((recorder, _)) = recorder {
        // An older guard that was never dropped: its freeze ended by
        // itself and nothing freezes while it lives. Enlarging the window
        // now would make the recorder start a new video.
        let status = recorder.status();
        if status.running && !status.frozen {
            return Err(hotsample_err("the recorder cannot be frozen"));
        }
    }
    set_window_pos(window, rect.left, rect.top, outer).map_err(|e| {
        if e.code() == ERROR_ACCESS_DENIED.to_hresult() {
            hotsample_err("game runs as administrator: hotsampling is not possible")
        } else {
            hotsample_err(format!("cannot resize the window: {e}"))
        }
    })?;
    // From here on the window is given back its size, errors included.
    let restore = Restore {
        window,
        rect,
        frame,
        grabber: &grabber,
        recorder,
        _freeze: freeze,
    };
    // Where the game draws only once it renders at the new size: past what
    // it filled before, inside the new client area.
    let beyond = (
        frame,
        (
            target_frame.0 - frame_extra.0,
            target_frame.1 - frame_extra.1,
        ),
    );
    let image = enlarged_frame(
        &grabber,
        window,
        client,
        target_client,
        target_frame,
        beyond,
    );
    drop(restore);
    image
}

/// Waits for the window to have a client area of `target_client` and for
/// its [`ENLARGED_FRAMES`]th whole frame of `target_frame`, in which the
/// game drew past its former size (`beyond`, see [`drawn_in`]), and reads
/// it. A frame of the new size left black there is the game still
/// rendering at `client`, the window's size before: some games keep the
/// resolution of their settings whatever the size of their window.
fn enlarged_frame(
    grabber: &FrameGrabber,
    window: HWND,
    client: (u32, u32),
    target_client: (u32, u32),
    target_frame: (u32, u32),
    beyond: ((u32, u32), (u32, u32)),
) -> Result<BgraImage, CoreError> {
    let start = Instant::now();
    let mut frames = 0;
    let mut last_frame = None;
    // The last frame read and found not drawn at the new size.
    let mut undrawn = None;
    loop {
        let mut staged_at = None;
        let staged = grabber.stage(FRAME_WAIT_SLICE, |f| {
            if (f.width, f.height) != target_frame || undrawn == Some(f.qpc_us) {
                return false;
            }
            if last_frame != Some(f.qpc_us) {
                last_frame = Some(f.qpc_us);
                frames += 1;
            }
            staged_at = Some(f.qpc_us);
            frames >= ENLARGED_FRAMES
        })?;
        if let Some(staged) = staged {
            let image = staged.read()?;
            if drawn_in(&image, beyond.0, beyond.1) {
                return Ok(image);
            }
            undrawn = staged_at;
        }
        let waited = start.elapsed();
        let got = client_size(window)?;
        if got != target_client && waited >= FOLLOW_TIMEOUT {
            return Err(hotsample_err(format!(
                "the game did not follow the window size (got {}x{})",
                got.0, got.1
            )));
        }
        if waited >= ENLARGED_TIMEOUT {
            return Err(hotsample_err(match undrawn {
                Some(_) => format!(
                    "the game kept rendering at {}x{} in its {}x{} window: it does not support hotsampling",
                    client.0, client.1, target_client.0, target_client.1
                ),
                None => format!(
                    "no frame at {}x{} within {} s",
                    target_client.0,
                    target_client.1,
                    ENLARGED_TIMEOUT.as_secs()
                ),
            }));
        }
    }
}

/// One pixel in this many, across and down, is looked at by [`drawn_in`].
const DRAWN_STEP: usize = 4;
/// The share of those that must not be pure black, in thousandths.
const DRAWN_PER_MILLE: usize = 10;

/// Whether the game drew in the rectangle of `image` from `from` (included)
/// to `to` (excluded): at least 1 % of it is not pure black. A window
/// enlarged around a game that did not follow is black there, but for an
/// overlay drawn at the window's new size (STAR WARS Battlefront: a 400 ×
/// 70 px one in a corner).
fn drawn_in(image: &BgraImage, from: (u32, u32), to: (u32, u32)) -> bool {
    let to = (to.0.min(image.width), to.1.min(image.height));
    if from.0 >= to.0 || from.1 >= to.1 {
        return true;
    }
    let stride = image.width as usize * 4;
    let (mut seen, mut drawn) = (0usize, 0usize);
    for y in (from.1 as usize..to.1 as usize).step_by(DRAWN_STEP) {
        let row = y * stride;
        for x in (from.0 as usize..to.0 as usize).step_by(DRAWN_STEP) {
            let px = &image.data[row + x * 4..row + x * 4 + 3];
            seen += 1;
            drawn += usize::from(px != [0, 0, 0]);
        }
    }
    drawn * 1000 >= seen * DRAWN_PER_MILLE
}

/// Gives an enlarged window its rectangle back when dropped, then lets the
/// recorder go on.
struct Restore<'a> {
    window: HWND,
    /// The rectangle of the window before the enlargement.
    rect: RECT,
    /// The size of its frames before the enlargement.
    frame: (u32, u32),
    grabber: &'a FrameGrabber,
    /// The recorder to keep frozen, with what it captured before the
    /// enlargement.
    recorder: Option<(&'a Recorder, Option<CaptureSize>)>,
    /// Dropped last, once the recorder's capture is back to its size or
    /// the recorder stopped: unfreezing sooner would make it follow the
    /// large size, with a new encoder and an empty replay buffer.
    _freeze: Option<FreezeGuard<'a>>,
}

impl Restore<'_> {
    /// Asks the window to take its rectangle back and waits, for at most
    /// [`RESTORE_TIMEOUT`], until its capture shows it. Returns what is
    /// wrong otherwise.
    fn restore_window(&self) -> Result<(), String> {
        let deadline = Instant::now() + RESTORE_TIMEOUT;
        let size = (
            self.rect.right - self.rect.left,
            self.rect.bottom - self.rect.top,
        );
        set_window_pos(self.window, self.rect.left, self.rect.top, size)
            .map_err(|e| format!("cannot resize the window: {e}"))?;
        // The window first (the request is asynchronous)…
        loop {
            match window_rect(self.window) {
                Ok(rect) if rect == self.rect => break,
                Ok(rect) if Instant::now() >= deadline => {
                    return Err(format!(
                        "the window is still {}x{}",
                        rect.right - rect.left,
                        rect.bottom - rect.top
                    ));
                }
                Ok(_) => std::thread::sleep(POLL),
                Err(e) => return Err(e.to_string()),
            }
        }
        // … then what is captured of it: a whole frame of the first size.
        let remaining = deadline.saturating_duration_since(Instant::now());
        let restored = self
            .grabber
            .wait(remaining, |f| (f.width, f.height) == self.frame)
            .map_err(|e| e.to_string())?;
        if !restored {
            return Err(format!("no frame at {}x{}", self.frame.0, self.frame.1));
        }
        Ok(())
    }

    /// Waits until the recorder can be unfrozen without starting a new
    /// video (which empties the replay buffer): the window has its
    /// rectangle back and the recorder's own capture shows a whole frame
    /// of the size it had, or the recorder stopped. Not on a timer: a game
    /// slow to answer keeps the recorder frozen, for as long as a freeze
    /// may last ([`Recorder::set_freeze_limit`], 15 s).
    ///
    /// Once the window is gone, the recorder is about to stop on its
    /// closed target: it is given [`RESTORE_TIMEOUT`] to do so, frozen, so
    /// that it encodes nothing of the enlarged window before it notices.
    ///
    /// Never longer than the freeze limit plus [`RECORDER_WAIT_MARGIN`]: a
    /// freeze that never took effect, or a recorder thread that hangs,
    /// must not block the caller for good.
    fn wait_for_recorder(&self) {
        // Nothing captured before the enlargement: nothing buffered.
        let Some((recorder, Some(before))) = self.recorder else {
            return;
        };
        let wanted = Some(CaptureSize {
            complete: true,
            ..before
        });
        let backstop = Instant::now() + recorder.freeze_limit() + RECORDER_WAIT_MARGIN;
        let mut gone_deadline = None;
        loop {
            if Instant::now() >= backstop {
                tracing::warn!(
                    "hotsampling: the recorder was not seen back at its size in time; unfreezing it"
                );
                return;
            }
            let status = recorder.status();
            // Stopped, or the freeze reached its limit.
            if !status.running || !status.frozen {
                return;
            }
            match window_rect(self.window) {
                Ok(rect) => {
                    if rect == self.rect && recorder.capture_size() == wanted {
                        return;
                    }
                }
                Err(_) => {
                    let deadline =
                        *gone_deadline.get_or_insert_with(|| Instant::now() + RESTORE_TIMEOUT);
                    if Instant::now() >= deadline {
                        return;
                    }
                }
            }
            std::thread::sleep(POLL);
        }
    }
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        if let Err(problem) = self.restore_window()
            // SAFETY: accepts any value.
            && unsafe { IsWindow(Some(self.window)) }.as_bool()
        {
            // Not for a window closed meanwhile: nothing to give a size
            // back to.
            tracing::warn!(
                "hotsampling: the window was not seen back at its size within {} s ({problem})",
                RESTORE_TIMEOUT.as_secs()
            );
        }
        self.wait_for_recorder();
    }
}

/// Asks `window` to move to (`x`, `y`) with the outer `size`, without
/// activating it or changing the window order, and without waiting for it:
/// a game that does not answer must not block the caller.
fn set_window_pos(window: HWND, x: i32, y: i32, size: (i32, i32)) -> windows::core::Result<()> {
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
    // SAFETY: plain call; an invalid or protected window is an error.
    unsafe { SetWindowPos(window, None, x, y, size.0, size.1, flags) }
}

/// The rectangle of `window` on the screen; [`CoreError::TargetClosed`] if
/// it is gone.
fn window_rect(window: HWND) -> Result<RECT, CoreError> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out pointer; an invalid handle is an error.
    unsafe { GetWindowRect(window, &mut rect) }.map_err(|_| CoreError::TargetClosed)?;
    Ok(rect)
}

/// The size of the client area of `window`; [`CoreError::TargetClosed`] if
/// it is gone.
fn client_size(window: HWND) -> Result<(u32, u32), CoreError> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out pointer; an invalid handle is an error.
    unsafe { GetClientRect(window, &mut rect) }.map_err(|_| CoreError::TargetClosed)?;
    Ok((
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(result: Result<(u32, u32), CoreError>) -> String {
        match result {
            Err(CoreError::Hotsample(message)) => message,
            other => panic!("expected a hotsampling error, got {other:?}"),
        }
    }

    #[test]
    fn the_client_area_is_multiplied_by_the_factor() {
        assert_eq!(target_client_size((3440, 1440), 2).unwrap(), (6880, 2880));
        assert_eq!(target_client_size((3440, 1440), 3).unwrap(), (10320, 4320));
        assert_eq!(target_client_size((3440, 1440), 4).unwrap(), (13760, 5760));
        assert_eq!(target_client_size((400, 300), 2).unwrap(), (800, 600));
    }

    #[test]
    fn the_factor_is_lowered_to_fit_in_a_texture() {
        // ×4 and ×3 would be 30 720 and 23 040 px wide.
        assert_eq!(target_client_size((7680, 2160), 4).unwrap(), (15360, 4320));
        // The height counts too.
        assert_eq!(target_client_size((1080, 4096), 4).unwrap(), (4320, 16384));
        assert_eq!(target_client_size((1080, 4097), 4).unwrap(), (3240, 12291));
    }

    #[test]
    fn a_window_that_cannot_be_doubled_is_refused() {
        assert_eq!(
            message(target_client_size((9000, 2000), 2)),
            "a 9000x2000 window cannot be enlarged: images are limited to 16384 px per side"
        );
        assert_eq!(
            message(target_client_size((3440, 1440), 1)),
            "the factor must be at least 2 (got 1)"
        );
        assert_eq!(
            message(target_client_size((3440, 1440), 0)),
            "the factor must be at least 2 (got 0)"
        );
        assert_eq!(
            message(target_client_size((0, 1440), 2)),
            "the window has no client area (0x1440)"
        );
    }

    /// A `width × height` black image, with the pixels `lit` grey.
    fn image(width: u32, height: u32, lit: &[(u32, u32)]) -> BgraImage {
        let mut data = vec![0; (width * height * 4) as usize];
        for chunk in data.as_chunks_mut::<4>().0 {
            chunk[3] = 255;
        }
        for &(x, y) in lit {
            let at = ((y * width + x) * 4) as usize;
            data[at..at + 3].copy_from_slice(&[40, 40, 40]);
        }
        BgraImage {
            width,
            height,
            data,
        }
    }

    /// The pixels of the rectangle from `from` to `to`.
    fn area(from: (u32, u32), to: (u32, u32)) -> Vec<(u32, u32)> {
        (from.0..to.0)
            .flat_map(|x| (from.1..to.1).map(move |y| (x, y)))
            .collect()
    }

    #[test]
    fn a_game_that_did_not_follow_leaves_black_past_its_size() {
        // A 400×200 game in a window enlarged to 800×400: it drew its
        // corner only.
        let corner = area((0, 0), (400, 200));
        let past = ((400, 200), (800, 400));
        assert!(!drawn_in(&image(800, 400, &corner), past.0, past.1));
        // An overlay drawn at the new size, in the other corner, is not the
        // game following.
        let mut overlay = corner.clone();
        overlay.extend(area((760, 390), (800, 400)));
        assert!(!drawn_in(&image(800, 400, &overlay), past.0, past.1));
        // The game drawing there is, even mostly dark (2 % lit).
        let mut followed = corner.clone();
        followed.extend(
            area((400, 200), (800, 400))
                .into_iter()
                .filter(|(x, y)| (x + y) % 50 == 0),
        );
        assert!(drawn_in(&image(800, 400, &followed), past.0, past.1));
        // A rectangle past the image is cut to it, an empty one says yes.
        assert!(!drawn_in(
            &image(800, 400, &corner),
            (400, 200),
            (2000, 2000)
        ));
        assert!(drawn_in(&image(800, 400, &[]), (800, 200), (800, 400)));
    }

    #[test]
    fn the_borders_keep_their_size() {
        // A 400×300 client area, 8 px borders, a 31 px title bar.
        let window = RECT {
            left: 100,
            top: 50,
            right: 100 + 8 + 400 + 8,
            bottom: 50 + 31 + 300 + 8,
        };
        assert_eq!(outer_size(window, (400, 300), (800, 600)), (816, 639));
        assert_eq!(outer_size(window, (400, 300), (1600, 1200)), (1616, 1239));
        // No border: the window is its client area.
        let borderless = RECT {
            left: -1720,
            top: 0,
            right: 1720,
            bottom: 1440,
        };
        assert_eq!(
            outer_size(borderless, (3440, 1440), (6880, 2880)),
            (6880, 2880)
        );
    }
}
