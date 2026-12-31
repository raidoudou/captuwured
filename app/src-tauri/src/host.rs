//! The engine inside the app: started off the UI thread, driven by the menu
//! and the commands, and listened to by the `clipper-app-events` thread,
//! which turns its events into the state, the toasts and the library index.
//!
//! Threads and locks:
//! - `clipper-app-start` runs [`Engine::start`] (it may wait for Windows,
//!   e.g. the capture permission), holding the engine lock;
//! - `clipper-app-events` reads the events until the engine ends (queue
//!   closed). While it reads, it takes the status lock, the settings copy
//!   of the host and, for a saved file, the library lock, one at a time and
//!   each for an instant: never the engine lock nor the `config` lock of
//!   the [`AppState`], which may be held for as long as a recorder start. A
//!   toast never waits for settings being applied. What the shares do with
//!   a file saved ([`auto_share`]) or a game change reads the settings: it
//!   runs on a short thread of its own;
//! - what is told of the state (tooltip, menu, `engine-status`) is told
//!   under the `publishing` lock, state read included: whoever publishes
//!   last publishes the latest state. Two threads publish (the event thread
//!   after each event, a command or a start after it changed the engine),
//!   and without it the older of two states could be sent last and stay
//!   shown. Lock order, after those of the [`AppState`] (`saving`, then
//!   `config`): the engine lock, then `publishing`, then the state or the
//!   settings copy. `publishing` is taken after the engine lock was
//!   released or on its own, never with `config` held, and only held across
//!   calls that never wait (the icon is updated by the UI thread when it
//!   gets to it, an event is queued). Toasts and the library index stay
//!   outside it;
//! - once the queue is closed without [`EngineHost::shutdown`], the engine
//!   thread died: the same thread, which has nothing left to read, takes
//!   the engine lock, drops the dead engine (its hotkeys are released: they
//!   would swallow the presses) and starts another one, once; a second
//!   death within [`RESTART_WINDOW`] is final;
//! - [`EngineHost::apply_config`] and [`EngineHost::suspend_hotkeys`] wait
//!   for the engine (up to a recorder start): they are for commands that run
//!   off the UI thread. [`EngineHost::request`] may wait behind them, so the
//!   menu calls it from a thread too.
//!
//! The engine and what is done with its events are behind [`EngineHandle`]
//! and [`EventSink`], so that the life cycle is tested without hotkeys nor
//! a Tauri runtime.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clipper_core::config::profile::{GameProfile, find_profile, resolve};
use clipper_core::config::{Config, ConfigPaths, HotkeyConfig, SessionsConfig};
use clipper_core::engine::{Engine, EngineAction, EngineEvent};
use clipper_core::library::sanitize_name;
use clipper_library::{MediaItem, MediaKind};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::titled;
use crate::i18n::tr;
use crate::remote::protocol::Event;
use crate::shares::{Destination, ShareEnv};
use crate::state::{AppState, LIBRARY_CHANGED, LibraryChange, lock};
use crate::status::{EngineStatus, Toast, ToastGame, media_path, not_enlarged, refusal, toast_for};
use crate::tray;

/// Name of the event that carries the [`EngineStatus`].
pub const ENGINE_STATUS: &str = "engine-status";

/// What [`EngineHost::request`] answers while there is no engine.
fn not_running() -> String {
    tr("error.engine.not_running", &[])
}

/// The state shown when the engine ended on its own for good: `why` under
/// « the engine stopped ».
fn engine_stopped(why: impl std::fmt::Display) -> String {
    titled(&tr("error.engine.stopped", &[]), why)
}

/// An engine that dies this soon after it was restarted is not restarted
/// again.
const RESTART_WINDOW: Duration = Duration::from_secs(60);

/// What the host needs of an engine ([`Engine`], or a fake one in tests).
pub(crate) trait EngineHandle: Send {
    fn apply_config(&mut self, config: Config) -> Result<(), String>;
    fn suspend_hotkeys(&mut self, suspended: bool) -> Result<(), String>;
    fn request(&self, action: EngineAction);
    fn stop(self: Box<Self>);
}

impl EngineHandle for Engine {
    fn apply_config(&mut self, config: Config) -> Result<(), String> {
        Engine::apply_config(self, config).map_err(|e| e.to_string())
    }

    fn suspend_hotkeys(&mut self, suspended: bool) -> Result<(), String> {
        Engine::suspend_hotkeys(self, suspended).map_err(|e| e.to_string())
    }

    fn request(&self, action: EngineAction) {
        Engine::request(self, action);
    }

    fn stop(self: Box<Self>) {
        Engine::stop(*self);
    }
}

type Started = (Box<dyn EngineHandle>, Receiver<EngineEvent>);
type Factory = dyn Fn(Config, ConfigPaths) -> Result<Started, String> + Send + Sync;

/// What is done with the events and the state of the engine: the app
/// ([`AppSink`]), or a recorder in tests.
pub(crate) trait EventSink: Clone + Send + 'static {
    /// Tooltip and menu of the notification-area icon.
    fn tray(&self, status: &EngineStatus);
    fn toast(&self, toast: Toast);
    /// The `engine-status` event.
    fn status(&self, status: &EngineStatus);
    /// A file was saved: library index, then `library-changed`, then its
    /// automatic share, if its profile asks for one ([`auto_share`]).
    fn media(&self, path: &Path);
    /// A game started or stopped: the shares follow
    /// ([`crate::shares::ShareQueue::game_changed`]).
    fn game_changed(&self);
    /// The game `exe`, process `pid`, started: the icon of its .exe is
    /// kept for the pages ([`crate::exe_icons`]).
    fn game_started(&self, _exe: &str, _pid: u32) {}
    /// `game` (`exe`) runs from now on: its play is recorded
    /// ([`crate::plays`]).
    fn play_started(&self, _game: &str, _exe: &str) {}
    /// The game stopped: its play ends, its session is announced later.
    fn play_stopped(&self) {}
    /// What was asked was refused or failed: `message` says why (the other
    /// devices, [`crate::remote`]; the user has the toast).
    fn failed(&self, _message: &str) {}
    /// The enlarged screenshot being taken will be a normal one (the other
    /// devices, as above).
    fn not_enlarged(&self) {}
}

/// What to do with an engine whose thread died.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AfterDeath {
    Restart,
    GiveUp,
}

/// One restart; an engine that dies again within [`RESTART_WINDOW`] of it
/// would only die in a loop.
pub(crate) fn after_death(restarted_at: Option<Instant>, now: Instant) -> AfterDeath {
    match restarted_at {
        Some(at) if now.saturating_duration_since(at) < RESTART_WINDOW => AfterDeath::GiveUp,
        _ => AfterDeath::Restart,
    }
}

/// Shows `toast` in the notification window of the app ([`crate::toasts`]).
pub fn notify(app: &AppHandle, toast: Toast) {
    crate::toasts::notify(app, toast);
}

/// The sink of the real app.
#[derive(Clone)]
struct AppSink(AppHandle);

impl EventSink for AppSink {
    fn tray(&self, status: &EngineStatus) {
        // The copy of the host, not the `config` lock: see the module docs.
        let hotkeys = self.0.state::<AppState>().host.hotkeys();
        tray::refresh(&self.0, status, &hotkeys);
    }

