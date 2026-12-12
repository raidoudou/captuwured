//! Capture session tests. They need a real desktop session: run with
//! `-- --ignored --test-threads=1`.

use std::time::{Duration, Instant};

use clipper_core::CoreError;
use clipper_core::capture::{CaptureSession, CaptureTarget, list_monitors};
use clipper_core::d3d;
use clipper_core::encode::VideoEncoder;
use clipper_core::encode::amf::AmfEncoder;
use clipper_core::settings::VideoSettings;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{GetStockObject, HBRUSH, WHITE_BRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    RegisterClassW, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, TranslateMessage, WINDOW_EX_STYLE,
    WNDCLASSW, WS_POPUP, WS_VISIBLE,
};
use windows::core::{IUnknown, Interface, w};

const FPS: u32 = 60;

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: forwards the arguments the system gave us.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Creates a visible borderless white window of `width`x`height`.
fn create_test_window(width: i32, height: i32) -> HWND {
    // SAFETY: plain Win32 calls with valid arguments; the class name and the
    // window procedure live for the whole process.
    unsafe {
        let instance = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: w!("ClipperCaptureTest"),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            ..Default::default()
        };
        // Fails harmlessly when a previous test already registered the class.
        let _ = RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("ClipperCaptureTest"),
            w!("clipper capture test"),
            WS_POPUP | WS_VISIBLE,
            100,
            100,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .unwrap()
    }
}

/// Pumps this thread's window messages until `done` returns true or
/// `timeout` elapses. Returns whether `done` became true.
fn pump_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        let mut msg = MSG::default();
        // SAFETY: `msg` is a valid out pointer.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if done() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "needs desktop"]
fn lists_monitors_with_one_primary_and_stable_indices() {
    let monitors = list_monitors();
    assert!(!monitors.is_empty());
    assert_eq!(monitors.iter().filter(|m| m.primary).count(), 1);
    for (i, m) in monitors.iter().enumerate() {
        assert_eq!(m.index, i);
        assert!(m.width > 0 && m.height > 0 && !m.name.is_empty(), "{m:?}");
    }
    assert_eq!(list_monitors(), monitors);
}

#[test]
#[ignore = "needs desktop"]
fn captures_primary_monitor_frames() {
    let (dev, _) = d3d::create_device().unwrap();
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let s = CaptureSession::start(CaptureTarget::Monitor(primary.index), &dev, FPS).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let f = s.latest().expect("no frame");
    assert_eq!((f.width, f.height), (primary.width, primary.height));
    assert_eq!(s.size(), (primary.width, primary.height));
    assert!(f.qpc_us > 0);
    assert!(!s.is_closed());
    assert!(s.error().is_none(), "{:?}", s.error());
    // Global constraint: no yellow border (this machine runs Windows 11).
    assert!(s.border_disabled());

    // The texture is a session-owned BGRA copy living on OUR device.
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: `desc` is a valid out pointer; plain COM calls.
    let owner = unsafe {
        f.texture.GetDesc(&mut desc);
        f.texture.GetDevice().unwrap()
    };
    assert_eq!(
        owner.cast::<IUnknown>().unwrap(),
        dev.cast::<IUnknown>().unwrap()
    );
    assert_eq!((desc.Width, desc.Height), (primary.width, primary.height));
    assert_eq!(desc.Format, DXGI_FORMAT_B8G8R8A8_UNORM);
    assert_eq!(desc.SampleDesc.Count, 1);
    s.stop();
}

#[test]
#[ignore = "needs desktop"]
fn captures_every_monitor() {
    let (dev, _) = d3d::create_device().unwrap();
    for m in list_monitors() {
        let s = CaptureSession::start(CaptureTarget::Monitor(m.index), &dev, FPS).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let f = s.latest().unwrap_or_else(|| panic!("no frame for {m:?}"));
        assert_eq!((f.width, f.height), (m.width, m.height), "{m:?}");
        s.stop();
    }
}

