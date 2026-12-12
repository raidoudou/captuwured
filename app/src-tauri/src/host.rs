//! The engine inside the app: started off the UI thread, driven by the menu
//! and the commands, and listened to by the `clipper-app-events` thread,
//! which turns its events into the state, the toasts and the library index.
//!
//! Threads and locks:
//! - `clipper-app-start` runs [`Engine::start`] (it may wait for Windows,
//!   e.g. the capture permission), holding the engine lock;
//! - `clipper-app-events` reads the events until the engine ends (queue
//!   closed). It takes the status lock and, for a saved file, the library
//!   lock, one at a time and never the engine lock: a toast never waits for
//!   settings being applied;
//! - [`EngineHost::apply_config`] and [`EngineHost::suspend_hotkeys`] wait
//!   for the engine (up to a recorder start): they are for commands that run
//!   off the UI thread. [`EngineHost::request`] may wait behind them, so the
//!   menu calls it from a thread too.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

use clipper_core::config::{Config, ConfigPaths};
use clipper_core::engine::{Engine, EngineAction, EngineEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::state::{AppState, LIBRARY_CHANGED, LibraryChange, lock};
use crate::status::{EngineStatus, Toast, media_path, toast_for};
use crate::tray;

/// Name of the event that carries the [`EngineStatus`].
pub const ENGINE_STATUS: &str = "engine-status";

/// What [`EngineHost::request`] answers while there is no engine.
const NOT_RUNNING: &str = "Le moteur ne tourne pas";

/// The state shown when the engine thread ended on its own (it panicked).
const ENGINE_ENDED: &str = "Le moteur s'est arrêté de façon inattendue";

/// The engine of the app, running or not. Cheap to clone: every clone is
/// the same host.
#[derive(Clone, Default)]
pub struct EngineHost {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Inner {
    /// The engine lock. May be held for seconds (start, settings applied).
    engine: Mutex<Option<Engine>>,
    /// Never held while another lock is taken, nor across a call that waits.
    status: Mutex<EngineStatus>,
    /// The hotkey picker of the settings wants the hotkeys released.
    hotkeys_suspended: AtomicBool,
    /// [`EngineHost::shutdown`] was called: the app is exiting.
    closed: AtomicBool,
}

/// What the event thread does with an event, in the order of
/// [`dispatch`].
pub(crate) trait EventSink {
    /// Tooltip and menu of the notification-area icon.
    fn tray(&self, status: &EngineStatus);
    fn toast(&self, toast: Toast);
    /// The `engine-status` event.
    fn status(&self, status: &EngineStatus);
    /// A file was saved: library index, then `library-changed`.
    fn media(&self, path: &Path);
}

/// Handles one event of the engine. The toast comes before the library:
/// its lock may be busy, and a toast tells that the key press worked.
pub(crate) fn dispatch(status: &Mutex<EngineStatus>, event: &EngineEvent, sink: &impl EventSink) {
    match event {
        EngineEvent::Error(message) => tracing::error!("engine: {message}"),
        EngineEvent::Warning(message) => tracing::warn!("engine: {message}"),
        other => tracing::info!("engine: {other:?}"),
    }
    let now = {
        let mut status = lock(status);
        status.apply(event);
        status.clone()
    };
    sink.tray(&now);
    if let Some(toast) = toast_for(event) {
        sink.toast(toast);
    }
    sink.status(&now);
    if let Some(path) = media_path(event) {
        sink.media(path);
    }
}

/// Shows `toast` as a Windows notification. Silent: the sound is the
/// engine's.
pub fn notify(app: &AppHandle, toast: Toast) {
    let shown = app
        .notification()
        .builder()
        .title(toast.title)
        .body(toast.body)
        .show();
    if let Err(e) = shown {
        tracing::warn!("toast not shown: {e}");
    }
}

/// The event thread's sink: the real app.
struct AppSink<'a>(&'a AppHandle);

impl EventSink for AppSink<'_> {
    fn tray(&self, status: &EngineStatus) {
        let hotkeys = self.0.state::<AppState>().hotkeys();
        tray::refresh(self.0, status, &hotkeys);
    }

    fn toast(&self, toast: Toast) {
        notify(self.0, toast);
    }

    fn status(&self, status: &EngineStatus) {
        if let Err(e) = self.0.emit(ENGINE_STATUS, status) {
            tracing::warn!("{ENGINE_STATUS} not sent: {e}");
        }
    }

    fn media(&self, path: &Path) {
        let state = self.0.state::<AppState>();
        // The guard is dropped at the end of this statement.
        let added = lock(&state.library).add_file(path);
        match added {
            Ok(Some(item)) => {
                if let Err(e) = self.0.emit(LIBRARY_CHANGED, LibraryChange::added(item)) {
                    tracing::warn!("{LIBRARY_CHANGED} not sent: {e}");
                }
            }
            // Not a media file of the library folder.
            Ok(None) => {}
            // Caught up by the next rescan.
            Err(e) => tracing::warn!("{} not indexed: {e}", path.display()),
        }
    }
}

