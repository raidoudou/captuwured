//! `clipper-cli`: the daemon (game detection, clips, screenshots), one-shot
//! screenshots, game profiles and a detection diagnostic; without a
//! subcommand, records a monitor or a window into the replay buffer and
//! saves a clip each time the clip hotkey is pressed.

mod addon;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use clap::{Parser, Subcommand, ValueEnum};
use clipper_core::CoreError;
use clipper_core::audio::process::find_root_process;
use clipper_core::capture::{CaptureTarget, list_monitors};
use clipper_core::config::profile::{add_game_profile, load_game_profiles};
use clipper_core::config::{Config, ConfigPaths, load_config};
use clipper_core::display::{
    init_dpi_awareness, monitor_of_window, monitor_or_primary, monitor_under_cursor,
};
use clipper_core::engine::{Engine, EngineEvent, StopReason};
use clipper_core::game::{
    Detector, GameEvent, GameLists, ProbeReport, Verdict, builtin_exclusions, builtin_games,
};
use clipper_core::hotkey::{Hotkey, HotkeyListener};
use clipper_core::library::{
    DESKTOP_NAME, default_library_dir, desktop_name, local_now, media_dir, sanitize_name,
};
use clipper_core::recorder::Recorder;
use clipper_core::settings::{AudioSettings, Codec, Track, VideoSettings};
use clipper_core::shot::{HotsampleRequest, ShotRequest, ShotSource, take_screenshot};
use tracing_subscriber::EnvFilter;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::Console::GetConsoleWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
};
use windows::core::BOOL;

/// Id of the clip hotkey.
const CLIP_HOTKEY: u32 = 1;
/// How often the recorder status and Ctrl+C are checked.
const POLL_INTERVAL: Duration = Duration::from_millis(500);
/// `detect`: polls before the first line, so that a window still being
/// measured (3D use) has its verdict. The first poll is immediate: the first
/// line comes `DETECT_WARMUP_POLLS - 1` seconds after the start.
const DETECT_WARMUP_POLLS: u32 = 3;
/// `detect`: one poll per second, like the daemon.
const DETECT_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Parser)]
#[command(
    version,
    about = "Captuwured: records the screen and saves the last seconds on a hotkey",
    long_about = "Captuwured: records the screen and saves the last seconds on a hotkey.\n\n\
                  Without a subcommand, records a monitor or a window with the options below \
                  (Alt+F10 saves a clip). The daemon subcommand detects games and records them \
                  with their profile.",
    args_conflicts_with_subcommands = true
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    record: RecordArgs,
}

#[derive(Subcommand)]
enum Command {
    /// Detect the game in the foreground and record it with its profile;
    /// clips, screenshots and the buffer on hotkeys. Ctrl+C to quit.
    Daemon(DaemonArgs),
    /// Take one screenshot (PNG) into the library. Without a target: the
    /// monitor under the mouse cursor.
    Screenshot(ScreenshotArgs),
    /// List the known games or add a game profile.
    Games {
        #[command(subcommand)]
        command: GamesCommand,
    },
    /// Show every second what the detection sees in the foreground, to find
    /// a game's executable name. Ctrl+C to quit.
    Detect(DetectArgs),
    /// Check, pack and publish add-ons; make theme add-ons from the logo
    /// palettes (docs/design/palettes.json).
    Addon {
        #[command(subcommand)]
        command: addon::AddonCommand,
    },
}

#[derive(Subcommand)]
enum GamesCommand {
    /// The built-in games, the game profiles and the excluded executables.
    List {
        #[command(flatten)]
        config: ConfigDirArg,
    },
    /// Create a game profile (profiles\<EXE>.toml), so that the game is
    /// detected even windowed.
    Add {
        /// Executable of the game, e.g. StarCitizen.exe (see `detect`).
        #[arg(value_name = "EXE")]
        exe: String,
        /// Name of the game, also its folder in the library [default: from
        /// the executable].
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        config: ConfigDirArg,
    },
}

/// Where the settings are read from.
#[derive(clap::Args)]
struct ConfigDirArg {
    /// Settings folder (config.toml and profiles\) [default: %APPDATA%\Captuwured].
    #[arg(long, value_name = "DIR")]
    config_dir: Option<PathBuf>,
}

impl ConfigDirArg {
    fn paths(&self) -> Result<ConfigPaths, String> {
        match &self.config_dir {
            Some(dir) => Ok(ConfigPaths { dir: dir.clone() }),
            None => ConfigPaths::default_dir().map_err(|e| format!("{e}; pass --config-dir <DIR>")),
        }
    }
}

#[derive(clap::Args)]
struct DaemonArgs {
    #[command(flatten)]
    config: ConfigDirArg,
}

#[derive(clap::Args)]
struct DetectArgs {
    #[command(flatten)]
    config: ConfigDirArg,
}

#[derive(clap::Args)]
struct ScreenshotArgs {
    /// Monitor to capture (see --list-monitors) [default: the one under the mouse cursor].
    #[arg(long, conflicts_with = "window_title")]
    monitor: Option<usize>,
    /// Capture the first visible window whose title contains this text (case-insensitive).
    #[arg(long, value_name = "TEXT")]
    window_title: Option<String>,
    /// Also copy the screenshot to the clipboard (always done when
    /// [screenshots] clipboard = true in config.toml).
    #[arg(long)]
    clipboard: bool,
    /// Take the screenshot larger than the screen: the window is enlarged
    /// FACTOR times for a moment (borderless or windowed games only).
    #[arg(
        long,
        value_name = "FACTOR",
        requires = "window_title",
        // clap drops a requirement that conflicts with a present argument.
        conflicts_with = "monitor",
        value_parser = clap::value_parser!(u32).range(2..=4)
    )]
    hotsample: Option<u32>,
    #[command(flatten)]
    config: ConfigDirArg,
}

