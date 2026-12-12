//! Session engine: game detection, profiles, the recorder, clips and
//! screenshots, behind one thread (`clipper-engine`) that the CLI daemon
//! and the app drive with [`Engine::request`] and the hotkeys, and that
//! reports through [`EngineEvent`]s.
//!
//! The decisions are in [`state`] (pure logic); this module carries them
//! out. The engine thread polls the [`Detector`] once per second and waits
//! for requests in between. Whatever may take long runs on a thread of its
//! own: clip saving (`clipper-save`) and screenshots (`clipper-shot`,
//! hotsampling may take seconds).

mod state;

use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, IsWindow, MB_ICONHAND, MB_OK, MESSAGEBOX_STYLE,
};

use crate::CoreError;
use crate::capture::{CaptureTarget, list_monitors};
use crate::config::profile::{GameProfile, Profile, find_profile, load_game_profiles, resolve};
use crate::config::{Config, ConfigPaths};
use crate::display::{
    HDR_WARNING, hdr_active, init_dpi_awareness, monitor_of_window, monitor_or_primary,
    monitor_under_cursor,
};
use crate::game::probe::client_rect_on_screen;
use crate::game::{Detector, GameEvent, GameLists};
use crate::hotkey::HotkeyListener;
use crate::hotsample::hotsample_screenshot;
use crate::library::{DESKTOP_NAME, default_library_dir, media_dir};
use crate::mux::ClipInfo;
use crate::recorder::Recorder;
use crate::screenshot::{
    BgraImage, ScreenshotInfo, capture_once, copy_to_clipboard, encode_png, save_png,
};
use crate::settings::{AudioSettings, Codec, Track};
use state::{
    Action, ClipSource, Input, RecordTarget, SessionState, keeps_older_buffer, pick_clip_source,
};

/// What the engine can be asked to do, by a hotkey or by the app (menu of
/// the notification area).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineAction {
    /// Save the replay buffer as a clip.
    SaveClip,
    /// Take a screenshot: of the game, or of the monitor under the cursor.
    Screenshot,
    /// Start or stop the buffer (of the game, or of the desktop).
    ToggleBuffer,
}

/// Why the buffer stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// Turned off by the user.
    Toggled,
    /// The game ended; its buffer stays saveable for 60 s.
    GameExited,
    /// Another recording takes its place (a game over the desktop, a new
    /// window of the game).
    Replaced,
    /// The recorder stopped on this error.
    Failed(String),
}

/// What the engine reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    GameStarted {
        name: String,
        exe: String,
        pid: u32,
    },
    GameStopped {
        name: String,
    },
    BufferStarted {
        /// What is recorded: the game's name, `<name> (monitor N)` when its
        /// window could not be captured, `Bureau (monitor N)`.
        target: String,
        /// Encoded size.
        width: u32,
        height: u32,
        fps: u32,
        codec: Codec,
        bitrate_bps: u64,
        /// Length of the buffer.
        seconds: u32,
        audio_tracks: Vec<String>,
    },
    BufferStopped {
        reason: StopReason,
    },
    ClipSaved {
        info: ClipInfo,
        elapsed: Duration,
    },
    ScreenshotSaved {
        info: ScreenshotInfo,
        /// Also copied to the clipboard.
        clipboard: bool,
        /// Taken larger than the screen ([`crate::hotsample`]).
        hotsampled: bool,
        elapsed: Duration,
    },
    Warning(String),
    Error(String),
}

/// Ids of the three hotkeys, in [`Config::hotkeys`] order.
const HOTKEY_CLIP: u32 = 1;
const HOTKEY_SCREENSHOT: u32 = 2;
const HOTKEY_TOGGLE: u32 = 3;

/// Detection poll, profile and recorder checks.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

enum Request {
    Action(EngineAction),
    Stop,
}

/// A running session engine. Stops when [`stop`](Self::stop)ped or
/// dropped.
pub struct Engine {
    requests: Sender<Request>,
    thread: Option<JoinHandle<()>>,
    hotkeys: Option<HotkeyListener>,
    forwarder: Option<JoinHandle<()>>,
}

