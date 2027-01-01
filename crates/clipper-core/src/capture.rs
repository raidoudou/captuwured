//! Screen / window capture through Windows.Graphics.Capture (no injection).
//!
//! WGC only delivers a frame when the content changes. The session keeps the
//! **latest** frame, as a GPU→GPU copy into a texture it owns on the caller's
//! D3D11 device (the encoder's); the fixed frame rate is the recorder's job.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use windows::Foundation::Metadata::ApiInformation;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureAccess, GraphicsCaptureAccessKind,
    GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, MONITORINFOF_PRIMARY};
use windows::core::{BOOL, HSTRING, IInspectable, Interface, PCWSTR, w};

use crate::CoreError;

/// Frames WGC may hold at once (the one being copied and the next).
const POOL_BUFFERS: i32 = 2;
const PIXEL_FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

/// What to capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureTarget {
    /// A monitor, by [`MonitorInfo::index`].
    Monitor(usize),
    /// A top-level window, by `HWND`.
    Window(isize),
}

/// A connected monitor, as listed by [`list_monitors`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorInfo {
    /// Position in [`list_monitors`]; what [`CaptureTarget::Monitor`] takes.
    pub index: usize,
    /// GDI device name, e.g. `\\.\DISPLAY1`.
    pub name: String,
    /// Width in physical pixels.
    pub width: u32,
    /// Height in physical pixels.
    pub height: u32,
    pub primary: bool,
}

/// The latest captured frame: a BGRA texture owned by the session, on the
/// device given to [`CaptureSession::start`].
///
/// The session writes its two textures in turn, so this one is overwritten
/// by the second frame that follows it: copy it (the encoder does) soon
/// after [`CaptureSession::latest`] rather than keeping it.
#[derive(Debug, Clone)]
pub struct CapturedFrame {
    pub texture: ID3D11Texture2D,
    pub width: u32,
    pub height: u32,
    /// Capture time of the frame on the QPC clock, in microseconds.
    pub qpc_us: i64,
    /// Whether the texture holds the whole content. `false` for the frame
    /// that follows an enlargement of the target: Windows still delivered
    /// it in a texture of the previous size, so only that part was copied
    /// and the rest of the texture is undefined.
    pub complete: bool,
}

fn capture_err(what: &str, e: windows::core::Error) -> CoreError {
    CoreError::Capture(format!("{what}: {e}"))
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: `data` is the `&mut Vec` passed by `enum_monitors`, alive and
    // not otherwise accessed for the whole (synchronous) enumeration.
    let monitors = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    monitors.push(monitor);
    true.into()
}

/// Lists the monitors with their handle, ordered by device name
/// (`\\.\DISPLAY1`, `\\.\DISPLAY2`, …) so that indices are stable.
pub(crate) fn enum_monitors() -> Vec<(HMONITOR, MonitorInfo)> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only runs during this call and `handles` outlives it.
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM(&raw mut handles as isize),
        )
    };

    let mut monitors: Vec<(HMONITOR, MonitorInfo)> = handles
        .into_iter()
        .filter_map(|handle| {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            // SAFETY: `info` is a MONITORINFOEXW whose cbSize says so.
            unsafe { GetMonitorInfoW(handle, (&raw mut info).cast()) }
                .ok()
                .ok()?;
            let name_len = info.szDevice.iter().position(|&c| c == 0)?;
            let name = String::from_utf16_lossy(&info.szDevice[..name_len]);

            // The display mode gives physical pixels whatever the DPI
            // awareness of the process (the monitor rectangle does not).
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            // SAFETY: `szDevice` is NUL-terminated (checked above) and
            // `mode` is a valid DEVMODEW with dmSize set.
            let has_mode = unsafe {
                EnumDisplaySettingsW(
                    PCWSTR(info.szDevice.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut mode,
                )
            }
            .as_bool();
            let rect = info.monitorInfo.rcMonitor;
            let (width, height) = if has_mode {
                (mode.dmPelsWidth, mode.dmPelsHeight)
            } else {
                (
                    (rect.right - rect.left).max(0) as u32,
                    (rect.bottom - rect.top).max(0) as u32,
                )
            };
            let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
            Some((
                handle,
                MonitorInfo {
                    index: 0,
                    name,
                    width,
                    height,
                    primary,
                },
            ))
        })
        .collect();
    // Shorter names first so that DISPLAY2 comes before DISPLAY10.
    monitors.sort_by(|(_, a), (_, b)| (a.name.len(), &a.name).cmp(&(b.name.len(), &b.name)));
    for (index, (_, info)) in monitors.iter_mut().enumerate() {
        info.index = index;
    }
    monitors
}