    fn toast(&self, toast: Toast) {
        notify(&self.0, toast);
    }

    fn status(&self, status: &EngineStatus) {
        if let Err(e) = self.0.emit(ENGINE_STATUS, status) {
            tracing::warn!("{ENGINE_STATUS} not sent: {e}");
        }
        self.0.state::<AppState>().remote.status(status);
    }

    fn failed(&self, message: &str) {
        self.0.state::<AppState>().remote.tell(&Event::Failed {
            message: message.into(),
        });
    }

    fn not_enlarged(&self) {
        self.0.state::<AppState>().remote.tell(&Event::NotEnlarged);
    }

    fn media(&self, path: &Path) {
        let state = self.0.state::<AppState>();
        // The library lock is released at the end of this statement.
        let added = state.with_library(|library| library.add_file(path));
        match added {
            Ok(Ok(Some(item))) => {
                crate::toasts::media_indexed(&self.0, path, &item);
                state.remote.tell(&Event::Saved((&item).into()));
                if let Err(e) = self
                    .0
                    .emit(LIBRARY_CHANGED, LibraryChange::added(item.clone()))
                {
                    tracing::warn!("{LIBRARY_CHANGED} not sent: {e}");
                }
                // The game that runs as the file is saved, not as the
                // thread below starts: the profile is that of the game the
                // file comes from.
                let game_exe = state.host.status().game_exe;
                // Off this thread: a share reads the settings (the `config`
                // lock), the Credential Manager and an uploader's file.
                let app = self.0.clone();
                crate::spawn("clipper-app-auto-share", move || {
                    auto_share(&app, &item, game_exe.as_deref());
                });
            }
            // Not a media file of the library folder.
            Ok(Ok(None)) => {}
            // Caught up by the next rescan.
            Ok(Err(e)) => tracing::warn!("{} not indexed: {e}", path.display()),
            // No index (told once at startup).
            Err(_) => {}
        }
    }

    fn game_changed(&self) {
        // Kept while a game runs, released after it (never waits).
        crate::toasts::game_changed(&self.0);
        // Off this thread: the rate of an upload follows the profile, read
        // under the `config` lock. Whichever runs last reads the game as it
        // is then.
        let app = self.0.clone();
        crate::spawn("clipper-app-game-change", move || {
            app.state::<AppState>().shares.game_changed();
        });
    }

    // The plays are written on this thread, to keep the order of the events
    // (the library lock, for an instant).
    fn play_started(&self, game: &str, exe: &str) {
        let state = self.0.state::<AppState>();
        state.teller.game_started();
        let running = crate::plays::Running {
            game: game.into(),
            exe: exe.into(),
        };
        let on = state.host.sessions_config().play_time;
        state
            .plays
            .started(&state, on, running, &crate::plays::Moment::now());
    }

    fn play_stopped(&self) {
        let state = self.0.state::<AppState>();
        let on = state.host.sessions_config().play_time;
        state
            .plays
            .stopped(&state, on, &crate::plays::Moment::now());
        crate::plays::announce_later(&self.0);
    }

    fn game_started(&self, exe: &str, pid: u32) {
        // Off this thread: the extraction reads the .exe. The pages read
        // the tiles again once an icon is new.
        let (app, exe) = (self.0.clone(), exe.to_owned());
        crate::spawn("clipper-app-exe-icon", move || {
            let dir = crate::exe_icons::icons_dir(&app.state::<AppState>());
            if crate::exe_icons::icon_of(&dir, &exe).is_some() {
                return;
            }
            if crate::exe_icons::cache_icon_of_pid(&dir, &exe, pid).is_none() {
                return;
            }
            // The buffer of a game never seen before is announced before
            // its icon is there.
            crate::toasts::icon_ready(&app);
            if let Err(e) = app.emit(LIBRARY_CHANGED, LibraryChange::reset(None)) {
                tracing::warn!("{LIBRARY_CHANGED} not sent: {e}");
            }
        });
    }
}

/// Where the media of kind `kind` just saved goes on its own, if anywhere:
/// the profile of the game that runs (`game_exe`; none: the default
/// profile) asks for it (`upload_auto` for a clip, `upload_screenshots` for
/// a screenshot), to its destination (else `[share] default_destination`).
/// Never to a ShareX uploader whose « fichier public » warning was not
/// accepted (`public_ok`), nor a screenshot to a Fireshare known to refuse
/// images (`images_refused`).
pub(crate) fn auto_destination(
    config: &Config,
    profiles: &[GameProfile],
    game_exe: Option<&str>,
    kind: MediaKind,
    images_refused: bool,
) -> Option<String> {
    let game = game_exe.and_then(|exe| find_profile(profiles, exe));
    let profile = resolve(&config.profile, game.map(|game| &game.overrides));
    let wanted = match kind {
        MediaKind::Clip => profile.upload_auto,
        MediaKind::Screenshot => profile.upload_screenshots,
    };
    if !wanted {
        return None;
    }
    let destination = profile
        .share_destination
        .unwrap_or_else(|| config.share.default_destination.clone());
    match Destination::parse(&destination)? {
        Destination::Sxcu(name) if !config.share.public_ok.contains(&name) => None,
        Destination::Fireshare if kind == MediaKind::Screenshot && images_refused => None,
        // Never without the user having seen the title and who can see it.
        Destination::YouTube => None,
        _ => Some(destination),
    }
}

/// Starts the automatic share of `item`, a clip or a screenshot just saved
/// by the engine, if its profile asks for one ([`auto_destination`]): that
/// of `game_exe`, the game that ran when the file was saved. Media added by
/// a rescan or an export never go on their own. A share that cannot be
/// asked (Fireshare not configured…) is told in a toast.
pub(crate) fn auto_share(env: &dyn ShareEnv, item: &MediaItem, game_exe: Option<&str>) {
    let Ok(config) = env.config() else {
        return;
    };
    let queue = &env.app_state().shares;
    let Some(destination) = auto_destination(
        &config,
        &env.profiles(),
        game_exe,
        item.kind,
        queue.images_refused(),
    ) else {
        return;
    };
    match queue.request(env, item.id, Some(&destination), false, false, None) {
        Ok(asked) => tracing::info!("automatic share of {}: {asked:?}", item.name),
        Err(message) => {
            tracing::warn!("automatic share of {} not asked: {message}", item.name);
            env.toast(Toast::error(titled(
                &tr("toast.auto_share_failed", &[]),
                message,
            )));
        }
    }
}

/// The engine of the app, running or not. Cheap to clone: every clone is
/// the same host.
#[derive(Clone)]
pub struct EngineHost {
    inner: Arc<Inner>,
}

struct Inner {
    factory: Box<Factory>,
    /// The engine lock. May be held for seconds (start, settings applied).
    engine: Mutex<Slot>,
    /// Held while the state is read and told to the icon and the windows,
    /// so that the states are told in the order they were read (see the
    /// module docs). After the engine lock, before `status` and `settings`;
    /// never across a call that waits.
    publishing: Mutex<()>,
    /// Held for an instant, never across a call that waits.
    status: Mutex<EngineStatus>,
    /// The settings last given to the engine, and where its profiles are:
    /// what a restart uses and what the menu shows, without the `config`
    /// lock of the app. Held for an instant, never across a call that waits.
    settings: Mutex<Option<(Config, ConfigPaths)>>,
    /// The games seen since the app started, by the name of their folder in
    /// lower case: a clip may be saved once its game is gone. Held for an
    /// instant.
    games: Mutex<HashMap<String, ToastGame>>,
    /// The hotkey picker of the settings wants the hotkeys released.
    hotkeys_suspended: AtomicBool,
    /// [`EngineHost::shutdown`] was called: the app is exiting.
    closed: AtomicBool,
}