impl Engine {
    /// Starts the engine with `config` (read by
    /// [`crate::config::load_config`]); the game profiles are read from
    /// `paths`. Fails if a hotkey is invalid or taken by another program,
    /// or if the library folder cannot be found.
    ///
    /// Makes the process per-monitor DPI aware, which the detection and
    /// hotsampling need.
    pub fn start(
        config: Config,
        paths: ConfigPaths,
    ) -> Result<(Engine, Receiver<EngineEvent>), CoreError> {
        init_dpi_awareness();
        let [clip, screenshot, toggle] = config.hotkeys()?;
        let library = match &config.library_dir {
            Some(dir) => dir.clone(),
            None => default_library_dir()?,
        };
        let (events_tx, events_rx) = mpsc::channel();
        let (requests_tx, requests_rx) = mpsc::channel();

        let (hotkeys, presses) = HotkeyListener::spawn(vec![
            (HOTKEY_CLIP, clip),
            (HOTKEY_SCREENSHOT, screenshot),
            (HOTKEY_TOGGLE, toggle),
        ])?;
        // Hotkeys and requests reach the engine through one channel.
        let forwarder = {
            let requests = requests_tx.clone();
            std::thread::Builder::new()
                .name("clipper-hotkeys-fwd".into())
                .spawn(move || {
                    for id in presses {
                        let action = match id {
                            HOTKEY_CLIP => EngineAction::SaveClip,
                            HOTKEY_SCREENSHOT => EngineAction::Screenshot,
                            HOTKEY_TOGGLE => EngineAction::ToggleBuffer,
                            _ => continue,
                        };
                        if requests.send(Request::Action(action)).is_err() {
                            break;
                        }
                    }
                })?
        };
        let thread = std::thread::Builder::new()
            .name("clipper-engine".into())
            .spawn(move || Core::new(config, paths, library, events_tx).run(requests_rx));
        let thread = match thread {
            Ok(thread) => thread,
            Err(e) => {
                drop(hotkeys);
                let _ = forwarder.join();
                return Err(e.into());
            }
        };
        Ok((
            Engine {
                requests: requests_tx,
                thread: Some(thread),
                hotkeys: Some(hotkeys),
                forwarder: Some(forwarder),
            },
            events_rx,
        ))
    }

    /// Asks for `action`, as its hotkey would.
    pub fn request(&self, action: EngineAction) {
        let _ = self.requests.send(Request::Action(action));
    }

    /// Stops the engine: waits for the clips and screenshots being taken
    /// (a hotsampling screenshot gives the game window its size back; a
    /// clip is completely written), then stops the recorders and releases
    /// the hotkeys. Without work in progress this takes well under 2 s.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let _ = self.requests.send(Request::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        // The listener's channel closes with it, which ends the forwarder.
        drop(self.hotkeys.take());
        if let Some(forwarder) = self.forwarder.take() {
            let _ = forwarder.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// What a recorder captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Captured {
    /// The game window `hwnd`.
    GameWindow(isize),
    /// The monitor of the game window hwnd (the window could not be
    /// captured): the cursor is in the video, and in
    /// [`Recorder::screenshot`]. Its capture outlives the window, so it is
    /// halted when kept ([`Recorder::halt`]).
    GameMonitor(isize),
    Desktop,
}

/// Why a recorder did not start.
struct StartError {
    message: String,
    /// The game window cannot be captured yet (minimized, no size): a
    /// later attempt may succeed.
    retry: bool,
}

impl StartError {
    fn retry(message: impl ToString) -> Self {
        StartError {
            message: message.to_string(),
            retry: true,
        }
    }

