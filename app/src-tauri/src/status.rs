//! What the app shows of the engine, computed from its [`EngineEvent`]s:
//! the state sent to the windows (`engine-status`), the toasts and the
//! tooltip of the notification-area icon, in the language in use at the
//! moment they are made. Pure logic, no Tauri.

use std::path::{Path, PathBuf};

use clipper_core::display::HDR_WARNING;
use clipper_core::engine::{
    CLIP_ELSEWHERE, CLIP_SAVING, CLIP_WAITS, EngineEvent, GAME_NOT_READY, HOTKEYS_BACK, LOW_SPACE,
    NO_BUFFER, NOT_ENLARGED, SETTINGS_PENDING, SHOT_BUSY,
};
use clipper_core::game::builtin_games;
use clipper_core::hotkey::HOTKEY_ALONE;
use clipper_core::settings::Codec;
use serde::Serialize;

use crate::i18n::{app_name, tr};

/// End of the engine's warning `"<n> engine events dropped"` (its event
/// queue was full).
const EVENTS_DROPPED: &str = " engine events dropped";

/// Longest tooltip of a notification-area icon, in UTF-16 units
/// (`NOTIFYICONDATA::szTip` holds 128 with its terminator).
const TOOLTIP_MAX_UTF16: usize = 127;

/// State of the engine, payload of the `engine-status` event.
#[derive(Debug, Serialize, Clone, Default, PartialEq)]
pub struct EngineStatus {
    /// The engine runs (it may be waiting for a game).
    pub running: bool,
    /// Why it does not: invalid settings, hotkey taken by another program…
    pub error: Option<String>,
    /// The game detected, and its executable.
    pub game: Option<String>,
    pub game_exe: Option<String>,
    /// The buffer that records, if any.
    pub buffer: Option<BufferStatus>,
    /// Recording settings changed while the buffer runs: they wait for its
    /// next start.
    pub pending_settings: bool,
}

/// The buffer that records.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub struct BufferStatus {
    /// What is recorded, as the engine names it (`Bureau (monitor 1)`).
    pub target: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// `hevc`, `h264` or `av1`, as written in the settings.
    pub codec: String,
    pub bitrate_bps: u64,
    /// Length of the buffer.
    pub seconds: u32,
}

/// The name of `codec` in the settings files and in the JSON of the front.
fn codec_name(codec: Codec) -> &'static str {
    match codec {
        Codec::Hevc => "hevc",
        Codec::H264 => "h264",
        Codec::Av1 => "av1",
    }
}

impl EngineStatus {
    /// Takes `event` into account. `running` and `error` are not events of
    /// the engine: its host sets them.
    pub fn apply(&mut self, event: &EngineEvent) {
        match event {
            EngineEvent::GameStarted { name, exe, .. } => {
                self.game = Some(name.clone());
                self.game_exe = Some(exe.clone());
            }
            EngineEvent::GameStopped { .. } => {
                self.game = None;
                self.game_exe = None;
            }
            EngineEvent::BufferStarted {
                target,
                width,
                height,
                fps,
                codec,
                bitrate_bps,
                seconds,
                ..
            } => {
                self.buffer = Some(BufferStatus {
                    target: target.clone(),
                    width: *width,
                    height: *height,
                    fps: *fps,
                    codec: codec_name(*codec).into(),
                    bitrate_bps: *bitrate_bps,
                    seconds: *seconds,
                });
                // It started with the settings in use.
                self.pending_settings = false;
            }
            EngineEvent::BufferStopped { .. } => {
                self.buffer = None;
                self.pending_settings = false;
            }
            EngineEvent::Warning(message) if message == SETTINGS_PENDING => {
                self.pending_settings = true;
            }
            EngineEvent::Warning(message) if message.ends_with(EVENTS_DROPPED) => {
                // A `BufferStopped` may be among the events lost: rather a
                // menu that offers to start a buffer that runs (the next
                // buffer event corrects it) than one stuck on a buffer
                // that is gone.
                self.buffer = None;
            }
            EngineEvent::ClipSaved { .. }
            | EngineEvent::ScreenshotSaved { .. }
            | EngineEvent::MicrophoneMissing { .. }
            | EngineEvent::MicrophoneBack { .. }
            | EngineEvent::Warning(_)
            | EngineEvent::Error(_) => {}
        }
    }
}