impl EngineHost {
    fn running(&self) -> bool {
        lock(&self.inner.status).running
    }

    /// The state of the engine.
    pub fn status(&self) -> EngineStatus {
        lock(&self.inner.status).clone()
    }

    /// Tooltip, menu and `engine-status` for the state as it is now.
    fn publish(&self, app: &AppHandle) {
        let sink = AppSink(app);
        let status = self.status();
        sink.tray(&status);
        sink.status(&status);
    }

    /// The engine does not run because of `message` (invalid settings,
    /// hotkey taken by another program…): state, toast, windows told.
    pub fn fail(&self, app: &AppHandle, message: String) {
        tracing::error!("engine not running: {message}");
        let status = EngineStatus {
            error: Some(message.clone()),
            ..EngineStatus::default()
        };
        *lock(&self.inner.status) = status.clone();
        let sink = AppSink(app);
        sink.tray(&status);
        sink.toast(Toast::error(message));
        sink.status(&status);
    }

    /// Starts the engine on the `clipper-app-start` thread and returns at
    /// once. Success: the engine is kept and its events are read; failure:
    /// [`fail`](Self::fail). If an engine runs already, it takes `config`
    /// instead.
    pub fn start(&self, app: &AppHandle, config: Config, paths: ConfigPaths) {
        let host = self.clone();
        let thread_app = app.clone();
        let spawned = std::thread::Builder::new()
            .name("clipper-app-start".into())
            .spawn(move || host.start_blocking(&thread_app, config, paths));
        if let Err(e) = spawned {
            self.fail(app, format!("clipper-app-start: {e}"));
        }
    }

    fn start_blocking(&self, app: &AppHandle, config: Config, paths: ConfigPaths) {
        let mut slot = lock(&self.inner.engine);
        if self.inner.closed.load(Ordering::SeqCst) {
            return;
        }
        if self.running()
            && let Some(engine) = slot.as_mut()
        {
            // Two starts in a row (settings saved twice): the second one
            // only brings newer settings.
            let applied = self.apply_to(engine, config);
            drop(slot);
            if let Err(message) = applied {
                notify(app, Toast::error(message));
            }
            return;
        }
        // An engine that ended on its own, if any.
        *slot = None;
        let started = Engine::start(config, paths).and_then(|(engine, events)| {
            // Before its events are read (the end of the engine is one of
            // them) and before the lock is released: whoever takes it next
            // sees an engine that runs.
            *lock(&self.inner.status) = EngineStatus {
                running: true,
                ..EngineStatus::default()
            };
            let host = self.clone();
            let app = app.clone();
            // If it cannot be spawned, the engine is dropped: stopped.
            std::thread::Builder::new()
                .name("clipper-app-events".into())
                .spawn(move || host.read_events(&app, events))?;
            Ok(engine)
        });
        match started {
            Ok(mut engine) => {
                if self.inner.hotkeys_suspended.load(Ordering::SeqCst) {
                    let _ = engine.suspend_hotkeys(true);
                }
                *slot = Some(engine);
                drop(slot);
                tracing::info!("engine started");
                self.publish(app);
            }
            Err(e) => {
                drop(slot);
                self.fail(app, e.to_string());
            }
        }
    }