/// The recording options, used without a subcommand.
#[derive(clap::Args)]
struct RecordArgs {
    /// Monitor to record (see --list-monitors). Default: the primary one.
    #[arg(long, conflicts_with = "window_title")]
    monitor: Option<usize>,
    /// Record the first visible window whose title contains this text (case-insensitive).
    #[arg(long, value_name = "TEXT")]
    window_title: Option<String>,
    /// Length of the replay buffer, in seconds [default: 30].
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=3600))]
    seconds: Option<u32>,
    /// Frame rate [default: 60].
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=240))]
    fps: Option<u32>,
    /// Video codec [default: hevc].
    #[arg(long, value_enum)]
    codec: Option<CodecArg>,
    /// Bitrate in Mbps [default: proportional to the resolution and frame rate].
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..=1000))]
    bitrate_mbps: Option<u64>,
    /// Library root: clips go into <DIR>\<name>\, <name> being the window
    /// title or Desktop for a monitor (Bureau in a library that already has
    /// that folder) [default: %USERPROFILE%\Videos\Captuwured].
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
    /// Hotkey that saves a clip.
    #[arg(long, value_name = "KEYS", default_value = "Alt+F10")]
    clip_key: String,
    /// List the monitors and exit.
    #[arg(long)]
    list_monitors: bool,
    /// Record no audio at all.
    #[arg(long, conflicts_with_all = ["tracks", "no_mic", "no_voice", "game_exe"])]
    no_audio: bool,
    /// Audio tracks to record, comma-separated; they are always written in the
    /// order mix, game, voice, mic, gvm (gvm = game + voice + mic)
    /// [default: all five].
    #[arg(long, value_enum, value_delimiter = ',', value_name = "TRACKS")]
    tracks: Option<Vec<TrackArg>>,
    /// Do not record the microphone at all: no Mic track, and no microphone in
    /// Mix or Game + voice + mic.
    #[arg(long)]
    no_mic: bool,
    /// Leave out the Voice (Discord) track and keep Discord out of Game +
    /// voice + mic (Discord stays in Mix, which is everything you hear).
    #[arg(long)]
    no_voice: bool,
    /// Executable of the game, whose audio goes to the Game tracks (needed with
    /// --monitor); the root of its process tree is followed. Overrides the
    /// captured window's process [default: the captured window's process
    /// with --window-title].
    #[arg(long, value_name = "NAME.exe")]
    game_exe: Option<String>,
}

#[derive(Clone, Copy, ValueEnum)]
enum TrackArg {
    /// Everything you hear, plus the microphone.
    Mix,
    /// The game.
    Game,
    /// Discord.
    Voice,
    /// The default microphone.
    Mic,
    /// Game + voice + mic.
    Gvm,
}

