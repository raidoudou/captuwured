//! Session engine on the real GPU and desktop. Run with
//! `-- --ignored --test-threads=1`, with no game in the foreground.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use clipper_core::audio::devices::{AudioFlow, default_device};
use clipper_core::config::{Config, ConfigPaths, load_config};
use clipper_core::engine::{
    CLIP_SAVING, EVENT_QUEUE, Engine, EngineAction, EngineEvent, HOTKEYS_BACK, NO_BUFFER,
    SETTINGS_PENDING, StopReason,
};
use clipper_core::hotkey::Hotkey;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey,
};

/// The hotkeys of the tests: unlikely to be used by anything else.
const CLIP: &str = "Ctrl+Alt+Shift+F20";
const SCREENSHOT: &str = "Ctrl+Alt+Shift+F21";
const TOGGLE: &str = "Ctrl+Alt+Shift+F22";
const HOTSAMPLE: &str = "Ctrl+Alt+Shift+F23";

/// Settings in `temp` (silent, the test hotkeys), as read by `load_config`,
/// with their paths and the library folder.
fn test_config(temp: &Path) -> (Config, ConfigPaths, PathBuf) {
    let paths = ConfigPaths {
        dir: temp.join("config"),
    };
    let library = temp.join("library");
    std::fs::create_dir_all(&paths.dir).unwrap();
    std::fs::write(
        paths.config_file(),
        format!(
            "library_dir = '{}'\nfeedback_sound = false\n\n[hotkeys]\nclip = \"{CLIP}\"\nscreenshot = \"{SCREENSHOT}\"\ntoggle_buffer = \"{TOGGLE}\"\nhotsample_x2 = \"{HOTSAMPLE}\"\nhotsample_x3 = \"\"\nhotsample_x4 = \"\"\n",
            library.display()
        ),
    )
    .unwrap();
    let config = load_config(&paths).unwrap();
    (config, paths, library)
}

/// Registers `combination` for this thread: `false` when someone (the
/// engine) holds it. Released by [`release`].
fn hold(id: i32, combination: &str) -> bool {
    let hotkey = Hotkey::parse(combination).unwrap();
    // SAFETY: no window: bound to this thread, which releases it.
    unsafe { RegisterHotKey(None, id, HOT_KEY_MODIFIERS(hotkey.modifiers), hotkey.vk) }.is_ok()
}

fn release(id: i32) {
    // SAFETY: registered by this thread.
    unsafe { UnregisterHotKey(None, id) }.unwrap();
}

/// Whether `combination` is free: this thread can register it (and
/// releases it at once).
fn is_free(combination: &str) -> bool {
    let free = hold(900, combination);
    if free {
        release(900);
    }
    free
}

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

