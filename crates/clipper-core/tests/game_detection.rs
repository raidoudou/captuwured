//! Game detection on the real desktop and GPU: window facts, GPU activity
//! counters, the detector's poll. Run with
//! `-- --ignored --test-threads=1`.

use std::time::{Duration, Instant};

use clipper_core::capture::list_monitors;
use clipper_core::d3d::{bgra_texture, create_device};
use clipper_core::display::init_dpi_awareness;
use clipper_core::game::probe::{
    client_rect_on_screen, monitor_rect_of_window, pid_of_instance, window_facts,
};
use clipper_core::game::{
    Detector, GameLists, GpuUsage, Origin, Verdict, classify, foreground_facts, main_window_of,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_MENU, keybd_event,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

mod common;
use common::TestWindow;

/// Waits up to a second for `window` to be the foreground window.
fn is_in_front(window: &TestWindow) -> bool {
    let start = Instant::now();
    loop {
        // SAFETY: no precondition.
        if unsafe { GetForegroundWindow() } == window.hwnd() {
            return true;
        }
        if start.elapsed() > Duration::from_secs(1) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Brings `window` to the foreground. Windows refuses when the test was not
/// started by the foreground application; a key press from this process
/// lifts that lock, so Alt is tapped then.
fn bring_to_front(window: &TestWindow) {
    // SAFETY: plain calls on a live window.
    unsafe {
        let _ = SetForegroundWindow(window.hwnd());
        if is_in_front(window) {
            return;
        }
        keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        let _ = SetForegroundWindow(window.hwnd());
    }
    assert!(
        is_in_front(window),
        "Windows did not let the test window take the foreground"
    );
}

/// A borderless window that covers the primary monitor.
fn open_full_screen() -> TestWindow {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let window = TestWindow::open(primary.width as i32, primary.height as i32);
    // The primary monitor's top-left corner is the origin of the desktop.
    window.move_to(0, 0);
    window
}

#[test]
#[ignore = "needs desktop + GPU"]
fn a_borderless_window_covering_its_monitor_is_a_candidate() {
    init_dpi_awareness();
    let window = open_full_screen();
    bring_to_front(&window);

    let facts = foreground_facts().expect("foreground window");
    println!("{facts:?}");
    assert_eq!(facts.hwnd, window.handle());
    assert_eq!(facts.pid, std::process::id());
    assert!(facts.exe.to_lowercase().ends_with(".exe"), "{}", facts.exe);
    assert!(facts.covers_monitor);
    assert!(!facts.cloaked && !facts.minimized);
    assert!(facts.own_process);
    assert_eq!(window_facts(window.handle()), Some(facts.clone()));
    assert_eq!(
        client_rect_on_screen(window.handle()),
        monitor_rect_of_window(window.handle())
    );

    // As another process's window, with no list that names it.
    let lists = GameLists::new(&[], &[]);
    let foreign = clipper_core::game::WindowFacts {
        own_process: false,
        ..facts.clone()
    };
    assert_eq!(classify(&foreign, &lists, || Origin::Unknown), Verdict::NeedsGpuCheck);
    // Ours is never a game.
    assert_eq!(classify(&facts, &lists, || Origin::Unknown), Verdict::NotGame);

    // One pixel short of the monitor: an ordinary window.
    let (width, height) = window.size();
    window.resize(width, height - 1);
    let facts = window_facts(window.handle()).unwrap();
    assert!(!facts.covers_monitor);
    let foreign = clipper_core::game::WindowFacts {
        own_process: false,
        ..facts
    };
    assert_eq!(classify(&foreign, &lists, || Origin::Unknown), Verdict::NotGame);
}

#[test]
#[ignore = "needs desktop + GPU"]
fn the_main_window_follows_a_recreated_window() {
    init_dpi_awareness();
    let me = std::process::id();
    let first = open_full_screen();
    assert_eq!(main_window_of(me), Some(first.handle()));
    // A smaller window of the same process does not take its place.
    let small = TestWindow::open(320, 200);
    assert_eq!(main_window_of(me), Some(first.handle()));
    // The display mode changes: the game destroys its window and opens
    // another one.
    let old = first.handle();
    first.close();
    assert_eq!(window_facts(old), None);
    assert_eq!(main_window_of(me), Some(small.handle()));
    let second = open_full_screen();
    assert_eq!(main_window_of(me), Some(second.handle()));
    assert_ne!(second.handle(), old);
}

#[test]
#[ignore = "needs desktop + GPU"]
fn the_detector_never_takes_our_own_window_for_a_game() {
    init_dpi_awareness();
    let window = open_full_screen();
    bring_to_front(&window);

    let mut detector = Detector::new(GameLists::new(&[], &[]));
    assert_eq!(detector.last_probe(), None);
    for _ in 0..3 {
        assert_eq!(detector.poll(Instant::now()), []);
        std::thread::sleep(Duration::from_millis(300));
    }
    assert_eq!(detector.current(), None);
    let probe = detector.last_probe().expect("foreground window");
    println!("{probe:?}");
    assert_eq!(probe.facts.hwnd, window.handle());
    assert_eq!(probe.verdict, Verdict::NotGame);
    assert_eq!(probe.is_game, Some(false));
    // Not a candidate: the GPU counters were not read.
    assert_eq!(probe.gpu_3d_percent, None);
}

#[test]
#[ignore = "needs desktop + GPU"]
fn gpu_usage_sees_a_process_that_renders() {
    use windows::Win32::Graphics::Direct3D11::ID3D11RenderTargetView;

    let me = std::process::id();
    // Counters opened before our process has anything on the GPU, as the
    // detector's are before a game starts.
    let mut gpu = GpuUsage::new().unwrap();

    let (device, context) = create_device().unwrap();
    let texture = bgra_texture(&device, 3840, 2160).unwrap();
    let mut view: Option<ID3D11RenderTargetView> = None;
    // SAFETY: the out pointer is valid; the view targets a texture of the
    // same device.
    unsafe {
        device
            .CreateRenderTargetView(&texture, None, Some(&mut view))
            .unwrap();
    }
    let view = view.unwrap();
    let mut clears = 0u32;
    let mut render_for = |duration: Duration| {
        let start = Instant::now();
        while start.elapsed() < duration {
            let shade = (clears % 256) as f32 / 255.0;
            // SAFETY: plain calls on live interfaces.
            unsafe {
                context.ClearRenderTargetView(&view, &[shade, 0.5, 1.0 - shade, 1.0]);
                context.Flush();
            }
            clears += 1;
        }
    };

    // The first sample sets the starting point: our process must already
    // be on the GPU for the second one to measure it.
    render_for(Duration::from_millis(500));
    let first = gpu.sample();
    println!(
        "first sample: {} processes, ours {:?}",
        first.len(),
        first.get(&me)
    );
    render_for(Duration::from_secs(2));

    let second = gpu.sample();
    let ours = second.get(&me).copied();
    println!(
        "second sample after {clears} clears: {} processes, ours {ours:?}",
        second.len()
    );
    assert!(
        ours.is_some_and(|percent| percent > 0.0),
        "no 3D use seen for our process: {second:?}"
    );

    // Once idle, our use falls back (to nothing, or close to it).
    std::thread::sleep(Duration::from_secs(1));
    let idle = gpu.sample().get(&me).copied().unwrap_or(0.0);
    println!("idle sample: ours {idle}");
    assert!(idle < ours.unwrap(), "{idle} after {ours:?}");

    assert_eq!(pid_of_instance(&format!("pid_{me}_luid_0x0_0x1")), Some(me));
}