impl From<TrackArg> for Track {
    fn from(track: TrackArg) -> Track {
        match track {
            TrackArg::Mix => Track::Mix,
            TrackArg::Game => Track::Game,
            TrackArg::Voice => Track::Voice,
            TrackArg::Mic => Track::Mic,
            TrackArg::Gvm => Track::GameVoiceMic,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CodecArg {
    Hevc,
    H264,
    Av1,
}

impl From<CodecArg> for Codec {
    fn from(codec: CodecArg) -> Codec {
        match codec {
            CodecArg::Hevc => Codec::Hevc,
            CodecArg::H264 => Codec::H264,
            CodecArg::Av1 => Codec::Av1,
        }
    }
}

/// What is recorded, with the clip name prefix and its size.
struct Target {
    capture: CaptureTarget,
    name: String,
    width: u32,
    height: u32,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // The add-on tools touch no settings, no screen: before anything else.
    if let Some(Command::Addon { command }) = cli.command {
        return match addon::run(command) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        };
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();
    // The folders of the app's former name take the new one, before any
    // settings file is read.
    let migrated = clipper_core::app_dirs::migrate_legacy_dirs();
    for done in migrated.results() {
        eprintln!("app folder: {done}");
    }
    if let Some(message) = migration_error(&migrated, cli.config_dir_given()) {
        eprintln!("error: {message}");
        return ExitCode::FAILURE;
    }
    // Physical pixels everywhere (window sizes, detection, hotsampling),
    // before any window exists.
    init_dpi_awareness();
    let result = match cli.command {
        Some(command) => run_command(command),
        None => record(cli.record),
    };
    match result {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

impl Cli {
    /// Whether the settings are read from a `--config-dir` given on the
    /// command line rather than from `%APPDATA%`.
    fn config_dir_given(&self) -> bool {
        let config = match &self.command {
            Some(Command::Daemon(args)) => &args.config,
            Some(Command::Detect(args)) => &args.config,
            Some(Command::Games {
                command: GamesCommand::List { config } | GamesCommand::Add { config, .. },
            }) => config,
            Some(Command::Screenshot(_) | Command::Addon { .. }) | None => return false,
        };
        config.config_dir.is_some()
    }
}

/// Why the CLI must stop after the move of the old folders: the settings
/// folder of the app's former name could not be taken over, and the
/// settings would be read from (or written to) a new, empty one. Not when
/// the settings come from a `--config-dir`.
fn migration_error(
    migrated: &clipper_core::app_dirs::LegacyMigration,
    config_dir_given: bool,
) -> Option<&'static str> {
    (!config_dir_given && migrated.settings_left_behind()).then_some(
        "the settings folder of Raidtech Clipper could not be moved to Captuwured \
         (see above); close Raidtech Clipper and run this again, or pass --config-dir <DIR>",
    )
}

fn run_command(command: Command) -> Result<ExitCode, String> {
    match command {
        Command::Addon { command } => addon::run(command).map(|()| ExitCode::SUCCESS),
        Command::Daemon(args) => daemon(&args.config),
        Command::Screenshot(args) => screenshot(&args),
        Command::Games {
            command: GamesCommand::List { config },
        } => games_list(&config),
        Command::Games {
            command: GamesCommand::Add { exe, name, config },
        } => {
            let file = add_game_profile(&config.paths()?, &exe, name.as_deref())
                .map_err(|e| e.to_string())?;
            println!("Profile created: {}", file.display());
            println!(
                "Add the settings that change for this game to it (see the [profile] section of config.toml)."
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Detect(args) => detect(&args.config),
    }
}

/// A Ctrl+C flag.
fn ctrl_c_flag() -> Result<Arc<AtomicBool>, String> {
    let interrupted = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&interrupted);
    ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst))
        .map_err(|e| format!("cannot install the Ctrl+C handler: {e}"))?;
    Ok(interrupted)
}

/// The library root of `config`.
fn library_root(config: &Config) -> Result<PathBuf, String> {
    match &config.library_dir {
        Some(dir) => Ok(dir.clone()),
        None => default_library_dir().map_err(|e| e.to_string()),
    }
}

/// Local time, `HH:MM:SS`, at the start of the daemon and `detect` lines.
fn clock() -> String {
    let t = local_now();
    format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
}

fn daemon(config_dir: &ConfigDirArg) -> Result<ExitCode, String> {
    clipper_core::init().map_err(|e| e.to_string())?;
    let paths = config_dir.paths()?;
    let config = load_config(&paths).map_err(|e| e.to_string())?;
    let library = library_root(&config)?;
    println!("Settings: {}", paths.config_file().display());
    println!("Game profiles: {}", paths.profiles_dir().display());
    println!("Library: {}", library.display());
    let [x2, x3, x4] = config
        .hotkeys
        .hotsample()
        .map(|hotkey| match hotkey.trim() {
            "" => "no",
            hotkey => hotkey,
        });
    println!(
        "Hotkeys: {} clip, {} screenshot, {} buffer on/off, \
         {x2} / {x3} / {x4} enlarged screenshot x2 / x3 / x4",
        config.hotkeys.clip, config.hotkeys.screenshot, config.hotkeys.toggle_buffer
    );
    let interrupted = ctrl_c_flag()?;
    let config_file = paths.config_file();
    let (engine, events) = Engine::start(config, paths).map_err(|e| match e {
        CoreError::Hotkey(message) => format!(
            "{message}; choose another combination in the [hotkeys] section of {}",
            config_file.display()
        ),
        other => format!("cannot start the daemon: {other}"),
    })?;
    println!("Waiting for a game. Ctrl+C to quit.");

    let print = |event: &EngineEvent| {
        let line = format!("{} {}", clock(), describe(event));
        match event {
            EngineEvent::Warning(_)
            | EngineEvent::MicrophoneMissing { .. }
            | EngineEvent::Error(_) => eprintln!("{line}"),
            _ => println!("{line}"),
        }
    };
    loop {
        match events.recv_timeout(POLL_INTERVAL) {
            Ok(event) => print(&event),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                engine.stop();
                return Err("the engine stopped".into());
            }
        }
        if interrupted.load(Ordering::SeqCst) {
            println!("Stopping…");
            engine.stop();
            // What the work in progress reported while the engine stopped.
            for event in events.try_iter() {
                print(&event);
            }
            return Ok(ExitCode::SUCCESS);
        }
    }
}

/// One line describing `event` (English, the HDR warning as is).
fn describe(event: &EngineEvent) -> String {
    match event {
        EngineEvent::GameStarted { name, exe, pid } => {
            format!("Game started: {name} ({exe}, PID {pid})")
        }
        EngineEvent::GameStopped { name } => format!("Game stopped: {name}"),
        EngineEvent::BufferStarted {
            target,
            width,
            height,
            fps,
            codec,
            bitrate_bps,
            seconds,
            audio_tracks,
        } => {
            let audio = if audio_tracks.is_empty() {
                "no audio".to_string()
            } else {
                format!("audio: {}", audio_tracks.join(", "))
            };
            format!(
                "Buffer started: {target} ({width}x{height} @ {fps} fps, {codec:?}, {:.1} Mbps, last {seconds} s, {audio})",
                *bitrate_bps as f64 / 1_000_000.0
            )
        }
        EngineEvent::BufferStopped { reason } => {
            let reason = match reason {
                StopReason::Toggled => "turned off".to_string(),
                StopReason::GameExited => {
                    "the game ended (its buffer stays saveable for 60 s)".to_string()
                }
                StopReason::Replaced => "replaced by another recording".to_string(),
                StopReason::Failed(error) => format!("error: {error}"),
            };
            format!("Buffer stopped: {reason}")
        }
        EngineEvent::ClipSaved { info, elapsed } => format!(
            "Clip saved: {} ({} ms, {:.1} s, {:.1} MB)",
            info.path.display(),
            elapsed.as_millis(),
            info.duration_us as f64 / 1_000_000.0,
            info.bytes as f64 / 1_000_000.0
        ),
        EngineEvent::ScreenshotSaved {
            info,
            clipboard,
            hotsampled,
            elapsed,
        } => {
            let mut extras = String::new();
            if *hotsampled {
                extras.push_str(", hotsampled");
            }
            if *clipboard {
                extras.push_str(", copied to the clipboard");
            }
            format!(
                "Screenshot saved: {} ({}x{}, {} ms, {:.1} MB{extras})",
                info.path.display(),
                info.width,
                info.height,
                elapsed.as_millis(),
                info.bytes as f64 / 1_000_000.0
            )
        }
        EngineEvent::MicrophoneMissing { name, instead } => match instead {
            Some(instead) => {
                format!("Warning: the microphone {name} is not plugged in, recording {instead}")
            }
            None => {
                format!("Warning: the microphone {name} is not plugged in, and there is no other")
            }
        },
        EngineEvent::MicrophoneBack { name } => {
            format!("Microphone plugged in again: {name}")
        }
        EngineEvent::Warning(message) => format!("Warning: {message}"),
        EngineEvent::Error(message) => format!("Error: {message}"),
    }
}

fn screenshot(args: &ScreenshotArgs) -> Result<ExitCode, String> {
    let paths = args.config.paths()?;
    let config = load_config(&paths).map_err(|e| e.to_string())?;
    let root = library_root(&config)?;
    let start = Instant::now();

    // What to capture: its capture target, its name in the library, its
    // monitor (for the HDR warning) and, for a window, its handle.
    let (target, name, monitor, hwnd) = match (&args.window_title, args.monitor) {
        (Some(text), _) => {
            let (hwnd, title) = find_window(text)
                .ok_or_else(|| format!("no visible window whose title contains \"{text}\""))?;
            let hwnd = hwnd.0 as isize;
            (
                CaptureTarget::Window(hwnd),
                sanitize_name(&title),
                monitor_of_window(hwnd),
                Some(hwnd),
            )
        }
        (None, Some(index)) => {
            if !list_monitors().iter().any(|m| m.index == index) {
                return Err(format!("no monitor {index} (see --list-monitors)"));
            }
            (
                CaptureTarget::Monitor(index),
                desktop_name(&root).to_string(),
                Some(index),
                None,
            )
        }
        (None, None) => {
            let index = monitor_or_primary(monitor_under_cursor());
            (
                CaptureTarget::Monitor(index),
                desktop_name(&root).to_string(),
                Some(index),
                None,
            )
        }
    };

    let request = ShotRequest {
        dir: media_dir(&root, &name),
        name,
        source: ShotSource::Once(target),
        hotsample: match (args.hotsample, hwnd) {
            (Some(factor), Some(hwnd)) => Some(HotsampleRequest {
                hwnd,
                factor,
                recorder: None,
            }),
            _ => None,
        },
        monitor,
        clipboard: args.clipboard || config.screenshots.clipboard,
    };
    let outcome = take_screenshot(&request, &mut |warning| {
        eprintln!("{}", describe(&EngineEvent::Warning(warning)));
    })
    .map_err(|e| e.to_string())?;
    println!(
        "{}",
        describe(&EngineEvent::ScreenshotSaved {
            info: outcome.info,
            clipboard: outcome.clipboard,
            hotsampled: outcome.hotsampled,
            elapsed: start.elapsed(),
        })
    );
    Ok(ExitCode::SUCCESS)
}

fn games_list(config_dir: &ConfigDirArg) -> Result<ExitCode, String> {
    let paths = config_dir.paths()?;
    let config = load_config(&paths).map_err(|e| e.to_string())?;
    let (profiles, warnings) = load_game_profiles(&paths);
    for warning in &warnings {
        eprintln!("Warning: {warning}");
    }
    println!("Built-in games (detected even windowed):");
    for (exe, name) in builtin_games() {
        println!("  {exe}  {name}");
    }
    println!("Game profiles ({}):", paths.profiles_dir().display());
    if profiles.is_empty() {
        println!("  (none)");
    }
    for profile in &profiles {
        let name = profile.name.as_deref().unwrap_or("-");
        println!("  {}  {name}  {}", profile.exe, profile.file.display());
    }
    println!("Never taken for a game (built-in):");
    println!("  {}", builtin_exclusions().join(", "));
    println!(
        "Never taken for a game ([detection] exclude of {}):",
        paths.config_file().display()
    );
    if config.detection.exclude.is_empty() {
        println!("  (none)");
    } else {
        println!("  {}", config.detection.exclude.join(", "));
    }
    Ok(ExitCode::SUCCESS)
}

fn detect(config_dir: &ConfigDirArg) -> Result<ExitCode, String> {
    let paths = config_dir.paths()?;
    let config = load_config(&paths).map_err(|e| e.to_string())?;
    let (profiles, warnings) = load_game_profiles(&paths);
    for warning in &warnings {
        eprintln!("Warning: {warning}");
    }
    let mut detector = Detector::new(GameLists::new(&profiles, &config.detection.exclude));
    let interrupted = ctrl_c_flag()?;
    println!(
        "Put the game in the foreground. First line in about {} s, then one per second; Ctrl+C to quit.",
        DETECT_WARMUP_POLLS - 1
    );
    let mut polls = 0u32;
    while !interrupted.load(Ordering::SeqCst) {
        let started = Instant::now();
        for event in detector.poll(started) {
            println!("{} {}", clock(), describe_game_event(&event));
        }
        polls = polls.saturating_add(1);
        if polls >= DETECT_WARMUP_POLLS {
            let current = match detector.current() {
                Some(game) => format!("{} ({}, PID {})", game.name, game.exe, game.pid),
                None => "none".to_string(),
            };
            println!(
                "{} {} | current game: {current}",
                clock(),
                describe_probe(detector.last_probe().as_ref())
            );
        }
        // Sleep in small steps so that Ctrl+C is quick.
        while started.elapsed() < DETECT_INTERVAL && !interrupted.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// One line for a detection change.
fn describe_game_event(event: &GameEvent) -> String {
    match event {
        GameEvent::Started(game) => {
            format!(
                "Game started: {} ({}, PID {})",
                game.name, game.exe, game.pid
            )
        }
        GameEvent::Stopped(game) => format!("Game stopped: {} ({})", game.name, game.exe),
        GameEvent::WindowChanged(game) => {
            format!("Game window changed: {} ({})", game.name, game.exe)
        }
    }
}

/// What the detection saw in the foreground.
fn describe_probe(probe: Option<&ProbeReport>) -> String {
    let Some(probe) = probe else {
        return "no foreground window".to_string();
    };
    let facts = &probe.facts;
    let verdict = match probe.verdict {
        Verdict::Game => "known game",
        Verdict::NotGame => "not a game",
        Verdict::NeedsGpuCheck => "candidate (3D use decides)",
    };
    let gpu = match probe.gpu_3d_percent {
        Some(percent) => format!("{percent:.1} %"),
        None => "-".to_string(),
    };
    let is_game = match probe.is_game {
        Some(true) => "yes",
        Some(false) => "no",
        None => "measuring",
    };
    let mut state = String::new();
    if facts.minimized {
        state.push_str(", minimized");
    }
    if facts.cloaked {
        state.push_str(", cloaked");
    }
    format!(
        "{} (PID {}), covers its monitor: {}{state}, verdict: {verdict}, 3D: {gpu}, game: {is_game}",
        facts.exe,
        facts.pid,
        if facts.covers_monitor { "yes" } else { "no" },
    )
}

/// Records without a subcommand (the options of Plans 1 and 2).
fn record(args: RecordArgs) -> Result<ExitCode, String> {
    clipper_core::init().map_err(|e| e.to_string())?;

    if args.list_monitors {
        for m in list_monitors() {
            let primary = if m.primary { " (primary)" } else { "" };
            println!("{}: {} {}x{}{primary}", m.index, m.name, m.width, m.height);
        }
        return Ok(ExitCode::SUCCESS);
    }

    let clip_key = Hotkey::parse(&args.clip_key).map_err(|e| e.to_string())?;
    let mut target = resolve_target(&args)?;
    let settings = settings_for(&args, &target);
    // The root of the game's process tree, as the daemon follows it.
    let (audio, game_exe_warning) =
        audio_settings_for(&args, |exe: &str| find_root_process(&[exe]));
    if let Some(warning) = game_exe_warning {
        eprintln!("Audio warning: {warning}");
    }
    let audio_wanted = !audio.tracks.is_empty();
    let root = match &args.out {
        Some(dir) => dir.clone(),
        None => default_library_dir().map_err(|e| format!("{e}; pass --out <DIR>"))?,
    };
    if matches!(target.capture, CaptureTarget::Monitor(_)) {
        // A library that already has the former desktop folder keeps it.
        target.name = desktop_name(&root).into();
    }
    let out_dir = media_dir(&root, &target.name);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;

    let (_hotkeys, presses) =
        HotkeyListener::spawn(vec![(CLIP_HOTKEY, clip_key)]).map_err(|e| e.to_string())?;
    let interrupted = ctrl_c_flag()?;

    let recorder = Recorder::start(target.capture, settings.clone(), audio)
        .map_err(|e| format!("cannot start recording: {e}"))?;
    let status = recorder.status();
    println!(
        "Recording {} ({}x{} @ {} fps, {:?}, {} Mbps, last {} s) into {}",
        target.name,
        target.width,
        target.height,
        settings.fps,
        settings.codec,
        status.bitrate_bps / 1_000_000,
        settings.buffer_seconds,
        out_dir.display()
    );
    match (audio_wanted, status.audio_tracks.is_empty()) {
        (false, _) => println!("Audio: off"),
        (true, true) => println!("Audio: no track recorded"),
        (true, false) => println!("Audio tracks: {}", status.audio_tracks.join(", ")),
    }
    let mut warnings_shown = 0;
    print_new_warnings(&status.audio_warnings, &mut warnings_shown);
    println!("Press {clip_key} to save a clip, Ctrl+C to quit.");

    loop {
        match presses.recv_timeout(POLL_INTERVAL) {
            Ok(CLIP_HOTKEY) => save_clip(&recorder, &out_dir, &target.name),
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let _ = recorder.stop();
                return Err("the hotkey listener stopped".into());
            }
        }
        if interrupted.load(Ordering::SeqCst) {
            println!("Stopping…");
            recorder.stop().map_err(|e| e.to_string())?;
            return Ok(ExitCode::SUCCESS);
        }
        let status = recorder.status();
        print_new_warnings(&status.audio_warnings, &mut warnings_shown);
        if !status.running {
            let reason = status.last_error.unwrap_or_else(|| "unknown error".into());
            eprintln!("Recording stopped: {reason}");
            let _ = recorder.stop();
            return Ok(ExitCode::FAILURE);
        }
    }
}

/// Prints the audio warnings after the first `shown` ones (the recorder only
/// appends to the list) and counts them as shown.
fn print_new_warnings(warnings: &[String], shown: &mut usize) {
    for warning in warnings.iter().skip(*shown) {
        eprintln!("Audio warning: {warning}");
    }
    *shown = (*shown).max(warnings.len());
}

fn save_clip(recorder: &Recorder, dir: &Path, name: &str) {
    let started = Instant::now();
    match recorder.save_clip(dir, name) {
        Ok(clip) => println!(
            "Clip saved: {} ({} ms, {:.1} MB)",
            clip.path.display(),
            started.elapsed().as_millis(),
            clip.bytes as f64 / 1_000_000.0
        ),
        Err(CoreError::NothingToSave) => eprintln!("Nothing to save yet"),
        Err(e) => eprintln!("Clip failed: {e}"),
    }
}

fn resolve_target(args: &RecordArgs) -> Result<Target, String> {
    if let Some(text) = &args.window_title {
        let (hwnd, title) = find_window(text)
            .ok_or_else(|| format!("no visible window whose title contains \"{text}\""))?;
        let mut rect = RECT::default();
        // SAFETY: `rect` is a valid RECT.
        unsafe { GetClientRect(hwnd, &mut rect) }
            .map_err(|e| format!("cannot read the size of \"{title}\": {e}"))?;
        return Ok(Target {
            capture: CaptureTarget::Window(hwnd.0 as isize),
            name: sanitize_name(&title),
            width: (rect.right - rect.left).max(0) as u32,
            height: (rect.bottom - rect.top).max(0) as u32,
        });
    }

    let monitors = list_monitors();
    let monitor = match args.monitor {
        Some(index) => monitors.iter().find(|m| m.index == index),
        None => monitors.iter().find(|m| m.primary),
    };
    let monitor = monitor.ok_or_else(|| match args.monitor {
        Some(index) => format!("no monitor {index} (see --list-monitors)"),
        None => "no primary monitor found".into(),
    })?;
    Ok(Target {
        capture: CaptureTarget::Monitor(monitor.index),
        name: DESKTOP_NAME.into(),
        width: monitor.width,
        height: monitor.height,
    })
}

/// Defaults for the target's size, then the command-line overrides.
fn settings_for(args: &RecordArgs, target: &Target) -> VideoSettings {
    let mut settings = VideoSettings::default_for(target.width, target.height);
    if let Some(seconds) = args.seconds {
        settings.buffer_seconds = seconds;
    }
    if let Some(fps) = args.fps {
        settings.fps = fps;
    }
    if let Some(codec) = args.codec {
        settings.codec = codec.into();
    }
    // Without it the bitrate follows the encoded size and the frame rate.
    if let Some(mbps) = args.bitrate_mbps {
        settings.auto_bitrate = false;
        settings.bitrate_bps = mbps * 1_000_000;
    }
    settings
}

/// The audio tracks asked for on the command line, with the game process
/// found by `find_exe` for `--game-exe`. The second value is a warning when
/// that executable is not running (the recording goes on without it).
fn audio_settings_for(
    args: &RecordArgs,
    find_exe: impl Fn(&str) -> Option<u32>,
) -> (AudioSettings, Option<String>) {
    if args.no_audio {
        return (AudioSettings::disabled(), None);
    }
    let tracks: Vec<Track> = match &args.tracks {
        Some(tracks) => tracks.iter().map(|&t| t.into()).collect(),
        None => Track::ALL.to_vec(),
    };
    let mut warning = None;
    let game_pid = args.game_exe.as_deref().and_then(|exe| {
        let pid = find_exe(exe);
        if pid.is_none() {
            warning = Some(format!("--game-exe: {exe} is not running, ignored"));
        }
        pid
    });
    let settings = AudioSettings::with_tracks(&tracks, !args.no_mic, !args.no_voice, game_pid);
    (settings, warning)
}

/// The first visible top-level window whose title contains `text`
/// (case-insensitive), with its title.
fn find_window(text: &str) -> Option<(HWND, String)> {
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the Vec passed to EnumWindows below, alive for
        // the whole enumeration.
        let windows = unsafe { &mut *(lparam.0 as *mut Vec<WindowCandidate>) };
        // SAFETY: `hwnd` comes from EnumWindows.
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return true.into();
        }
        let mut buf = [0u16; 512];
        // SAFETY: `hwnd` comes from EnumWindows.
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
        let mut pid = 0;
        // SAFETY: `hwnd` comes from EnumWindows; `pid` is a valid u32.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        windows.push(WindowCandidate {
            hwnd: hwnd.0 as isize,
            pid,
            title: String::from_utf16_lossy(&buf[..len.max(0) as usize]),
        });
        true.into()
    }

    let mut windows = Vec::new();
    // SAFETY: `windows` outlives the call.
    let _ = unsafe {
        EnumWindows(
            Some(visit),
            LPARAM(&mut windows as *mut Vec<WindowCandidate> as isize),
        )
    };
    let own = Process {
        pid: std::process::id(),
        // SAFETY: no precondition (null when there is no console).
        console: unsafe { GetConsoleWindow() }.0 as isize,
    };
    select_window(&windows, text, own)
        .map(|w| (HWND(w.hwnd as *mut std::ffi::c_void), w.title.clone()))
}

