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
//!
//! The events go through a queue of [`EVENT_QUEUE`] entries that no thread
//! of the engine ever waits on: a reader that falls behind loses events
//! (and is told how many), it never stalls a clip or the detection.
//!
//! New settings are taken without restarting ([`Engine::apply_config`], or
//! a game profile changed on disk): the buffer that runs is never stopped
//! for them, and what it cannot change while running waits for its next
//! start ([`SETTINGS_PENDING`]).

mod left_on;
mod state;

use std::collections::{HashSet, VecDeque};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsIconic, IsWindow, MB_ICONHAND, MB_OK, MESSAGEBOX_STYLE,
};
use windows::core::HSTRING;

use crate::CoreError;
use crate::audio::devices::MissingDevice;
use crate::audio::process::window_process_id;
use crate::capture::{CaptureTarget, list_monitors};
use crate::config::profile::{
    GameProfile, Profile, ensure_game_profile, find_profile, load_game_profiles, resolve,
};
use crate::config::{Config, ConfigPaths};
use crate::display::{
    HDR_WARNING, hdr_active, init_dpi_awareness, monitor_of_window, monitor_or_primary,
    monitor_under_cursor,
};
use crate::game::probe::client_rect_on_screen;
use crate::game::{
    DetectedGame, Detector, GameEvent, GameLists, detected_name, process_path, product_name,
    store_name,
    window_title,
};
use crate::hotkey::{Hotkey, HotkeyListener};
use crate::library::{default_library_dir, desktop_name, media_dir};
use crate::mux::ClipInfo;
use crate::recorder::Recorder;
use crate::screenshot::ScreenshotInfo;
use crate::settings::{AudioSettings, Codec, Track};
pub use crate::shot::NOT_ENLARGED;
use crate::shot::{HotsampleRequest, ShotRequest, ShotSource, take_screenshot};
use left_on::LeftOn;
use state::{
    Action, ClipSource, Input, RecordTarget, SessionState, ShotKind, ShotSubject, hotsample_factor,
    keeps_older_buffer, pick_clip_source, remote_subject, screenshot_subject,
};

/// How many [`EngineEvent`]s wait for the reader at most. One that finds
/// the queue full is lost; the engine then reports how many were, in a
/// [`EngineEvent::Warning`] `"<n> engine events dropped"`, once there is
/// room again.
pub const EVENT_QUEUE: usize = 256;

/// The [`EngineEvent::Warning`] of a clip asked while no buffer holds
/// anything.
pub const NO_BUFFER: &str = "no buffer running";
/// The [`EngineEvent::Warning`] of a clip that takes a while to write (slow
/// disk, another clip being written), and of one asked again meanwhile, which
/// is not saved twice.
pub const CLIP_SAVING: &str = "the clip is being saved";
/// The [`EngineEvent::Warning`] of a screenshot asked while another one is
/// being taken.
pub const SHOT_BUSY: &str = "screenshot already in progress";
/// The [`EngineEvent::Warning`] of a buffer asked by another device while the
/// game cannot be recorded (minimized): it starts once the game is back.
pub const GAME_NOT_READY: &str =
    "the game cannot be recorded yet: the buffer starts when it is back";
/// The [`EngineEvent::Warning`] of recording settings (buffer length,
/// resolution, frame rate, bitrate, codec, tracks, microphone and which
/// one, voice) that
/// changed while the buffer runs: it goes on as it was started.
pub const SETTINGS_PENDING: &str =
    "recording settings changed: they apply when the buffer restarts";

/// Starts the [`EngineEvent::Warning`] of a clip that could not be written
/// in the library and was written elsewhere; its folder follows.
pub const CLIP_ELSEWHERE: &str = "the library cannot be written to; clip saved in ";
/// Starts the [`EngineEvent::Warning`] of a clip that could be written
/// nowhere yet, and is kept in memory to be tried again; the reason follows.
pub const CLIP_WAITS: &str = "the clip cannot be written yet, trying again: ";
/// Starts the [`EngineEvent::Warning`] of a library disk almost full, when
/// the buffer starts; the free space in MB follows.
pub const LOW_SPACE: &str = "almost no space left for clips, in MB: ";

/// What the engine can be asked to do, by a hotkey or by the app (menu of
/// the notification area).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineAction {
    /// Save the replay buffer as a clip.
    SaveClip,
    /// Take a screenshot: of the game when its window is in the
    /// foreground, else of the monitor under the cursor. Never enlarged.
    Screenshot,
    /// Take a screenshot of the game in the foreground this many times (2,
    /// 3 or 4) as large as the screen (hotsampling; windowed or borderless
    /// only, a normal one otherwise), else a normal one of the monitor
    /// under the cursor.
    HotsampleScreenshot(u32),
    /// Start or stop the buffer (of the game, or of the desktop). Started,
    /// it is left on until it is stopped the same way: for every game, on
    /// the desktop between games, and when the app starts again.
    ToggleBuffer,
    /// Stop the buffer for now, without forgetting that it was left on: it
    /// comes back with the next game, after the current one, or when the app
    /// starts again. Nothing if it is off.
    PauseBuffer,
    /// Take a screenshot for another device (a touch screen…): of the game
    /// wherever the focus is, else of the main monitor. Never enlarged.
    GameScreenshot,
    /// [`EngineAction::GameScreenshot`], this many times (2, 3 or 4) as
    /// large as the screen. A normal one, after a warning that ends with
    /// [`NOT_ENLARGED`], if the game does not follow or is not there.
    GameHotsampleScreenshot(u32),
    /// Start (`true`) or stop the buffer for another device; nothing if it
    /// is already so. Without a game, it records the main monitor. Left on
    /// like [`EngineAction::ToggleBuffer`].
    SetBuffer(bool),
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
    /// The microphone chosen in the settings is not plugged in: `instead`,
    /// the default one of Windows, is recorded until it is back (`None`:
    /// there is no other, the microphone is silent).
    MicrophoneMissing {
        name: String,
        instead: Option<String>,
    },
    /// It is plugged in again, and recorded.
    MicrophoneBack {
        name: String,
    },
    Warning(String),
    Error(String),
}

/// Ids of the six hotkeys, in [`Config::hotkeys`] order.
const HOTKEY_CLIP: u32 = 1;
const HOTKEY_SCREENSHOT: u32 = 2;
const HOTKEY_TOGGLE: u32 = 3;
const HOTKEY_HOTSAMPLE_X2: u32 = 4;
const HOTKEY_HOTSAMPLE_X3: u32 = 5;
const HOTKEY_HOTSAMPLE_X4: u32 = 6;

/// A clip not saved after this long is announced ([`CLIP_SAVING`]): the user
/// would think that the key press was lost.
const CLIP_NOTICE: Duration = Duration::from_millis(500);

/// A clip asked this soon after another one, which is still being written,
/// is the same one: the user pressed again for want of an answer.
const CLIP_REPEAT: Duration = Duration::from_secs(10);