    /// Trying again the same way would fail the same way.
    fn fatal(message: impl ToString) -> Self {
        StartError {
            message: message.to_string(),
            retry: false,
        }
    }
}

/// A recorder of the engine, current or kept.
struct Running {
    recorder: Arc<Recorder>,
    /// Folder and file-name prefix of its clips.
    name: String,
    captured: Captured,
}

/// The engine thread's state.
struct Core {
    config: Config,
    paths: ConfigPaths,
    library: PathBuf,
    events: Sender<EngineEvent>,
    session: SessionState,
    detector: Detector,
    profiles: Vec<GameProfile>,
    /// Warnings of the last profile reading (only new ones are reported).
    profile_warnings: Vec<String>,
    /// Modification time of `profiles\` at the last reading.
    profiles_stamp: Option<SystemTime>,
    /// The resolved profile of the current game.
    game_profile: Option<Profile>,
    current: Option<Running>,
    /// The last buffer kept (see [`state::LAST_BUFFER_KEPT`]).
    last: Option<Running>,
    /// A screenshot is being taken.
    shot_busy: Arc<AtomicBool>,
    /// The `clipper-save` and `clipper-shot` threads not yet seen ended:
    /// waited for before the engine stops.
    workers: Vec<JoinHandle<()>>,
}

impl Core {
    fn new(
        config: Config,
        paths: ConfigPaths,
        library: PathBuf,
        events: Sender<EngineEvent>,
    ) -> Self {
        let lists = GameLists::new(&[], &config.detection.exclude);
        let mut core = Core {
            config,
            paths,
            library,
            events,
            session: SessionState::new(),
            detector: Detector::new(lists),
            profiles: Vec::new(),
            profile_warnings: Vec::new(),
            profiles_stamp: None,
            game_profile: None,
            current: None,
            last: None,
            shot_busy: Arc::new(AtomicBool::new(false)),
            workers: Vec::new(),
        };
        core.reload_profiles();
        core
    }