/// A visible top-level window, in Z-order.
struct WindowCandidate {
    hwnd: isize,
    pid: u32,
    title: String,
}

/// This process and its console window (0 if none), never a capture target.
#[derive(Clone, Copy)]
struct Process {
    pid: u32,
    console: isize,
}

/// The window to capture for `--window-title text`: an exact title match
/// (case-insensitive) if there is one, else the first title containing
/// `text`. Our own windows, our console and any terminal showing our command
/// line (its title contains "--window-title") are skipped.
fn select_window<'a>(
    windows: &'a [WindowCandidate],
    text: &str,
    own: Process,
) -> Option<&'a WindowCandidate> {
    let needle = text.to_lowercase();
    let eligible = || {
        windows.iter().filter(move |w| {
            let title = w.title.to_lowercase();
            !title.is_empty()
                && w.pid != own.pid
                && w.hwnd != own.console
                && !title.contains("--window-title")
        })
    };
    eligible()
        .find(|w| w.title.to_lowercase() == needle)
        .or_else(|| eligible().find(|w| w.title.to_lowercase().contains(&needle)))
}

/// The build helper shared with the app's build.rs, compiled here only to test it.
#[cfg(test)]
#[allow(dead_code)]
mod build_helper {
    include!("../../../scripts/build/copy_ffmpeg_dlls.rs");

