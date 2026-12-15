//! Hotsampling tests on the real GPU and desktop. Run with
//! `-- --ignored --test-threads=1`.

use std::thread;
use std::time::{Duration, Instant};

use clipper_core::CoreError;
use clipper_core::capture::{CaptureTarget, list_monitors};
use clipper_core::display::init_dpi_awareness;
use clipper_core::hotsample::{hotsample_or_before, hotsample_screenshot};
use clipper_core::recorder::Recorder;
use clipper_core::screenshot::{BgraImage, capture_once};
use clipper_core::settings::{AudioSettings, VideoSettings};
use windows::Win32::UI::WindowsAndMessaging::{SW_MINIMIZE, ShowWindow};

mod common;
use common::{Presenter, TestWindow, ffprobe_json, pump_until, tmp};

/// Moves `window` astride the right edge of the primary monitor (200 px of
/// it stay on that monitor) and shows white images in it as a game would.
/// Returns its rectangle.
fn play_astride_the_screen_edge(
    window: &TestWindow,
) -> (Presenter, windows::Win32::Foundation::RECT) {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    window.move_to(primary.width as i32 - 200, 100);
    (Presenter::start(window), window.rect())
}

/// Panics unless every pixel of `image` is white (255 ± 2 on each channel).
/// A partial frame, or a part of the window that was not captured, fails.
fn assert_all_white(image: &BgraImage) {
    assert_eq!(
        image.data.len(),
        image.width as usize * image.height as usize * 4
    );
    if let Some(i) = image.data.iter().position(|&c| c < 253) {
        let pixel = i / 4;
        panic!(
            "pixel ({}, {}) of the {}x{} image is {:?} (BGRA), not white",
            pixel % image.width as usize,
            pixel / image.width as usize,
            image.width,
            image.height,
            &image.data[pixel * 4..pixel * 4 + 4]
        );
    }
}

fn hotsample_error(result: Result<BgraImage, CoreError>) -> String {
    match result {
        Err(CoreError::Hotsample(message)) => message,
        Err(e) => panic!("expected a hotsampling error, got {e:?}"),
        Ok(image) => panic!(
            "expected a hotsampling error, got a {}x{} image",
            image.width, image.height
        ),
    }
}

/// Starts recording `window` (no audio) and waits until something is
/// buffered.
fn record(window: &TestWindow) -> Recorder {
    let (width, height) = window.size();
    let rec = Recorder::start(
        CaptureTarget::Window(window.handle()),
        VideoSettings::default_for(width as u32, height as u32),
        AudioSettings::disabled(),
    )
    .unwrap();
    assert!(
        pump_until(Duration::from_secs(3), || rec.status().buffered_us > 0),
        "nothing buffered: {:?}",
        rec.status()
    );
    rec
}

#[test]
#[ignore = "needs desktop + GPU"]
fn hotsample_doubles_a_window_and_restores_it() {
    init_dpi_awareness();
    let window = TestWindow::open(400, 300);
    let (_presenter, rect) = play_astride_the_screen_edge(&window);

    let t = Instant::now();
    let image = hotsample_screenshot(window.handle(), 2, None).unwrap();
    println!("hotsample_screenshot took {:?}", t.elapsed());

    // The part beyond the screen edge is there too.
    assert_eq!((image.width, image.height), (800, 600));
    assert_all_white(&image);
    assert_eq!(window.rect(), rect);
    assert_eq!(window.size(), (400, 300));
}

#[test]
#[ignore = "needs desktop + GPU"]
fn hotsample_of_a_window_with_a_title_bar_keeps_its_borders() {
    init_dpi_awareness();
    let window = TestWindow::open_framed(400, 300);
    let (_presenter, rect) = play_astride_the_screen_edge(&window);
    // What is captured of such a window: its client area, its title bar
    // and its visible borders.
    let normal = capture_once(CaptureTarget::Window(window.handle())).unwrap();
    assert!(normal.width >= 400 && normal.height > 300);

    let image = hotsample_screenshot(window.handle(), 3, None).unwrap();

    // The client area is tripled, the rest keeps its size.
    assert_eq!(
        (image.width, image.height),
        (normal.width + 800, normal.height + 600)
    );
    assert_eq!(window.rect(), rect);
    assert_eq!(window.size(), (400, 300));
}