/// The game a notification is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastGame {
    pub name: String,
    /// Its executable, if known: its card shows the icon.
    pub exe: Option<String>,
}

/// A notification of the app ([`crate::toasts`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub title: String,
    pub body: String,
    /// It tells an error (shown longer, in the colour of errors).
    pub error: bool,
    /// The clip or screenshot it announces: its card shows it, with its
    /// actions, once the library has indexed it.
    pub media: Option<PathBuf>,
    /// The session it announces: its card has a button to it.
    pub session: Option<String>,
    /// The executable just taken for a game: its card has a button to say
    /// it is not one.
    pub not_game: Option<String>,
    /// The game recorded, or the one the media saved comes from: its card
    /// shows its name and its icon. `None` for the desktop.
    pub game: Option<ToastGame>,
}

impl Toast {
    fn new(title: &str, body: impl Into<String>) -> Toast {
        Toast {
            title: title.into(),
            body: body.into(),
            error: false,
            media: None,
            session: None,
            not_game: None,
            game: None,
        }
    }

    /// The toast of an error: the message (the app's, in the language in
    /// use; or the engine's, in English) under the title of errors.
    pub fn error(message: impl Into<String>) -> Toast {
        Toast {
            error: true,
            ..Toast::new(&tr("toast.error_title", &[]), message)
        }
    }

    /// The toast of the session `id`.
    pub fn session(title: &str, body: String, id: &str) -> Toast {
        Toast {
            session: Some(id.into()),
            ..Toast::new(title, body)
        }
    }

    /// The media saved at `path`, and its game: the one of its folder.
    fn with_media(self, path: &Path) -> Toast {
        let game = path
            .parent()
            .and_then(Path::file_name)
            .map(|folder| folder.to_string_lossy().into_owned())
            .filter(|folder| !clipper_core::library::is_desktop(folder));
        Toast {
            media: Some(path.to_path_buf()),
            game: game.map(|name| ToastGame { name, exe: None }),
            ..self
        }
    }

    fn with_game(self, name: &str) -> Toast {
        Toast {
            game: Some(ToastGame {
                name: name.into(),
                exe: None,
            }),
            ..self
        }
    }

    /// The toast of a buffer that starts on the game `exe`: it can be
    /// answered that it is not a game, unless the app knows it is.
    pub fn of_game(mut self, exe: Option<&str>) -> Toast {
        if let Some(game) = &mut self.game {
            game.exe = exe.map(str::to_string);
        }
        let known = |exe: &str| {
            builtin_games()
                .iter()
                .any(|(game, _)| game.eq_ignore_ascii_case(exe))
        };
        Toast {
            not_game: exe.filter(|exe| !known(exe)).map(str::to_string),
            ..self
        }
    }

    /// A toast of the app itself, under its name.
    pub fn info(body: impl Into<String>) -> Toast {
        Toast::new(app_name(), body)
    }
}