/// Lists the connected monitors. The order is stable as long as the display
/// configuration does not change.
pub fn list_monitors() -> Vec<MonitorInfo> {
    enum_monitors().into_iter().map(|(_, info)| info).collect()
}

/// Remembers the first failure of the frame callback: WinRT discards what
/// an event handler returns, so the session keeps it for [`CaptureSession::error`].
#[derive(Default)]
struct ErrorSlot(Mutex<Option<String>>);

impl ErrorSlot {
    /// Keeps `message` if it is the first one, and logs it.
    fn record(&self, message: String) {
        let mut first = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if first.is_none() {
            tracing::warn!("capture stopped updating: {message}");
            *first = Some(message);
        }
    }

    fn get(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

struct State {
    /// The two "latest" textures, written in turn; both `size`.
    buffers: Option<[ID3D11Texture2D; 2]>,
    /// Index in `buffers` of the latest frame.
    front: Option<usize>,
    /// Whether the latest frame was copied whole (see
    /// [`CapturedFrame::complete`]).
    complete: bool,
    /// Content size of the target (size of `buffers` once they exist).
    size: (u32, u32),
    /// Size of the textures of the WGC frame pool.
    pool_size: (u32, u32),
    qpc_us: i64,
}

/// What the WGC callbacks share with the session.
struct Shared {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt_device: IDirect3DDevice,
    closed: AtomicBool,
    error: ErrorSlot,
    state: Mutex<State>,
}

// SAFETY: `ID3D11Device` is free-threaded; the immediate context is only
// used with D3D11 multithread protection on (`start` enables it), which
// serializes every call; `IDirect3DDevice` is an agile wrapper around the
// same device; the textures are only reached through the mutex.
unsafe impl Send for Shared {}
// SAFETY: as above.
unsafe impl Sync for Shared {}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn new_buffer(&self, (width, height): (u32, u32)) -> windows::core::Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: `desc` and the out pointer are valid for the call.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }?;
        texture.ok_or_else(windows::core::Error::empty)
    }

    /// Copies the frame WGC just delivered into the back buffer and makes it
    /// the latest. Runs on a WGC worker thread.
    fn on_frame(&self, pool: &Direct3D11CaptureFramePool) -> windows::core::Result<()> {
        let Some(frame) = none_if_null(pool.TryGetNextFrame())? else {
            return Ok(()); // no frame available: nothing to do
        };
        let content = frame.ContentSize()?;
        if content.Width <= 0 || content.Height <= 0 {
            return Ok(()); // nothing to show (e.g. minimized window)
        }
        let size = (content.Width as u32, content.Height as u32);
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: plain COM call; a capture surface is a D3D11 texture.
        let source: ID3D11Texture2D = unsafe { access.GetInterface() }?;
        let mut source_desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `source_desc` is a valid out pointer.
        unsafe { source.GetDesc(&mut source_desc) };

        let mut state = self.state();
        if state.buffers.is_none() || state.size != size {
            // First frame, or the target was resized: the frames handed out
            // from now on have the new size.
            // Allocate first: if this fails, the last good frame stays.
            let buffers = [self.new_buffer(size)?, self.new_buffer(size)?];
            state.front = None;
            state.buffers = Some(buffers);
            state.size = size;
        }
        let back = match state.front {
            Some(0) => 1,
            _ => 0,
        };
        if let Some(buffers) = &state.buffers {
            // Until the pool is recreated (below), its textures still have
            // the previous size: copy the part both have.
            let region = D3D11_BOX {
                left: 0,
                top: 0,
                front: 0,
                right: size.0.min(source_desc.Width),
                bottom: size.1.min(source_desc.Height),
                back: 1,
            };
            // SAFETY: both textures are live BGRA textures of `device`, the
            // box lies inside both, and the context is multithread-protected.
            unsafe {
                self.context.CopySubresourceRegion(
                    &buffers[back],
                    0,
                    0,
                    0,
                    0,
                    &source,
                    0,
                    Some(&region),
                );
            }
        }
        state.front = Some(back);
        // A larger pool texture (target shrunk) still holds the whole
        // content in its top-left corner; a smaller one does not.
        state.complete = source_desc.Width >= size.0 && source_desc.Height >= size.1;
        // SystemRelativeTime is the QPC time of the frame, in 100 ns ticks.
        state.qpc_us = frame.SystemRelativeTime()?.ticks() / 10;

        if state.pool_size != size {
            pool.Recreate(&self.winrt_device, PIXEL_FORMAT, POOL_BUFFERS, content)?;
            state.pool_size = size;
        }
        Ok(())
    }
}

