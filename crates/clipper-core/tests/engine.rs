//! Session engine on the real GPU and desktop. Run with
//! `-- --ignored --test-threads=1`, with no game in the foreground.

use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use clipper_core::config::{ConfigPaths, load_config};
use clipper_core::engine::{Engine, EngineAction, EngineEvent, StopReason};

/// Waits up to `timeout` for the first event `accept` takes, printing the
/// others. Panics on an `Error` event or when the time is up.
fn wait_for(
    events: &Receiver<EngineEvent>,
    timeout: Duration,
    what: &str,
    mut accept: impl FnMut(&EngineEvent) -> bool,
) -> EngineEvent {
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match events.recv_timeout(left) {
            Ok(event) if accept(&event) => return event,
            Ok(EngineEvent::Error(e)) => panic!("error while waiting for {what}: {e}"),
            Ok(other) => println!("event: {other:?}"),
            Err(RecvTimeoutError::Timeout) => panic!("no {what} within {timeout:?}"),
            Err(RecvTimeoutError::Disconnected) => panic!("the engine stopped"),
        }
    }
}

/// `Bureau YYYY-MM-DD HH-MM-SS.<ext>`, possibly with ` (n)`.
fn assert_desktop_name(path: &Path, ext: &str) {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let stamp = name
        .strip_prefix("Bureau ")
        .and_then(|rest| rest.strip_suffix(&format!(".{ext}")))
        .unwrap_or_else(|| panic!("unexpected name {name}"));
    let date_time = &stamp[..19.min(stamp.len())];
    let shape: String = date_time
        .chars()
        .map(|c| if c.is_ascii_digit() { 'D' } else { c })
        .collect();
    assert_eq!(shape, "DDDD-DD-DD DD-DD-DD", "{name}");
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn engine_records_the_desktop_on_demand() {
    let temp = tempfile::tempdir().unwrap();
    let paths = ConfigPaths {
        dir: temp.path().join("config"),
    };
    let library = temp.path().join("library");
    std::fs::create_dir_all(&paths.dir).unwrap();
    std::fs::write(
        paths.config_file(),
        format!(
            "library_dir = '{}'\nfeedback_sound = false\n\n[hotkeys]\nclip = \"Ctrl+Alt+Shift+F20\"\nscreenshot = \"Ctrl+Alt+Shift+F21\"\ntoggle_buffer = \"Ctrl+Alt+Shift+F22\"\n",
            library.display()
        ),
    )
    .unwrap();
    let config = load_config(&paths).unwrap();
    let (engine, events) = Engine::start(config, paths).unwrap();

    engine.request(EngineAction::ToggleBuffer);
    let started = wait_for(&events, Duration::from_secs(5), "BufferStarted", |e| {
        matches!(e, EngineEvent::BufferStarted { .. })
    });
    println!("{started:?}");
    if let EngineEvent::BufferStarted {
        width,
        height,
        bitrate_bps,
        ..
    } = &started
    {
        assert!(*width > 0 && *height > 0);
        assert!(*bitrate_bps > 0);
    }

    std::thread::sleep(Duration::from_secs(3));
    engine.request(EngineAction::SaveClip);
    let clip = match wait_for(&events, Duration::from_secs(5), "ClipSaved", |e| {
        matches!(e, EngineEvent::ClipSaved { .. })
    }) {
        EngineEvent::ClipSaved { info, elapsed } => {
            println!("clip {} in {elapsed:?}", info.path.display());
            info
        }
        _ => unreachable!(),
    };
    let desktop_dir = library.join("Bureau");
    assert_eq!(clip.path.parent().unwrap(), desktop_dir);
    assert_desktop_name(&clip.path, "mp4");
    assert!(clip.path.is_file());
    assert!(clip.duration_us >= 2_000_000, "{clip:?}");

    engine.request(EngineAction::Screenshot);
    let shot = match wait_for(&events, Duration::from_secs(5), "ScreenshotSaved", |e| {
        matches!(e, EngineEvent::ScreenshotSaved { .. })
    }) {
        EngineEvent::ScreenshotSaved {
            info,
            clipboard,
            hotsampled,
            elapsed,
        } => {
            println!("screenshot {} in {elapsed:?}", info.path.display());
            assert!(!clipboard);
            assert!(!hotsampled);
            info
        }
        _ => unreachable!(),
    };
    assert_eq!(shot.path.parent().unwrap(), desktop_dir);
    assert_desktop_name(&shot.path, "png");
    assert!(shot.path.is_file());

    engine.request(EngineAction::ToggleBuffer);
    wait_for(&events, Duration::from_secs(5), "BufferStopped", |e| {
        *e == EngineEvent::BufferStopped {
            reason: StopReason::Toggled,
        }
    });

    let t = Instant::now();
    engine.stop();
    let elapsed = t.elapsed();
    assert!(elapsed < Duration::from_secs(2), "stop took {elapsed:?}");
}