/// File name of `path`, as shown in a toast.
fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// The toast `event` deserves: saved files, errors, and the warnings that
/// answer a key press. The other warnings only go to the log and the state.
pub fn toast_for(event: &EngineEvent) -> Option<Toast> {
    match event {
        EngineEvent::ClipSaved { info, .. } => {
            let seconds = (info.duration_us as f64 / 1_000_000.0).round() as i64;
            Some(
                Toast::new(
                    &tr("toast.clip_saved", &[]),
                    tr(
                        "toast.clip_saved_text",
                        &[("file", &file_name(&info.path)), ("seconds", &seconds)],
                    ),
                )
                .with_media(&info.path),
            )
        }
        EngineEvent::ScreenshotSaved {
            info, clipboard, ..
        } => {
            let file = file_name(&info.path);
            let body = if *clipboard {
                tr("toast.screenshot_copied", &[("file", &file)])
            } else {
                file
            };
            Some(Toast::new(&tr("toast.screenshot_saved", &[]), body).with_media(&info.path))
        }
        EngineEvent::Error(message) => Some(Toast::error(message.clone())),
        EngineEvent::Warning(message) if message.starts_with(HOTKEY_ALONE) => {
            let combo = &message[HOTKEY_ALONE.len()..];
            Some(Toast::new(
                app_name(),
                tr("toast.hotkey_alone", &[("combo", &combo)]),
            ))
        }
        EngineEvent::Warning(message) if message.starts_with(CLIP_ELSEWHERE) => {
            let folder = &message[CLIP_ELSEWHERE.len()..];
            Some(Toast::new(
                &tr("toast.clip_elsewhere", &[]),
                tr("toast.clip_elsewhere_text", &[("folder", &folder)]),
            ))
        }
        EngineEvent::Warning(message) if message.starts_with(CLIP_WAITS) => Some(Toast::new(
            &tr("toast.clip_waits", &[]),
            tr("toast.clip_waits_text", &[]),
        )),
        EngineEvent::Warning(message) if message.starts_with(LOW_SPACE) => {
            let megabytes: u64 = message[LOW_SPACE.len()..].parse().unwrap_or(0);
            let free = format!("{}.{}", megabytes / 1000, megabytes % 1000 / 100);
            Some(Toast::new(
                &tr("toast.low_space", &[]),
                tr("toast.low_space_text", &[("free", &free)]),
            ))
        }
        EngineEvent::Warning(message) => {
            let body = match message.as_str() {
                NO_BUFFER => tr("toast.no_buffer", &[]),
                CLIP_SAVING => tr("toast.clip_saving", &[]),
                SHOT_BUSY => tr("toast.screenshot_busy", &[]),
                GAME_NOT_READY => tr("toast.game_not_ready", &[]),
                HDR_WARNING => tr("toast.hdr_unsupported", &[]),
                // Ends the error toast "the hotkeys are no longer registered".
                HOTKEYS_BACK => tr("toast.hotkeys_back", &[]),
                _ => return None,
            };
            Some(Toast::new(app_name(), body))
        }
        // A game's buffer starts: the player knows clips can be saved. The
        // desktop's does not ask for it (`<desktop> (monitor N)`).
        EngineEvent::BufferStarted {
            target, seconds, ..
        } if !is_desktop_target(target) => Some(
            Toast::new(
                &tr("toast.buffer_started", &[]),
                tr("toast.buffer_started_text", &[("seconds", seconds)]),
            )
            .with_game(target),
        ),
        EngineEvent::MicrophoneMissing { name, instead } => Some(Toast::new(
            &tr("toast.microphone_missing", &[("name", name)]),
            match instead {
                Some(instead) => tr("toast.microphone_instead", &[("instead", instead)]),
                None => tr("toast.microphone_silent", &[]),
            },
        )),
        EngineEvent::MicrophoneBack { name } => Some(Toast::new(
            app_name(),
            tr("toast.microphone_back", &[("name", name)]),
        )),
        EngineEvent::GameStarted { .. }
        | EngineEvent::GameStopped { .. }
        | EngineEvent::BufferStarted { .. }
        | EngineEvent::BufferStopped { .. } => None,
    }
}

/// Why what was asked is not done, as its toast says it: an error, nothing
/// to save, a screenshot already being taken, a clip that cannot be written
/// yet. `None` for any other event.
pub fn refusal(event: &EngineEvent) -> Option<String> {
    let refused = match event {
        EngineEvent::Error(_) => true,
        EngineEvent::Warning(message) => {
            matches!(message.as_str(), NO_BUFFER | SHOT_BUSY | GAME_NOT_READY)
                || message.starts_with(CLIP_WAITS)
        }
        _ => false,
    };
    refused
        .then(|| toast_for(event))
        .flatten()
        .map(|toast| toast.body)
}