/// Turns the "null object" result of a WinRT call into `None`.
///
/// windows-rs reports a null object returned with `S_OK` as an error whose
/// code is `S_OK`. `TryGetNextFrame` does that when no frame is available,
/// which is not a failure.
fn none_if_null<T>(result: windows::core::Result<T>) -> windows::core::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.code().is_ok() => Ok(None),
        Err(e) => Err(e),
    }
}

/// Keeps `GraphicsCapture.dll` loaded until the process exits.
///
/// Once a captured window has been destroyed, releasing the session and
/// then the D3D11 device lets Windows unload that DLL while one of its own
/// threads is still starting: access violation in the unloaded code
/// (observed on Windows 11 build 26300).
fn pin_capture_dll() {
    let mut module = HMODULE::default();
    // SAFETY: valid NUL-terminated name and out pointer. Failure (DLL not
    // loaded under that name) only loses the protection.
    let _ = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_PIN,
            w!("GraphicsCapture.dll"),
            &mut module,
        )
    };
}

/// Whether this Windows version has `GraphicsCaptureSession.<property>`.
fn session_has(property: &str) -> bool {
    ApiInformation::IsPropertyPresent(
        &HSTRING::from("Windows.Graphics.Capture.GraphicsCaptureSession"),
        &HSTRING::from(property),
    )
    .unwrap_or(false)
}

/// Turns the yellow capture border off. Returns whether it is off.
fn disable_border(session: &GraphicsCaptureSession) -> bool {
    if !session_has("IsBorderRequired") {
        tracing::warn!("this Windows version cannot hide the capture border");
        return false;
    }
    let mut result = session.SetIsBorderRequired(false);
    if result.is_err() {
        // Windows may want the borderless capability to be requested first.
        let access =
            GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
                .and_then(|request| request.join());
        match access {
            Ok(status) => tracing::warn!("borderless capture access: {status:?}"),
            Err(e) => tracing::warn!("borderless capture access request failed: {e}"),
        }
        result = session.SetIsBorderRequired(false);
    }
    match result.and_then(|()| session.IsBorderRequired()) {
        Ok(required) if !required => true,
        Ok(_) => {
            tracing::warn!("the capture border stays visible: Windows kept it required");
            false
        }
        Err(e) => {
            tracing::warn!("the capture border stays visible: {e}");
            false
        }
    }
}

/// The shortest time between two updates, for a reader at `fps`.
///
/// Half its period and not the whole: a picture that comes a little before
/// the interval is over is dropped, and the next one is a refresh of the
/// screen later. With the whole period, a game filmed at 60 fps gave about 50
/// different pictures per second, the others being there twice.
fn update_interval(fps: u32) -> TimeSpan {
    TimeSpan::from_micros(1_000_000 / (2 * i64::from(fps)))
}

/// The captured object, as a raw handle value (`HMONITOR` / `HWND`).
#[derive(Clone, Copy)]
enum TargetHandle {
    Monitor(isize),
    Window(isize),
}

/// A running capture of one monitor or window.
pub struct CaptureSession {
    target: TargetHandle,
    border_disabled: bool,
    shared: Arc<Shared>,
    item: GraphicsCaptureItem,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    frame_token: i64,
    closed_token: i64,
}

impl CaptureSession {
    /// Starts capturing `target` into textures of `device`, for a reader that
    /// takes [`latest`](Self::latest) `fps` times per second: Windows updates
    /// it at most twice as often, whatever the rate of the screen.
    ///
    /// The cursor is drawn for a monitor and left out for a window (the game
    /// draws its own). The yellow capture border is disabled.
    pub fn start(
        target: CaptureTarget,
        device: &ID3D11Device,
        fps: u32,
    ) -> Result<Self, CoreError> {
        let cursor = matches!(target, CaptureTarget::Monitor(_));
        Self::start_with_cursor(target, device, fps, cursor)
    }