#[test]
#[ignore = "needs desktop"]
fn captured_frame_is_accepted_by_the_encoder() {
    // Same device, BGRA, right size: the frame goes straight into AMF.
    let (dev, _) = d3d::create_device().unwrap();
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let s = CaptureSession::start(CaptureTarget::Monitor(primary.index), &dev, FPS).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let f = s.latest().expect("no frame");
    let settings = VideoSettings::default_for(f.width, f.height);
    let mut enc = AmfEncoder::new(&dev, f.width, f.height, &settings).unwrap();
    let mut packets = enc.encode(&f.texture, 0).unwrap();
    packets.extend(enc.flush().unwrap());
    assert_eq!(packets.len(), 1);
    s.stop();
}

#[test]
#[ignore = "needs desktop"]
fn rejects_unknown_targets_and_zero_fps() {
    let (dev, _) = d3d::create_device().unwrap();
    let err = CaptureSession::start(CaptureTarget::Monitor(999), &dev, FPS)
        .err()
        .expect("monitor 999 accepted");
    assert!(matches!(err, CoreError::Capture(_)), "{err:?}");
    let err = CaptureSession::start(CaptureTarget::Monitor(0), &dev, 0)
        .err()
        .expect("0 fps accepted");
    assert!(matches!(err, CoreError::Capture(_)), "{err:?}");
    // Not a window (any more): the game already quit.
    let err = CaptureSession::start(CaptureTarget::Window(0x7FFF_FFF0), &dev, FPS)
        .err()
        .expect("bogus window accepted");
    assert!(matches!(err, CoreError::TargetClosed), "{err:?}");
}

#[test]
#[ignore = "needs desktop"]
fn window_resize_changes_frame_size() {
    // Review Focus: the window size changes while recording.
    let (dev, _) = d3d::create_device().unwrap();
    let hwnd = create_test_window(640, 480);
    let s = CaptureSession::start(CaptureTarget::Window(hwnd.0 as isize), &dev, FPS).unwrap();
    assert_eq!(s.size(), (640, 480));
    assert!(
        pump_until(Duration::from_secs(1), || s.latest().is_some()),
        "no frame"
    );
    let f = s.latest().unwrap();
    assert_eq!((f.width, f.height), (640, 480));

    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { SetWindowPos(hwnd, None, 0, 0, 800, 600, SWP_NOMOVE | SWP_NOZORDER).unwrap() };
    let resized = pump_until(Duration::from_secs(1), || {
        s.latest()
            .is_some_and(|f| (f.width, f.height) == (800, 600))
    });
    assert!(
        resized,
        "latest is {:?}",
        s.latest().map(|f| (f.width, f.height))
    );
    assert_eq!(s.size(), (800, 600));
    let f = s.latest().unwrap();
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: `desc` is a valid out pointer.
    unsafe { f.texture.GetDesc(&mut desc) };
    assert_eq!((desc.Width, desc.Height), (800, 600));
    assert!(!s.is_closed());
    assert!(s.error().is_none(), "{:?}", s.error());
    assert!(s.border_disabled());

    s.stop();
    // SAFETY: as above.
    unsafe { DestroyWindow(hwnd).unwrap() };
}

#[test]
#[ignore = "needs desktop"]
fn closed_window_reports_target_closed() {
    // Review Focus: the game quits.
    let (dev, _) = d3d::create_device().unwrap();
    let hwnd = create_test_window(640, 480);
    let s = CaptureSession::start(CaptureTarget::Window(hwnd.0 as isize), &dev, FPS).unwrap();
    assert!(
        pump_until(Duration::from_secs(1), || s.latest().is_some()),
        "no frame"
    );
    assert!(!s.is_closed());

    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { DestroyWindow(hwnd).unwrap() };
    assert!(
        pump_until(Duration::from_secs(1), || s.is_closed()),
        "is_closed() still false 1 s after DestroyWindow"
    );
    // The last frame stays readable and stopping does not panic.
    assert!(s.latest().is_some());
    // Releasing everything a while after the window died used to crash the
    // process (GraphicsCapture.dll unloaded under one of its threads).
    pump_until(Duration::from_millis(1500), || false);
    s.stop();
    drop(dev);
    std::thread::sleep(Duration::from_millis(300));
}