#[derive(Default)]
struct Slot {
    engine: Option<Box<dyn EngineHandle>>,
    /// Number of the engine in `engine`: an event thread only acts on the
    /// end of its own engine.
    generation: u64,
    /// When an engine was last started in place of a dead one; forgotten
    /// when one is started on purpose (settings saved, « Redémarrer le
    /// moteur »).
    restarted_at: Option<Instant>,
}

impl Default for EngineHost {
    /// The host of a real [`Engine`].
    fn default() -> Self {
        EngineHost::with_factory(Box::new(|config, paths| {
            let (engine, events) = Engine::start(config, paths).map_err(|e| e.to_string())?;
            Ok((Box::new(engine) as Box<dyn EngineHandle>, events))
        }))
    }
}

impl EngineHost {
    fn with_factory(factory: Box<Factory>) -> Self {
        EngineHost {
            inner: Arc::new(Inner {
                factory,
                engine: Mutex::default(),
                publishing: Mutex::default(),
                status: Mutex::default(),
                settings: Mutex::default(),
                games: Mutex::default(),
                hotkeys_suspended: AtomicBool::new(false),
                closed: AtomicBool::new(false),
            }),
        }
    }

    fn running(&self) -> bool {
        lock(&self.inner.status).running
    }

    /// The state of the engine.
    pub fn status(&self) -> EngineStatus {
        lock(&self.inner.status).clone()
    }

    /// The hotkeys of the settings last given to the engine (the default
    /// ones before any), as the menu shows them. Never waits.
    pub fn hotkeys(&self) -> HotkeyConfig {
        match &*lock(&self.inner.settings) {
            Some((config, _)) => config.hotkeys.clone(),
            None => HotkeyConfig::default(),
        }
    }

    /// `[sessions]` of the settings last given to the engine (the default
    /// ones before any). Never waits.
    pub fn sessions_config(&self) -> SessionsConfig {
        match &*lock(&self.inner.settings) {
            Some((config, _)) => config.sessions,
            None => SessionsConfig::default(),
        }
    }

    /// Handles one event of the engine: the state takes it and is told
    /// (under `publishing`), then the toast, then the library, whose lock
    /// may be busy: a toast tells that the key press worked.
    fn dispatch(&self, event: &EngineEvent, sink: &impl EventSink) {
        match event {
            EngineEvent::Error(message) => tracing::error!("engine: {message}"),
            EngineEvent::Warning(message) => tracing::warn!("engine: {message}"),
            other => tracing::info!("engine: {other:?}"),
        }
        let game_exe = {
            let _publishing = lock(&self.inner.publishing);
            let now = {
                let mut status = lock(&self.inner.status);
                status.apply(event);
                status.clone()
            };
            sink.tray(&now);
            sink.status(&now);
            now.game_exe
        };
        if let Some(message) = refusal(event) {
            sink.failed(&message);
        }
        if not_enlarged(event) {
            sink.not_enlarged();
        }
        if let EngineEvent::GameStarted { name, exe, .. } = event {
            let game = ToastGame {
                name: name.clone(),
                exe: Some(exe.clone()),
            };
            lock(&self.inner.games).insert(sanitize_name(name).to_lowercase(), game);
        }
        if let Some(mut toast) = toast_for(event) {
            if matches!(event, EngineEvent::BufferStarted { .. }) {
                toast = toast.of_game(game_exe.as_deref());
            } else if let Some(game) = &mut toast.game
                && let Some(seen) = lock(&self.inner.games).get(&game.name.to_lowercase())
            {
                // A media: named after its folder so far.
                *game = seen.clone();
            }
            sink.toast(toast);
        }
        // After the state: the shares read the game from it.
        if matches!(
            event,
            EngineEvent::GameStarted { .. } | EngineEvent::GameStopped { .. }
        ) {
            sink.game_changed();
        }
        match event {
            EngineEvent::GameStarted { name, exe, pid } => {
                sink.game_started(exe, *pid);
                sink.play_started(name, exe);
            }
            EngineEvent::GameStopped { .. } => sink.play_stopped(),
            _ => {}
        }
        if let Some(path) = media_path(event) {
            sink.media(path);
        }
    }

    /// Tooltip, menu and `engine-status` for the state as it is now. The
    /// caller holds neither the engine lock nor the `config` lock of the
    /// [`AppState`].
    fn publish(&self, sink: &impl EventSink) {
        let _publishing = lock(&self.inner.publishing);
        let status = self.status();
        sink.tray(&status);
        sink.status(&status);
    }

    /// Tells the icon and the windows the state, the hotkeys and the name of
    /// the app as they are now, e.g. after the settings changed. Never waits for the engine;
    /// the caller must not hold the `config` lock of the [`AppState`].
    pub fn republish(&self, app: &AppHandle) {
        self.publish(&AppSink(app.clone()));
        crate::windows::retitle(app);
    }

    /// The engine does not run because of `message` (invalid settings…):
    /// state, windows told, toast. May wait for an engine being started
    /// (the state it leaves must not be replaced halfway): from the UI
    /// thread only while none can be, as at startup.
    pub fn fail(&self, app: &AppHandle, message: String) {
        self.fail_with(&AppSink(app.clone()), message);
    }

    fn fail_with(&self, sink: &impl EventSink, message: String) {
        {
            let _slot = lock(&self.inner.engine);
            self.set_failed(&message);
        }
        self.tell_failure(sink, message);
    }

    /// The state becomes "stopped because of `message`". With the engine
    /// lock held: an engine started right after replaces this state, never
    /// the other way round.
    fn set_failed(&self, message: &str) {
        tracing::error!("engine not running: {message}");
        *lock(&self.inner.status) = EngineStatus {
            error: Some(message.into()),
            ..EngineStatus::default()
        };
    }

    /// After [`set_failed`](Self::set_failed), once the engine lock is
    /// released: the state as it is now (an engine may have been started
    /// since) to the icon and the windows, and the reason in a toast.
    fn tell_failure(&self, sink: &impl EventSink, message: String) {
        self.publish(sink);
        sink.toast(Toast::error(message));
    }

    /// Starts the engine on the `clipper-app-start` thread and returns at
    /// once. Success: the engine is kept and its events are read; failure:
    /// [`fail`](Self::fail). If an engine runs already, it takes `config`
    /// instead.
    pub fn start(&self, app: &AppHandle, config: Config, paths: ConfigPaths) {
        self.start_with(AppSink(app.clone()), config, paths);
    }

    fn start_with(&self, sink: impl EventSink, config: Config, paths: ConfigPaths) {
        let host = self.clone();
        let thread_sink = sink.clone();
        let spawned = std::thread::Builder::new()
            .name("clipper-app-start".into())
            .spawn(move || host.start_blocking(&thread_sink, config, paths));
        if let Err(e) = spawned {
            self.fail_with(&sink, format!("clipper-app-start: {e}"));
        }
    }