    /// The `clipper-app-events` thread: until the engine ends.
    fn read_events(&self, app: &AppHandle, events: Receiver<EngineEvent>) {
        let sink = AppSink(app);
        for event in events {
            dispatch(&self.inner.status, &event, &sink);
        }
        if self.inner.closed.load(Ordering::SeqCst) {
            tracing::info!("engine stopped");
            *lock(&self.inner.status) = EngineStatus::default();
        } else {
            self.fail(app, ENGINE_ENDED.into());
        }
    }

    /// `config` given to a running engine. Applying settings registers the
    /// hotkeys again, whether it succeeds or not: released again if the
    /// hotkey picker is still open.
    fn apply_to(&self, engine: &mut Engine, config: Config) -> Result<(), String> {
        let applied = engine.apply_config(config).map_err(|e| e.to_string());
        if self.inner.hotkeys_suspended.load(Ordering::SeqCst) {
            let _ = engine.suspend_hotkeys(true);
        }
        applied
    }

    /// Gives new settings to the engine. Running: waits until it has taken
    /// them (up to a recorder start: not for the UI thread) and returns its
    /// refusal, e.g. a hotkey taken by another program; nothing of `config`
    /// is applied then. Not running: starts it ([`start`](Self::start)) and
    /// returns `Ok` at once; a failure comes as a toast and in the state.
    pub fn apply_config(&self, app: &AppHandle, config: Config) -> Result<(), String> {
        {
            let mut slot = lock(&self.inner.engine);
            if self.running()
                && let Some(engine) = slot.as_mut()
            {
                return self.apply_to(engine, config);
            }
        }
        let paths = app.state::<AppState>().paths.clone();
        self.start(app, config, paths);
        Ok(())
    }

    /// Asks the engine for `action`, as its hotkey would. May wait for
    /// settings being applied: not for the UI thread.
    pub fn request(&self, action: EngineAction) -> Result<(), String> {
        if !self.running() {
            return Err(NOT_RUNNING.into());
        }
        match lock(&self.inner.engine).as_ref() {
            Some(engine) => {
                engine.request(action);
                Ok(())
            }
            None => Err(NOT_RUNNING.into()),
        }
    }

    /// `true` releases the hotkeys while the hotkey picker of the settings
    /// is open, `false` registers them again. Without a running engine
    /// this does nothing and is not an error; an engine started meanwhile
    /// starts with its hotkeys released. Not for the UI thread.
    ///
    /// When `false` fails (another program took a combination), the engine
    /// says so in an `Error` event (a toast) and tries again on its own.
    pub fn suspend_hotkeys(&self, suspended: bool) -> Result<(), String> {
        let mut slot = lock(&self.inner.engine);
        self.inner
            .hotkeys_suspended
            .store(suspended, Ordering::SeqCst);
        if self.running()
            && let Some(engine) = slot.as_mut()
        {
            return engine.suspend_hotkeys(suspended).map_err(|e| e.to_string());
        }
        Ok(())
    }