#[test]
#[ignore = "needs desktop + GPU"]
fn hotsample_keeps_the_recorder_buffer() {
    // Review Focus: hotsampling must not empty the replay buffer.
    init_dpi_awareness();
    let window = TestWindow::open(400, 300);
    let (_presenter, rect) = play_astride_the_screen_edge(&window);
    let rec = record(&window);
    thread::sleep(Duration::from_secs(3));
    let before = rec.status();
    assert!(before.buffered_us >= 2_900_000, "{before:?}");

    let image = hotsample_screenshot(window.handle(), 2, Some(&rec)).unwrap();

    assert_eq!((image.width, image.height), (800, 600));
    assert_all_white(&image);
    assert_eq!(window.rect(), rect);
    let after = rec.status();
    assert!(after.running && !after.frozen, "{after:?}");
    assert_eq!((after.width, after.height), (400, 300), "{after:?}");
    assert!(
        after.buffered_us >= before.buffered_us,
        "before {before:?}, after {after:?}"
    );
    // Live again, and still the same video stream.
    thread::sleep(Duration::from_millis(500));
    let later = rec.status();
    assert!(later.running, "{later:?}");
    assert_eq!((later.width, later.height), (400, 300), "{later:?}");
    assert!(
        later.buffered_us >= before.buffered_us + 400_000,
        "before {before:?}, later {later:?}"
    );
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs desktop + GPU"]
fn a_window_that_refuses_the_size_is_restored() {
    // Review Focus: a game that does not follow the size it is given.
    init_dpi_awareness();
    let window = TestWindow::open_capped(400, 300, (600, 450));
    let (_presenter, rect) = play_astride_the_screen_edge(&window);
    let rec = record(&window);
    thread::sleep(Duration::from_secs(1));
    let before = rec.status();

    let message = hotsample_error(hotsample_screenshot(window.handle(), 2, Some(&rec)));

    assert_eq!(
        message,
        "the game did not follow the window size (got 600x450)"
    );
    assert_eq!(window.rect(), rect);
    let after = rec.status();
    assert!(after.running && !after.frozen, "{after:?}");
    assert_eq!((after.width, after.height), (400, 300), "{after:?}");
    assert!(
        after.buffered_us >= before.buffered_us,
        "before {before:?}, after {after:?}"
    );
    thread::sleep(Duration::from_millis(500));
    let later = rec.status();
    assert_eq!((later.width, later.height), (400, 300), "{later:?}");
    assert!(
        later.buffered_us >= before.buffered_us + 400_000,
        "before {before:?}, later {later:?}"
    );
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs desktop + GPU"]
fn a_window_closed_during_hotsampling_is_a_clean_error() {
    // Review Focus: the game quits while its window is enlarged.
    init_dpi_awareness();
    let window = TestWindow::open(400, 300);
    let (presenter, _) = play_astride_the_screen_edge(&window);
    let rec = record(&window);
    thread::sleep(Duration::from_secs(2));
    let before = rec.status();
    assert!(before.buffered_us >= 1_900_000, "{before:?}");
    let hwnd = window.handle();
    // Closes the window as soon as it is enlarged.
    let closer = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        while window.size() != (800, 600) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        let enlarged = window.size() == (800, 600);
        // The game stops presenting, then its window goes.
        drop(presenter);
        window.close();
        enlarged
    });

    let t = Instant::now();
    let result = hotsample_screenshot(hwnd, 2, Some(&rec));
    let elapsed = t.elapsed();

    assert!(closer.join().unwrap(), "the window was never enlarged");
    let error = result.map(|image| (image.width, image.height)).unwrap_err();
    println!("closed during hotsampling: {error} (after {elapsed:?})");
    assert!(matches!(error, CoreError::TargetClosed), "{error:?}");
    assert!(elapsed < Duration::from_secs(2), "took {elapsed:?}");
    // The recorder stopped on the closed window, at its size, with its
    // buffer whole: the clip of the crash can still be saved.
    let after = rec.status();
    assert!(!after.frozen && !after.running, "{after:?}");
    assert_eq!(after.last_error.as_deref(), Some("target closed"));
    assert_eq!((after.width, after.height), (400, 300), "{after:?}");
    assert!(
        after.buffered_us >= before.buffered_us,
        "before {before:?}, after {after:?}"
    );
    let clip = rec.save_clip(&tmp("hotsample-closed"), "Closed").unwrap();
    let probe = ffprobe_json(&clip.path);
    assert_eq!(
        (probe.streams[0].width, probe.streams[0].height),
        (400, 300),
        "{probe:?}"
    );
    assert!(probe.duration_s >= 1.9, "{probe:?}");
}