    fn start_blocking(&self, sink: &impl EventSink, config: Config, paths: ConfigPaths) {
        let mut slot = lock(&self.inner.engine);
        if self.inner.closed.load(Ordering::SeqCst) {
            return;
        }
        if self.running()
            && let Some(engine) = slot.engine.as_mut()
        {
            // Two starts in a row (settings saved twice): the second one
            // only brings newer settings.
            let applied = self.apply_to(engine.as_mut(), config);
            drop(slot);
            match applied {
                Ok(()) => self.publish(sink),
                Err(message) => sink.toast(Toast::error(message)),
            }
            return;
        }
        // An engine that ended, if any.
        slot.engine = None;
        // Started on purpose: should it die, it is restarted once like the
        // first one, however recent the last automatic restart.
        slot.restarted_at = None;
        let started = self.start_locked(&mut slot, sink, config, paths);
        if let Err(message) = &started {
            self.set_failed(message);
        }
        drop(slot);
        match started {
            Ok(()) => {
                tracing::info!("engine started");
                self.publish(sink);
            }
            Err(message) => self.tell_failure(sink, message),
        }
    }

    /// Starts an engine into the empty `slot` and has its events read. On
    /// an error nothing runs; the caller resets the state before it
    /// releases the engine lock ([`set_failed`](Self::set_failed)), then
    /// tells why ([`tell_failure`](Self::tell_failure)).
    fn start_locked(
        &self,
        slot: &mut Slot,
        sink: &impl EventSink,
        config: Config,
        paths: ConfigPaths,
    ) -> Result<(), String> {
        // Even if it does not start: the menu shows the hotkeys wanted.
        *lock(&self.inner.settings) = Some((config.clone(), paths.clone()));
        let (mut engine, events) = (self.inner.factory)(config, paths)?;
        slot.generation += 1;
        let generation = slot.generation;
        // In this order:
        // 1. the state says "running" before the events are read, since
        //    the end of the engine is told by the event thread and must
        //    come after;
        // 2. the event thread is spawned; should that fail, the engine is
        //    stopped here (its hotkeys released) before the error is
        //    returned, and the caller's `set_failed` replaces the state of 1;
        // 3. the engine is put in the slot, still under the engine lock:
        //    an event thread that already saw the queue close waits for
        //    this lock and finds its own engine there.
        *lock(&self.inner.status) = EngineStatus {
            running: true,
            ..EngineStatus::default()
        };
        let host = self.clone();
        let thread_sink = sink.clone();
        let spawned = std::thread::Builder::new()
            .name("clipper-app-events".into())
            .spawn(move || host.read_events(thread_sink, events, generation));
        if let Err(e) = spawned {
            engine.stop();
            return Err(format!("clipper-app-events: {e}"));
        }
        if self.inner.hotkeys_suspended.load(Ordering::SeqCst) {
            let _ = engine.suspend_hotkeys(true);
        }
        slot.engine = Some(engine);
        Ok(())
    }

    /// The `clipper-app-events` thread: until the engine ends.
    fn read_events(&self, sink: impl EventSink, events: Receiver<EngineEvent>, generation: u64) {
        for event in events {
            self.dispatch(&event, &sink);
        }
        self.engine_ended(&sink, generation);
    }

    /// The event queue of engine `generation` closed. On purpose
    /// ([`shutdown`](Self::shutdown)): nothing to do. Else its thread died,
    /// and the handle left in the slot would keep the hotkeys registered
    /// with nothing behind them: it is dropped, and another engine is
    /// started with the same settings, unless that was just tried.
    fn engine_ended(&self, sink: &impl EventSink, generation: u64) {
        let mut slot = lock(&self.inner.engine);
        if self.inner.closed.load(Ordering::SeqCst) {
            tracing::info!("engine stopped");
            *lock(&self.inner.status) = EngineStatus::default();
            return;
        }
        if slot.generation != generation {
            return;
        }
        tracing::error!("the engine thread ended unexpectedly");
        // Releases its hotkeys.
        slot.engine = None;
        let now = Instant::now();
        let settings = lock(&self.inner.settings).clone();
        let restarted = match (after_death(slot.restarted_at, now), settings) {
            (AfterDeath::Restart, Some((config, paths))) => {
                slot.restarted_at = Some(now);
                self.start_locked(&mut slot, sink, config, paths)
                    .map_err(engine_stopped)
            }
            _ => Err(engine_stopped(tr("error.engine.died_again", &[]))),
        };
        if let Err(message) = &restarted {
            self.set_failed(message);
        }
        drop(slot);
        match restarted {
            Ok(()) => {
                tracing::info!("engine restarted");
                sink.toast(Toast::info(tr("toast.engine_restarted", &[])));
                self.publish(sink);
            }
            Err(message) => self.tell_failure(sink, message),
        }
    }

    /// `config` given to a running engine; kept as the settings in use if
    /// it takes them.
    ///
    /// Applying settings registers the hotkeys again, whether it succeeds
    /// or not, so they are released again if the hotkey picker is still
    /// open. Ruling of the controller, which overrides finding F18 of the
    /// preflight ("apply_config ends the suspension"): the picker's
    /// suspension lasts until the picker ends it.
    fn apply_to(&self, engine: &mut dyn EngineHandle, config: Config) -> Result<(), String> {
        let applied = engine.apply_config(config.clone());
        if self.inner.hotkeys_suspended.load(Ordering::SeqCst) {
            let _ = engine.suspend_hotkeys(true);
        }
        if applied.is_ok()
            && let Some((in_use, _)) = lock(&self.inner.settings).as_mut()
        {
            *in_use = config;
        }
        applied
    }

    /// [`apply_config`](Self::apply_config) when an engine runs; `None`
    /// when none does.
    fn apply_running(&self, config: Config) -> Option<Result<(), String>> {
        let mut slot = lock(&self.inner.engine);
        if !self.running() {
            return None;
        }
        let engine = slot.engine.as_mut()?;
        Some(self.apply_to(engine.as_mut(), config))
    }

    /// Gives new settings to the engine. Running: waits until it has taken
    /// them (up to a recorder start: not for the UI thread) and returns its
    /// refusal, e.g. a hotkey taken by another program; nothing of `config`
    /// is applied then. Not running: starts it ([`start`](Self::start)) and
    /// returns `Ok` at once; a failure comes as a toast and in the state.
    ///
    /// The caller must not hold the `config` lock of the [`AppState`].
    pub fn apply_config(&self, app: &AppHandle, config: Config) -> Result<(), String> {
        let sink = AppSink(app.clone());
        match self.apply_running(config.clone()) {
            Some(applied) => {
                if applied.is_ok() {
                    // The menu shows the new hotkeys.
                    self.publish(&sink);
                }
                applied
            }
            None => {
                let paths = app.state::<AppState>().paths.clone();
                self.start_with(sink, config, paths);
                Ok(())
            }
        }
    }

    /// Gives new settings to the engine if one runs, as
    /// [`apply_config`](Self::apply_config) does; `None` when none runs
    /// (nothing is started). Not for the UI thread; the caller must not
    /// hold the `config` lock of the [`AppState`].
    pub fn apply_if_running(&self, app: &AppHandle, config: Config) -> Option<Result<(), String>> {
        let applied = self.apply_running(config)?;
        if applied.is_ok() {
            // The menu shows the new hotkeys.
            self.publish(&AppSink(app.clone()));
        }
        Some(applied)
    }

