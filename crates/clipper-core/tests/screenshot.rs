//! Screenshot tests on the real GPU and desktop: recorder screenshot,
//! one-shot capture, display queries. Run with
//! `-- --ignored --test-threads=1`.

use std::time::{Duration, Instant};

use clipper_core::CoreError;
use clipper_core::capture::{CaptureTarget, list_monitors};
use clipper_core::display::{
    HDR_WARNING, hdr_active, init_dpi_awareness, monitor_of_window, monitor_or_primary,
    monitor_under_cursor,
};
use clipper_core::recorder::Recorder;
use clipper_core::screenshot::{BgraImage, FrameGrabber, capture_once};
use clipper_core::settings::{AudioSettings, VideoSettings};
use clipper_core::shot::{HotsampleRequest, ShotRequest, ShotSource, take_screenshot};

mod common;
use common::TestWindow;

/// Starts recording `window` (no audio).
fn record(window: &TestWindow) -> Recorder {
    let (width, height) = window.size();
    Recorder::start(
        CaptureTarget::Window(window.handle()),
        VideoSettings::default_for(width as u32, height as u32),
        AudioSettings::disabled(),
    )
    .unwrap()
}

/// Panics unless every pixel of `image` is white (255 ± 2 on each channel).
/// A partial frame fails: what was not copied is not white.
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

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn recorder_screenshot_reads_the_window() {
    init_dpi_awareness();
    let window = TestWindow::open(640, 360);
    let rec = record(&window);
    std::thread::sleep(Duration::from_secs(1));

    let dropped_before = rec.status().dropped_frames;
    let t = Instant::now();
    let image = rec.screenshot().unwrap();
    let elapsed = t.elapsed();
    let status = rec.status();
    println!(
        "screenshot() took {elapsed:?}; dropped frames {dropped_before} -> {}",
        status.dropped_frames
    );

    assert_eq!((image.width, image.height), (640, 360));
    assert_all_white(&image);
    // The readback must not stall the encoding.
    assert!(
        status.dropped_frames <= dropped_before + 1,
        "{} frames dropped during the screenshot",
        status.dropped_frames - dropped_before
    );
    assert!(status.running, "{status:?}");
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn full_screen_screenshot_does_not_stall_the_encoding() {
    init_dpi_awareness();
    // The largest readback there is: the whole primary monitor.
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let rec = Recorder::start(
        CaptureTarget::Monitor(primary.index),
        VideoSettings::default_for(primary.width, primary.height),
        AudioSettings::disabled(),
    )
    .unwrap();
    std::thread::sleep(Duration::from_secs(1));

    let dropped_before = rec.status().dropped_frames;
    for _ in 0..5 {
        let t = Instant::now();
        let image = rec.screenshot().unwrap();
        println!(
            "{}x{} screenshot() took {:?}",
            image.width,
            image.height,
            t.elapsed()
        );
        assert_eq!((image.width, image.height), (primary.width, primary.height));
        assert!(image.data.iter().any(|&c| c != 0), "all zero");
    }
    std::thread::sleep(Duration::from_millis(100));
    let status = rec.status();
    println!(
        "dropped frames {dropped_before} -> {}",
        status.dropped_frames
    );
    assert!(
        status.dropped_frames <= dropped_before + 1,
        "{} frames dropped during 5 screenshots",
        status.dropped_frames - dropped_before
    );
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn screenshot_before_the_first_frame_is_a_clear_error() {
    init_dpi_awareness();
    let window = TestWindow::open(640, 360);
    let rec = record(&window);

    let t = Instant::now();
    let result = rec.screenshot();
    let elapsed = t.elapsed();
    println!(
        "screenshot() right after start: {:?} in {elapsed:?}",
        result.as_ref().map(|i| (i.width, i.height))
    );
    match result {
        // The first frame was already there (or came within the wait).
        Ok(image) => {
            assert_eq!((image.width, image.height), (640, 360));
            assert_all_white(&image);
        }
        Err(CoreError::Screenshot(message)) => assert!(message.contains("no frame"), "{message}"),
        Err(e) => panic!("unexpected error: {e:?}"),
    }
    // At most 1 s of waiting for a frame, plus the readback.
    assert!(elapsed < Duration::from_millis(1_500), "took {elapsed:?}");
    assert!(rec.status().running);
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn recorder_screenshot_after_a_resize_is_never_partial() {
    init_dpi_awareness();
    let window = TestWindow::open(640, 360);
    let rec = record(&window);
    std::thread::sleep(Duration::from_millis(500));

    window.resize(800, 450);
    // Right after an enlargement the capture holds a frame of which only
    // the old region was copied: it must never come out as a screenshot.
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        // Like a game, the window keeps presenting: without a new image
        // Windows delivers no frame, so no whole one either.
        window.repaint();
        match rec.screenshot() {
            Ok(image) => {
                assert_all_white(&image);
                if (image.width, image.height) == (800, 450) {
                    break;
                }
                // The capture had not seen the resize yet: a whole image
                // of the old size.
                assert_eq!((image.width, image.height), (640, 360));
            }
            Err(CoreError::Screenshot(message)) => {
                assert!(message.contains("no complete frame"), "{message}");
            }
            Err(e) => panic!("unexpected error: {e:?}"),
        }
        assert!(
            Instant::now() < deadline,
            "no 800x450 screenshot within 3 s"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn screenshot_of_a_stopped_recorder_is_a_clear_error() {
    init_dpi_awareness();
    let window = TestWindow::open(640, 360);
    let rec = record(&window);
    std::thread::sleep(Duration::from_millis(300));
    window.close();
    let deadline = Instant::now() + Duration::from_secs(2);
    while rec.status().running {
        assert!(
            Instant::now() < deadline,
            "still running: {:?}",
            rec.status()
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    let t = Instant::now();
    let err = rec.screenshot().unwrap_err();
    assert!(
        t.elapsed() < Duration::from_millis(100),
        "{:?}",
        t.elapsed()
    );
    match err {
        CoreError::Screenshot(message) => assert_eq!(message, "recorder stopped"),
        e => panic!("unexpected error: {e:?}"),
    }
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn grabber_waits_for_a_whole_frame_of_the_new_size() {
    init_dpi_awareness();
    let window = TestWindow::open(640, 360);
    let grabber = FrameGrabber::start(CaptureTarget::Window(window.handle())).unwrap();
    let image = grabber.grab(Duration::from_secs(2), |_| true).unwrap();
    assert_eq!((image.width, image.height), (640, 360));
    assert_all_white(&image);

    window.resize(800, 450);
    // The frame that follows the enlargement is partial; the next whole one
    // comes when the window presents again (a game does all the time).
    let deadline = Instant::now() + Duration::from_secs(3);
    let image = loop {
        window.repaint();
        match grabber.grab(Duration::from_millis(100), |f| {
            (f.width, f.height) == (800, 450)
        }) {
            Ok(image) => break image,
            Err(CoreError::Screenshot(message)) => {
                assert_eq!(message, "no complete frame");
                assert!(Instant::now() < deadline, "no whole 800x450 frame in 3 s");
            }
            Err(e) => panic!("unexpected error: {e:?}"),
        }
    };
    assert_eq!((image.width, image.height), (800, 450));
    assert_all_white(&image);

    // A frame nobody accepts: a clear error once the time is up.
    let t = Instant::now();
    let err = grabber
        .grab(Duration::from_millis(200), |_| false)
        .unwrap_err();
    assert!(matches!(err, CoreError::Screenshot(_)), "{err:?}");
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "{:?}",
        t.elapsed()
    );

    // The window goes away: no wait until the timeout.
    window.close();
    let t = Instant::now();
    let result = grabber.grab(Duration::from_secs(5), |_| false);
    assert!(matches!(result, Err(CoreError::TargetClosed)), "{result:?}");
    assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn capture_once_of_each_monitor() {
    init_dpi_awareness();
    let monitors = list_monitors();
    assert!(!monitors.is_empty());
    for monitor in monitors {
        let t = Instant::now();
        let image = capture_once(CaptureTarget::Monitor(monitor.index)).unwrap();
        println!("{}: captured in {:?}", monitor.name, t.elapsed());
        assert_eq!(
            (image.width, image.height),
            (monitor.width, monitor.height),
            "{monitor:?}"
        );
        assert_eq!(
            image.data.len(),
            monitor.width as usize * monitor.height as usize * 4
        );
        // A desktop is not a uniform black image (an empty readback is).
        assert!(image.data.iter().any(|&c| c != 0), "{monitor:?}: all zero");
    }
    let err = capture_once(CaptureTarget::Monitor(999)).unwrap_err();
    assert!(matches!(err, CoreError::Capture(_)), "{err:?}");
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn take_screenshot_of_a_monitor_saves_a_png() {
    init_dpi_awareness();
    let monitor = list_monitors().into_iter().find(|m| m.index == 0).unwrap();
    // The HDR warning is the only one a monitor in HDR may add.
    let expected: Vec<String> = match hdr_active(0) {
        Some(true) => vec![HDR_WARNING.to_string()],
        _ => Vec::new(),
    };
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("Bureau");
    let mut request = ShotRequest {
        name: "Bureau".into(),
        dir: dir.clone(),
        source: ShotSource::Once(CaptureTarget::Monitor(0)),
        hotsample: None,
        monitor: Some(0),
        clipboard: false,
    };

    let mut warnings = Vec::new();
    let outcome = take_screenshot(&request, &mut |w| warnings.push(w)).unwrap();
    assert_eq!(warnings, expected);
    assert!(!outcome.hotsampled && !outcome.clipboard, "{outcome:?}");
    let info = &outcome.info;
    assert_eq!((info.width, info.height), (monitor.width, monitor.height));
    assert_eq!(info.path.parent(), Some(dir.as_path()));
    assert_eq!(info.path.extension().unwrap(), "png");
    let decoder = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(&info.path).unwrap(),
    ));
    let header = decoder.read_info().unwrap();
    assert_eq!(
        (header.info().width, header.info().height),
        (monitor.width, monitor.height)
    );
    assert_eq!(std::fs::metadata(&info.path).unwrap().len(), info.bytes);

    // Hotsampling a window that does not exist: a normal screenshot.
    request.hotsample = Some(HotsampleRequest {
        hwnd: 0x7fff_fff0,
        factor: 2,
        recorder: None,
    });
    let mut warnings = Vec::new();
    let outcome = take_screenshot(&request, &mut |w| warnings.push(w)).unwrap();
    assert!(!outcome.hotsampled);
    assert_eq!(warnings.len(), expected.len() + 1, "{warnings:?}");
    assert!(
        warnings[0].contains("taking a normal screenshot instead"),
        "{warnings:?}"
    );
    assert_ne!(outcome.info.path, info.path);
    assert!(outcome.info.path.exists());
}

#[test]
#[ignore = "needs desktop"]
fn display_queries_do_not_fail() {
    init_dpi_awareness();
    // Idempotent.
    init_dpi_awareness();
    let monitors = list_monitors();

    let under_cursor = monitor_under_cursor().expect("a monitor under the cursor");
    assert!(under_cursor < monitors.len());
    assert_eq!(monitor_or_primary(Some(under_cursor)), under_cursor);
    let primary = monitors.iter().find(|m| m.primary).unwrap().index;
    assert_eq!(monitor_or_primary(None), primary);

    // Every monitor has its DXGI output: a broken mapping would hide HDR.
    for monitor in &monitors {
        let hdr = hdr_active(monitor.index);
        println!("{}: HDR {hdr:?}", monitor.name);
        assert!(hdr.is_some(), "no DXGI output for {monitor:?}");
    }
    assert_eq!(hdr_active(999), None);

    // Created at (100, 100): on the primary monitor.
    let window = TestWindow::open(320, 200);
    assert_eq!(monitor_of_window(window.handle()), Some(primary));
    let handle = window.handle();
    window.close();
    assert_eq!(monitor_of_window(handle), None);
}