    /// Stops the engine for good, waiting for the clips and screenshots
    /// being written. Does nothing the second time.
    pub fn shutdown(&self) {
        self.inner.closed.store(true, Ordering::SeqCst);
        // Stopped outside the lock.
        let engine = lock(&self.inner.engine).take();
        if let Some(engine) = engine {
            engine.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::time::Duration;

    use clipper_core::engine::{NO_BUFFER, SETTINGS_PENDING, StopReason};
    use clipper_core::mux::ClipInfo;
    use clipper_core::settings::Codec;

    use super::*;

    /// Records what the event thread would do, in order.
    #[derive(Default)]
    struct Recorded(RefCell<Vec<String>>);

    impl EventSink for Recorded {
        fn tray(&self, status: &EngineStatus) {
            let buffer = status.buffer.is_some();
            self.0.borrow_mut().push(format!("tray buffer={buffer}"));
        }

        fn toast(&self, toast: Toast) {
            self.0.borrow_mut().push(format!("toast {}", toast.title));
        }

        fn status(&self, status: &EngineStatus) {
            let pending = status.pending_settings;
            self.0
                .borrow_mut()
                .push(format!("status pending={pending}"));
        }

        fn media(&self, path: &Path) {
            self.0
                .borrow_mut()
                .push(format!("media {}", path.display()));
        }
    }

    fn dispatched(status: &Mutex<EngineStatus>, event: EngineEvent) -> Vec<String> {
        let sink = Recorded::default();
        dispatch(status, &event, &sink);
        sink.0.into_inner()
    }

    #[test]
    fn a_saved_clip_is_announced_before_it_is_indexed() {
        let status = Mutex::new(EngineStatus::default());
        let event = EngineEvent::ClipSaved {
            info: ClipInfo {
                path: PathBuf::from(r"C:\lib\Bureau\a.mp4"),
                duration_us: 30_000_000,
                bytes: 1_000,
                start_us: 0,
            },
            elapsed: Duration::from_millis(200),
        };
        assert_eq!(
            dispatched(&status, event),
            [
                "tray buffer=false",
                "toast Clip enregistré",
                "status pending=false",
                r"media C:\lib\Bureau\a.mp4",
            ]
        );
    }

    #[test]
    fn the_state_shown_is_the_one_after_the_event() {
        let status = Mutex::new(EngineStatus::default());
        let started = EngineEvent::BufferStarted {
            target: "Bureau (monitor 1)".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            codec: Codec::Hevc,
            bitrate_bps: 20_000_000,
            seconds: 120,
            audio_tracks: Vec::new(),
        };
        assert_eq!(
            dispatched(&status, started),
            ["tray buffer=true", "status pending=false"]
        );
        assert_eq!(
            dispatched(&status, EngineEvent::Warning(SETTINGS_PENDING.into())),
            ["tray buffer=true", "status pending=true"]
        );
        assert!(status.lock().unwrap().pending_settings);
        let stopped = EngineEvent::BufferStopped {
            reason: StopReason::Toggled,
        };
        assert_eq!(
            dispatched(&status, stopped),
            ["tray buffer=false", "status pending=false"]
        );
    }

    #[test]
    fn a_warning_of_a_key_press_is_a_toast_and_no_file() {
        let status = Mutex::new(EngineStatus::default());
        assert_eq!(
            dispatched(&status, EngineEvent::Warning(NO_BUFFER.into())),
            [
                "tray buffer=false",
                "toast Raidtech Clipper",
                "status pending=false"
            ]
        );
    }

    #[test]
    fn without_an_engine_a_request_is_refused() {
        let host = EngineHost::default();
        assert_eq!(
            host.request(EngineAction::SaveClip),
            Err("Le moteur ne tourne pas".to_string())
        );
        assert_eq!(host.status(), EngineStatus::default());
    }

    #[test]
    fn without_an_engine_suspending_the_hotkeys_is_not_an_error() {
        let host = EngineHost::default();
        assert_eq!(host.suspend_hotkeys(true), Ok(()));
        assert!(host.inner.hotkeys_suspended.load(Ordering::SeqCst));
        assert_eq!(host.suspend_hotkeys(false), Ok(()));
        assert!(!host.inner.hotkeys_suspended.load(Ordering::SeqCst));
    }

    #[test]
    fn shutting_down_twice_is_harmless() {
        let host = EngineHost::default();
        host.shutdown();
        host.shutdown();
        assert_eq!(
            host.request(EngineAction::ToggleBuffer),
            Err("Le moteur ne tourne pas".to_string())
        );
    }
}