    /// Asks the engine for `action`, as its hotkey would. May wait for
    /// settings being applied: not for the UI thread.
    pub fn request(&self, action: EngineAction) -> Result<(), String> {
        if !self.running() {
            return Err(not_running());
        }
        match lock(&self.inner.engine).engine.as_ref() {
            Some(engine) => {
                engine.request(action);
                Ok(())
            }
            None => Err(not_running()),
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
            && let Some(engine) = slot.engine.as_mut()
        {
            return engine.suspend_hotkeys(suspended);
        }
        Ok(())
    }

    /// Stops the engine for good, waiting for the clips and screenshots
    /// being written. Does nothing the second time.
    pub fn shutdown(&self) {
        self.inner.closed.store(true, Ordering::SeqCst);
        // Stopped outside the lock.
        let engine = lock(&self.inner.engine).engine.take();
        if let Some(engine) = engine {
            engine.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc::{SyncSender, sync_channel};

    use clipper_core::config::profile::ProfileOverrides;
    use clipper_core::engine::{NO_BUFFER, SETTINGS_PENDING, StopReason};
    use clipper_core::mux::ClipInfo;
    use clipper_core::settings::Codec;

    use super::*;

    type Queue = Arc<Mutex<Option<SyncSender<EngineEvent>>>>;

    /// A fake engine factory and a sink that records, in order, what the
    /// engines were asked and what the app would have shown.
    #[derive(Clone, Default)]
    struct Fake {
        log: Arc<Mutex<Vec<String>>>,
        /// The event queue of every engine started; emptied when it ends.
        queues: Arc<Mutex<Vec<Queue>>>,
        refuse_apply: Arc<AtomicBool>,
        refuse_start: Arc<AtomicBool>,
    }

    struct FakeEngine {
        fake: Fake,
        queue: Queue,
    }

    impl EngineHandle for FakeEngine {
        fn apply_config(&mut self, config: Config) -> Result<(), String> {
            self.fake.note(format!("apply {}", config.hotkeys.clip));
            if self.fake.refuse_apply.load(Ordering::SeqCst) {
                Err("hotkey taken".into())
            } else {
                Ok(())
            }
        }

        fn suspend_hotkeys(&mut self, suspended: bool) -> Result<(), String> {
            self.fake.note(format!("suspend {suspended}"));
            Ok(())
        }

        fn request(&self, action: EngineAction) {
            self.fake.note(format!("request {action:?}"));
        }

        fn stop(self: Box<Self>) {
            self.fake.note("stop");
        }
    }

    impl Drop for FakeEngine {
        fn drop(&mut self) {
            // As the real one: its event queue closes with it.
            self.queue.lock().unwrap().take();
            self.fake.note("drop");
        }
    }

    impl EventSink for Fake {
        fn tray(&self, _status: &EngineStatus) {}

        fn toast(&self, toast: Toast) {
            self.note(format!("toast {}", toast.body));
        }

        fn status(&self, _status: &EngineStatus) {}

        fn media(&self, path: &Path) {
            self.note(format!("media {}", path.display()));
        }

        fn game_changed(&self) {
            self.note("game changed");
        }
    }

    impl Fake {
        fn note(&self, line: impl Into<String>) {
            self.log.lock().unwrap().push(line.into());
        }

        fn log(&self) -> Vec<String> {
            self.log.lock().unwrap().clone()
        }

        fn count(&self, line: &str) -> usize {
            self.log().iter().filter(|l| *l == line).count()
        }

        fn host(&self) -> EngineHost {
            let fake = self.clone();
            EngineHost::with_factory(Box::new(move |_config, _paths| {
                if fake.refuse_start.load(Ordering::SeqCst) {
                    return Err("no encoder".into());
                }
                fake.note("start");
                let (sender, events) = sync_channel(8);
                let queue: Queue = Arc::new(Mutex::new(Some(sender)));
                fake.queues.lock().unwrap().push(Arc::clone(&queue));
                let engine = FakeEngine {
                    fake: fake.clone(),
                    queue,
                };
                Ok((Box::new(engine) as Box<dyn EngineHandle>, events))
            }))
        }

        /// A started host, its engine running.
        fn started(&self) -> EngineHost {
            let host = self.host();
            host.start_with(self.clone(), Config::default(), paths());
            wait_until("the engine runs", || host.status().running);
            host
        }

        /// What the engine thread does when it panics: its queue closes,
        /// the handle stays where it is.
        fn kill_engine(&self) {
            let queues = self.queues.lock().unwrap();
            queues.last().unwrap().lock().unwrap().take();
        }

        fn send(&self, event: EngineEvent) {
            let queues = self.queues.lock().unwrap();
            let queue = queues.last().unwrap().lock().unwrap();
            queue.as_ref().unwrap().send(event).unwrap();
        }
    }

    fn paths() -> ConfigPaths {
        ConfigPaths {
            dir: PathBuf::from("unused"),
        }
    }

    fn wait_until(what: &str, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting until {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn with_clip_hotkey(clip: &str) -> Config {
        let mut config = Config::default();
        config.hotkeys.clip = clip.into();
        config
    }

    /// Records what the event thread does with one event, in order.
    #[derive(Clone, Default)]
    struct Recorded(Arc<Mutex<Vec<String>>>);

    impl EventSink for Recorded {
        fn tray(&self, status: &EngineStatus) {
            let buffer = status.buffer.is_some();
            self.0.lock().unwrap().push(format!("tray buffer={buffer}"));
        }

        fn toast(&self, toast: Toast) {
            self.0
                .lock()
                .unwrap()
                .push(format!("toast {}", toast.title));
            if let Some(game) = toast.game {
                let exe = game.exe.unwrap_or_default();
                self.0
                    .lock()
                    .unwrap()
                    .push(format!("toast game {} [{exe}]", game.name));
            }
        }

        fn status(&self, status: &EngineStatus) {
            let pending = status.pending_settings;
            self.0
                .lock()
                .unwrap()
                .push(format!("status pending={pending}"));
        }

        fn media(&self, path: &Path) {
            self.0
                .lock()
                .unwrap()
                .push(format!("media {}", path.display()));
        }

        fn game_changed(&self) {
            self.0.lock().unwrap().push("shares game".into());
        }

        fn play_started(&self, game: &str, exe: &str) {
            self.0.lock().unwrap().push(format!("play {game} {exe}"));
        }

        fn play_stopped(&self) {
            self.0.lock().unwrap().push("play stopped".into());
        }

        fn failed(&self, message: &str) {
            self.0.lock().unwrap().push(format!("failed {message}"));
        }
    }

    fn dispatched(host: &EngineHost, event: EngineEvent) -> Vec<String> {
        let sink = Recorded::default();
        host.dispatch(&event, &sink);
        sink.0.lock().unwrap().clone()
    }

    fn buffer_started() -> EngineEvent {
        EngineEvent::BufferStarted {
            target: "Bureau (monitor 1)".into(),
            width: 1920,
            height: 1080,
            fps: 60,
            codec: Codec::Hevc,
            bitrate_bps: 20_000_000,
            seconds: 120,
            audio_tracks: Vec::new(),
        }
    }

    /// A sink whose first `tray` waits (the UI thread is busy, say) until
    /// it is released, and that keeps the `pending_settings` of the states
    /// sent to the windows, in order.
    #[derive(Clone)]
    struct Gated {
        entered: SyncSender<()>,
        release: Arc<Mutex<Receiver<()>>>,
        waited: Arc<AtomicBool>,
        sent: Arc<Mutex<Vec<bool>>>,
    }

    impl EventSink for Gated {
        fn tray(&self, _status: &EngineStatus) {
            if !self.waited.swap(true, Ordering::SeqCst) {
                self.entered.send(()).unwrap();
                let release = self.release.lock().unwrap();
                let _ = release.recv_timeout(Duration::from_secs(5));
            }
        }

        fn toast(&self, _toast: Toast) {}

        fn status(&self, status: &EngineStatus) {
            self.sent.lock().unwrap().push(status.pending_settings);
        }

        fn media(&self, _path: &Path) {}

        fn game_changed(&self) {}
    }

    #[test]
    fn the_plays_follow_the_events_of_the_games() {
        let host = Fake::default().host();
        let plays = |event| -> Vec<String> {
            let mut lines = dispatched(&host, event);
            lines.retain(|line| line.starts_with("play"));
            lines
        };
        let started = EngineEvent::GameStarted {
            name: "Elden Ring".into(),
            exe: "eldenring.exe".into(),
            pid: 7,
        };
        assert_eq!(plays(started), ["play Elden Ring eldenring.exe"]);
        assert_eq!(plays(buffer_started()), [""; 0]);
        let stopped = EngineEvent::GameStopped {
            name: "Elden Ring".into(),
        };
        assert_eq!(plays(stopped), ["play stopped"]);
        assert_eq!(host.sessions_config(), SessionsConfig::default());
    }

    #[test]
    fn a_publish_never_tells_an_older_state_after_a_newer_one() {
        let host = Fake::default().host();
        host.dispatch(&buffer_started(), &Recorded::default());
        let (entered_tx, entered) = sync_channel(1);
        let (release, release_rx) = sync_channel(1);
        let sink = Gated {
            entered: entered_tx,
            release: Arc::new(Mutex::new(release_rx)),
            waited: Arc::default(),
            sent: Arc::default(),
        };

        // Settings saved: the command publishes the state it read…
        let publisher = {
            let (host, sink) = (host.clone(), sink.clone());
            std::thread::spawn(move || host.publish(&sink))
        };
        entered.recv_timeout(Duration::from_secs(5)).unwrap();
        // … while the engine says that they wait for the next buffer.
        let (done_tx, done) = sync_channel(1);
        let dispatcher = {
            let (host, sink) = (host.clone(), sink.clone());
            std::thread::spawn(move || {
                host.dispatch(&EngineEvent::Warning(SETTINGS_PENDING.into()), &sink);
                let _ = done_tx.send(());
            })
        };
        // The event waits for the publish to be over; should it not, it is
        // given the time to get ahead of it.
        let overtook = done.recv_timeout(Duration::from_millis(150)).is_ok();
        release.send(()).unwrap();
        publisher.join().unwrap();
        dispatcher.join().unwrap();

        assert!(!overtook, "the event was told before the older state");
        assert_eq!(*sink.sent.lock().unwrap(), [false, true]);
        assert!(host.status().pending_settings);
    }

    #[test]
    fn a_failure_is_shown_then_toasted() {
        let host = Fake::default().host();
        let sink = Recorded::default();
        host.fail_with(&sink, "config.toml: line 2".into());
        assert_eq!(
            *sink.0.lock().unwrap(),
            [
                "tray buffer=false",
                "status pending=false",
                "toast Captuwured: error"
            ]
        );
        assert_eq!(
            host.status(),
            EngineStatus {
                error: Some("config.toml: line 2".into()),
                ..EngineStatus::default()
            }
        );
    }

    #[test]
    fn a_start_on_purpose_forgets_the_last_automatic_restart() {
        const RESTARTED: &str = "toast The engine restarted after an error";
        let fake = Fake::default();
        let host = fake.started();
        fake.kill_engine();
        wait_until("the engine is restarted", || fake.count(RESTARTED) == 1);
        fake.kill_engine();
        // The status is set before the toast (`tell_failure`): both waited for.
        wait_until("the host gives up", || {
            host.status()
                .error
                .is_some_and(|e| fake.count(&format!("toast {e}")) == 1)
        });

        // « Redémarrer le moteur », or settings saved.
        host.start_with(fake.clone(), Config::default(), paths());
        wait_until("the engine runs", || host.status().running);
        assert_eq!(fake.count("start"), 3);

        // Dead within the minute of the old automatic restart: that one no
        // longer counts, this engine is restarted once too.
        fake.kill_engine();
        wait_until("the engine is restarted", || fake.count(RESTARTED) == 2);
        assert!(host.status().running);
        assert_eq!(host.status().error, None);
        assert_eq!(fake.count("start"), 4);
    }

    #[test]
    fn a_saved_clip_is_announced_before_it_is_indexed() {
        let host = Fake::default().host();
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
            dispatched(&host, event),
            [
                "tray buffer=false",
                "status pending=false",
                "toast Clip saved",
                r"media C:\lib\Bureau\a.mp4",
            ]
        );
    }

    #[test]
    fn the_toasts_tell_the_game_even_once_it_is_gone() {
        let host = Fake::default().host();
        let told = |event| -> Vec<String> {
            let mut lines = dispatched(&host, event);
            lines.retain(|line| line.starts_with("toast game"));
            lines
        };
        let saved = |folder: &str| EngineEvent::ClipSaved {
            info: ClipInfo {
                path: PathBuf::from(format!(r"C:\lib\{folder}\a.mp4")),
                duration_us: 30_000_000,
                bytes: 1_000,
                start_us: 0,
            },
            elapsed: Duration::from_millis(200),
        };
        let start = |name: &str, exe: &str| EngineEvent::GameStarted {
            name: name.into(),
            exe: exe.into(),
            pid: 7,
        };
        // Windows refuses « : » in a folder: the toast has the real name.
        told(start("Nier: Automata", "nier.exe"));
        let mut buffer = buffer_started();
        if let EngineEvent::BufferStarted { target, .. } = &mut buffer {
            *target = "Nier: Automata".into();
        }
        assert_eq!(told(buffer), ["toast game Nier: Automata [nier.exe]"]);
        told(EngineEvent::GameStopped {
            name: "Nier: Automata".into(),
        });
        told(start("Doom", "doom.exe"));
        // The clip of the game before, saved while another runs.
        assert_eq!(
            told(saved("Nier Automata")),
            ["toast game Nier: Automata [nier.exe]"]
        );
        assert_eq!(told(saved("Doom")), ["toast game Doom [doom.exe]"]);
        assert_eq!(told(saved("Unknown")), ["toast game Unknown []"]);
        assert_eq!(told(saved("Bureau")), [""; 0]);
    }

    #[test]
    fn a_game_change_is_told_to_the_shares_after_the_state() {
        let host = Fake::default().host();
        let started = EngineEvent::GameStarted {
            name: "Star Citizen".into(),
            exe: "StarCitizen.exe".into(),
            pid: 4,
        };
        assert_eq!(
            dispatched(&host, started),
            [
                "tray buffer=false",
                "status pending=false",
                "shares game",
                "play Star Citizen StarCitizen.exe"
            ]
        );
        assert_eq!(host.status().game_exe.as_deref(), Some("StarCitizen.exe"));
        let stopped = EngineEvent::GameStopped {
            name: "Star Citizen".into(),
        };
        assert_eq!(
            dispatched(&host, stopped),
            [
                "tray buffer=false",
                "status pending=false",
                "shares game",
                "play stopped"
            ]
        );
        // Nothing else changes the game.
        assert_eq!(
            dispatched(&host, buffer_started()),
            ["tray buffer=true", "status pending=false"]
        );
    }

    /// The settings of the automatic shares: the default profile shares
    /// nothing; `StarCitizen.exe` shares its clips to Discord, `Game.exe`
    /// its screenshots too, to the default destination.
    fn share_profiles() -> (Config, Vec<GameProfile>) {
        let mut config = Config::default();
        config.share.default_destination = "fireshare".into();
        let profile = |exe: &str, overrides: ProfileOverrides| GameProfile {
            exe: exe.into(),
            name: None,
            overrides,
            file: PathBuf::from(format!(r"C:\profiles\{exe}.toml")),
        };
        let profiles = vec![
            profile(
                "StarCitizen.exe",
                ProfileOverrides {
                    upload_auto: Some(true),
                    share_destination: Some("discord".into()),
                    ..ProfileOverrides::default()
                },
            ),
            profile(
                "Game.exe",
                ProfileOverrides {
                    upload_auto: Some(true),
                    upload_screenshots: Some(true),
                    ..ProfileOverrides::default()
                },
            ),
        ];
        (config, profiles)
    }

    #[test]
    fn auto_upload_follows_the_profile_of_the_running_game() {
        let (mut config, profiles) = share_profiles();
        let auto = |config: &Config, exe: Option<&str>| {
            auto_destination(config, &profiles, exe, MediaKind::Clip, false)
        };
        // No game, or a game without a profile: the default profile.
        assert_eq!(auto(&config, None), None);
        assert_eq!(auto(&config, Some("Other.exe")), None);
        // The profile of the game, case ignored.
        assert_eq!(
            auto(&config, Some("starcitizen.EXE")).as_deref(),
            Some("discord")
        );
        // No destination of its own: the default one.
        assert_eq!(
            auto(&config, Some("Game.exe")).as_deref(),
            Some("fireshare")
        );
        // The default profile asks for it: every game without a profile.
        config.profile.upload_auto = Some(true);
        config.share.default_destination = "discord".into();
        assert_eq!(auto(&config, None).as_deref(), Some("discord"));
        assert_eq!(auto(&config, Some("Other.exe")).as_deref(), Some("discord"));
        // A game profile can say no.
        let mut quiet = profiles.clone();
        quiet[0].overrides.upload_auto = Some(false);
        assert_eq!(
            auto_destination(
                &config,
                &quiet,
                Some("StarCitizen.exe"),
                MediaKind::Clip,
                false
            ),
            None
        );
    }

    #[test]
    fn screenshots_go_only_with_upload_screenshots() {
        let (config, profiles) = share_profiles();
        let auto = |exe: &str, kind| auto_destination(&config, &profiles, Some(exe), kind, false);
        // Clips only.
        assert_eq!(
            auto("StarCitizen.exe", MediaKind::Clip).as_deref(),
            Some("discord")
        );
        assert_eq!(auto("StarCitizen.exe", MediaKind::Screenshot), None);
        // Screenshots too.
        assert_eq!(
            auto("Game.exe", MediaKind::Screenshot).as_deref(),
            Some("fireshare")
        );
        // Screenshots alone: their own key, without `upload_auto`.
        let mut shots = profiles.clone();
        shots[1].overrides.upload_auto = Some(false);
        let only = |kind| auto_destination(&config, &shots, Some("Game.exe"), kind, false);
        assert_eq!(only(MediaKind::Clip), None);
        assert_eq!(only(MediaKind::Screenshot).as_deref(), Some("fireshare"));
    }

    #[test]
    fn an_sxcu_without_public_ok_is_never_auto() {
        let (mut config, mut profiles) = share_profiles();
        profiles[1].overrides.share_destination = Some("sxcu:catbox.moe".into());
        let auto = |config: &Config, kind| {
            auto_destination(config, &profiles, Some("Game.exe"), kind, false)
        };
        assert_eq!(auto(&config, MediaKind::Clip), None);
        assert_eq!(auto(&config, MediaKind::Screenshot), None);
        // Another uploader accepted is not this one.
        config.share.public_ok = vec!["0x0.st".into()];
        assert_eq!(auto(&config, MediaKind::Clip), None);
        config.share.public_ok.push("catbox.moe".into());
        assert_eq!(
            auto(&config, MediaKind::Clip).as_deref(),
            Some("sxcu:catbox.moe")
        );
        assert_eq!(
            auto(&config, MediaKind::Screenshot).as_deref(),
            Some("sxcu:catbox.moe")
        );
    }

    #[test]
    fn a_fireshare_that_refuses_images_still_takes_the_clips() {
        let (config, profiles) = share_profiles();
        let auto = |kind| auto_destination(&config, &profiles, Some("Game.exe"), kind, true);
        assert_eq!(auto(MediaKind::Screenshot), None);
        assert_eq!(auto(MediaKind::Clip).as_deref(), Some("fireshare"));
    }

    #[test]
    fn the_state_shown_is_the_one_after_the_event() {
        let host = Fake::default().host();
        assert_eq!(
            dispatched(&host, buffer_started()),
            ["tray buffer=true", "status pending=false"]
        );
        assert_eq!(
            dispatched(&host, EngineEvent::Warning(SETTINGS_PENDING.into())),
            ["tray buffer=true", "status pending=true"]
        );
        assert!(host.status().pending_settings);
        let stopped = EngineEvent::BufferStopped {
            reason: StopReason::Toggled,
        };
        assert_eq!(
            dispatched(&host, stopped),
            ["tray buffer=false", "status pending=false"]
        );
    }

    #[test]
    fn a_warning_of_a_key_press_is_a_toast_and_no_file() {
        let host = Fake::default().host();
        assert_eq!(
            dispatched(&host, EngineEvent::Warning(NO_BUFFER.into())),
            [
                "tray buffer=false",
                "status pending=false",
                "failed No buffer running",
                "toast Captuwured"
            ]
        );
    }

    #[test]
    fn without_an_engine_a_request_is_refused() {
        let host = Fake::default().host();
        assert_eq!(
            host.request(EngineAction::SaveClip),
            Err("The engine isn't running".to_string())
        );
        assert_eq!(host.status(), EngineStatus::default());
        assert_eq!(host.hotkeys(), HotkeyConfig::default());
    }

    #[test]
    fn without_an_engine_suspending_the_hotkeys_is_not_an_error() {
        let host = Fake::default().host();
        assert_eq!(host.suspend_hotkeys(true), Ok(()));
        assert!(host.inner.hotkeys_suspended.load(Ordering::SeqCst));
        assert_eq!(host.suspend_hotkeys(false), Ok(()));
        assert!(!host.inner.hotkeys_suspended.load(Ordering::SeqCst));
        assert_eq!(host.apply_running(Config::default()), None);
    }

    #[test]
    fn shutting_down_twice_is_harmless() {
        let host = Fake::default().host();
        host.shutdown();
        host.shutdown();
        assert_eq!(
            host.request(EngineAction::ToggleBuffer),
            Err("The engine isn't running".to_string())
        );
    }

    #[test]
    fn an_engine_is_started_driven_and_stopped() {
        let fake = Fake::default();
        let host = fake.started();
        assert_eq!(host.status().error, None);
        assert_eq!(host.request(EngineAction::SaveClip), Ok(()));
        fake.send(EngineEvent::Warning(NO_BUFFER.into()));
        wait_until("the event is handled", || {
            fake.count("toast No buffer running") == 1
        });

        host.shutdown();
        wait_until("the event thread ends", || !host.status().running);
        assert_eq!(host.status(), EngineStatus::default());
        assert_eq!(
            fake.log(),
            [
                "start",
                "request SaveClip",
                "toast No buffer running",
                "stop",
                "drop"
            ],
            "stopped on purpose: no restart, no error toast"
        );
        // Nothing starts once the app is exiting.
        host.start_with(fake.clone(), Config::default(), paths());
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(fake.count("start"), 1);
    }

    #[test]
    fn an_engine_that_cannot_start_is_reported() {
        let fake = Fake::default();
        fake.refuse_start.store(true, Ordering::SeqCst);
        let host = fake.host();
        host.start_with(fake.clone(), with_clip_hotkey("Ctrl+K"), paths());
        // The status is set before the toast is shown (`tell_failure`, once
        // the engine lock is released): the toast is what is waited for.
        wait_until("the failure is told", || !fake.log().is_empty());
        assert_eq!(
            host.status(),
            EngineStatus {
                error: Some("no encoder".into()),
                ..EngineStatus::default()
            }
        );
        assert_eq!(fake.log(), ["toast no encoder"]);
        // The menu shows the hotkeys that were wanted.
        assert_eq!(host.hotkeys().clip, "Ctrl+K");

        // Started later (settings fixed, or the menu entry).
        fake.refuse_start.store(false, Ordering::SeqCst);
        host.start_with(fake.clone(), Config::default(), paths());
        wait_until("the engine runs", || host.status().running);
        assert_eq!(host.status().error, None);
    }

    #[test]
    fn a_dead_engine_is_restarted_once_then_given_up() {
        let fake = Fake::default();
        let host = fake.started();
        host.apply_running(with_clip_hotkey("Ctrl+K"))
            .unwrap()
            .unwrap();

        fake.kill_engine();
        wait_until("the engine is restarted", || {
            fake.count("toast The engine restarted after an error") == 1
        });
        assert_eq!(
            fake.log(),
            [
                "start",
                "apply Ctrl+K",
                // The dead handle: its hotkeys are released.
                "drop",
                "start",
                "toast The engine restarted after an error"
            ]
        );
        assert!(host.status().running);
        assert_eq!(host.status().error, None);
        // With the settings in use, not those of the first start.
        assert_eq!(host.hotkeys().clip, "Ctrl+K");
        assert_eq!(host.request(EngineAction::Screenshot), Ok(()));

        // Dead again right away: not started a third time.
        fake.kill_engine();
        // The status is set before the toast (`tell_failure`): both waited for.
        wait_until("the host gives up", || {
            host.status()
                .error
                .is_some_and(|e| fake.count(&format!("toast {e}")) == 1)
        });
        let status = host.status();
        assert!(!status.running);
        let error = status.error.unwrap();
        assert!(error.starts_with("The engine stopped: "), "{error}");
        assert_eq!(fake.count("start"), 2);
        assert_eq!(fake.count("drop"), 2, "no handle is left holding hotkeys");
        assert_eq!(fake.count(&format!("toast {error}")), 1);
        assert_eq!(
            host.request(EngineAction::SaveClip),
            Err("The engine isn't running".to_string())
        );

        // The menu entry: a start by hand works again.
        host.start_with(fake.clone(), Config::default(), paths());
        wait_until("the engine runs", || host.status().running);
        assert_eq!(fake.count("start"), 3);
    }

    #[test]
    fn a_restart_that_fails_is_final() {
        let fake = Fake::default();
        let host = fake.started();
        fake.refuse_start.store(true, Ordering::SeqCst);
        fake.kill_engine();
        // The status is set before the toast (`tell_failure`): both waited for.
        wait_until("the host gives up", || {
            host.status()
                .error
                .is_some_and(|e| fake.count(&format!("toast {e}")) == 1)
        });
        assert_eq!(
            host.status().error.as_deref(),
            Some("The engine stopped: no encoder")
        );
        assert_eq!(fake.count("drop"), 1);
    }

    #[test]
    fn an_engine_dies_again_only_within_a_minute_of_its_restart() {
        let now = Instant::now();
        assert_eq!(after_death(None, now), AfterDeath::Restart);
        let ago = |seconds| Some(now - Duration::from_secs(seconds));
        assert_eq!(after_death(ago(0), now), AfterDeath::GiveUp);
        assert_eq!(after_death(ago(59), now), AfterDeath::GiveUp);
        assert_eq!(after_death(ago(60), now), AfterDeath::Restart);
        assert_eq!(after_death(ago(3600), now), AfterDeath::Restart);
    }

    #[test]
    fn refused_settings_are_not_kept_and_the_refusal_is_returned() {
        let fake = Fake::default();
        let host = fake.started();
        fake.refuse_apply.store(true, Ordering::SeqCst);
        assert_eq!(
            host.apply_running(with_clip_hotkey("Ctrl+K")),
            Some(Err("hotkey taken".to_string()))
        );
        assert_eq!(host.hotkeys(), HotkeyConfig::default());

        fake.refuse_apply.store(false, Ordering::SeqCst);
        assert_eq!(host.apply_running(with_clip_hotkey("Ctrl+K")), Some(Ok(())));
        assert_eq!(host.hotkeys().clip, "Ctrl+K");
        assert_eq!(fake.count("suspend true"), 0);
    }

    #[test]
    fn the_hotkeys_stay_released_while_the_picker_is_open() {
        let fake = Fake::default();
        let host = fake.host();
        // Picker opened while the engine was not running.
        host.suspend_hotkeys(true).unwrap();
        host.start_with(fake.clone(), Config::default(), paths());
        wait_until("the engine runs", || host.status().running);
        assert_eq!(fake.log(), ["start", "suspend true"]);

        // Applying settings registers them again: released again, whether
        // the engine took the settings or not.
        host.apply_running(Config::default()).unwrap().unwrap();
        fake.refuse_apply.store(true, Ordering::SeqCst);
        host.apply_running(with_clip_hotkey("Ctrl+K"))
            .unwrap()
            .unwrap_err();
        assert_eq!(
            fake.log()[2..],
            [
                "apply Alt+F10",
                "suspend true",
                "apply Ctrl+K",
                "suspend true"
            ]
        );

        host.suspend_hotkeys(false).unwrap();
        fake.refuse_apply.store(false, Ordering::SeqCst);
        host.apply_running(Config::default()).unwrap().unwrap();
        assert_eq!(fake.log()[6..], ["suspend false", "apply Alt+F10"]);
    }
}