    mod tests {
        use super::*;

        #[test]
        fn artifact_dir_is_the_profile_dir_above_build() {
            assert_eq!(
                artifact_dir(Path::new(r"X:\build\target\debug\build\pkg-123\out")),
                Some(PathBuf::from(r"X:\build\target\debug"))
            );
        }

        #[test]
        fn artifact_dir_follows_the_build_dir_layout() {
            assert_eq!(
                artifact_dir(Path::new(r"X:\build\target\debug\build\pkg\0123abcd\out")),
                Some(PathBuf::from(r"X:\build\target\debug"))
            );
        }

        #[test]
        fn artifact_dir_needs_build_at_the_right_place() {
            assert_eq!(
                artifact_dir(Path::new(r"X:\build\target\debug\pkg-123\out")),
                None
            );
            assert_eq!(
                artifact_dir(Path::new(r"X:\build\target\debug\pkg\0123abcd\out")),
                None
            );
            assert_eq!(artifact_dir(Path::new(r"X:\out")), None);
        }

        const PINS: &str = "# version release archive sha256\n\
                            9.1  rel  ffmpeg-9.1  ABCDEF0123\n";

        #[test]
        fn a_pinned_build_passes_the_pin_check() {
            assert_eq!(pin_problem(Some("abcdef0123\r\n"), PINS), None);
        }

