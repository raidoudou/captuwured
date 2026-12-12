//! Display queries: DPI awareness, which monitor the cursor or a window is
//! on, HDR state. Monitors are named by their [`MonitorInfo::index`].

use std::ffi::c_void;
use std::sync::Once;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
use windows::Win32::Graphics::Gdi::{
    HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    GetThreadDpiAwarenessContext, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, IsWindow};
use windows::core::Interface;

use crate::capture::{MonitorInfo, enum_monitors};

/// What the user is told when a capture is taken from an HDR display.
pub const HDR_WARNING: &str = "HDR non pris en charge en V1";

static DPI_INIT: Once = Once::new();

/// Makes the process "Per-Monitor DPI Aware V2", so that window and cursor
/// coordinates are physical pixels on every monitor (what captures are
/// measured in). Call it before creating any window; later calls do
/// nothing. A failure is only logged: Windows refuses once the awareness is
/// set, by a manifest or by an earlier window.
pub fn init_dpi_awareness() {
    DPI_INIT.call_once(|| {
        // SAFETY: plain calls, no pointer involved.
        let result =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        if let Err(e) = result {
            // SAFETY: as above.
            let already = unsafe {
                AreDpiAwarenessContextsEqual(
                    GetThreadDpiAwarenessContext(),
                    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
                )
            }
            .as_bool();
            if !already {
                tracing::warn!(
                    "cannot make the process per-monitor DPI aware \
                     (sizes may be off on scaled displays): {e}"
                );
            }
        }
    });
}

/// Index of the monitor whose handle is `handle`.
fn index_of(handle: HMONITOR) -> Option<usize> {
    if handle.is_invalid() {
        return None;
    }
    enum_monitors()
        .into_iter()
        .find(|(h, _)| *h == handle)
        .map(|(_, info)| info.index)
}

/// The monitor the mouse cursor is on (the nearest one if it is on none).
/// `None` if the cursor position cannot be read (secure desktop, locked
/// session) or the display configuration is changing: see
/// [`monitor_or_primary`].
pub fn monitor_under_cursor() -> Option<usize> {
    let mut point = POINT::default();
    // SAFETY: `point` is a valid out pointer.
    unsafe { GetCursorPos(&mut point) }.ok()?;
    // SAFETY: no precondition.
    index_of(unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) })
}

/// `monitor`, or when there is none the primary monitor (index 0 if no
/// monitor is marked primary): a capture asked "under the cursor" always
/// has a monitor to capture.
pub fn monitor_or_primary(monitor: Option<usize>) -> usize {
    monitor.unwrap_or_else(|| primary_of(&crate::capture::list_monitors()))
}

fn primary_of(monitors: &[MonitorInfo]) -> usize {
    monitors.iter().find(|m| m.primary).map_or(0, |m| m.index)
}

/// The monitor most of the window `hwnd` is on (the nearest one if it is
/// off-screen or minimized). `None` if `hwnd` is not a window.
///
/// Only an index, for [`hdr_active`]; it says nothing of the monitor's
/// rectangle.
pub fn monitor_of_window(hwnd: isize) -> Option<usize> {
    let hwnd = HWND(hwnd as *mut c_void);
    // SAFETY: IsWindow accepts any value.
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return None;
    }
    // SAFETY: no precondition; a window destroyed meanwhile gives a null
    // handle.
    index_of(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) })
}

/// Whether Windows drives monitor `monitor` in HDR (its desktop is
/// composed in the HDR10 colour space). `None` if the monitor does not
/// exist or its DXGI output cannot be found.
///
/// Captures are SDR either way: with HDR on, show [`HDR_WARNING`].
pub fn hdr_active(monitor: usize) -> Option<bool> {
    let (handle, _) = enum_monitors()
        .into_iter()
        .find(|(_, info)| info.index == monitor)?;
    // SAFETY: plain DXGI calls on live interfaces; enumerations end with an
    // error (DXGI_ERROR_NOT_FOUND).
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let adapters = (0..).map_while(|i| factory.EnumAdapters1(i).ok());
        for adapter in adapters {
            let outputs = (0..).map_while(|i| adapter.EnumOutputs(i).ok());
            for output in outputs {
                // IDXGIOutput6 needs Windows 10 1803, like HDR itself.
                let Ok(desc) = output
                    .cast::<IDXGIOutput6>()
                    .and_then(|output| output.GetDesc1())
                else {
                    continue;
                };
                if desc.Monitor == handle {
                    return Some(desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(index: usize, primary: bool) -> MonitorInfo {
        MonitorInfo {
            index,
            name: format!(r"\\.\DISPLAY{}", index + 1),
            width: 1920,
            height: 1080,
            primary,
        }
    }

    #[test]
    fn without_a_monitor_under_the_cursor_the_primary_is_used() {
        let monitors = [monitor(0, false), monitor(1, true), monitor(2, false)];
        assert_eq!(primary_of(&monitors), 1);
        // No primary (display configuration changing), or no monitor at all.
        assert_eq!(primary_of(&[monitor(0, false), monitor(1, false)]), 0);
        assert_eq!(primary_of(&[]), 0);
        // A known monitor is kept as is.
        assert_eq!(monitor_or_primary(Some(2)), 2);
    }
}