    /// [`start`](Self::start), with the cursor drawn in the frames or not
    /// as `cursor` says, whatever the target.
    pub fn start_with_cursor(
        target: CaptureTarget,
        device: &ID3D11Device,
        fps: u32,
        cursor: bool,
    ) -> Result<Self, CoreError> {
        if fps == 0 {
            return Err(CoreError::Capture("fps must be greater than 0".into()));
        }
        // The free-threaded frame pool needs no DispatcherQueue, only the MTA.
        crate::init_com();
        let interop: IGraphicsCaptureItemInterop =
            windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                .map_err(|e| capture_err("GraphicsCaptureItem factory", e))?;
        pin_capture_dll();
        let (item, target): (GraphicsCaptureItem, _) = match target {
            CaptureTarget::Monitor(index) => {
                let (handle, _) = enum_monitors()
                    .into_iter()
                    .find(|(_, m)| m.index == index)
                    .ok_or_else(|| CoreError::Capture(format!("no monitor with index {index}")))?;
                // SAFETY: plain COM call; an invalid handle is an error.
                let item = unsafe { interop.CreateForMonitor(handle) }
                    .map_err(|e| capture_err("CreateForMonitor", e))?;
                (item, TargetHandle::Monitor(handle.0 as isize))
            }
            CaptureTarget::Window(handle) => {
                let hwnd = HWND(handle as *mut c_void);
                // SAFETY: IsWindow accepts any value.
                if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
                    return Err(CoreError::TargetClosed);
                }
                // SAFETY: plain COM call; an invalid handle is an error.
                let item = unsafe { interop.CreateForWindow(hwnd) }
                    .map_err(|e| capture_err("CreateForWindow", e))?;
                (item, TargetHandle::Window(handle))
            }
        };