/// `Desktop YYYY-MM-DD HH-MM-SS.<ext>`, possibly with ` (n)`.
fn assert_desktop_name(path: &Path, ext: &str) {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let stamp = name
        .strip_prefix("Desktop ")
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
    let (config, paths, library) = test_config(temp.path());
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
    let desktop_dir = library.join("Desktop");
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

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn a_buffer_left_on_comes_back_with_the_engine() {
    let temp = tempfile::tempdir().unwrap();
    let (config, paths, _library) = test_config(temp.path());
    let is_start = |e: &EngineEvent| matches!(e, EngineEvent::BufferStarted { .. });
    let target = |e: EngineEvent| match e {
        EngineEvent::BufferStarted { target, .. } => target,
        _ => unreachable!(),
    };
    let limit = Duration::from_secs(5);

    let (engine, events) = Engine::start(config.clone(), paths.clone()).unwrap();
    engine.request(EngineAction::ToggleBuffer);
    let first = target(wait_for(&events, limit, "BufferStarted", is_start));
    engine.stop();

    // Nothing asked: the same monitor again. A pause does not forget it.
    for _ in 0..2 {
        let (engine, events) = Engine::start(config.clone(), paths.clone()).unwrap();
        let again = target(wait_for(&events, limit, "BufferStarted", is_start));
        assert_eq!(again, first);
        engine.request(EngineAction::PauseBuffer);
        engine.stop();
    }

    // Turned off: off at the next start.
    let (engine, events) = Engine::start(config.clone(), paths.clone()).unwrap();
    wait_for(&events, limit, "BufferStarted", is_start);
    engine.request(EngineAction::ToggleBuffer);
    engine.stop();
    let (engine, events) = Engine::start(config, paths).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    engine.stop();
    assert!(!events.try_iter().any(|e| is_start(&e)));
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn a_clip_key_pressed_again_and_again_saves_one_clip() {
    const PRESSES: usize = 18;
    let temp = tempfile::tempdir().unwrap();
    let (config, paths, library) = test_config(temp.path());
    let (engine, events) = Engine::start(config, paths).unwrap();
    engine.request(EngineAction::ToggleBuffer);
    wait_for(&events, Duration::from_secs(5), "BufferStarted", |e| {
        matches!(e, EngineEvent::BufferStarted { .. })
    });
    std::thread::sleep(Duration::from_secs(5));
    for _ in 0..PRESSES {
        engine.request(EngineAction::SaveClip);
    }
    // Waits for the clips being written.
    engine.stop();
    let events: Vec<EngineEvent> = events.try_iter().collect();
    let saved = events
        .iter()
        .filter(|e| matches!(e, EngineEvent::ClipSaved { .. }))
        .count();
    let told = events
        .iter()
        .filter(|e| **e == EngineEvent::Warning(CLIP_SAVING.into()))
        .count();
    println!("{saved} saved, {told} told");
    // Two if the disk had finished the first one before the last press.
    assert!((1..=2).contains(&saved), "{events:?}");
    assert!(told >= PRESSES - saved, "{events:?}");
    let files = std::fs::read_dir(library.join("Desktop")).unwrap().count();
    assert_eq!(files, saved);
}
#[test]
#[ignore = "needs desktop"]
fn a_full_event_queue_never_blocks_the_engine() {
    let temp = tempfile::tempdir().unwrap();
    let (config, paths, _library) = test_config(temp.path());

    // Nobody reads the events: the engine still serves every request and
    // stops at once.
    let (engine, events) = Engine::start(config.clone(), paths.clone()).unwrap();
    for _ in 0..300 {
        engine.request(EngineAction::SaveClip);
    }
    let t = Instant::now();
    engine.stop();
    let elapsed = t.elapsed();
    assert!(elapsed < Duration::from_secs(2), "stop took {elapsed:?}");
    // The queue kept what it had room for, the first ones.
    let kept: Vec<EngineEvent> = events.try_iter().collect();
    assert_eq!(kept.len(), EVENT_QUEUE);
    assert_eq!(kept[0], EngineEvent::Warning(NO_BUFFER.into()));

    // Once the queue has room again, the engine says how many were lost.
    let (mut engine, events) = Engine::start(config.clone(), paths).unwrap();
    for _ in 0..300 {
        engine.request(EngineAction::SaveClip);
    }
    // Read only once the engine has gone through them all (`apply_config`
    // returns after the requests sent before it): the queue is full and
    // the rest is lost.
    engine.apply_config(config).unwrap();
    assert_eq!(events.try_iter().take(EVENT_QUEUE).count(), EVENT_QUEUE);
    engine.request(EngineAction::SaveClip);
    let dropped = wait_for(
        &events,
        Duration::from_millis(1500),
        "the dropped events warning",
        |e| matches!(e, EngineEvent::Warning(m) if m.contains("events dropped")),
    );
    println!("{dropped:?}");
    // Told once.
    std::thread::sleep(Duration::from_millis(1500));
    assert!(
        !events
            .try_iter()
            .any(|e| matches!(e, EngineEvent::Warning(m) if m.contains("events dropped")))
    );
    let t = Instant::now();
    engine.stop();
    let elapsed = t.elapsed();
    assert!(elapsed < Duration::from_secs(2), "stop took {elapsed:?}");
}

#[test]
#[ignore = "needs desktop"]
fn suspended_hotkeys_are_released() {
    let temp = tempfile::tempdir().unwrap();
    let (config, paths, _library) = test_config(temp.path());
    let (mut engine, _events) = Engine::start(config.clone(), paths).unwrap();
    for held in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(!is_free(held), "{held} should be held by the engine");
    }

    engine.suspend_hotkeys(true).unwrap();
    engine.suspend_hotkeys(true).unwrap();
    // What the hotkey picker of the settings window does.
    assert!(hold(1, CLIP), "{CLIP} should be free while suspended");
    release(1);
    for freed in [SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(is_free(freed), "{freed} should be free while suspended");
    }

    engine.suspend_hotkeys(false).unwrap();
    engine.suspend_hotkeys(false).unwrap();
    for held in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(!is_free(held), "{held} should be held again");
    }

    // New settings end a suspension; ending it again changes nothing.
    engine.suspend_hotkeys(true).unwrap();
    engine.apply_config(config).unwrap();
    for held in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(!is_free(held), "{held} should be held after apply_config");
    }
    engine.suspend_hotkeys(false).unwrap();
    for held in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(!is_free(held), "{held} should still be held");
    }

    // A combination taken meanwhile: the suspension cannot end, and can
    // once it is free again.
    engine.suspend_hotkeys(true).unwrap();
    assert!(hold(2, TOGGLE));
    assert!(engine.suspend_hotkeys(false).is_err());
    assert!(is_free(CLIP), "nothing is left registered after a failure");
    release(2);
    engine.suspend_hotkeys(false).unwrap();
    assert!(!is_free(CLIP));
    engine.stop();
    for freed in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(is_free(freed), "{freed} should be free after stop");
    }
}