        #[test]
        fn a_missing_or_unknown_pin_is_reported() {
            let missing = pin_problem(None, PINS).unwrap();
            assert!(missing.contains("no PIN file"), "{missing}");
            let unknown = pin_problem(Some("0000"), PINS).unwrap();
            assert!(unknown.contains("-Force"), "{unknown}");
            // A comment line is not a pin.
            assert!(pin_problem(Some("sha256"), PINS).is_some());
        }

        #[test]
        fn the_pins_file_has_a_sha256_per_line() {
            for line in FFMPEG_PINS
                .lines()
                .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            {
                let sha256 = line.split_whitespace().nth(3).unwrap_or_default();
                assert_eq!(sha256.len(), 64, "{line}");
                assert!(sha256.chars().all(|c| c.is_ascii_hexdigit()), "{line}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use clipper_core::display::HDR_WARNING;
    use clipper_core::game::{DetectedGame, WindowFacts};
    use clipper_core::mux::ClipInfo;
    use clipper_core::screenshot::ScreenshotInfo;
    use clipper_core::settings::encoder_settings;

    use super::*;

    fn candidate(hwnd: isize, pid: u32, title: &str) -> WindowCandidate {
        WindowCandidate {
            hwnd,
            pid,
            title: title.into(),
        }
    }

    #[test]
    fn window_selection_skips_our_own_console_and_process() {
        let own = Process {
            pid: 10,
            console: 1,
        };
        let windows = [
            candidate(1, 99, "game - console"),
            candidate(2, 10, "Game helper"),
            candidate(3, 50, "cmd - clipper-cli --window-title game"),
            candidate(4, 60, "My Game"),
        ];
        assert_eq!(select_window(&windows, "GAME", own).unwrap().hwnd, 4);
    }

    #[test]
    fn window_selection_prefers_an_exact_title() {
        let own = Process {
            pid: 10,
            console: 0,
        };
        let windows = [
            candidate(1, 20, "Game Launcher"),
            candidate(2, 30, "game"),
            candidate(3, 40, ""),
        ];
        assert_eq!(select_window(&windows, "Game", own).unwrap().hwnd, 2);
        assert_eq!(select_window(&windows, "launch", own).unwrap().hwnd, 1);
        assert!(select_window(&windows, "nothing", own).is_none());
    }

    #[test]
    fn overrides_apply_on_top_of_size_defaults() {
        let target = Target {
            capture: CaptureTarget::Monitor(0),
            name: DESKTOP_NAME.into(),
            width: 3440,
            height: 1440,
        };
        let args = Cli::parse_from([
            "clipper-cli",
            "--fps",
            "120",
            "--codec",
            "av1",
            "--seconds",
            "30",
        ])
        .record;
        let s = settings_for(&args, &target);
        assert_eq!((s.fps, s.codec, s.buffer_seconds), (120, Codec::Av1, 30));
        // The bitrate is left to the recorder: it follows the size and fps.
        assert!(s.auto_bitrate);
        assert_eq!(encoder_settings(&s, (3440, 1440)).bitrate_bps, 100_000_000);

        let args = Cli::parse_from(["clipper-cli", "--bitrate-mbps", "40", "--fps", "120"]).record;
        let s = settings_for(&args, &target);
        assert!(!s.auto_bitrate);
        assert_eq!(s.bitrate_bps, 40_000_000);
        assert_eq!(encoder_settings(&s, (640, 360)).bitrate_bps, 40_000_000);
    }

    fn audio(argv: &[&str]) -> (AudioSettings, Option<String>) {
        let args = Cli::try_parse_from(std::iter::once("clipper-cli").chain(argv.iter().copied()))
            .expect("valid arguments");
        audio_settings_for(&args.record, |exe| (exe == "game.exe").then_some(42))
    }

    #[test]
    fn all_tracks_are_recorded_by_default() {
        assert_eq!(audio(&[]), (AudioSettings::default(), None));
    }

    #[test]
    fn tracks_are_a_subset_in_mp4_order() {
        assert_eq!(
            audio(&["--tracks", "mix,mic"]).0.tracks,
            [Track::Mix, Track::Mic]
        );
        assert_eq!(
            audio(&["--tracks", "gvm,mic,mix,mic"]).0.tracks,
            [Track::Mix, Track::Mic, Track::GameVoiceMic]
        );
    }

    #[test]
    fn no_mic_and_no_voice_remove_their_track() {
        assert_eq!(
            audio(&["--no-mic"]).0.tracks,
            [Track::Mix, Track::Game, Track::Voice, Track::GameVoiceMic]
        );
        assert_eq!(
            audio(&["--tracks", "mix,voice,mic", "--no-voice", "--no-mic"])
                .0
                .tracks,
            [Track::Mix]
        );
    }

    #[test]
    fn no_mic_and_no_voice_keep_their_source_out_of_every_track() {
        let (settings, _) = audio(&[]);
        assert!(settings.mic && settings.voice);
        let (settings, _) = audio(&["--no-mic"]);
        assert!(!settings.mic && settings.voice);
        let (settings, _) = audio(&["--no-voice"]);
        assert!(settings.mic && !settings.voice);
    }

    #[test]
    fn unknown_tracks_are_rejected_clearly() {
        let error = Cli::try_parse_from(["clipper-cli", "--tracks", "mix,music"])
            .err()
            .expect("an error")
            .to_string();
        assert!(error.contains("music"), "{error}");
        assert!(error.contains("gvm"), "{error}");
    }

    #[test]
    fn no_audio_disables_everything() {
        assert_eq!(audio(&["--no-audio"]), (AudioSettings::disabled(), None));
        assert!(Cli::try_parse_from(["clipper-cli", "--no-audio", "--no-mic"]).is_err());
    }

    fn cli(argv: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("clipper-cli").chain(argv.iter().copied()))
    }

    #[test]
    fn a_given_config_dir_is_recognized_for_each_command() {
        for argv in [
            &["daemon", "--config-dir", "D:\\cfg"][..],
            &["detect", "--config-dir", "D:\\cfg"],
            &["games", "list", "--config-dir", "D:\\cfg"],
            &["games", "add", "a.exe", "--config-dir", "D:\\cfg"],
        ] {
            assert!(cli(argv).unwrap().config_dir_given(), "{argv:?}");
        }
        for argv in [
            &["daemon"][..],
            &["detect"],
            &["games", "list"],
            &["screenshot"],
            &[],
        ] {
            assert!(!cli(argv).unwrap().config_dir_given(), "{argv:?}");
        }
    }

    #[test]
    fn settings_not_taken_over_stop_the_cli() {
        use clipper_core::app_dirs::{DirMigration, LegacyMigration};
        let failed = DirMigration::Failed {
            from: PathBuf::from(r"C:\x\Raidtech Clipper"),
            to: PathBuf::from(r"C:\x\Captuwured"),
            error: "in use".into(),
        };
        let roaming = LegacyMigration {
            roaming: Some(failed.clone()),
            local: None,
        };
        let message = migration_error(&roaming, false).expect("an error");
        assert!(message.contains("close Raidtech Clipper"), "{message}");
        assert_eq!(migration_error(&roaming, true), None, "--config-dir");

        let local = LegacyMigration {
            roaming: None,
            local: Some(failed),
        };
        assert_eq!(migration_error(&local, false), None, "caches only");
        assert_eq!(migration_error(&LegacyMigration::default(), false), None);
    }

    #[test]
    fn daemon_takes_a_config_dir() {
        match cli(&["daemon", "--config-dir", r"D:\cfg"]).unwrap().command {
            Some(Command::Daemon(daemon)) => {
                assert_eq!(daemon.config.config_dir, Some(PathBuf::from(r"D:\cfg")));
            }
            _ => panic!("expected the daemon command"),
        }
        match cli(&["daemon"]).unwrap().command {
            Some(Command::Daemon(daemon)) => assert_eq!(daemon.config.config_dir, None),
            _ => panic!("expected the daemon command"),
        }
    }

    #[test]
    fn without_a_subcommand_the_options_still_record() {
        let parsed = cli(&["--monitor", "1"]).unwrap();
        assert!(parsed.command.is_none());
        assert_eq!(parsed.record.monitor, Some(1));
        // Recording options do not mix with a subcommand.
        assert!(cli(&["--monitor", "1", "daemon"]).is_err());
    }

    #[test]
    fn screenshot_targets_are_exclusive() {
        assert!(cli(&["screenshot", "--monitor", "0", "--window-title", "x"]).is_err());
        assert!(cli(&["screenshot", "--monitor", "0"]).is_ok());
        assert!(cli(&["screenshot"]).is_ok());
    }

    #[test]
    fn hotsampling_needs_a_window() {
        assert!(cli(&["screenshot", "--hotsample", "2"]).is_err());
        assert!(cli(&["screenshot", "--hotsample", "2", "--monitor", "0"]).is_err());
        match cli(&[
            "screenshot",
            "--hotsample",
            "2",
            "--window-title",
            "Star Citizen",
        ])
        .unwrap()
        .command
        {
            Some(Command::Screenshot(shot)) => {
                assert_eq!(shot.hotsample, Some(2));
                assert_eq!(shot.window_title.as_deref(), Some("Star Citizen"));
            }
            _ => panic!("expected the screenshot command"),
        }
    }

    #[test]
    fn games_add_creates_the_profile_in_the_config_dir() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("Captuwured");
        let dir_arg = dir.to_str().unwrap();
        let parsed = cli(&[
            "games",
            "add",
            "StarCitizen.exe",
            "--name",
            "Star Citizen",
            "--config-dir",
            dir_arg,
        ])
        .unwrap();
        let command = parsed.command.expect("a subcommand");
        assert!(matches!(run_command(command), Ok(ExitCode::SUCCESS)));
        let file = dir.join("profiles").join("StarCitizen.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("StarCitizen.exe"), "{text}");
        assert!(text.contains("Star Citizen"), "{text}");
        // A second time: refused, the file is kept.
        let again = cli(&["games", "add", "StarCitizen.exe", "--config-dir", dir_arg]).unwrap();
        assert!(run_command(again.command.unwrap()).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    #[test]
    fn games_list_reads_the_config_dir() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("cfg");
        let parsed = cli(&["games", "list", "--config-dir", dir.to_str().unwrap()]).unwrap();
        assert!(matches!(
            run_command(parsed.command.unwrap()),
            Ok(ExitCode::SUCCESS)
        ));
        // Reading the settings wrote the model there, not in %APPDATA%.
        assert!(dir.join("config.toml").is_file());
    }

    #[test]
    fn a_saved_clip_is_described_with_its_path_and_time() {
        let path = PathBuf::from(r"C:\Clips\Star Citizen\Star Citizen 2026-12-12 21-04-05.mp4");
        let text = describe(&EngineEvent::ClipSaved {
            info: ClipInfo {
                path: path.clone(),
                duration_us: 120_000_000,
                bytes: 750_000_000,
                start_us: 0,
            },
            elapsed: Duration::from_millis(412),
        });
        assert!(text.contains(&path.display().to_string()), "{text}");
        assert!(text.contains("412 ms"), "{text}");
        assert!(!text.contains('\n'), "{text}");
    }

    #[test]
    fn the_hdr_warning_is_shown_as_is() {
        let text = describe(&EngineEvent::Warning(HDR_WARNING.into()));
        assert!(text.contains("HDR non pris en charge en V1"), "{text}");
    }

    #[test]
    fn every_event_is_one_line() {
        let events = [
            EngineEvent::GameStarted {
                name: "Star Citizen".into(),
                exe: "StarCitizen.exe".into(),
                pid: 1234,
            },
            EngineEvent::GameStopped {
                name: "Star Citizen".into(),
            },
            EngineEvent::BufferStarted {
                target: "Star Citizen".into(),
                width: 3440,
                height: 1440,
                fps: 60,
                codec: Codec::Hevc,
                bitrate_bps: 50_000_000,
                seconds: 120,
                audio_tracks: vec!["Mix".into(), "Game".into()],
            },
            EngineEvent::BufferStopped {
                reason: StopReason::Failed("capture lost".into()),
            },
            EngineEvent::ScreenshotSaved {
                info: ScreenshotInfo {
                    path: PathBuf::from(r"C:\Clips\Bureau\Bureau 2026-12-12 21-04-05.png"),
                    width: 6880,
                    height: 2880,
                    bytes: 20_000_000,
                },
                clipboard: true,
                hotsampled: true,
                elapsed: Duration::from_millis(1500),
            },
            EngineEvent::Error("screenshot not taken".into()),
        ];
        for event in &events {
            let text = describe(event);
            assert!(
                !text.is_empty() && !text.contains('\n'),
                "{event:?}: {text}"
            );
        }
        let started = describe(&events[0]);
        assert!(
            started.contains("StarCitizen.exe") && started.contains("1234"),
            "{started}"
        );
        let buffer = describe(&events[2]);
        assert!(
            buffer.contains("3440x1440") && buffer.contains("50.0 Mbps"),
            "{buffer}"
        );
        assert!(describe(&events[3]).contains("capture lost"));
        let shot = describe(&events[4]);
        assert!(
            shot.contains("6880x2880") && shot.contains("clipboard"),
            "{shot}"
        );
    }

    #[test]
    fn a_bitrate_is_shown_with_one_decimal() {
        let text = describe(&EngineEvent::BufferStarted {
            target: "Bureau (monitor 0)".into(),
            width: 1280,
            height: 720,
            fps: 60,
            codec: Codec::H264,
            bitrate_bps: 18_750_000,
            seconds: 120,
            audio_tracks: Vec::new(),
        });
        assert!(text.contains("18.8 Mbps"), "{text}");
    }

    fn detected() -> DetectedGame {
        DetectedGame {
            pid: 4321,
            exe: "helldivers2.exe".into(),
            name: "Helldivers 2".into(),
            hwnd: 1,
        }
    }

    #[test]
    fn game_started_is_described() {
        let text = describe_game_event(&GameEvent::Started(detected()));
        assert!(
            text.starts_with("Game started: Helldivers 2") && text.contains("4321"),
            "{text}"
        );
    }

    #[test]
    fn game_stopped_is_described() {
        let text = describe_game_event(&GameEvent::Stopped(detected()));
        assert!(text.starts_with("Game stopped: Helldivers 2"), "{text}");
    }

    #[test]
    fn game_window_changed_is_described() {
        let text = describe_game_event(&GameEvent::WindowChanged(detected()));
        assert!(
            text.starts_with("Game window changed: Helldivers 2"),
            "{text}"
        );
    }

    fn probe(verdict: Verdict, gpu: Option<f64>, is_game: Option<bool>) -> String {
        describe_probe(Some(&ProbeReport {
            facts: WindowFacts {
                hwnd: 1,
                pid: 99,
                exe: "Game.exe".into(),
                covers_monitor: true,
                cloaked: false,
                minimized: false,
                own_process: false,
                overlay: false,
            },
            verdict,
            gpu_3d_percent: gpu,
            is_game,
        }))
    }

    #[test]
    fn no_foreground_window_is_described() {
        assert_eq!(describe_probe(None), "no foreground window");
    }

    #[test]
    fn a_known_game_probe_is_described() {
        let text = probe(Verdict::Game, None, Some(true));
        assert!(
            text.contains("Game.exe (PID 99)") && text.contains("covers its monitor: yes"),
            "{text}"
        );
        assert!(
            text.contains("verdict: known game") && text.contains("game: yes"),
            "{text}"
        );
    }

    #[test]
    fn a_not_game_probe_is_described() {
        let text = probe(Verdict::NotGame, None, Some(false));
        assert!(
            text.contains("verdict: not a game") && text.contains("3D: -"),
            "{text}"
        );
        assert!(text.contains("game: no"), "{text}");
    }

    #[test]
    fn a_candidate_probe_is_described() {
        let text = probe(Verdict::NeedsGpuCheck, Some(12.34), None);
        assert!(
            text.contains("verdict: candidate") && text.contains("3D: 12.3 %"),
            "{text}"
        );
        assert!(text.contains("game: measuring"), "{text}");
    }

    #[test]
    fn game_exe_gives_the_game_process() {
        assert_eq!(audio(&["--game-exe", "game.exe"]).0.game_pid, Some(42));
        let (settings, warning) = audio(&["--game-exe", "missing.exe"]);
        assert_eq!(settings.game_pid, None);
        assert_eq!(settings.tracks, Track::ALL);
        let warning = warning.expect("a warning");
        assert!(warning.contains("missing.exe"), "{warning}");
    }
}