    fn run(mut self, requests: Receiver<Request>) {
        let mut next_poll = Instant::now();
        loop {
            let wait = next_poll.saturating_duration_since(Instant::now());
            match requests.recv_timeout(wait) {
                Ok(Request::Action(action)) => self.act(action),
                Ok(Request::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            if now >= next_poll {
                self.poll(now);
                next_poll = now + POLL_INTERVAL;
            }
        }
        // Work in progress first: a clip being written, a window being
        // given its size back after hotsampling (with the recorder still
        // running, which it may have frozen).
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        self.current = None;
        self.last = None;
    }

    /// Spawns a worker thread named `name`, waited for when the engine
    /// stops. An error if it cannot be spawned (`work` is then dropped).
    fn spawn_worker(
        &mut self,
        name: &str,
        work: impl FnOnce() + Send + 'static,
    ) -> std::io::Result<()> {
        self.workers.retain(|worker| !worker.is_finished());
        let worker = std::thread::Builder::new().name(name.into()).spawn(work)?;
        self.workers.push(worker);
        Ok(())
    }

    /// The failure sound, for a request that cannot be served.
    fn refuse(&self, message: &str) {
        beep(self.config.feedback_sound, false);
        self.warn(message);
    }

    fn emit(&self, event: EngineEvent) {
        let _ = self.events.send(event);
    }

    fn warn(&self, message: impl Into<String>) {
        self.emit(EngineEvent::Warning(message.into()));
    }

    fn act(&mut self, action: EngineAction) {
        match action {
            EngineAction::ToggleBuffer => self.feed(Input::Toggle, Instant::now()),
            EngineAction::SaveClip => self.save_clip(),
            EngineAction::Screenshot => self.screenshot(),
        }
    }

    /// The once-per-second work: profiles, detection, recorder health.
    fn poll(&mut self, now: Instant) {
        self.workers.retain(|worker| !worker.is_finished());
        if profiles_stamp(&self.paths) != self.profiles_stamp {
            self.reload_profiles();
        }
        // The detector first: a game that ended is a normal exit, not a
        // recorder that lost its window.
        self.poll_detector(now);
        if let Some(running) = &self.current {
            let status = running.recorder.status();
            if !status.running {
                let error = status
                    .last_error
                    .unwrap_or_else(|| "the recorder stopped".into());
                self.feed(Input::RecorderFailed(error), now);
            }
        }
        self.feed(Input::Tick, now);
    }

    /// Whether the current recorder still records something that exists:
    /// it runs, and the game window it is about is still a window. A
    /// recorder replaced then is stopped (it would go on filling its
    /// buffer); otherwise its buffer is frozen and kept. Read when the
    /// replacement happens.
    fn recorder_live(&self) -> bool {
        let Some(running) = &self.current else {
            return false;
        };
        running.recorder.status().running
            && match running.captured {
                Captured::GameWindow(hwnd) | Captured::GameMonitor(hwnd) => is_window(hwnd),
                Captured::Desktop => true,
            }
    }

    fn poll_detector(&mut self, now: Instant) {
        for event in self.detector.poll(now) {
            match event {
                GameEvent::Started(mut game) => {
                    // A profile changed since the last start applies now.
                    self.reload_profiles();
                    game.name = GameLists::new(&self.profiles, &self.config.detection.exclude)
                        .display_name(&game.exe);
                    let profile = resolve(
                        &self.config.profile,
                        find_profile(&self.profiles, &game.exe).map(|p| &p.overrides),
                    );
                    let auto_buffer = profile.auto_buffer;
                    self.game_profile = Some(profile);
                    let recorder_live = self.recorder_live();
                    self.feed(
                        Input::GameStarted {
                            game,
                            auto_buffer,
                            recorder_live,
                        },
                        now,
                    );
                }
                event => {
                    let recorder_live = self.recorder_live();
                    self.feed(
                        Input::Game {
                            event,
                            recorder_live,
                        },
                        now,
                    );
                    if self.session.game().is_none() {
                        self.game_profile = None;
                    }
                }
            }
        }
    }

    /// Reads the game profiles again and gives the detector its new lists.
    fn reload_profiles(&mut self) {
        self.profiles_stamp = profiles_stamp(&self.paths);
        let (profiles, warnings) = load_game_profiles(&self.paths);
        for warning in &warnings {
            if !self.profile_warnings.contains(warning) {
                self.warn(warning.clone());
            }
        }
        self.profile_warnings = warnings;
        self.detector
            .set_lists(GameLists::new(&profiles, &self.config.detection.exclude));
        self.profiles = profiles;
    }

    /// Gives `input` to the session state and carries out what it decides,
    /// with the answers of the recorder starts.
    fn feed(&mut self, input: Input, now: Instant) {
        let mut inputs = VecDeque::from([input]);
        while let Some(input) = inputs.pop_front() {
            for action in self.session.on(input, now) {
                if let Some(answer) = self.apply(action) {
                    inputs.push_back(answer);
                }
            }
        }
    }

    fn apply(&mut self, action: Action) -> Option<Input> {
        match action {
            Action::StartRecorder(target) => Some(match self.start_recorder(target) {
                Ok(()) => Input::RecorderStarted,
                Err(StartError { message, retry }) => Input::RecorderStartFailed { message, retry },
            }),
            Action::StopRecorder(_) => {
                self.current = None;
                None
            }
            Action::KeepLastBuffer => {
                // Only a recorder that lost its target is kept (see
                // `recorder_live`). Halted all the same: a game recorded
                // through its monitor would otherwise go on capturing and
                // encoding, its buffer growing to win every clip.
                let newer = self.current.take();
                if let Some(newer) = &newer {
                    newer.recorder.halt();
                }
                // A recorder of a few seconds (a crash dialog after the
                // game window closed) leaves a longer last buffer in place.
                match (&self.last, newer) {
                    (Some(older), Some(newer))
                        if keeps_older_buffer(
                            older.recorder.status().buffered_us,
                            newer.recorder.status().buffered_us,
                        ) => {}
                    (_, None) => {}
                    (_, newer) => self.last = newer,
                }
                None
            }
            Action::DropLastBuffer => {
                self.last = None;
                None
            }
            Action::Emit(event) => {
                self.emit(event);
                None
            }
        }
    }

    fn start_recorder(&mut self, target: RecordTarget) -> Result<(), StartError> {
        match target {
            RecordTarget::Game(game) => {
                let profile = self
                    .game_profile
                    .clone()
                    .unwrap_or_else(|| resolve(&self.config.profile, None));
                let hwnd = game.hwnd;
                if window_gone_or_minimized(hwnd) {
                    return Err(StartError::retry("the game window is minimized or closed"));
                }
                let size = client_size(hwnd)
                    .ok_or_else(|| StartError::retry("the game window has no size"))?;
                let audio = profile.audio_settings(Some(game.pid));
                match Recorder::start(
                    CaptureTarget::Window(hwnd),
                    profile.video_settings(size),
                    audio.clone(),
                ) {
                    Ok(recorder) => {
                        self.started(
                            recorder,
                            &profile,
                            game.name.clone(),
                            Captured::GameWindow(hwnd),
                            game.name,
                            monitor_of_window(hwnd),
                        );
                        Ok(())
                    }
                    Err(e) if window_gone_or_minimized(hwnd) => Err(StartError::retry(e)),
                    Err(e) => {
                        let monitor = monitor_or_primary(monitor_of_window(hwnd));
                        self.warn(format!(
                            "cannot capture the window of {} ({e}); recording its monitor instead",
                            game.name
                        ));
                        let size = monitor_size(monitor).unwrap_or(size);
                        let recorder = Recorder::start(
                            CaptureTarget::Monitor(monitor),
                            profile.video_settings(size),
                            audio,
                        )
                        .map_err(StartError::fatal)?;
                        self.started(
                            recorder,
                            &profile,
                            format!("{} (monitor {monitor})", game.name),
                            Captured::GameMonitor(hwnd),
                            game.name,
                            Some(monitor),
                        );
                        Ok(())
                    }
                }
            }
            RecordTarget::Desktop => {
                let profile = resolve(&self.config.profile, None);
                let monitor = monitor_or_primary(monitor_under_cursor());
                let size = monitor_size(monitor)
                    .ok_or_else(|| StartError::fatal(format!("monitor {monitor} not found")))?;
                // No game: no game tracks.
                let tracks: Vec<Track> = profile
                    .tracks
                    .iter()
                    .copied()
                    .filter(|t| !matches!(t, Track::Game | Track::GameVoiceMic))
                    .collect();
                let audio = AudioSettings::with_tracks(&tracks, profile.mic, profile.voice, None);
                let recorder = Recorder::start(
                    CaptureTarget::Monitor(monitor),
                    profile.video_settings(size),
                    audio,
                )
                .map_err(StartError::fatal)?;
                self.started(
                    recorder,
                    &profile,
                    format!("{DESKTOP_NAME} (monitor {monitor})"),
                    Captured::Desktop,
                    DESKTOP_NAME.to_string(),
                    Some(monitor),
                );
                Ok(())
            }
        }
    }

    /// Makes `recorder` the current one and reports it.
    fn started(
        &mut self,
        recorder: Recorder,
        profile: &Profile,
        target: String,
        captured: Captured,
        name: String,
        monitor: Option<usize>,
    ) {
        let status = recorder.status();
        self.emit(EngineEvent::BufferStarted {
            target,
            width: status.width,
            height: status.height,
            fps: profile.fps,
            codec: profile.codec,
            bitrate_bps: status.bitrate_bps,
            seconds: profile.buffer_seconds,
            audio_tracks: status.audio_tracks,
        });
        for warning in status.audio_warnings {
            self.warn(warning);
        }
        if monitor.and_then(hdr_active) == Some(true) {
            self.warn(HDR_WARNING);
        }
        self.current = Some(Running {
            recorder: Arc::new(recorder),
            name,
            captured,
        });
    }

    fn save_clip(&mut self) {
        let mut source = self.session.clip_source(Instant::now());
        if source == ClipSource::Either
            && let (Some(current), Some(last)) = (&self.current, &self.last)
        {
            source = pick_clip_source(
                current.recorder.status().buffered_us,
                last.recorder.status().buffered_us,
            );
        }
        let running = match source {
            ClipSource::Active | ClipSource::Either => self.current.as_ref(),
            ClipSource::Last => self.last.as_ref(),
            ClipSource::None => None,
        };
        let Some(running) = running else {
            self.refuse("no buffer running");
            return;
        };
        let recorder = Arc::clone(&running.recorder);
        let name = running.name.clone();
        let dir = media_dir(&self.library, &name);
        let events = self.events.clone();
        let sound = self.config.feedback_sound;
        let spawned = self.spawn_worker("clipper-save", move || {
            let start = Instant::now();
            let saved = std::fs::create_dir_all(&dir)
                .map_err(CoreError::from)
                .and_then(|()| recorder.save_clip(&dir, &name));
            let event = match saved {
                Ok(info) => EngineEvent::ClipSaved {
                    info,
                    elapsed: start.elapsed(),
                },
                Err(e) => EngineEvent::Error(format!("clip not saved: {e}")),
            };
            beep(sound, matches!(event, EngineEvent::ClipSaved { .. }));
            let _ = events.send(event);
        });
        if let Err(e) = spawned {
            self.emit(EngineEvent::Error(format!("clip not saved: {e}")));
        }
    }

    fn screenshot(&mut self) {
        if self.shot_busy.swap(true, Ordering::SeqCst) {
            self.refuse("screenshot already in progress");
            return;
        }
        let busy = BusyFlag(Arc::clone(&self.shot_busy));
        let shot = self.plan_screenshot();
        let spawned = self.spawn_worker("clipper-shot", move || {
            let _busy = busy;
            shot.take();
        });
        // On failure the closure, and the flag with it, is dropped.
        if let Err(e) = spawned {
            self.emit(EngineEvent::Error(format!("screenshot not taken: {e}")));
        }
    }

    /// How to take a screenshot now.
    fn plan_screenshot(&self) -> Screenshot {
        let common = |name: String, normal, hotsample, monitor| Screenshot {
            dir: media_dir(&self.library, &name),
            name,
            normal,
            hotsample,
            monitor,
            clipboard: self.config.screenshots.clipboard,
            sound: self.config.feedback_sound,
            events: self.events.clone(),
        };
        let Some(game) = self.session.game() else {
            let monitor = monitor_or_primary(monitor_under_cursor());
            return common(
                DESKTOP_NAME.to_string(),
                Normal::Once(CaptureTarget::Monitor(monitor)),
                None,
                Some(monitor),
            );
        };
        let game_recorder = self
            .current
            .as_ref()
            .filter(|running| running.captured != Captured::Desktop);
        // The recorder's image only when it captures the game window: a
        // monitor capture has the cursor in it.
        let normal = match game_recorder {
            Some(running) if running.captured == Captured::GameWindow(game.hwnd) => {
                Normal::Recorder(Arc::clone(&running.recorder), game.hwnd)
            }
            _ => Normal::Once(CaptureTarget::Window(game.hwnd)),
        };
        let hotsample = self
            .game_profile
            .as_ref()
            .filter(|profile| profile.hotsampling)
            .map(|profile| Hotsample {
                hwnd: game.hwnd,
                factor: profile.hotsampling_factor,
                recorder: game_recorder.map(|running| Arc::clone(&running.recorder)),
            });
        common(
            game.name.clone(),
            normal,
            hotsample,
            monitor_of_window(game.hwnd),
        )
    }
}

/// Clears the "screenshot in progress" flag when dropped.
struct BusyFlag(Arc<AtomicBool>);

impl Drop for BusyFlag {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// A normal screenshot.
enum Normal {
    /// The latest frame of the recorder of the game window `hwnd`; if it
    /// has none, a capture of that window.
    Recorder(Arc<Recorder>, isize),
    /// A capture of its own.
    Once(CaptureTarget),
}

impl Normal {
    fn take(&self) -> Result<BgraImage, CoreError> {
        match self {
            Normal::Recorder(recorder, hwnd) => recorder.screenshot().or_else(|e| {
                tracing::warn!("recorder screenshot failed ({e}); capturing the window");
                capture_once(CaptureTarget::Window(*hwnd))
            }),
            Normal::Once(target) => capture_once(*target),
        }
    }
}

/// A screenshot larger than the screen.
struct Hotsample {
    hwnd: isize,
    factor: u32,
    /// The game's recorder, frozen meanwhile.
    recorder: Option<Arc<Recorder>>,
}

/// A screenshot to take, on its own thread.
struct Screenshot {
    name: String,
    dir: PathBuf,
    normal: Normal,
    hotsample: Option<Hotsample>,
    /// The monitor shown, for the HDR warning.
    monitor: Option<usize>,
    clipboard: bool,
    sound: bool,
    events: Sender<EngineEvent>,
}

impl Screenshot {
    fn take(self) {
        let start = Instant::now();
        let event = match self.capture_and_save(start) {
            Ok(event) => event,
            Err(e) => EngineEvent::Error(format!("screenshot not taken: {e}")),
        };
        beep(
            self.sound,
            matches!(event, EngineEvent::ScreenshotSaved { .. }),
        );
        let _ = self.events.send(event);
    }

    fn warn(&self, message: impl Into<String>) {
        let _ = self.events.send(EngineEvent::Warning(message.into()));
    }

    fn capture_and_save(&self, start: Instant) -> Result<EngineEvent, CoreError> {
        let mut hotsampled = false;
        let image = match &self.hotsample {
            Some(h) => match hotsample_screenshot(h.hwnd, h.factor, h.recorder.as_deref()) {
                Ok(image) => {
                    hotsampled = true;
                    image
                }
                Err(e) => {
                    self.warn(format!("{e}; taking a normal screenshot instead"));
                    self.normal.take()?
                }
            },
            None => self.normal.take()?,
        };
        if self.monitor.and_then(hdr_active) == Some(true) {
            self.warn(HDR_WARNING);
        }
        let png = encode_png(&image)?;
        std::fs::create_dir_all(&self.dir)?;
        let info = save_png(&png, image.width, image.height, &self.dir, &self.name)?;
        let clipboard = self.clipboard
            && match copy_to_clipboard(&image, &png) {
                Ok(()) => true,
                Err(e) => {
                    // The PNG is saved: only the copy is missing.
                    self.warn(format!("screenshot not copied to the clipboard: {e}"));
                    false
                }
            };
        Ok(EngineEvent::ScreenshotSaved {
            info,
            clipboard,
            hotsampled,
            elapsed: start.elapsed(),
        })
    }
}

/// Modification time of `profiles\` (changes when a file is added,
/// removed or renamed). `None` without the folder.
fn profiles_stamp(paths: &ConfigPaths) -> Option<SystemTime> {
    std::fs::metadata(paths.profiles_dir())
        .and_then(|meta| meta.modified())
        .ok()
}

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

/// Whether `hwnd` is a window.
fn is_window(hwnd: isize) -> bool {
    // SAFETY: accepts any value.
    unsafe { IsWindow(Some(handle(hwnd))) }.as_bool()
}

/// Whether `hwnd` is no longer a window, or is minimized: no capture can
/// start until the game restores or recreates it.
fn window_gone_or_minimized(hwnd: isize) -> bool {
    // SAFETY: both accept any value.
    unsafe { !IsWindow(Some(handle(hwnd))).as_bool() || IsIconic(handle(hwnd)).as_bool() }
}

/// Size of the client area of `hwnd`, `None` if it is empty.
fn client_size(hwnd: isize) -> Option<(u32, u32)> {
    let rect = client_rect_on_screen(hwnd)?;
    let width = u32::try_from(rect.right - rect.left).ok()?;
    let height = u32::try_from(rect.bottom - rect.top).ok()?;
    (width > 0 && height > 0).then_some((width, height))
}

fn monitor_size(monitor: usize) -> Option<(u32, u32)> {
    list_monitors()
        .into_iter()
        .find(|m| m.index == monitor)
        .map(|m| (m.width, m.height))
}

/// The feedback sound, if `enabled`.
fn beep(enabled: bool, success: bool) {
    if !enabled {
        return;
    }
    let style: MESSAGEBOX_STYLE = if success { MB_OK } else { MB_ICONHAND };
    // SAFETY: no precondition. A sound that cannot be played is no error.
    let _ = unsafe { MessageBeep(style) };
}