/// Whether `event` says that the enlarged screenshot being taken will be a
/// normal one.
pub fn not_enlarged(event: &EngineEvent) -> bool {
    matches!(event, EngineEvent::Warning(message) if message.ends_with(NOT_ENLARGED))
}

/// Whether the engine's capture target (`BufferStarted.target`) is the
/// desktop: `<desktop name> (monitor N)`.
fn is_desktop_target(target: &str) -> bool {
    target
        .split_once(" (monitor ")
        .is_some_and(|(name, _)| clipper_core::library::is_desktop(name))
}

/// The file `event` says was saved: to be added to the library index.
pub fn media_path(event: &EngineEvent) -> Option<&Path> {
    match event {
        EngineEvent::ClipSaved { info, .. } => Some(&info.path),
        EngineEvent::ScreenshotSaved { info, .. } => Some(&info.path),
        _ => None,
    }
}

/// Tooltip of the notification-area icon, at most 127 UTF-16 units (what
/// Windows shows), cut between two characters.
pub fn tray_tooltip(status: &EngineStatus) -> String {
    let text = match (&status.buffer, status.running, &status.error) {
        (Some(buffer), true, _) => tr(
            "tray.tooltip.buffer",
            &[("target", &buffer.target), ("seconds", &buffer.seconds)],
        ),
        (None, true, _) => tr("tray.tooltip.waiting", &[]),
        (_, false, Some(error)) => tr("tray.tooltip.stopped_because", &[("error", error)]),
        (_, false, None) => tr("tray.tooltip.stopped", &[]),
    };
    let mut units = 0;
    text.chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= TOOLTIP_MAX_UTF16
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use clipper_core::engine::StopReason;
    use clipper_core::mux::ClipInfo;
    use clipper_core::screenshot::ScreenshotInfo;

    use super::*;

    fn clip_saved(path: &str, duration_us: i64) -> EngineEvent {
        EngineEvent::ClipSaved {
            info: ClipInfo {
                path: PathBuf::from(path),
                duration_us,
                bytes: 1_000,
                start_us: 0,
            },
            elapsed: Duration::from_millis(300),
        }
    }

    fn screenshot_saved(path: &str, clipboard: bool) -> EngineEvent {
        EngineEvent::ScreenshotSaved {
            info: ScreenshotInfo {
                path: PathBuf::from(path),
                width: 3440,
                height: 1440,
                bytes: 1_000,
            },
            clipboard,
            hotsampled: false,
            elapsed: Duration::from_millis(80),
        }
    }

    fn buffer_started(target: &str) -> EngineEvent {
        EngineEvent::BufferStarted {
            target: target.into(),
            width: 3440,
            height: 1440,
            fps: 60,
            codec: Codec::Hevc,
            bitrate_bps: 50_000_000,
            seconds: 120,
            audio_tracks: vec!["Mix".into()],
        }
    }

    fn toast(title: &str, body: &str) -> Option<Toast> {
        Some(Toast::new(title, body))
    }

    fn media_toast(title: &str, body: &str, path: &str) -> Option<Toast> {
        Some(Toast::new(title, body).with_media(Path::new(path)))
    }

    #[test]
    fn a_screenshot_that_will_not_be_enlarged_is_told_not_refused() {
        let event = EngineEvent::Warning(format!("hotsampling: no{NOT_ENLARGED}"));
        assert!(not_enlarged(&event));
        assert_eq!(refusal(&event), None);
        assert!(!not_enlarged(&EngineEvent::Warning(SHOT_BUSY.into())));
    }

    #[test]
    fn only_a_refusal_or_an_error_is_told_as_failed() {
        let warning = |message: &str| refusal(&EngineEvent::Warning(message.into()));
        assert_eq!(warning(NO_BUFFER), Some("No buffer running".into()));
        assert!(warning(SHOT_BUSY).is_some());
        assert!(warning(GAME_NOT_READY).is_some());
        assert!(warning(&format!("{CLIP_WAITS}disk full")).is_some());
        // Saved all the same, or nothing was asked: told, not failed.
        for message in [
            format!("{CLIP_ELSEWHERE}D:\\Videos"),
            format!("{LOW_SPACE}1234"),
        ] {
            assert_eq!(warning(&message), None, "{message}");
            assert!(toast_for(&EngineEvent::Warning(message)).is_some());
        }
        assert_eq!(
            refusal(&EngineEvent::Error("clip not saved: disk full".into())),
            Some("clip not saved: disk full".into())
        );
        for message in [SETTINGS_PENDING, HDR_WARNING, HOTKEYS_BACK, CLIP_SAVING] {
            assert_eq!(warning(message), None, "{message}");
        }
        assert_eq!(
            refusal(&EngineEvent::GameStopped {
                name: "Doom".into()
            }),
            None
        );
    }

    #[test]
    fn only_a_game_the_app_does_not_know_can_be_denied() {
        let toast = |exe| Toast::info("x").of_game(exe).not_game;
        assert_eq!(toast(Some("krita.exe")), Some("krita.exe".to_string()));
        assert_eq!(toast(Some("starcitizen.exe")), None);
        assert_eq!(toast(None), None);
    }

    #[test]
    fn a_buffer_started_on_a_game_is_announced_not_on_the_desktop() {
        let game_toast = |title: &str, body: &str, game: &str| {
            toast(title, body).map(|toast| toast.with_game(game))
        };
        for game in ["Star Citizen", "Star Citizen (monitor 2)"] {
            assert_eq!(
                toast_for(&buffer_started(game)),
                game_toast("Buffer started", "The last 120 s are kept", game)
            );
        }
        assert_eq!(toast_for(&buffer_started("Bureau (monitor 1)")), None);
        assert_eq!(toast_for(&buffer_started("Desktop (monitor 1)")), None);
        crate::i18n::set_language("fr");
        assert_eq!(
            toast_for(&buffer_started("Star Citizen")),
            game_toast(
                "Buffer démarré",
                "Les 120 dernières secondes sont gardées",
                "Star Citizen"
            )
        );
    }

    #[test]
    fn a_media_saved_tells_its_game_not_the_desktop() {
        let game = |path: &str| toast_for(&clip_saved(path, 1_000_000)).unwrap().game;
        let named = |name: &str| {
            Some(ToastGame {
                name: name.into(),
                exe: None,
            })
        };
        assert_eq!(game(r"C:\Videos\Elden Ring\a.mp4"), named("Elden Ring"));
        assert_eq!(game(r"C:\Videos\Bureau\a.mp4"), None);
        assert_eq!(game(r"C:\Videos\Desktop\a.mp4"), None);
        let shot = toast_for(&screenshot_saved(r"C:\Videos\Doom\a.png", false)).unwrap();
        assert_eq!(shot.game, named("Doom"));
    }

    #[test]
    fn a_saved_clip_is_announced_with_its_name_and_rounded_length() {
        let path = r"C:\Videos\Captuwured\Bureau\Bureau 2026-12-13 10-00-00.mp4";
        let event = clip_saved(path, 119_600_000);
        assert_eq!(
            toast_for(&event),
            media_toast("Clip saved", "Bureau 2026-12-13 10-00-00.mp4 · 120 s", path)
        );
    }

    #[test]
    fn a_saved_screenshot_is_announced_with_its_name() {
        let path = r"C:\Videos\Captuwured\Bureau\Bureau 2026-12-13 10-00-00.png";
        assert_eq!(
            toast_for(&screenshot_saved(path, false)),
            media_toast("Screenshot saved", "Bureau 2026-12-13 10-00-00.png", path)
        );
        assert_eq!(
            toast_for(&screenshot_saved(path, true)),
            media_toast(
                "Screenshot saved",
                "Bureau 2026-12-13 10-00-00.png · copied to the clipboard",
                path
            )
        );
    }

    #[test]
    fn the_toasts_speak_the_language_in_use() {
        crate::i18n::set_language("fr");
        let path = r"C:\Videos\Captuwured\Bureau\Bureau 2026-12-13 10-00-00.png";
        assert_eq!(
            toast_for(&screenshot_saved(path, true)),
            media_toast(
                "Screenshot enregistré",
                "Bureau 2026-12-13 10-00-00.png · copié dans le presse-papier",
                path
            )
        );
        assert_eq!(
            toast_for(&clip_saved(r"C:\a\b.mp4", 2_000_000))
                .unwrap()
                .title,
            "Clip enregistré"
        );
        assert_eq!(Toast::error("boom").title, "Captuwured : erreur");
        assert_eq!(
            toast_for(&EngineEvent::Warning(NO_BUFFER.into())),
            toast("Captuwured", "Aucun buffer en cours")
        );
        let alone = toast_for(&EngineEvent::Warning(format!("{HOTKEY_ALONE}Shift+S"))).unwrap();
        assert!(alone.body.contains("« Shift+S »"), "{}", alone.body);
        assert!(
            alone.body.contains("Réglages › Raccourcis"),
            "{}",
            alone.body
        );
        // Made after a switch back: English again.
        crate::i18n::set_language("en");
        assert_eq!(Toast::error("boom").title, "Captuwured: error");
    }

    #[test]
    fn an_error_is_shown_as_is_under_the_title_of_errors() {
        assert_eq!(
            toast_for(&EngineEvent::Error("recorder: device lost".into())),
            Some(Toast {
                title: "Captuwured: error".into(),
                body: "recorder: device lost".into(),
                error: true,
                media: None,
                session: None,
                not_game: None,
                game: None,
            })
        );
    }

    #[test]
    fn the_warnings_that_answer_a_key_press_are_toasts() {
        let warning = |m: &str| toast_for(&EngineEvent::Warning(m.into()));
        assert_eq!(warning(NO_BUFFER), toast("Captuwured", "No buffer running"));
        assert_eq!(warning(CLIP_SAVING), toast("Captuwured", "Saving the clip…"));
        assert_eq!(
            warning(SHOT_BUSY),
            toast("Captuwured", "A screenshot is already being taken")
        );
        assert_eq!(
            warning(HDR_WARNING),
            toast("Captuwured", "HDR isn't supported in V1")
        );
    }

    #[test]
    fn a_microphone_unplugged_and_back_is_announced() {
        let missing = |instead: Option<&str>| {
            toast_for(&EngineEvent::MicrophoneMissing {
                name: "Yeti".into(),
                instead: instead.map(String::from),
            })
        };
        let back = EngineEvent::MicrophoneBack {
            name: "Yeti".into(),
        };
        assert_eq!(
            missing(Some("Webcam")),
            toast(
                "Microphone not connected: Yeti",
                "Recording Webcam, the Windows default, until it's back."
            )
        );
        assert_eq!(
            missing(None),
            toast(
                "Microphone not connected: Yeti",
                "There is no other microphone: your voice isn't recorded until it's back."
            )
        );
        assert_eq!(
            toast_for(&back),
            toast("Captuwured", "Microphone connected again: Yeti")
        );
        assert_eq!(refusal(&back), None);
        crate::i18n::set_language("fr");
        assert_eq!(
            missing(Some("Webcam")),
            toast(
                "Micro non connecté : Yeti",
                "Webcam, le micro par défaut de Windows, est enregistré en attendant son retour."
            )
        );
    }

    #[test]
    fn hotkeys_registered_again_are_announced() {
        // The error that precedes it is an `Error`, hence a toast too.
        assert_eq!(
            toast_for(&EngineEvent::Warning(HOTKEYS_BACK.into())),
            toast("Captuwured", "Shortcuts work again")
        );
    }

    #[test]
    fn a_hotkey_without_ctrl_alt_or_win_asks_to_be_changed() {
        let toast = toast_for(&EngineEvent::Warning(format!("{HOTKEY_ALONE}Shift+S"))).unwrap();
        assert_eq!(toast.title, "Captuwured");
        assert!(toast.body.contains("“Shift+S”"), "{}", toast.body);
        assert!(
            toast.body.contains("Settings › Shortcuts"),
            "{}",
            toast.body
        );
    }

    #[test]
    fn the_other_events_are_not_toasts() {
        for event in [
            EngineEvent::Warning(SETTINGS_PENDING.into()),
            EngineEvent::Warning("3 engine events dropped".into()),
            EngineEvent::GameStarted {
                name: "Star Citizen".into(),
                exe: "StarCitizen.exe".into(),
                pid: 4,
            },
            EngineEvent::GameStopped {
                name: "Star Citizen".into(),
            },
            buffer_started("Bureau (monitor 1)"),
            EngineEvent::BufferStopped {
                reason: StopReason::Toggled,
            },
        ] {
            assert_eq!(toast_for(&event), None, "{event:?}");
        }
    }

    #[test]
    fn the_buffer_is_known_between_its_start_and_its_stop() {
        let mut status = EngineStatus::default();
        status.apply(&buffer_started("Bureau (monitor 1)"));
        assert_eq!(
            status.buffer,
            Some(BufferStatus {
                target: "Bureau (monitor 1)".into(),
                width: 3440,
                height: 1440,
                fps: 60,
                codec: "hevc".into(),
                bitrate_bps: 50_000_000,
                seconds: 120,
            })
        );
        status.apply(&EngineEvent::BufferStopped {
            reason: StopReason::Failed("device lost".into()),
        });
        assert_eq!(status.buffer, None);
    }

    #[test]
    fn the_codec_has_its_name_of_the_settings() {
        for (codec, name) in [
            (Codec::Hevc, "hevc"),
            (Codec::H264, "h264"),
            (Codec::Av1, "av1"),
        ] {
            assert_eq!(
                serde_json::to_value(codec).unwrap(),
                serde_json::Value::String(name.into()),
                "the settings name of {codec:?} changed"
            );
            assert_eq!(codec_name(codec), name);
        }
    }

    #[test]
    fn the_game_is_known_between_its_start_and_its_stop() {
        let mut status = EngineStatus::default();
        status.apply(&EngineEvent::GameStarted {
            name: "Star Citizen".into(),
            exe: "StarCitizen.exe".into(),
            pid: 4,
        });
        assert_eq!(status.game.as_deref(), Some("Star Citizen"));
        assert_eq!(status.game_exe.as_deref(), Some("StarCitizen.exe"));
        status.apply(&EngineEvent::GameStopped {
            name: "Star Citizen".into(),
        });
        assert_eq!(status.game, None);
        assert_eq!(status.game_exe, None);
    }

    #[test]
    fn pending_settings_last_until_the_buffer_starts_or_stops() {
        let pending = EngineEvent::Warning(SETTINGS_PENDING.into());
        let mut status = EngineStatus::default();
        status.apply(&buffer_started("Bureau (monitor 1)"));
        status.apply(&pending);
        assert!(status.pending_settings);
        // Told twice (two saves): one stop still clears it.
        status.apply(&pending);
        status.apply(&EngineEvent::BufferStopped {
            reason: StopReason::Toggled,
        });
        assert!(!status.pending_settings);

        status.apply(&pending);
        status.apply(&buffer_started("Bureau (monitor 1)"));
        assert!(!status.pending_settings);
    }

    #[test]
    fn after_lost_events_no_buffer_is_claimed() {
        let mut status = EngineStatus {
            running: true,
            ..EngineStatus::default()
        };
        status.apply(&buffer_started("Bureau (monitor 1)"));
        // The engine's own text (`Events::report_dropped`).
        status.apply(&EngineEvent::Warning("3 engine events dropped".into()));
        assert_eq!(status.buffer, None);
        assert!(status.running);
    }

    #[test]
    fn other_events_leave_the_state_alone() {
        let mut status = EngineStatus {
            running: true,
            ..EngineStatus::default()
        };
        status.apply(&buffer_started("Bureau (monitor 1)"));
        let before = status.clone();
        status.apply(&EngineEvent::Warning(NO_BUFFER.into()));
        status.apply(&EngineEvent::Error("clip: disk full".into()));
        status.apply(&clip_saved(r"C:\a\b.mp4", 1_000_000));
        assert_eq!(status, before);
    }

    #[test]
    fn the_status_is_sent_with_these_json_names() {
        let mut status = EngineStatus {
            running: true,
            ..EngineStatus::default()
        };
        status.apply(&buffer_started("Bureau (monitor 1)"));
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            serde_json::json!({
                "running": true,
                "error": null,
                "game": null,
                "game_exe": null,
                "buffer": {
                    "target": "Bureau (monitor 1)",
                    "width": 3440,
                    "height": 1440,
                    "fps": 60,
                    "codec": "hevc",
                    "bitrate_bps": 50_000_000,
                    "seconds": 120,
                },
                "pending_settings": false,
            })
        );
    }

    #[test]
    fn the_tooltip_tells_the_state() {
        let mut status = EngineStatus::default();
        assert_eq!(tray_tooltip(&status), "Captuwured — engine stopped");
        status.error = Some("config.toml: line 3, column 7: invalid key".into());
        assert_eq!(
            tray_tooltip(&status),
            "Captuwured — engine stopped: config.toml: line 3, column 7: invalid key"
        );
        status = EngineStatus {
            running: true,
            ..EngineStatus::default()
        };
        assert_eq!(tray_tooltip(&status), "Captuwured — waiting for a game");
        status.apply(&buffer_started("Star Citizen"));
        assert_eq!(
            tray_tooltip(&status),
            "Captuwured — buffer: Star Citizen, 120 s"
        );
    }

    #[test]
    fn the_tooltip_follows_the_language() {
        crate::i18n::set_language("fr");
        let mut status = EngineStatus {
            running: true,
            ..EngineStatus::default()
        };
        assert_eq!(tray_tooltip(&status), "Captuwured — en attente d'un jeu");
        status.apply(&buffer_started("Star Citizen"));
        assert_eq!(
            tray_tooltip(&status),
            "Captuwured — buffer : Star Citizen, 120 s"
        );
        assert_eq!(
            tray_tooltip(&EngineStatus::default()),
            "Captuwured — moteur arrêté"
        );
    }

    #[test]
    fn a_long_tooltip_is_cut_between_two_characters() {
        let mut status = EngineStatus {
            running: true,
            ..EngineStatus::default()
        };
        status.apply(&buffer_started(&"é".repeat(200)));
        let tooltip = tray_tooltip(&status);
        assert_eq!(tooltip.encode_utf16().count(), 127);
        assert!(tooltip.chars().count() <= 127);
        assert!(tooltip.ends_with('é'), "{tooltip}");
        assert!(tooltip.starts_with("Captuwured — buffer: é"));
    }

    #[test]
    fn a_tooltip_never_ends_in_half_a_character() {
        // Characters of two UTF-16 units: 127 falls in the middle of one.
        let mut status = EngineStatus {
            running: true,
            ..EngineStatus::default()
        };
        status.apply(&buffer_started(&format!("x{}", "🎮".repeat(100))));
        let tooltip = tray_tooltip(&status);
        let prefix = "Captuwured — buffer: x".encode_utf16().count();
        assert_eq!(prefix % 2, 0, "the case this test is about");
        assert_eq!(tooltip.encode_utf16().count(), 126);
        assert!(tooltip.ends_with('🎮'));
    }

    #[test]
    fn the_saved_file_is_the_path_of_the_event() {
        let path = r"C:\Videos\Captuwured\Bureau\Bureau 2026-12-13 10-00-00.mp4";
        assert_eq!(
            media_path(&clip_saved(path, 1_000_000)),
            Some(Path::new(path))
        );
        let shot = r"C:\Videos\Captuwured\Bureau\Bureau 2026-12-13 10-00-00.png";
        assert_eq!(
            media_path(&screenshot_saved(shot, true)),
            Some(Path::new(shot))
        );
        assert_eq!(media_path(&EngineEvent::Warning(NO_BUFFER.into())), None);
    }
}
