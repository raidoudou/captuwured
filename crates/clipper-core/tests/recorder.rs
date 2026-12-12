//! Recorder tests: the whole pipeline on the real GPU and desktop. Run with
//! `-- --ignored --test-threads=1`.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use clipper_core::CoreError;
use clipper_core::capture::{CaptureTarget, list_monitors};
use clipper_core::recorder::Recorder;
use clipper_core::settings::VideoSettings;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
};

mod common;
use common::{create_test_window, ffprobe_json, pump_until, tmp};

/// Starts recording a new test window of `width`x`height` and waits until
/// something is buffered.
fn record_test_window(width: i32, height: i32) -> (windows::Win32::Foundation::HWND, Recorder) {
    let hwnd = create_test_window(width, height);
    let settings = VideoSettings::default_for(width as u32, height as u32);
    let rec = Recorder::start(CaptureTarget::Window(hwnd.0 as isize), settings).unwrap();
    assert!(
        pump_until(Duration::from_secs(3), || rec.status().buffered_us > 0),
        "nothing buffered: {:?}",
        rec.status()
    );
    (hwnd, rec)
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn saves_last_n_seconds_fast() {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let mut s = VideoSettings::default_for(primary.width, primary.height);
    s.buffer_seconds = 5;
    let rec = Recorder::start(CaptureTarget::Monitor(primary.index), s).unwrap();
    std::thread::sleep(Duration::from_secs(10));

    let status = rec.status();
    println!("status after 10 s: {status:?}");
    assert!(status.running, "{status:?}");
    assert_eq!(status.last_error, None);
    assert_eq!(
        (status.width, status.height),
        (primary.width & !1, primary.height & !1)
    );
    // The buffer holds 5 s, plus at most the GOP being evicted.
    assert!(
        (5_000_000..=6_100_000).contains(&status.buffered_us),
        "{status:?}"
    );
    assert!(status.buffered_bytes > 0);

    let dir = tmp("recorder-fast");
    let t = Instant::now();
    let info = rec.save_clip(&dir, "Test").unwrap();
    let elapsed = t.elapsed();
    println!("save_clip took {elapsed:?} for {} bytes", info.bytes);
    assert!(elapsed < Duration::from_secs(1), "save took {elapsed:?}");

    let name = info.path.file_name().unwrap().to_str().unwrap();
    // `Test AAAA-MM-JJ HH-MM-SS.mp4`
    assert!(
        name.starts_with("Test 20") && name.ends_with(".mp4"),
        "{name}"
    );
    assert_eq!(name.len(), "Test 2026-12-12 21-04-05.mp4".len(), "{name}");

    let p = ffprobe_json(&info.path);
    println!(
        "ffprobe: duration {} s, avg_fps {}, {}x{} {}",
        p.duration_s,
        p.streams[0].avg_fps,
        p.streams[0].width,
        p.streams[0].height,
        p.streams[0].codec_name
    );
    assert!((5.0..=6.2).contains(&p.duration_s), "{p:?}");
    assert!((59.0..=61.0).contains(&p.streams[0].avg_fps), "{p:?}");
    assert_eq!(p.streams[0].codec_name, "hevc");
    assert_eq!(
        (p.streams[0].width, p.streams[0].height),
        (status.width, status.height)
    );

    println!("status before stop: {:?}", rec.status());
    rec.stop().unwrap();
    // No `.part` file left behind.
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p != &info.path)
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn twenty_consecutive_saves_are_all_valid() {
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let mut s = VideoSettings::default_for(primary.width, primary.height);
    s.buffer_seconds = 2;
    let rec = Recorder::start(CaptureTarget::Monitor(primary.index), s).unwrap();
    std::thread::sleep(Duration::from_secs(3));

    let dir = tmp("recorder-twenty");
    let clips: Vec<_> = (0..20)
        .map(|i| {
            rec.save_clip(&dir, "Burst")
                .unwrap_or_else(|e| panic!("save {i}: {e}"))
        })
        .collect();
    // Still recording after the burst.
    let status = rec.status();
    assert!(status.running, "{status:?}");
    rec.stop().unwrap();

    let paths: HashSet<_> = clips.iter().map(|c| c.path.clone()).collect();
    assert_eq!(paths.len(), 20, "clips overwrote each other");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 20);
    for clip in &clips {
        let p = ffprobe_json(&clip.path);
        assert!(
            (2.0..=3.2).contains(&p.duration_s),
            "{}: {p:?}",
            clip.path.display()
        );
        assert_eq!(p.streams[0].width, primary.width & !1);
    }
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn window_resize_reinitializes_encoder() {
    // Review Focus: the resolution changes while recording.
    let (hwnd, rec) = record_test_window(800, 600);
    let status = rec.status();
    assert_eq!((status.width, status.height), (800, 600));

    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { SetWindowPos(hwnd, None, 0, 0, 1024, 768, SWP_NOMOVE | SWP_NOZORDER).unwrap() };
    pump_until(Duration::from_secs(1), || false);

    let status = rec.status();
    assert_eq!((status.width, status.height), (1024, 768), "{status:?}");
    assert!(status.running, "{status:?}");
    assert_eq!(status.last_error, None);

    let info = rec.save_clip(&tmp("recorder-resize"), "Resize").unwrap();
    let p = ffprobe_json(&info.path);
    assert_eq!((p.streams[0].width, p.streams[0].height), (1024, 768));
    // Only what was encoded since the resize: the buffer was cleared.
    assert!(p.duration_s < 1.5, "{p:?}");

    rec.stop().unwrap();
    // SAFETY: as above.
    unsafe { DestroyWindow(hwnd).unwrap() };
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn odd_window_size_is_cropped_to_even() {
    // The encoder only takes even sizes; a window can have any.
    let (hwnd, rec) = record_test_window(801, 601);
    let status = rec.status();
    assert_eq!((status.width, status.height), (800, 600), "{status:?}");
    assert!(status.running, "{status:?}");

    let info = rec.save_clip(&tmp("recorder-odd"), "Odd").unwrap();
    let p = ffprobe_json(&info.path);
    assert_eq!((p.streams[0].width, p.streams[0].height), (800, 600));

    rec.stop().unwrap();
    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { DestroyWindow(hwnd).unwrap() };
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn closed_window_stops_the_recorder_cleanly() {
    // Review Focus: the game quits.
    let (hwnd, rec) = record_test_window(800, 600);
    // SAFETY: `hwnd` is a live window owned by this thread.
    unsafe { DestroyWindow(hwnd).unwrap() };
    assert!(
        pump_until(Duration::from_secs(2), || !rec.status().running),
        "still running: {:?}",
        rec.status()
    );
    assert_eq!(rec.status().last_error.as_deref(), Some("target closed"));

    // What was recorded can still be saved.
    let info = rec.save_clip(&tmp("recorder-closed"), "Closed").unwrap();
    assert_eq!(ffprobe_json(&info.path).streams[0].width, 800);
    rec.stop().unwrap();
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn save_errors_are_clear_and_leave_nothing_behind() {
    // Review Focus: save right after start, missing output directory.
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let s = VideoSettings::default_for(primary.width, primary.height);
    let rec = Recorder::start(CaptureTarget::Monitor(primary.index), s).unwrap();

    // Nothing encoded yet, or a very short clip: never a panic.
    let dir = tmp("recorder-errors");
    match rec.save_clip(&dir, "Early") {
        Ok(info) => assert!(info.path.exists()),
        Err(e) => assert!(matches!(e, CoreError::NothingToSave), "{e:?}"),
    }

    std::thread::sleep(Duration::from_millis(500));
    let missing = dir.join("missing");
    let err = rec.save_clip(&missing, "Nowhere").unwrap_err();
    assert!(matches!(err, CoreError::Io(_)), "{err:?}");
    assert!(!missing.exists());
    assert!(rec.status().running);
    rec.stop().unwrap();

    let err = Recorder::start(
        CaptureTarget::Monitor(999),
        VideoSettings::default_for(64, 64),
    )
    .err()
    .expect("monitor 999 accepted");
    assert!(matches!(err, CoreError::Capture(_)), "{err:?}");
}