/// A clip that could not be written is tried again this often…
const CLIP_RETRY: Duration = Duration::from_secs(15);
/// … for this long: the time to make room, or to plug a disk back in.
const CLIP_RETRY_FOR: Duration = Duration::from_secs(600);

/// The library disk is almost full when it holds fewer clips than this.
const LOW_SPACE_CLIPS: u64 = 3;

/// Detection poll, profile and recorder checks.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Delay between two attempts at registering hotkeys that were lost.
const HOTKEY_RETRY: Duration = Duration::from_secs(5);

/// The [`EngineEvent::Warning`] that ends an
/// `Error("the hotkeys are no longer registered: …")`.
pub const HOTKEYS_BACK: &str = "hotkeys registered again";

enum Request {
    Action(EngineAction),
    /// New settings and their library root; answered once applied.
    Config(Box<Config>, PathBuf, SyncSender<()>),
    /// An event of the [`Engine`] handle, which holds no end of the event
    /// queue: the queue closes when the engine thread ends, whatever the
    /// handle does.
    Report(EngineEvent),
    Stop,
}

/// The sending side of the event queue, shared by every thread of the
/// engine. Never blocks.
#[derive(Clone)]
struct Events {
    queue: SyncSender<EngineEvent>,
    /// Events lost since the last report.
    dropped: Arc<AtomicUsize>,
}

impl Events {
    fn new() -> (Events, Receiver<EngineEvent>) {
        let (queue, receiver) = mpsc::sync_channel(EVENT_QUEUE);
        let events = Events {
            queue,
            dropped: Arc::new(AtomicUsize::new(0)),
        };
        (events, receiver)
    }