        // SAFETY: plain COM calls on live interfaces.
        let context = unsafe { device.GetImmediateContext() }
            .map_err(|e| capture_err("GetImmediateContext", e))?;
        // The WGC thread and the encoder share the immediate context.
        let multithread: ID3D11Multithread = context
            .cast()
            .map_err(|e| capture_err("ID3D11Multithread", e))?;
        // SAFETY: as above.
        let _was_protected = unsafe { multithread.SetMultithreadProtected(true) };
        let dxgi_device: IDXGIDevice = device.cast().map_err(|e| capture_err("IDXGIDevice", e))?;
        // SAFETY: `dxgi_device` is a live DXGI device.
        let winrt_device: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device) }
                .and_then(|inspectable| inspectable.cast())
                .map_err(|e| capture_err("CreateDirect3D11DeviceFromDXGIDevice", e))?;

        let item_size = item
            .Size()
            .map_err(|e| capture_err("GraphicsCaptureItem::Size", e))?;
        let pool_size = SizeInt32 {
            Width: item_size.Width.max(1),
            Height: item_size.Height.max(1),
        };
        let size = (pool_size.Width as u32, pool_size.Height as u32);
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt_device,
            PIXEL_FORMAT,
            POOL_BUFFERS,
            pool_size,
        )
        .map_err(|e| capture_err("CreateFreeThreaded", e))?;
        let session = pool
            .CreateCaptureSession(&item)
            .map_err(|e| capture_err("CreateCaptureSession", e))?;
        session
            .SetIsCursorCaptureEnabled(cursor)
            .map_err(|e| capture_err("IsCursorCaptureEnabled", e))?;
        let border_disabled = disable_border(&session);
        if session_has("MinUpdateInterval") {
            if let Err(e) = session.SetMinUpdateInterval(update_interval(fps)) {
                tracing::warn!("cannot limit the capture rate to {fps} fps: {e}");
            }
        } else {
            tracing::warn!("this Windows version cannot limit the capture rate");
        }

        let shared = Arc::new(Shared {
            device: device.clone(),
            context,
            winrt_device,
            closed: AtomicBool::new(false),
            error: ErrorSlot::default(),
            state: Mutex::new(State {
                buffers: None,
                front: None,
                complete: false,
                size,
                pool_size: size,
                qpc_us: 0,
            }),
        });

        let closed_token = {
            let shared = Arc::clone(&shared);
            item.Closed(
                &TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
                    shared.closed.store(true, Ordering::SeqCst);
                    Ok(())
                }),
            )
            .map_err(|e| capture_err("GraphicsCaptureItem::Closed", e))?
        };
        let frame_token = {
            let shared = Arc::clone(&shared);
            pool.FrameArrived(
                &TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
                    move |pool, _| {
                        // WinRT drops the handler's result: keep the error.
                        if let Err(e) = pool.ok().and_then(|pool| shared.on_frame(pool)) {
                            shared.error.record(format!("frame callback: {e}"));
                        }
                        Ok(())
                    },
                ),
            )
            .map_err(|e| capture_err("FrameArrived", e))?
        };
        let this = Self {
            target,
            border_disabled,
            shared,
            item,
            pool,
            session,
            frame_token,
            closed_token,
        };
        // On failure, dropping `this` unregisters the handlers.
        this.session
            .StartCapture()
            .map_err(|e| capture_err("StartCapture", e))?;
        Ok(this)
    }

    /// The most recent frame, or `None` before the first one arrives.
    pub fn latest(&self) -> Option<CapturedFrame> {
        let state = self.shared.state();
        let texture = state.buffers.as_ref()?[state.front?].clone();
        Some(CapturedFrame {
            texture,
            width: state.size.0,
            height: state.size.1,
            qpc_us: state.qpc_us,
            complete: state.complete,
        })
    }

    /// Current size of the captured content; it changes when the window is
    /// resized. Frames from [`Self::latest`] have this size.
    pub fn size(&self) -> (u32, u32) {
        self.shared.state().size
    }

    /// Whether the target went away (window closed, monitor unplugged). The
    /// session delivers no new frame after that.
    pub fn is_closed(&self) -> bool {
        // The `Closed` event was never observed in tests (threads without
        // a DispatcherQueue), so it cannot be relied on alone: also ask the
        // system whether the target still exists.
        self.shared.closed.load(Ordering::SeqCst) || !self.target_exists()
    }

    /// The error that stopped the session from updating [`Self::latest`]
    /// (device removed, allocation failure on resize, …), if any. Only the
    /// first one is kept; the session should then be restarted.
    pub fn error(&self) -> Option<CoreError> {
        self.shared.error.get().map(CoreError::Capture)
    }

    /// Whether the yellow capture border could be turned off. `false` on
    /// Windows 10 (no such setting) or when Windows refused.
    pub fn border_disabled(&self) -> bool {
        self.border_disabled
    }

    fn target_exists(&self) -> bool {
        match self.target {
            TargetHandle::Monitor(handle) => {
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                // SAFETY: `info` is a valid MONITORINFO; a stale handle is
                // an error, not undefined behaviour.
                unsafe { GetMonitorInfoW(HMONITOR(handle as *mut c_void), &mut info) }.as_bool()
            }
            // SAFETY: IsWindow accepts any value.
            TargetHandle::Window(handle) => {
                unsafe { IsWindow(Some(HWND(handle as *mut c_void))) }.as_bool()
            }
        }
    }

    /// Stops the capture and releases the WGC resources.
    pub fn stop(self) {}
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        // Nothing useful can be done if closing fails.
        let _ = self.pool.RemoveFrameArrived(self.frame_token);
        let _ = self.item.RemoveClosed(self.closed_token);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_slot_keeps_the_first_error() {
        let slot = ErrorSlot::default();
        assert_eq!(slot.get(), None);
        slot.record("device removed".into());
        slot.record("later failure".into());
        assert_eq!(slot.get().as_deref(), Some("device removed"));
    }

    #[test]
    fn updates_come_twice_as_often_as_they_are_read() {
        // In units of 100 ns.
        assert_eq!(update_interval(60).duration, 83_330);
        assert_eq!(update_interval(90).duration, 55_550);
    }

    #[test]
    fn null_frame_is_not_an_error() {
        // What windows-rs returns for a null object with S_OK.
        let null: windows::core::Result<u32> = Err(windows::core::Error::empty());
        assert_eq!(none_if_null(null), Ok(None));
        assert_eq!(none_if_null(Ok(7)), Ok(Some(7)));
        let failure =
            windows::core::Error::from_hresult(windows::core::HRESULT(0x887A0005_u32 as i32));
        assert_eq!(none_if_null::<u32>(Err(failure.clone())), Err(failure));
    }
}