#[test]
#[ignore = "needs desktop"]
fn a_hotkey_swap_is_applied() {
    const OTHER: &str = "Ctrl+Alt+Shift+F19";
    let temp = tempfile::tempdir().unwrap();
    let (config, paths, _library) = test_config(temp.path());
    let (mut engine, events) = Engine::start(config.clone(), paths).unwrap();

    // Clip and screenshot swapped: each is taken while the other still
    // holds it.
    let mut swapped = config.clone();
    swapped.hotkeys.clip = SCREENSHOT.into();
    swapped.hotkeys.screenshot = CLIP.into();
    engine.apply_config(swapped.clone()).unwrap();
    for held in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(!is_free(held), "{held} should be held after the swap");
    }

    // A combination another program holds: refused, the hotkeys in use
    // stay registered.
    assert!(hold(1, OTHER));
    let mut taken = swapped.clone();
    taken.hotkeys.toggle_buffer = OTHER.into();
    let error = engine.apply_config(taken).unwrap_err().to_string();
    assert!(error.contains(OTHER), "{error}");
    for held in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(!is_free(held), "{held} should still be held");
    }
    engine.apply_config(swapped.clone()).unwrap();
    release(1);

    // An invalid combination is refused before anything is touched.
    let mut invalid = swapped.clone();
    invalid.hotkeys.clip = "Alt+".into();
    assert!(engine.apply_config(invalid).is_err());
    for held in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(!is_free(held), "{held} should still be held");
    }

    // A new combination frees the one it replaces.
    let mut moved = swapped;
    moved.hotkeys.toggle_buffer = OTHER.into();
    engine.apply_config(moved).unwrap();
    assert!(is_free(TOGGLE));
    assert!(!is_free(OTHER));

    engine.stop();
    for event in events.try_iter() {
        assert!(!matches!(event, EngineEvent::Error(_)), "{event:?}");
    }
}

#[test]
#[ignore = "needs a GPU + desktop + microphone"]
fn a_microphone_chosen_but_not_plugged_in_is_told_and_replaced() {
    let temp = tempfile::tempdir().unwrap();
    let (mut config, paths, _library) = test_config(temp.path());
    config.profile.fps = Some(30);
    config.audio.input = Some("{0.0.1.00000000}.{00000000-0000-0000-0000-000000000000}".into());
    config.audio.input_name = Some("Unplugged".into());
    let (mut engine, events) = Engine::start(config.clone(), paths).unwrap();
    engine.request(EngineAction::ToggleBuffer);
    let started = wait_for(&events, Duration::from_secs(5), "BufferStarted", |e| {
        matches!(e, EngineEvent::BufferStarted { .. })
    });
    let EngineEvent::BufferStarted { audio_tracks, .. } = started else {
        unreachable!()
    };
    assert!(audio_tracks.contains(&"Mic".into()), "{audio_tracks:?}");
    let missing = wait_for(&events, Duration::from_secs(6), "MicrophoneMissing", |e| {
        matches!(e, EngineEvent::MicrophoneMissing { .. })
    });
    let default = default_device(AudioFlow::Input).expect("a microphone");
    assert_eq!(
        missing,
        EngineEvent::MicrophoneMissing {
            name: "Unplugged".into(),
            instead: Some(default.name),
        }
    );

    // Another microphone waits for the next start of the buffer.
    config.audio.input = None;
    engine.apply_config(config).unwrap();
    wait_for(&events, Duration::from_secs(3), "SETTINGS_PENDING", |e| {
        *e == EngineEvent::Warning(SETTINGS_PENDING.into())
    });
    engine.stop();
}