    /// Queues `event`; lost, and counted, when the queue is full.
    fn send(&self, event: EngineEvent) {
        if let Err(TrySendError::Full(_)) = self.queue.try_send(event) {
            self.dropped.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Reports the events lost, if any and if the queue has room now.
    fn report_dropped(&self) {
        let dropped = self.dropped.swap(0, Ordering::SeqCst);
        if dropped == 0 {
            return;
        }
        let report = EngineEvent::Warning(format!("{dropped} engine events dropped"));
        if let Err(TrySendError::Full(_)) = self.queue.try_send(report) {
            // Still full: told later, with those lost meanwhile.
            self.dropped.fetch_add(dropped, Ordering::SeqCst);
        }
    }
}

/// The ids and combinations to register for `hotkeys` ([`Config::hotkeys`]
/// order): one left empty (`None`) is not registered.
fn registrations(hotkeys: [Option<Hotkey>; 6]) -> Vec<(u32, Hotkey)> {
    [
        HOTKEY_CLIP,
        HOTKEY_SCREENSHOT,
        HOTKEY_TOGGLE,
        HOTKEY_HOTSAMPLE_X2,
        HOTKEY_HOTSAMPLE_X3,
        HOTKEY_HOTSAMPLE_X4,
    ]
    .into_iter()
    .zip(hotkeys)
    .filter_map(|(id, hotkey)| hotkey.map(|hotkey| (id, hotkey)))
    .collect()
}

/// What the hotkey `id` asks for; `None` for an unknown id.
fn hotkey_action(id: u32) -> Option<EngineAction> {
    match id {
        HOTKEY_CLIP => Some(EngineAction::SaveClip),
        HOTKEY_SCREENSHOT => Some(EngineAction::Screenshot),
        HOTKEY_TOGGLE => Some(EngineAction::ToggleBuffer),
        HOTKEY_HOTSAMPLE_X2 => Some(EngineAction::HotsampleScreenshot(2)),
        HOTKEY_HOTSAMPLE_X3 => Some(EngineAction::HotsampleScreenshot(3)),
        HOTKEY_HOTSAMPLE_X4 => Some(EngineAction::HotsampleScreenshot(4)),
        _ => None,
    }
}

/// The registered hotkeys and the thread (`clipper-hotkeys-fwd`) that
/// turns their presses into requests. Dropping it releases the
/// combinations, keyboard hook included, and ends the thread.
struct HotkeyRelay {
    listener: Option<HotkeyListener>,
    forwarder: Option<JoinHandle<()>>,
}

impl HotkeyRelay {
    /// Registers `hotkeys` (clip, screenshot, buffer toggle, enlarged
    /// screenshots). Fails, with nothing left registered, if one of them is
    /// taken.
    fn spawn(hotkeys: [Option<Hotkey>; 6], requests: Sender<Request>) -> Result<Self, CoreError> {
        let (listener, presses) = HotkeyListener::spawn(registrations(hotkeys))?;
        // Hotkeys and requests reach the engine through one channel. If the
        // thread cannot be spawned, `listener` is dropped: nothing stays
        // registered.
        let forwarder = std::thread::Builder::new()
            .name("clipper-hotkeys-fwd".into())
            .spawn(move || {
                for id in presses {
                    let Some(action) = hotkey_action(id) else {
                        continue;
                    };
                    if requests.send(Request::Action(action)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(HotkeyRelay {
            listener: Some(listener),
            forwarder: Some(forwarder),
        })
    }
}

impl Drop for HotkeyRelay {
    fn drop(&mut self) {
        // The listener's channel closes with it, which ends the forwarder.
        drop(self.listener.take());
        if let Some(forwarder) = self.forwarder.take() {
            let _ = forwarder.join();
        }
    }
}

/// The hotkeys of the engine: owned by the [`Engine`] handle, which
/// registers and releases them, and shared with the engine thread, which
/// tries again when they were lost.
struct Hotkeys {
    /// The combinations of the settings in use.
    set: [Option<Hotkey>; 6],
    /// `None` while they are not registered: suspended, or lost.
    relay: Option<HotkeyRelay>,
    /// Released on purpose ([`Engine::suspend_hotkeys`]): not wanted.
    suspended: bool,
    /// They are lost (wanted, but another program holds one), which was
    /// reported: when to try again.
    retry_at: Option<Instant>,
}

impl Hotkeys {
    /// `relay` holds `set`: they are in use. Says so if they were lost.
    fn registered(
        &mut self,
        set: [Option<Hotkey>; 6],
        relay: HotkeyRelay,
        requests: &Sender<Request>,
    ) {
        self.set = set;
        self.relay = Some(relay);
        self.suspended = false;
        if self.retry_at.take().is_some() {
            let _ = requests.send(Request::Report(EngineEvent::Warning(HOTKEYS_BACK.into())));
        }
    }

    /// Registers the combinations in use, which are wanted from now on. If
    /// one is taken, they are lost: reported once in an
    /// [`EngineEvent::Error`], then tried again every [`HOTKEY_RETRY`] by
    /// the engine thread.
    fn register(&mut self, requests: &Sender<Request>) -> Result<(), CoreError> {
        self.suspended = false;
        match HotkeyRelay::spawn(self.set, requests.clone()) {
            Ok(relay) => {
                self.registered(self.set, relay, requests);
                Ok(())
            }
            Err(e) => {
                if self.retry_at.is_none() {
                    let _ = requests.send(Request::Report(EngineEvent::Error(format!(
                        "the hotkeys are no longer registered: {e}"
                    ))));
                }
                self.retry_at = Some(Instant::now() + HOTKEY_RETRY);
                Err(e)
            }
        }
    }

    /// Whether it is time to try registering lost hotkeys again.
    fn retry_due(&self, now: Instant) -> bool {
        !self.suspended && self.relay.is_none() && self.retry_at.is_some_and(|at| now >= at)
    }
}

/// The library root of `config`.
fn library_root(config: &Config) -> Result<PathBuf, CoreError> {
    match &config.library_dir {
        Some(dir) => Ok(dir.clone()),
        None => default_library_dir(),
    }
}

/// A running session engine. Stops when [`stop`](Self::stop)ped or
/// dropped.
pub struct Engine {
    requests: Sender<Request>,
    thread: Option<JoinHandle<()>>,
    hotkeys: Arc<Mutex<Hotkeys>>,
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
        let hotkey_set = config.hotkeys()?;
        let library = library_root(&config)?;
        let (events, events_rx) = Events::new();
        // Older settings: kept, but the user is asked to change them.
        for text in config.hotkeys_alone() {
            tracing::warn!("hotkey {text} has no Ctrl, Alt or Win");
            events.send(EngineEvent::Warning(format!(
                "{}{text}",
                crate::hotkey::HOTKEY_ALONE
            )));
        }
        let (requests_tx, requests_rx) = mpsc::channel();

        let relay = HotkeyRelay::spawn(hotkey_set, requests_tx.clone())?;
        let hotkeys = Arc::new(Mutex::new(Hotkeys {
            set: hotkey_set,
            relay: Some(relay),
            suspended: false,
            retry_at: None,
        }));
        let core_hotkeys = Arc::clone(&hotkeys);
        let core_requests = requests_tx.clone();
        // If it cannot be spawned, the closure and its hotkeys are dropped:
        // released.
        let thread = std::thread::Builder::new()
            .name("clipper-engine".into())
            .spawn(move || {
                Core::new(config, paths, library, events, core_hotkeys, core_requests)
                    .run(requests_rx)
            })?;
        Ok((
            Engine {
                requests: requests_tx,
                thread: Some(thread),
                hotkeys,
            },
            events_rx,
        ))
    }

    fn hotkeys(&self) -> MutexGuard<'_, Hotkeys> {
        // Its state is whole between two statements: usable after a panic.
        self.hotkeys.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes new settings without restarting: the buffer that runs is kept.
    ///
    /// The hotkeys first. When they change, the old ones are released
    /// before the new ones are registered (so that two actions can swap
    /// their combinations); if one is invalid or taken by another program,
    /// the old ones are registered again, the error is returned and nothing
    /// of `config` is applied. While the combinations change hands (a few
    /// milliseconds), none is registered: a press made just then is lost.
    ///
    /// This also ends a suspension of the hotkeys, whether it succeeds
    /// (the new ones are registered) or not (the old ones are).
    ///
    /// The hotkeys are never left unregistered silently. Should the old
    /// ones fail too (taken meanwhile), they are lost: the engine goes on
    /// without them, says so once in an
    /// `EngineEvent::Error("the hotkeys are no longer registered: …")`,
    /// tries again every 5 s, and reports its success in a
    /// [`HOTKEYS_BACK`] warning.
    ///
    /// Then the rest, on the engine thread: the library folder, the sound,
    /// the clipboard and the exclusions at once, the hotsampling factor of
    /// the current game at its next enlarged screenshot, `auto_buffer` at the next game
    /// start. The recording settings wait for the next start of the buffer:
    /// if it runs and they changed, a [`SETTINGS_PENDING`] warning says so.
    /// Returns once the engine thread has taken them: what is asked after
    /// that uses the new settings. If the engine thread is gone (it
    /// panicked), there is nothing to apply them to and this still returns
    /// `Ok`: the closed event queue is what tells that the engine stopped.
    ///
    /// Waits for the hotkeys to be registered, as [`start`](Self::start)
    /// does, and for the engine thread, which may be starting a recorder:
    /// not for a UI thread.
    pub fn apply_config(&mut self, config: Config) -> Result<(), CoreError> {
        let wanted = config.hotkeys()?;
        let library = library_root(&config)?;
        for text in config.hotkeys_alone() {
            tracing::warn!("hotkey {text} has no Ctrl, Alt or Win");
        }
        {
            let mut hotkeys = self.hotkeys();
            if wanted != hotkeys.set || hotkeys.relay.is_none() {
                // Released first: two actions can swap their combinations.
                hotkeys.relay = None;
                match HotkeyRelay::spawn(wanted, self.requests.clone()) {
                    Ok(relay) => hotkeys.registered(wanted, relay, &self.requests),
                    Err(e) => {
                        // The old ones, or the report that they are lost.
                        let _ = hotkeys.register(&self.requests);
                        return Err(e);
                    }
                }
            }
        }
        let (done, applied) = mpsc::sync_channel(1);
        if self
            .requests
            .send(Request::Config(Box::new(config), library, done))
            .is_ok()
        {
            // An error: the engine thread ended without answering.
            let _ = applied.recv();
        }
        Ok(())
    }

    /// `true` releases the hotkeys: the combinations are no longer
    /// reserved nor watched, so that a window of this process can receive
    /// them (the hotkey picker of the settings). `false` registers them
    /// again. Asking for the state already there does nothing.
    ///
    /// If another program took one meanwhile, `false` fails and the
    /// hotkeys are lost, as described in
    /// [`apply_config`](Self::apply_config): reported in an
    /// [`EngineEvent::Error`] (a caller that cannot show the returned
    /// error, such as a window being closed, need not), then tried again
    /// every 5 s.
    pub fn suspend_hotkeys(&mut self, suspended: bool) -> Result<(), CoreError> {
        let mut hotkeys = self.hotkeys();
        if suspended {
            hotkeys.suspended = true;
            hotkeys.relay = None;
            Ok(())
        } else if hotkeys.relay.is_none() {
            hotkeys.register(&self.requests)
        } else {
            Ok(())
        }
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
        // After the engine thread, which may have been registering them.
        self.hotkeys().relay = None;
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
    /// The name of its microphone, reported as not plugged in.
    missing_microphone: Option<String>,
}

/// What a recorder is started with, as far as the settings go.
struct RecordingSettings {
    profile: Profile,
    /// ID of the microphone chosen; `None` too when none is recorded.
    microphone: Option<String>,
}

impl RecordingSettings {
    fn same(&self, other: &RecordingSettings) -> bool {
        self.profile.same_recording(&other.profile) && self.microphone == other.microphone
    }
}

/// The engine thread's state.
struct Core {
    config: Config,
    paths: ConfigPaths,
    library: PathBuf,
    events: Events,
    session: SessionState,
    /// What the settings folder remembers of the buffer left on.
    saved_left_on: LeftOn,
    /// The monitor last recorded without a game.
    desktop_monitor: Option<usize>,
    detector: Detector,
    profiles: Vec<GameProfile>,
    /// Warnings of the last profile reading (only new ones are reported).
    profile_warnings: Vec<String>,
    /// What `profiles\` held at the last reading.
    profiles_stamp: ProfilesStamp,
    /// Games (lowercase exe) whose profile could not be created at
    /// detection: warned once per run of the app.
    profile_failures: HashSet<String>,
    /// The resolved profile of the current game.
    game_profile: Option<Profile>,
    current: Option<Running>,
    /// The last buffer kept (see [`state::LAST_BUFFER_KEPT`]).
    last: Option<Running>,
    /// When the last clip was asked, and whether it is still to be written.
    last_clip: Option<(Instant, Arc<AtomicBool>)>,
    /// Held while a clip is written: one at a time. Several at once would
    /// share the disk, and a hard disk would finish none for minutes.
    clip_writing: Arc<Mutex<()>>,
    /// A clip that could not be written is kept to be tried again: one at
    /// a time, for the memory.
    clip_waiting: Arc<AtomicBool>,
    /// The disk of the library was told almost full, and still is.
    low_space_told: Arc<AtomicBool>,
    /// The engine stops: nothing is tried again.
    stopping: Arc<AtomicBool>,
    /// A screenshot is being taken.
    shot_busy: Arc<AtomicBool>,
    /// The `clipper-save` and `clipper-shot` threads not yet seen ended:
    /// waited for before the engine stops.
    workers: Vec<JoinHandle<()>>,
    /// The hotkeys of the [`Engine`] handle, to register them again when
    /// they were lost, and the channel their presses are sent on.
    hotkeys: Arc<Mutex<Hotkeys>>,
    requests: Sender<Request>,
}

impl Core {
    fn new(
        config: Config,
        paths: ConfigPaths,
        library: PathBuf,
        events: Events,
        hotkeys: Arc<Mutex<Hotkeys>>,
        requests: Sender<Request>,
    ) -> Self {
        let lists = GameLists::new(&[], &config.detection.exclude);
        let saved_left_on = LeftOn::load(&paths);
        let mut core = Core {
            config,
            paths,
            library,
            events,
            session: SessionState::new(),
            desktop_monitor: saved_left_on.monitor,
            saved_left_on,
            detector: Detector::new(lists),
            profiles: Vec::new(),
            profile_warnings: Vec::new(),
            profiles_stamp: ProfilesStamp::default(),
            profile_failures: HashSet::new(),
            game_profile: None,
            current: None,
            last: None,
            last_clip: None,
            clip_writing: Arc::new(Mutex::new(())),
            clip_waiting: Arc::new(AtomicBool::new(false)),
            low_space_told: Arc::new(AtomicBool::new(false)),
            stopping: Arc::new(AtomicBool::new(false)),
            shot_busy: Arc::new(AtomicBool::new(false)),
            workers: Vec::new(),
            hotkeys,
            requests,
        };
        core.reload_profiles();
        if core.saved_left_on.on {
            core.feed(Input::Resume, Instant::now());
        }
        core
    }

    fn run(mut self, requests: Receiver<Request>) {
        let mut next_poll = Instant::now();
        loop {
            let wait = next_poll.saturating_duration_since(Instant::now());
            match requests.recv_timeout(wait) {
                Ok(Request::Action(action)) => self.act(action),
                Ok(Request::Config(config, library, done)) => {
                    self.apply_config(*config, library);
                    let _ = done.try_send(());
                }
                Ok(Request::Report(event)) => self.emit(event),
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
        self.stopping.store(true, Ordering::SeqCst);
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
        self.events.send(event);
    }

    fn warn(&self, message: impl Into<String>) {
        self.emit(EngineEvent::Warning(message.into()));
    }

    fn act(&mut self, action: EngineAction) {
        match action {
            EngineAction::ToggleBuffer => self.feed(Input::Toggle, Instant::now()),
            EngineAction::PauseBuffer => self.feed(Input::Pause, Instant::now()),
            EngineAction::SetBuffer(on) => self.feed(Input::SetBuffer(on), Instant::now()),
            EngineAction::SaveClip => self.save_clip(),
            EngineAction::GameScreenshot => self.screenshot(ShotKind::Remote(None)),
            EngineAction::GameHotsampleScreenshot(factor) => {
                self.screenshot(ShotKind::Remote(Some(factor)))
            }
            EngineAction::Screenshot => self.screenshot(ShotKind::Normal),
            EngineAction::HotsampleScreenshot(factor) => {
                self.screenshot(ShotKind::Enlarged(factor))
            }
        }
    }

    /// The once-per-second work: profiles, detection, recorder health.
    fn poll(&mut self, now: Instant) {
        self.workers.retain(|worker| !worker.is_finished());
        self.events.report_dropped();
        self.retry_hotkeys(now);
        // A file added, removed, or rewritten in place.
        if profiles_stamp(&self.paths.profiles_dir()) != self.profiles_stamp {
            let before = self.recording_settings();
            self.reload_profiles();
            self.follow_game_name();
            self.settings_changed(before);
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
            } else {
                self.follow_microphone(status.missing_microphone);
            }
        }
        self.feed(Input::Tick, now);
    }

    /// Tells that the microphone chosen is not plugged in (`missing`), or
    /// that it is back.
    fn follow_microphone(&mut self, missing: Option<MissingDevice>) {
        let Some(running) = &mut self.current else {
            return;
        };
        let event = microphone_event(running.missing_microphone.as_deref(), missing.as_ref());
        running.missing_microphone = missing.map(|device| device.name);
        if let Some(event) = event {
            self.emit(event);
        }
    }

    /// Whether the current recorder still records something that exists:
    /// it runs, and the game window it is about is still a window. Read when
    /// it is replaced: a screen still recorded is then dropped, and a game
    /// still there was left for another one.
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
                    self.ensure_profile(&game);
                    // A profile changed since the last start applies now.
                    self.reload_profiles();
                    game.name = GameLists::new(&self.profiles, &self.config.detection.exclude)
                        .display_name(&game.exe);
                    let profile = self.profile_of(&game.exe);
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

    /// Gives `game` its profile file if it has none, named after its store,
    /// else the product name of its executable, else its window's title. A failure is logged
    /// once per game and per run of the app; the game starts all the same.
    fn ensure_profile(&mut self, game: &DetectedGame) {
        let exe = game.exe.as_str();
        let name = || {
            let path = process_path(game.pid);
            let store = path.as_deref().and_then(store_name);
            let product = path.as_deref().and_then(product_name);
            let title = window_title(game.hwnd);
            detected_name(exe, store.as_deref(), product.as_deref(), &title)
        };
        match ensure_game_profile(&self.paths, &self.profiles, exe, name) {
            Ok(true) => tracing::info!("created the profile of {exe}"),
            Ok(false) => {}
            Err(e) => {
                if self.profile_failures.insert(exe.to_lowercase()) {
                    tracing::warn!("{e}");
                }
            }
        }
    }

    /// Tries to register lost hotkeys again, every [`HOTKEY_RETRY`].
    fn retry_hotkeys(&self, now: Instant) {
        // `try_lock`: never waits for the handle, which holds the lock
        // while it registers or releases them. Next poll then.
        if let Some(mut hotkeys) = try_lock(&self.hotkeys)
            && hotkeys.retry_due(now)
        {
            let _ = hotkeys.register(&self.requests);
        }
    }

    /// The profile of the game `exe`, with the settings as they are now.
    fn profile_of(&self, exe: &str) -> Profile {
        resolve(
            &self.config.profile,
            find_profile(&self.profiles, exe).map(|p| &p.overrides),
        )
    }

    /// The settings the current recorder would be started with now; `None`
    /// without one.
    fn recording_settings(&self) -> Option<RecordingSettings> {
        let running = self.current.as_ref()?;
        let profile = match (running.captured, &self.game_profile) {
            (Captured::GameWindow(_) | Captured::GameMonitor(_), Some(profile)) => profile.clone(),
            _ => resolve(&self.config.profile, None),
        };
        Some(RecordingSettings {
            microphone: profile
                .mic
                .then(|| self.config.audio.input_device())
                .flatten()
                .map(|device| device.id),
            profile,
        })
    }

    /// New settings from [`Engine::apply_config`].
    fn apply_config(&mut self, config: Config, library: PathBuf) {
        let before = self.recording_settings();
        self.config = config;
        self.library = library;
        self.detector.set_lists(GameLists::new(
            &self.profiles,
            &self.config.detection.exclude,
        ));
        self.settings_changed(before);
    }

    /// After the settings or the game profiles changed: resolves the
    /// profile of the current game again (its hotsampling counts from the
    /// next screenshot; its `auto_buffer` does not start or stop anything,
    /// it is read when a game starts), and warns if the recorder that runs,
    /// whose settings were `before`, would now be started differently. It is
    /// left running: the new settings wait for its next start.
    fn settings_changed(&mut self, before: Option<RecordingSettings>) {
        if let Some(game) = self.session.game() {
            self.game_profile = Some(self.profile_of(&game.exe));
        }
        if let (Some(before), Some(after)) = (before, self.recording_settings())
            && !before.same(&after)
        {
            self.warn(SETTINGS_PENDING);
        }
    }

    /// Reads the game profiles again and gives the detector its new lists.
    /// The game running takes the name its profile now gives it: its next
    /// clips and screenshots go to the folder of that name (the app moves
    /// those already taken).
    fn follow_game_name(&mut self) {
        let Some(game) = self.session.game() else {
            return;
        };
        let name =
            GameLists::new(&self.profiles, &self.config.detection.exclude).display_name(&game.exe);
        if name == game.name {
            return;
        }
        let old = game.name.clone();
        tracing::info!("the game {old} is now named {name}");
        if let Some(running) = &mut self.current
            && matches!(
                running.captured,
                Captured::GameWindow(_) | Captured::GameMonitor(_)
            )
            && running.name == old
        {
            running.name = name.clone();
        }
        self.session.rename_game(name);
    }

    fn reload_profiles(&mut self) {
        self.profiles_stamp = profiles_stamp(&self.paths.profiles_dir());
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
        self.remember_left_on();
    }

    /// Writes whether the buffer is left on, and on which monitor, when that
    /// changed. A failure is logged: the buffer works all the same.
    fn remember_left_on(&mut self) {
        let now = LeftOn {
            on: self.session.left_on(),
            monitor: self.desktop_monitor,
        };
        if now != self.saved_left_on {
            if let Err(e) = now.save(&self.paths) {
                tracing::warn!("the state of the buffer is not remembered: {e}");
            }
            // Not tried again every second.
            self.saved_left_on = now;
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
                // Halted: its target may still be there, and it would go on
                // capturing and encoding, its buffer growing to win every
                // clip.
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
                let audio = profile
                    .audio_settings(Some(game.pid))
                    .with_input(self.config.audio.input_device());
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
            target @ (RecordTarget::Desktop { .. } | RecordTarget::LastDesktop) => {
                let profile = resolve(&self.config.profile, None);
                let monitor = monitor_or_primary(match target {
                    RecordTarget::Desktop {
                        main_monitor: false,
                    } => monitor_under_cursor(),
                    // Unplugged since: the main one, until it is back.
                    RecordTarget::LastDesktop => self
                        .desktop_monitor
                        .filter(|&monitor| monitor_size(monitor).is_some()),
                    _ => None,
                });
                let size = monitor_size(monitor)
                    .ok_or_else(|| StartError::fatal(format!("monitor {monitor} not found")))?;
                // No game: no game tracks.
                let tracks: Vec<Track> = profile
                    .tracks
                    .iter()
                    .copied()
                    .filter(|t| !matches!(t, Track::Game | Track::GameVoiceMic))
                    .collect();
                let audio = AudioSettings::with_tracks(&tracks, profile.mic, profile.voice, None)
                    .with_input(self.config.audio.input_device());
                let recorder = Recorder::start(
                    CaptureTarget::Monitor(monitor),
                    profile.video_settings(size),
                    audio,
                )
                .map_err(StartError::fatal)?;
                let desktop = desktop_name(&self.library);
                self.started(
                    recorder,
                    &profile,
                    format!("{desktop} (monitor {monitor})"),
                    Captured::Desktop,
                    desktop.to_string(),
                    Some(monitor),
                );
                if target != RecordTarget::LastDesktop {
                    self.desktop_monitor = Some(monitor);
                }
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
        self.check_space(status.bitrate_bps * u64::from(profile.buffer_seconds) / 8);
        self.current = Some(Running {
            recorder: Arc::new(recorder),
            name,
            captured,
            // Told at the next poll, once the audio has looked for it.
            missing_microphone: None,
        });
    }

    /// Warns, once, when the disk of the library has no room for a few
    /// clips of `clip_bytes`. Off this thread, and not waited for: a disk
    /// asleep or a server away takes its time to answer.
    fn check_space(&self, clip_bytes: u64) {
        let library = self.library.clone();
        let events = self.events.clone();
        let told = Arc::clone(&self.low_space_told);
        let spawned = std::thread::Builder::new()
            .name("clipper-space".into())
            .spawn(move || {
                let Some(free) = free_space(&library) else {
                    return;
                };
                let low = free < clip_bytes.saturating_mul(LOW_SPACE_CLIPS);
                if low && !told.load(Ordering::SeqCst) {
                    events.send(EngineEvent::Warning(format!(
                        "{LOW_SPACE}{}",
                        free / 1_000_000
                    )));
                }
                told.store(low, Ordering::SeqCst);
            });
        if let Err(e) = spawned {
            tracing::warn!("free space not checked: {e}");
        }
    }

    fn save_clip(&mut self) {
        let now = Instant::now();
        if let Some((asked, pending)) = &self.last_clip
            && repeats_clip(now - *asked, pending.load(Ordering::SeqCst))
        {
            self.warn(CLIP_SAVING);
            return;
        }
        let mut source = self.session.clip_source(now);
        if source == ClipSource::Either
            && let (Some(current), Some(last)) = (&self.current, &self.last)
        {
            source = pick_clip_source(
                current.recorder.status().buffered_us,
                last.recorder.status().buffered_us,
                self.session.left_behind() && current.name != last.name,
            );
        }
        let running = match source {
            ClipSource::Active | ClipSource::Either => self.current.as_ref(),
            ClipSource::Last => self.last.as_ref(),
            ClipSource::None => None,
        };
        let Some(running) = running else {
            self.refuse(NO_BUFFER);
            return;
        };
        let dir = media_dir(&self.library, &running.name);
        // Taken now: it may wait for another clip to be written.
        let clip = running.recorder.take_clip(&dir, &running.name);
        let events = self.events.clone();
        let sound = self.config.feedback_sound;
        let writing = Arc::clone(&self.clip_writing);
        let pending = Arc::new(AtomicBool::new(true));
        self.last_clip = Some((now, Arc::clone(&pending)));
        let pending = BusyFlag(pending);
        let waiting = Arc::clone(&self.clip_waiting);
        let stopping = Arc::clone(&self.stopping);
        // Where it goes if the library cannot be written to.
        let elsewhere = default_library_dir()
            .ok()
            .map(|root| media_dir(&root, &running.name))
            .filter(|other| *other != dir);
        let spawned = self.spawn_worker("clipper-save", move || {
            let pending = pending;
            let start = Instant::now();
            let write = |dir: &Path| {
                let _writing = writing.lock().unwrap_or_else(PoisonError::into_inner);
                std::fs::create_dir_all(dir)?;
                clip.write_in(dir)
            };
            let mut saved = announced_if_slow(&events, CLIP_NOTICE, || write(&dir));
            // Before the event: asked again once told, it is a new clip.
            drop(pending);
            if let Err(e) = &saved
                && !matches!(e, CoreError::NothingToSave)
            {
                tracing::warn!("clip not written in {}: {e}", dir.display());
                saved = write_despite(saved, &write, &dir, elsewhere, &events, &waiting, &stopping);
            }
            let event = match saved {
                Ok(info) => EngineEvent::ClipSaved {
                    info,
                    elapsed: start.elapsed(),
                },
                Err(e) => EngineEvent::Error(format!("clip not saved: {e}")),
            };
            beep(sound, matches!(event, EngineEvent::ClipSaved { .. }));
            let written = match &event {
                EngineEvent::ClipSaved { info, .. } => Some(info.path.clone()),
                _ => None,
            };
            events.send(event);
            // Told first: Windows writes a large clip to a hard disk long
            // after it was given it. A power cut meanwhile would damage it.
            if let Some(path) = written
                && let Err(e) = std::fs::File::options()
                    .write(true)
                    .open(&path)
                    .and_then(|file| file.sync_all())
            {
                tracing::debug!("{} not flushed: {e}", path.display());
            }
        });
        if let Err(e) = spawned {
            self.emit(EngineEvent::Error(format!("clip not saved: {e}")));
        }
    }

    fn screenshot(&mut self, kind: ShotKind) {
        if self.shot_busy.swap(true, Ordering::SeqCst) {
            self.refuse(SHOT_BUSY);
            return;
        }
        let busy = BusyFlag(Arc::clone(&self.shot_busy));
        let shot = self.plan_screenshot(kind);
        let spawned = self.spawn_worker("clipper-shot", move || {
            let _busy = busy;
            shot.take();
        });
        // On failure the closure, and the flag with it, is dropped.
        if let Err(e) = spawned {
            self.emit(EngineEvent::Error(format!("screenshot not taken: {e}")));
        }
    }

    /// How to take a screenshot of `kind` now.
    fn plan_screenshot(&self, kind: ShotKind) -> Screenshot {
        let common = |name: String, source, hotsample, monitor| Screenshot {
            request: ShotRequest {
                dir: media_dir(&self.library, &name),
                name,
                source,
                hotsample,
                monitor,
                clipboard: self.config.screenshots.clipboard,
            },
            sound: self.config.feedback_sound,
            events: self.events.clone(),
        };
        // The game only while it is in front: behind another window, what
        // the user sees, and wants, is the screen. Not so from another
        // device, which may itself be what is in front.
        let remote = matches!(kind, ShotKind::Remote(_));
        let subject = if remote {
            remote_subject(self.session.game().is_some_and(|game| shows(game.hwnd)))
        } else {
            screenshot_subject(self.session.game(), foreground_pid())
        };
        let game = match subject {
            ShotSubject::Game => self.session.game(),
            ShotSubject::Desktop => None,
        };
        let Some(game) = game else {
            if let ShotKind::Remote(Some(_)) = kind {
                self.warn(format!("no game window to enlarge{NOT_ENLARGED}"));
            }
            let monitor = monitor_or_primary(if remote { None } else { monitor_under_cursor() });
            return common(
                desktop_name(&self.library).to_string(),
                ShotSource::Once(CaptureTarget::Monitor(monitor)),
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
        let source = match game_recorder {
            Some(running) if running.captured == Captured::GameWindow(game.hwnd) => {
                ShotSource::Recorder(Arc::clone(&running.recorder), game.hwnd)
            }
            _ => ShotSource::Once(CaptureTarget::Window(game.hwnd)),
        };
        let hotsample = hotsample_factor(kind, ShotSubject::Game).map(|factor| HotsampleRequest {
            hwnd: game.hwnd,
            factor,
            recorder: game_recorder.map(|running| Arc::clone(&running.recorder)),
        });
        common(
            game.name.clone(),
            source,
            hotsample,
            monitor_of_window(game.hwnd),
        )
    }
}

/// What to report of the microphone chosen, reported missing under the name
/// `told` (`None`: it was there), now that it is `missing` or not.
fn microphone_event(told: Option<&str>, missing: Option<&MissingDevice>) -> Option<EngineEvent> {
    match (told, missing) {
        (None, Some(device)) => Some(EngineEvent::MicrophoneMissing {
            name: device.name.clone(),
            instead: device.instead.clone(),
        }),
        (Some(name), None) => Some(EngineEvent::MicrophoneBack { name: name.into() }),
        // Another default one meanwhile: nothing the user has to know.
        (Some(_), Some(_)) | (None, None) => None,
    }
}

/// The clip that `dir` refused (`saved`, an error), written by `write`: in
/// `elsewhere` at once, else in `dir` again, every [`CLIP_RETRY`] for
/// [`CLIP_RETRY_FOR`], unless another clip waits already (`waiting`) or the
/// engine stops (`stopping`). The last error if nothing works.
fn write_despite(
    saved: Result<ClipInfo, CoreError>,
    write: &dyn Fn(&Path) -> Result<ClipInfo, CoreError>,
    dir: &Path,
    elsewhere: Option<PathBuf>,
    events: &Events,
    waiting: &AtomicBool,
    stopping: &AtomicBool,
) -> Result<ClipInfo, CoreError> {
    if let Some(other) = elsewhere {
        match write(&other) {
            Ok(info) => {
                events.send(EngineEvent::Warning(format!(
                    "{CLIP_ELSEWHERE}{}",
                    other.display()
                )));
                return Ok(info);
            }
            Err(e) => tracing::warn!("clip not written in {}: {e}", other.display()),
        }
    }
    if waiting.swap(true, Ordering::SeqCst) {
        return saved;
    }
    let mut saved = saved;
    if let Err(e) = &saved {
        events.send(EngineEvent::Warning(format!("{CLIP_WAITS}{e}")));
    }
    let end = Instant::now() + CLIP_RETRY_FOR;
    while saved.is_err() && Instant::now() < end {
        let next = Instant::now() + CLIP_RETRY;
        while Instant::now() < next && !stopping.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
        saved = write(dir);
        if stopping.load(Ordering::SeqCst) {
            break;
        }
    }
    waiting.store(false, Ordering::SeqCst);
    saved
}

/// The bytes free on the disk of `dir`, which may not exist yet. `None` if
/// Windows does not say.
fn free_space(dir: &Path) -> Option<u64> {
    let there = dir.ancestors().find(|dir| dir.is_dir())?;
    let mut free = 0u64;
    // SAFETY: the path is a NUL-terminated string that outlives the call, and
    // `free` receives a u64.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(there), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// Whether a clip asked `since` the last one, still `pending` or not, is that
/// one asked again ([`CLIP_REPEAT`]).
fn repeats_clip(since: Duration, pending: bool) -> bool {
    pending && since < CLIP_REPEAT
}

/// Runs `save`, and sends [`CLIP_SAVING`] if it is not done after `notice`.
fn announced_if_slow<T>(events: &Events, notice: Duration, save: impl FnOnce() -> T) -> T {
    let (done, waiting) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        // Without the thread, the clip is saved all the same.
        let _ = std::thread::Builder::new()
            .name("clipper-save-notice".into())
            .spawn_scoped(scope, move || {
                if waiting.recv_timeout(notice) == Err(RecvTimeoutError::Timeout) {
                    events.send(EngineEvent::Warning(CLIP_SAVING.into()));
                }
            });
        // Dropped when `save` ends, by a panic too.
        let _done = done;
        save()
    })
}

/// Clears an "in progress" flag (screenshot, clip) when dropped.
struct BusyFlag(Arc<AtomicBool>);

impl Drop for BusyFlag {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// A screenshot to take, on its own thread.
struct Screenshot {
    request: ShotRequest,
    sound: bool,
    events: Events,
}

impl Screenshot {
    fn take(self) {
        let start = Instant::now();
        let events = &self.events;
        let mut warn = |message: String| events.send(EngineEvent::Warning(message));
        let event = match take_screenshot(&self.request, &mut warn) {
            Ok(outcome) => EngineEvent::ScreenshotSaved {
                info: outcome.info,
                clipboard: outcome.clipboard,
                hotsampled: outcome.hotsampled,
                elapsed: start.elapsed(),
            },
            Err(e) => EngineEvent::Error(format!("screenshot not taken: {e}")),
        };
        beep(
            self.sound,
            matches!(event, EngineEvent::ScreenshotSaved { .. }),
        );
        self.events.send(event);
    }
}

/// What the profiles folder holds, to notice any change: a file added,
/// removed or renamed, and a file rewritten in place (which leaves the
/// folder's own date alone).
#[derive(Debug, Default, PartialEq, Eq)]
struct ProfilesStamp {
    /// Modification time of the folder; `None` without it.
    dir: Option<SystemTime>,
    /// Name, modification time and size of its `*.toml` files, sorted.
    files: Vec<(String, Option<SystemTime>, u64)>,
}

/// The stamp of the profiles folder `dir`. Reads the folder's listing
/// only, no file is opened.
fn profiles_stamp(dir: &Path) -> ProfilesStamp {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_toml = Path::new(&name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"));
            let meta = entry.metadata().ok().filter(|meta| meta.is_file())?;
            is_toml.then(|| (name, meta.modified().ok(), meta.len()))
        })
        .collect();
    files.sort();
    ProfilesStamp {
        dir: std::fs::metadata(dir).and_then(|meta| meta.modified()).ok(),
        files,
    }
}

/// The process of the foreground window, `None` without one.
fn foreground_pid() -> Option<u32> {
    // SAFETY: no precondition.
    let hwnd = unsafe { GetForegroundWindow() };
    window_process_id(hwnd.0 as isize)
}

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

/// Whether `hwnd` is a window that is not minimized: it has a picture.
fn shows(hwnd: isize) -> bool {
    // SAFETY: accepts any value.
    is_window(hwnd) && !unsafe { IsIconic(handle(hwnd)) }.as_bool()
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

/// Locks `mutex` if it is free, poisoned or not (what it holds is whole
/// between two statements); `None` while another thread holds it.
fn try_lock<T>(mutex: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    match mutex.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hotkey_left_empty_is_not_registered() {
        let key = |text: &str| Hotkey::parse(text).unwrap();
        let all = Config::default().hotkeys().unwrap();
        assert_eq!(
            registrations(all),
            [
                (HOTKEY_CLIP, key("Alt+F10")),
                (HOTKEY_SCREENSHOT, key("Alt+F1")),
                (HOTKEY_TOGGLE, key("Alt+F9")),
                (HOTKEY_HOTSAMPLE_X2, key("Alt+F2")),
                (HOTKEY_HOTSAMPLE_X3, key("Alt+F3")),
                (HOTKEY_HOTSAMPLE_X4, key("Alt+F5")),
            ]
        );
        let mut config = Config::default();
        config.hotkeys.hotsample_x2 = String::new();
        config.hotkeys.hotsample_x4 = String::new();
        let ids: Vec<u32> = registrations(config.hotkeys().unwrap())
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            ids,
            [
                HOTKEY_CLIP,
                HOTKEY_SCREENSHOT,
                HOTKEY_TOGGLE,
                HOTKEY_HOTSAMPLE_X3
            ]
        );
    }

    #[test]
    fn each_enlarged_screenshot_hotkey_asks_for_its_factor() {
        assert_eq!(hotkey_action(HOTKEY_CLIP), Some(EngineAction::SaveClip));
        assert_eq!(
            hotkey_action(HOTKEY_SCREENSHOT),
            Some(EngineAction::Screenshot)
        );
        assert_eq!(
            hotkey_action(HOTKEY_TOGGLE),
            Some(EngineAction::ToggleBuffer)
        );
        assert_eq!(
            hotkey_action(HOTKEY_HOTSAMPLE_X2),
            Some(EngineAction::HotsampleScreenshot(2))
        );
        assert_eq!(
            hotkey_action(HOTKEY_HOTSAMPLE_X3),
            Some(EngineAction::HotsampleScreenshot(3))
        );
        assert_eq!(
            hotkey_action(HOTKEY_HOTSAMPLE_X4),
            Some(EngineAction::HotsampleScreenshot(4))
        );
        assert_eq!(hotkey_action(0), None);
        assert_eq!(hotkey_action(7), None);
    }

    #[test]
    fn a_microphone_unplugged_is_told_once_then_once_back() {
        let missing = |instead: Option<&str>| MissingDevice {
            name: "Yeti".into(),
            instead: instead.map(String::from),
        };
        assert_eq!(microphone_event(None, None), None);
        assert_eq!(
            microphone_event(None, Some(&missing(Some("Webcam")))),
            Some(EngineEvent::MicrophoneMissing {
                name: "Yeti".into(),
                instead: Some("Webcam".into()),
            })
        );
        assert_eq!(microphone_event(Some("Yeti"), Some(&missing(None))), None);
        assert_eq!(
            microphone_event(Some("Yeti"), None),
            Some(EngineEvent::MicrophoneBack {
                name: "Yeti".into()
            })
        );
    }

    #[test]
    fn another_microphone_waits_for_the_next_start() {
        let settings = |microphone: Option<&str>| RecordingSettings {
            profile: resolve(&Config::default().profile, None),
            microphone: microphone.map(String::from),
        };
        assert!(settings(None).same(&settings(None)));
        assert!(settings(Some("yeti")).same(&settings(Some("yeti"))));
        assert!(!settings(Some("yeti")).same(&settings(None)));
    }

    #[test]
    fn a_clip_asked_again_while_it_is_written_is_the_same_one() {
        assert!(repeats_clip(Duration::from_millis(200), true));
        assert!(repeats_clip(CLIP_REPEAT - Duration::from_millis(1), true));
        // Later, something else happened: another clip, even if the disk is
        // still busy with the first one.
        assert!(!repeats_clip(CLIP_REPEAT, true));
        // Written: pressing again asks for another one.
        assert!(!repeats_clip(Duration::from_millis(200), false));
    }

    #[test]
    fn only_a_slow_clip_is_announced_before_it_is_saved() {
        let (events, received) = Events::new();
        assert_eq!(announced_if_slow(&events, Duration::from_secs(20), || 1), 1);
        assert_eq!(received.try_iter().count(), 0);

        // Not finished until it is announced.
        let told = announced_if_slow(&events, Duration::from_millis(20), || {
            received.recv_timeout(Duration::from_secs(20))
        });
        assert_eq!(told, Ok(EngineEvent::Warning(CLIP_SAVING.into())));
        assert_eq!(received.try_iter().count(), 0, "told once");
    }

    fn written(path: &Path) -> ClipInfo {
        ClipInfo {
            path: path.join("clip.mp4"),
            duration_us: 1,
            bytes: 1,
            start_us: 0,
        }
    }

    fn full() -> CoreError {
        std::io::Error::from(std::io::ErrorKind::StorageFull).into()
    }

    #[test]
    fn a_clip_the_library_refuses_is_written_elsewhere_and_told() {
        let (events, received) = Events::new();
        let write = |dir: &Path| {
            if dir == Path::new("D:\\Videos") {
                Ok(written(dir))
            } else {
                Err(full())
            }
        };
        let flag = || AtomicBool::new(false);
        let saved = write_despite(
            Err(full()),
            &write,
            Path::new("X:\\Library"),
            Some("D:\\Videos".into()),
            &events,
            &flag(),
            &flag(),
        );
        assert_eq!(saved.unwrap().path, Path::new("D:\\Videos\\clip.mp4"));
        assert_eq!(
            received.try_recv().unwrap(),
            EngineEvent::Warning(format!("{CLIP_ELSEWHERE}D:\\Videos"))
        );
    }

    #[test]
    fn a_clip_that_waits_is_tried_a_last_time_when_the_engine_stops() {
        let (events, received) = Events::new();
        let tries = AtomicUsize::new(0);
        let write = |dir: &Path| {
            tries.fetch_add(1, Ordering::SeqCst);
            Ok(written(dir))
        };
        let dir = Path::new("X:\\Library");
        let (waiting, stopping) = (AtomicBool::new(false), AtomicBool::new(true));
        let saved = write_despite(Err(full()), &write, dir, None, &events, &waiting, &stopping);
        assert!(saved.is_ok());
        assert_eq!(tries.load(Ordering::SeqCst), 1);
        assert!(!waiting.load(Ordering::SeqCst));
        assert!(matches!(
            received.try_recv().unwrap(),
            EngineEvent::Warning(message) if message.starts_with(CLIP_WAITS)
        ));
        // Another one waits already: this one is not kept in memory too.
        waiting.store(true, Ordering::SeqCst);
        let saved = write_despite(Err(full()), &write, dir, None, &events, &waiting, &stopping);
        assert!(saved.is_err());
        assert_eq!(tries.load(Ordering::SeqCst), 1);
        assert!(waiting.load(Ordering::SeqCst));
    }

    #[test]
    fn the_free_space_of_a_folder_not_made_yet_is_that_of_its_disk() {
        let dir = std::env::temp_dir();
        assert!(free_space(&dir).unwrap() > 0);
        assert!(free_space(&dir.join("not").join("made")).unwrap() > 0);
        assert_eq!(free_space(Path::new("")), None);
    }

    #[test]
    fn a_poisoned_lock_is_still_taken_and_a_held_one_is_not_waited_for() {
        let mutex = Arc::new(Mutex::new(1));
        let poisoner = Arc::clone(&mutex);
        let panicked = std::thread::spawn(move || {
            let _guard = poisoner.lock().unwrap();
            // Unwinds with the lock held, without a panic message in the
            // test output.
            std::panic::resume_unwind(Box::new("poison"));
        })
        .join();
        assert!(panicked.is_err());
        assert!(mutex.is_poisoned());
        // The hotkeys lost are still registered again.
        *try_lock(&mutex).expect("poisoned, but free") += 1;
        assert_eq!(*try_lock(&mutex).unwrap(), 2);

        let held = try_lock(&mutex).unwrap();
        assert!(try_lock(&mutex).is_none(), "never waits");
        drop(held);
    }

    #[test]
    fn a_profile_rewritten_in_place_changes_the_stamp() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("profiles");
        // No folder yet.
        assert_eq!(profiles_stamp(&dir), ProfilesStamp::default());
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("game.toml");
        std::fs::write(&file, "exe = \"game.exe\"\nfps = 60\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "not a profile").unwrap();
        let before = profiles_stamp(&dir);
        assert_eq!(before.files.len(), 1, "{before:?}");
        assert_eq!(before.files[0].0, "game.toml");
        // Nothing changed: the same stamp.
        assert_eq!(profiles_stamp(&dir), before);

        // Same size, same name, another date: the folder's own date does not
        // change, the stamp does.
        std::fs::write(&file, "exe = \"game.exe\"\nfps = 30\n").unwrap();
        let later = before.files[0].1.unwrap() + Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let after = profiles_stamp(&dir);
        assert_ne!(after, before);
        let size = before.files[0].2;
        assert_eq!(after.files[0], ("game.toml".to_string(), Some(later), size));
        assert_eq!(after.dir, before.dir);
        assert_eq!(profiles_stamp(&dir), after);

        // Another size alone changes it too.
        std::fs::write(&file, "exe = \"game.exe\"\n").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_ne!(profiles_stamp(&dir), after);
    }
}