#[test]
#[ignore = "needs desktop + GPU"]
fn a_recorder_that_cannot_be_frozen_is_not_hotsampled() {
    // Its buffer would be emptied by the change of size.
    init_dpi_awareness();
    let window = TestWindow::open(400, 300);
    let (_presenter, rect) = play_astride_the_screen_edge(&window);
    let rec = record(&window);
    // A guard that was never dropped: its freeze ended by itself, and
    // nothing freezes while it lives.
    rec.set_freeze_limit(Duration::from_millis(200));
    let leaked = rec.freeze();
    assert!(
        pump_until(Duration::from_secs(2), || !rec.status().frozen),
        "{:?}",
        rec.status()
    );
    let before = rec.status();

    let message = hotsample_error(hotsample_screenshot(window.handle(), 2, Some(&rec)));

    assert_eq!(message, "the recorder cannot be frozen");
    assert_eq!(window.rect(), rect);
    thread::sleep(Duration::from_millis(300));
    let after = rec.status();
    assert!(after.running, "{after:?}");
    assert_eq!((after.width, after.height), (400, 300), "{after:?}");
    assert!(
        after.buffered_us >= before.buffered_us,
        "before {before:?}, after {after:?}"
    );
    drop(leaked);
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs desktop + GPU"]
fn a_failed_hotsampling_gives_the_window_as_it_was() {
    // The normal screenshot to take instead: not a capture made after the
    // failure, which may show a game still changing size.
    init_dpi_awareness();
    let window = TestWindow::open(400, 300);
    let (_presenter, _) = play_astride_the_screen_edge(&window);
    let rec = record(&window);
    rec.set_freeze_limit(Duration::from_millis(200));
    let leaked = rec.freeze();
    assert!(pump_until(Duration::from_secs(2), || !rec.status().frozen));
    let normal = capture_once(CaptureTarget::Window(window.handle())).unwrap();

    let failure = hotsample_or_before(window.handle(), 2, Some(&rec)).unwrap_err();

    assert!(
        matches!(&failure.error, CoreError::Hotsample(m) if m == "the recorder cannot be frozen"),
        "{:?}",
        failure.error
    );
    let before = failure.before.expect("the window before the enlargement");
    assert_eq!((before.width, before.height), (normal.width, normal.height));
    assert_all_white(&before);
    drop(leaked);
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs desktop + GPU"]
fn a_minimized_window_is_refused() {
    init_dpi_awareness();
    let window = TestWindow::open(400, 300);
    // SAFETY: plain call; the window's thread answers it.
    let _ = unsafe { ShowWindow(window.hwnd(), SW_MINIMIZE) };

    let message = hotsample_error(hotsample_screenshot(window.handle(), 2, None));

    assert_eq!(message, "the window is minimized");
}
