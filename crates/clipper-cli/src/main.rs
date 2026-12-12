//! `clipper-cli`: records a monitor or a window into the replay buffer and
//! saves a clip each time the clip hotkey is pressed.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use clap::{Parser, ValueEnum};
use clipper_core::CoreError;
use clipper_core::audio::process::process_id_by_exe;
use clipper_core::capture::{CaptureTarget, list_monitors};
use clipper_core::hotkey::{Hotkey, HotkeyListener};
use clipper_core::recorder::Recorder;
use clipper_core::settings::{AudioSettings, Codec, Track, VideoSettings};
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

#[derive(Parser)]
#[command(
    version,
    about = "Raidtech Clipper: records the screen and saves the last seconds on a hotkey"
)]
struct Args {
    /// Monitor to record (see --list-monitors). Default: the primary one.
    #[arg(long, conflicts_with = "window_title")]
    monitor: Option<usize>,
    /// Record the first visible window whose title contains this text (case-insensitive).
    #[arg(long, value_name = "TEXT")]
    window_title: Option<String>,
    /// Length of the replay buffer, in seconds [default: 120].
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
    /// Output folder [default: %USERPROFILE%\Videos\Raidtech Clipper].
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
    /// --monitor). Overrides the captured window's process [default: the
    /// captured window's process with --window-title].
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
    let args = Args::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();
    match run(args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<ExitCode, String> {
    clipper_core::init().map_err(|e| e.to_string())?;

    if args.list_monitors {
        for m in list_monitors() {
            let primary = if m.primary { " (primary)" } else { "" };
            println!("{}: {} {}x{}{primary}", m.index, m.name, m.width, m.height);
        }
        return Ok(ExitCode::SUCCESS);
    }

    let clip_key = Hotkey::parse(&args.clip_key).map_err(|e| e.to_string())?;
    let target = resolve_target(&args)?;
    let settings = settings_for(&args, &target);
    let (audio, game_exe_warning) = audio_settings_for(&args, process_id_by_exe);
    if let Some(warning) = game_exe_warning {
        eprintln!("Audio warning: {warning}");
    }
    let audio_wanted = !audio.tracks.is_empty();
    let out_dir = match &args.out {
        Some(dir) => dir.clone(),
        None => default_out_dir()?,
    };
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;

    let (_hotkeys, presses) =
        HotkeyListener::spawn(vec![(CLIP_HOTKEY, clip_key)]).map_err(|e| e.to_string())?;
    let interrupted = Arc::new(AtomicBool::new(false));
    {
        let interrupted = Arc::clone(&interrupted);
        ctrlc::set_handler(move || interrupted.store(true, Ordering::SeqCst))
            .map_err(|e| format!("cannot install the Ctrl+C handler: {e}"))?;
    }

    let recorder = Recorder::start(target.capture, settings.clone(), audio)
        .map_err(|e| format!("cannot start recording: {e}"))?;
    println!(
        "Recording {} ({}x{} @ {} fps, {:?}, {} Mbps, last {} s) into {}",
        target.name,
        target.width,
        target.height,
        settings.fps,
        settings.codec,
        settings.bitrate_bps / 1_000_000,
        settings.buffer_seconds,
        out_dir.display()
    );
    let status = recorder.status();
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

fn save_clip(recorder: &Recorder, dir: &std::path::Path, name: &str) {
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

fn resolve_target(args: &Args) -> Result<Target, String> {
    if let Some(text) = &args.window_title {
        let (hwnd, title) = find_window(text)
            .ok_or_else(|| format!("no visible window whose title contains \"{text}\""))?;
        let mut rect = RECT::default();
        // SAFETY: `rect` is a valid RECT.
        unsafe { GetClientRect(hwnd, &mut rect) }
            .map_err(|e| format!("cannot read the size of \"{title}\": {e}"))?;
        return Ok(Target {
            capture: CaptureTarget::Window(hwnd.0 as isize),
            name: clip_name_for_window(&title),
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
        name: "Desktop".into(),
        width: monitor.width,
        height: monitor.height,
    })
}

/// Defaults for the target's size, then the command-line overrides.
fn settings_for(args: &Args, target: &Target) -> VideoSettings {
    let mut settings = VideoSettings::default_for(target.width, target.height);
    if let Some(seconds) = args.seconds {
        settings.buffer_seconds = seconds;
    }
    if let Some(fps) = args.fps {
        settings.fps = fps;
        if args.bitrate_mbps.is_none() {
            settings.bitrate_bps =
                clipper_core::settings::default_bitrate_bps(target.width, target.height, fps);
        }
    }
    if let Some(codec) = args.codec {
        settings.codec = codec.into();
    }
    if let Some(mbps) = args.bitrate_mbps {
        settings.bitrate_bps = mbps * 1_000_000;
    }
    settings
}

/// The audio tracks asked for on the command line, with the game process
/// found by `find_exe` for `--game-exe`. The second value is a warning when
/// that executable is not running (the recording goes on without it).
fn audio_settings_for(
    args: &Args,
    find_exe: impl Fn(&str) -> Option<u32>,
) -> (AudioSettings, Option<String>) {
    if args.no_audio {
        return (AudioSettings::disabled(), None);
    }
    let mut tracks: Vec<Track> = match &args.tracks {
        Some(tracks) => tracks.iter().map(|&t| t.into()).collect(),
        None => Track::ALL.to_vec(),
    };
    tracks.sort();
    tracks.dedup();
    tracks.retain(|&t| !(args.no_mic && t == Track::Mic || args.no_voice && t == Track::Voice));
    let mut warning = None;
    let game_pid = args.game_exe.as_deref().and_then(|exe| {
        let pid = find_exe(exe);
        if pid.is_none() {
            warning = Some(format!("--game-exe: {exe} is not running, ignored"));
        }
        pid
    });
    let settings = AudioSettings {
        tracks,
        game_pid,
        mic: !args.no_mic,
        voice: !args.no_voice,
    };
    (settings, warning)
}

fn default_out_dir() -> Result<PathBuf, String> {
    let profile =
        std::env::var_os("USERPROFILE").ok_or("USERPROFILE is not set; pass --out <DIR>")?;
    Ok(PathBuf::from(profile)
        .join("Videos")
        .join("Raidtech Clipper"))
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

/// Longest clip name prefix, in characters (keeps file names well under the
/// NTFS component limit).
const MAX_CLIP_NAME_CHARS: usize = 80;

/// The window title without the characters Windows forbids in file names,
/// cut to [`MAX_CLIP_NAME_CHARS`].
fn clip_name_for_window(title: &str) -> String {
    let name: String = title
        .chars()
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .filter(|c| !c.is_control())
        .collect();
    let name: String = name.trim().chars().take(MAX_CLIP_NAME_CHARS).collect();
    match name.trim() {
        "" => "Window".into(),
        name => name.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_titles_become_valid_file_names() {
        assert_eq!(
            clip_name_for_window("  Game: \"Part 2\" <beta>?  "),
            "Game Part 2 beta"
        );
        assert_eq!(clip_name_for_window("a/b\\c|d*"), "abcd");
        assert_eq!(clip_name_for_window(" ?? "), "Window");
    }

    #[test]
    fn clip_names_are_truncated_at_a_char_boundary() {
        let long = "é".repeat(100);
        assert_eq!(clip_name_for_window(&long), "é".repeat(80));
        // Trimmed again after the cut.
        let spaced = format!("{} tail", "a".repeat(79));
        assert_eq!(clip_name_for_window(&spaced), "a".repeat(79));
    }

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
            name: "Desktop".into(),
            width: 3440,
            height: 1440,
        };
        let args = Args::parse_from([
            "clipper-cli",
            "--fps",
            "120",
            "--codec",
            "av1",
            "--seconds",
            "30",
        ]);
        let s = settings_for(&args, &target);
        assert_eq!((s.fps, s.codec, s.buffer_seconds), (120, Codec::Av1, 30));
        assert_eq!(s.bitrate_bps, 100_000_000);

        let args = Args::parse_from(["clipper-cli", "--bitrate-mbps", "40"]);
        assert_eq!(settings_for(&args, &target).bitrate_bps, 40_000_000);
    }

    fn audio(argv: &[&str]) -> (AudioSettings, Option<String>) {
        let args = Args::try_parse_from(std::iter::once("clipper-cli").chain(argv.iter().copied()))
            .expect("valid arguments");
        audio_settings_for(&args, |exe| (exe == "game.exe").then_some(42))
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
        let error = Args::try_parse_from(["clipper-cli", "--tracks", "mix,music"])
            .err()
            .expect("an error")
            .to_string();
        assert!(error.contains("music"), "{error}");
        assert!(error.contains("gvm"), "{error}");
    }

    #[test]
    fn no_audio_disables_everything() {
        assert_eq!(audio(&["--no-audio"]), (AudioSettings::disabled(), None));
        assert!(Args::try_parse_from(["clipper-cli", "--no-audio", "--no-mic"]).is_err());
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