#[test]
#[ignore = "needs AMD GPU + desktop"]
fn new_settings_keep_the_buffer() {
    let temp = tempfile::tempdir().unwrap();
    let (config, paths, _library) = test_config(temp.path());
    let (mut engine, events) = Engine::start(config.clone(), paths).unwrap();

    engine.request(EngineAction::ToggleBuffer);
    let started = wait_for(&events, Duration::from_secs(5), "BufferStarted", |e| {
        matches!(e, EngineEvent::BufferStarted { .. })
    });
    assert!(matches!(
        started,
        EngineEvent::BufferStarted { fps: 60, .. }
    ));
    std::thread::sleep(Duration::from_secs(3));

    let mut changed = config;
    changed.profile.fps = Some(30);
    changed.screenshots.clipboard = true;
    engine.apply_config(changed.clone()).unwrap();
    // The buffer goes on, with a warning that the video settings wait.
    let deadline = Instant::now() + Duration::from_millis(1500);
    let mut pending = 0;
    while let Ok(event) = events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        match event {
            EngineEvent::Warning(message) if message == SETTINGS_PENDING => pending += 1,
            EngineEvent::BufferStopped { .. } | EngineEvent::Error(_) => {
                panic!("unexpected {event:?}")
            }
            other => println!("event: {other:?}"),
        }
    }
    assert_eq!(pending, 1);

    // The same settings again: nothing new is pending.
    engine.apply_config(changed).unwrap();
    engine.request(EngineAction::SaveClip);
    let clip = wait_for(&events, Duration::from_secs(5), "ClipSaved", |e| {
        assert_ne!(*e, EngineEvent::Warning(SETTINGS_PENDING.into()));
        matches!(e, EngineEvent::ClipSaved { .. })
    });
    let EngineEvent::ClipSaved { info, .. } = clip else {
        unreachable!()
    };
    assert!(info.duration_us >= 3_000_000, "{info:?}");

    // The next buffer has the new settings.
    engine.request(EngineAction::ToggleBuffer);
    wait_for(&events, Duration::from_secs(5), "BufferStopped", |e| {
        matches!(e, EngineEvent::BufferStopped { .. })
    });
    engine.request(EngineAction::ToggleBuffer);
    let restarted = wait_for(&events, Duration::from_secs(5), "BufferStarted", |e| {
        matches!(e, EngineEvent::BufferStarted { .. })
    });
    assert!(
        matches!(restarted, EngineEvent::BufferStarted { fps: 30, .. }),
        "{restarted:?}"
    );
    engine.stop();
}

#[test]
#[ignore = "needs desktop"]
fn a_profile_changed_in_place_is_read_again() {
    let temp = tempfile::tempdir().unwrap();
    let (config, paths, _library) = test_config(temp.path());
    let file = paths.profiles_dir().join("game.toml");
    std::fs::create_dir_all(paths.profiles_dir()).unwrap();
    std::fs::write(&file, "exe = \"game.exe\"\nfps = 60\n").unwrap();
    let (engine, events) = Engine::start(config, paths).unwrap();
    // The first poll has read the profiles.
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(events.try_iter().count(), 0);

    // Rewritten without touching the folder: no file added or removed.
    std::fs::write(&file, "exe = \"game.exe\"\nfps = 999\n").unwrap();
    let warning = wait_for(
        &events,
        Duration::from_secs(3),
        "the warning about game.toml",
        |e| matches!(e, EngineEvent::Warning(m) if m.contains("game.toml")),
    );
    println!("{warning:?}");
    engine.stop();
}

#[test]
#[ignore = "needs desktop"]
fn lost_hotkeys_are_reported_once_and_registered_again() {
    let lost =
        |e: &EngineEvent| matches!(e, EngineEvent::Error(m) if m.contains("no longer registered"));
    let temp = tempfile::tempdir().unwrap();
    let (config, paths, _library) = test_config(temp.path());
    let (mut engine, events) = Engine::start(config, paths).unwrap();

    // Another program takes a combination while the hotkey picker has
    // them suspended: the resume fails, and says so on the event stream.
    engine.suspend_hotkeys(true).unwrap();
    assert!(hold(1, TOGGLE));
    assert!(engine.suspend_hotkeys(false).is_err());
    let error = wait_for(
        &events,
        Duration::from_secs(2),
        "the lost hotkeys error",
        lost,
    );
    println!("{error:?}");
    assert!(matches!(&error, EngineEvent::Error(m) if m.contains(TOGGLE)));

    // Tried again every 5 s, without saying it again (`wait_for` panics
    // on an error): one attempt fails here.
    std::thread::sleep(Duration::from_millis(6500));
    assert!(is_free(CLIP), "nothing is registered while one is taken");
    assert_eq!(events.try_iter().count(), 0);

    // Free again: registered at the next attempt.
    release(1);
    wait_for(&events, Duration::from_secs(7), "the hotkeys back", |e| {
        *e == EngineEvent::Warning(HOTKEYS_BACK.into())
    });
    for held in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(!is_free(held), "{held} should be held again");
    }

    // Suspended on purpose: not lost, never retried.
    engine.suspend_hotkeys(true).unwrap();
    std::thread::sleep(Duration::from_millis(6500));
    assert!(is_free(CLIP));

    // New settings that cannot be registered while they are suspended:
    // refused, and the hotkeys in use are registered again.
    assert!(hold(1, "Ctrl+Alt+Shift+F19"));
    let (mut taken, _, _) = test_config(temp.path());
    taken.hotkeys.clip = "Ctrl+Alt+Shift+F19".into();
    assert!(engine.apply_config(taken).is_err());
    release(1);
    for held in [CLIP, SCREENSHOT, TOGGLE, HOTSAMPLE] {
        assert!(
            !is_free(held),
            "{held} should be held after a refused apply_config"
        );
    }
    engine.stop();
    assert_eq!(events.try_iter().count(), 0);
}
