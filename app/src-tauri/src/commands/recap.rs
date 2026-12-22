//! Commands of the evening to share: what the page needs of the clips to
//! draw it (the frames of an extract, the sound), and the setting of its
//! look.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clipper_core::config::edit::save_config;
use clipper_core::config::{SessionLook, load_config};
use clipper_edit::{
    EditError, Extract, SoundPart, Voices, analyze, default_start_ms, extract_frames,
    has_game_sound, recap_sound as render_sound, sound_file,
};
use clipper_library::MediaItem;
use serde::Deserialize;
use tauri::ipc::{Request, Response};
use tauri::{AppHandle, Manager};
use windows::Win32::System::Threading::THREAD_PRIORITY_BELOW_NORMAL;

use super::editor::clip;
use super::sessions::{body_of, picture_name, save_as};
use super::settings::config_stale;
use super::share::{config_of, not_saved};
use super::{CONFIG_CHANGED, Events, blocking, send, titled};
use crate::editor::{in_background, new_token};
use crate::i18n::tr;
use crate::recap::{self, FileKind};
use crate::state::{AppState, lock};

/// The longest extract of a clip, in ms.
const MAX_LENGTH_MS: u64 = 5_000;

/// The most frames a second of an extract.
const MAX_FPS: i64 = 30;

/// The widest frame of an extract.
const MAX_WIDTH: u32 = 1_280;

/// The most clips in the sound of an evening (`MAX_MEDIA` of `story.ts`).
const MAX_PARTS: usize = 6;

/// The longest evening told, in ms: far over what the looks last.
pub(crate) const MAX_TOTAL_MS: u64 = 60_000;

/// One extract or one sound is read at a time.
static READING: Mutex<()> = Mutex::new(());

/// Never raised: a preview is short.
static GO_ON: AtomicBool = AtomicBool::new(false);

/// A clip in the sound of an evening: `length_ms` of it from `start_ms`
/// (`None`: where its extract starts by default), heard at `at_ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct SoundAsk {
    pub id: i64,
    pub start_ms: Option<u64>,
    pub length_ms: u64,
    pub at_ms: u64,
}

pub(crate) fn invalid() -> String {
    tr("error.recap.invalid", &[])
}

/// The media of the file `path` is gone: told by its name alone.
pub(crate) fn missing(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    tr("error.recap.missing", &[("name", &name)])
}

/// The clip `id`, its file still there.
fn present(state: &AppState, id: i64) -> Result<MediaItem, String> {
    let clip = clip(state, id)?;
    if !clip.path.is_file() {
        return Err(missing(&clip.path));
    }
    Ok(clip)
}

/// Where the extract of `clip` starts by default. The index does not know
/// the length of every clip.
fn start_of(clip: &MediaItem, length_ms: u64) -> Result<u64, EditError> {
    let duration_ms = match clip.duration_ms {
        Some(duration_ms) => duration_ms,
        None => u64::try_from(analyze(&clip.path)?.duration_us / 1_000).unwrap_or(0),
    };
    Ok(default_start_ms(duration_ms, length_ms))
}

/// Runs `work`, one at a time, below the priority of a game; its error is
/// told under `title`.
fn read<T: Send>(
    title: &str,
    work: impl FnOnce() -> Result<T, EditError> + Send,
) -> Result<T, String> {
    let _alone = lock(&READING);
    in_background("clipper-app-recap", THREAD_PRIORITY_BELOW_NORMAL, work)
        .map_err(|e| titled(title, e))?
        .map_err(|e| titled(title, e))
}

/// Keeps the look of the sessions and whether their video has sound.
pub(crate) fn session_recap_set_impl(
    state: &AppState,
    events: &dyn Events,
    look: SessionLook,
    sound: bool,
) -> Result<(), String> {
    let _saving = lock(&state.saving);
    let mut config = config_of(state)?;
    if (config.sessions.look, config.sessions.recap_sound) == (look, sound) {
        return Ok(());
    }
    if load_config(&state.paths).ok().as_ref() != Some(&config) {
        return Err(config_stale());
    }
    config.sessions.look = look;
    config.sessions.recap_sound = sound;
    save_config(&state.paths, &config).map_err(|e| titled(&not_saved(), e))?;
    *lock(&state.config) = Ok(config.clone());
    send(events, CONFIG_CHANGED, &config);
    Ok(())
}

/// The frames of an extract of the clip `id`: their count, then each one as
/// its length and its JPEG (the numbers on 4 bytes, little-endian).
pub(crate) fn recap_extract_impl(
    state: &AppState,
    id: i64,
    start_ms: Option<u64>,
    length_ms: u64,
    fps: (i32, i32),
    width: u32,
) -> Result<Vec<u8>, String> {
    let (num, den) = (i64::from(fps.0), i64::from(fps.1));
    if !(1..=MAX_LENGTH_MS).contains(&length_ms)
        || num <= 0
        || den <= 0
        || num > MAX_FPS * den
        || !(2..=MAX_WIDTH).contains(&width)
    {
        return Err(invalid());
    }
    let clip = present(state, id)?;
    let frames = read(&tr("error.recap.extract", &[]), || {
        let start_ms = match start_ms {
            Some(start_ms) => start_ms,
            None => start_of(&clip, length_ms)?,
        };
        let extract = Extract {
            start_ms,
            length_ms,
        };
        extract_frames(&clip.path, extract, fps, width, &GO_ON)
    })?;
    let mut packed =
        Vec::with_capacity(4 + frames.iter().map(|jpeg| 4 + jpeg.len()).sum::<usize>());
    packed.extend((frames.len() as u32).to_le_bytes());
    for jpeg in frames {
        packed.extend((jpeg.len() as u32).to_le_bytes());
        packed.extend(jpeg);
    }
    Ok(packed)
}

/// The parts of clips `asks` names, checked, in a sound of `total_ms`.
pub(crate) fn sound_parts(
    state: &AppState,
    asks: &[SoundAsk],
    total_ms: u64,
) -> Result<Vec<SoundPart>, String> {
    let fits =
        |ask: &SoundAsk| (1..=MAX_LENGTH_MS).contains(&ask.length_ms) && ask.at_ms < total_ms;
    if total_ms > MAX_TOTAL_MS || asks.len() > MAX_PARTS || !asks.iter().all(fits) {
        return Err(invalid());
    }
    asks.iter()
        .map(|ask| {
            let clip = present(state, ask.id)?;
            let start_ms = match ask.start_ms {
                Some(start_ms) => start_ms,
                None => start_of(&clip, ask.length_ms)
                    .map_err(|e| titled(&tr("error.recap.sound", &[]), e))?,
            };
            let us = |ms: u64| {
                let us = i64::try_from(ms).ok().and_then(|ms| ms.checked_mul(1_000));
                us.ok_or_else(invalid)
            };
            Ok(SoundPart {
                clip: clip.path,
                start_us: us(start_ms)?,
                length_us: us(ask.length_ms)?,
                at_us: us(ask.at_ms)?,
            })
        })
        .collect()
}

pub(crate) fn voices_of(voices: bool) -> Voices {
    if voices {
        Voices::With
    } else {
        Voices::Without
    }
}

/// The sound of an evening, for its preview: an M4A of `total_ms`.
pub(crate) fn recap_sound_impl(
    state: &AppState,
    asks: &[SoundAsk],
    voices: bool,
    total_ms: u64,
) -> Result<Vec<u8>, String> {
    let parts = sound_parts(state, asks, total_ms)?;
    let total_us = total_ms as i64 * 1_000;
    read(&tr("error.recap.sound", &[]), || {
        let samples = render_sound(&parts, voices_of(voices), total_us, &GO_ON)?;
        std::fs::create_dir_all(&state.recap_dir)?;
        let path = state.recap_dir.join(format!("{}.m4a", new_token()));
        let path = sound_file(&samples, voices_of(voices), &path)?;
        let bytes = std::fs::read(&path);
        if let Err(e) = std::fs::remove_file(&path) {
            tracing::warn!("{} not deleted: {e}", path.display());
        }
        Ok(bytes?)
    })
}

/// The clips of `ids` that have no Game track: silent without the voices.
/// What is not a clip of the library is left out; a clip that cannot be read
/// is silent too.
pub(crate) fn recap_voices_impl(state: &AppState, ids: &[i64]) -> Vec<i64> {
    let silent =
        |id: &i64| clip(state, *id).is_ok_and(|clip| !has_game_sound(&clip.path).unwrap_or(false));
    ids.iter().copied().filter(silent).collect()
}

#[tauri::command]
pub async fn session_recap_set(
    app: AppHandle,
    look: SessionLook,
    sound: bool,
) -> Result<(), String> {
    blocking(app, move |app| {
        session_recap_set_impl(&app.state::<AppState>(), app, look, sound)
    })
    .await
}

#[tauri::command]
pub async fn recap_extract(
    app: AppHandle,
    id: i64,
    start_ms: Option<u64>,
    length_ms: u64,
    fps: (i32, i32),
    width: u32,
) -> Result<Response, String> {
    blocking(app, move |app| {
        recap_extract_impl(
            &app.state::<AppState>(),
            id,
            start_ms,
            length_ms,
            fps,
            width,
        )
        .map(Response::new)
    })
    .await
}

#[tauri::command]
pub async fn recap_sound(
    app: AppHandle,
    parts: Vec<SoundAsk>,
    voices: bool,
    total_ms: u64,
) -> Result<Response, String> {
    blocking(app, move |app| {
        recap_sound_impl(&app.state::<AppState>(), &parts, voices, total_ms).map(Response::new)
    })
    .await
}

#[tauri::command]
pub async fn recap_voices(app: AppHandle, ids: Vec<i64>) -> Result<Vec<i64>, String> {
    blocking(app, move |app| {
        Ok(recap_voices_impl(&app.state::<AppState>(), &ids))
    })
    .await
}

/// A header of `request`.
fn header<'a>(request: &'a Request<'_>, name: &str) -> Result<&'a str, String> {
    let value = request.headers().get(name);
    value.and_then(|v| v.to_str().ok()).ok_or_else(invalid)
}

/// Whether the video of an evening can be encoded here. A success is kept;
/// a failure is tried again the next time.
fn can_encode() -> bool {
    static CAN: AtomicBool = AtomicBool::new(false);
    if !CAN.load(Ordering::Relaxed) {
        match clipper_edit::try_video_encoder() {
            Ok(()) => CAN.store(true, Ordering::Relaxed),
            Err(e) => tracing::warn!("no video of an evening here: {e}"),
        }
    }
    CAN.load(Ordering::Relaxed)
}

/// Starts the file of an evening: `frames` frames of `kind` will come, with
/// the `sound` of its clips (a video; empty: silent); `day`: its day, for
/// the name of the file. Answers its token.
#[tauri::command]
pub async fn recap_start(
    app: AppHandle,
    kind: FileKind,
    frames: u32,
    sound: Vec<SoundAsk>,
    voices: bool,
    day: String,
) -> Result<String, String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        let name = picture_name(&day).ok_or_else(invalid)?;
        let ask = recap::Ask {
            kind,
            frames,
            sound: sound_parts(&state, &sound, recap::total_ms(kind, frames))?,
            voices: voices_of(voices),
            name: name.trim_end_matches(".png").to_owned(),
        };
        let game = state.host.status().game.is_some();
        let token = recap::start(app, game, &can_encode, ask, Instant::now())?;
        let (app, watched) = (app.clone(), token.clone());
        std::thread::Builder::new()
            .name("clipper-app-recap-watch".into())
            .spawn(move || {
                while recap::watch(&app, &watched, Instant::now()) {
                    std::thread::sleep(Duration::from_millis(500));
                }
            })
            .map_err(|e| titled(&tr("error.recap.failed", &[]), e))?;
        Ok(token)
    })
    .await
}

/// A frame of an evening (the body: a JPEG); `recap-token` and
/// `recap-index` (headers): which one.
#[tauri::command]
pub async fn recap_frame(app: AppHandle, request: Request<'_>) -> Result<(), String> {
    let token = header(&request, "recap-token")?.to_owned();
    let index = header(&request, "recap-index")?
        .parse()
        .map_err(|_| invalid())?;
    let jpeg = body_of(&request)?;
    blocking(app, move |app| {
        recap::frame(
            &app.state::<AppState>(),
            &token,
            index,
            &jpeg,
            Instant::now(),
        )
    })
    .await
}

/// Every frame is sent: the file is made, told by `session-recap` events.
#[tauri::command]
pub async fn recap_finish(app: AppHandle, token: String) -> Result<(), String> {
    blocking(app, move |app| {
        recap::finish(
            Arc::new(app.clone()),
            Arc::new(clipper_edit::encode_recap),
            &token,
        )
    })
    .await
}

#[tauri::command]
pub async fn recap_cancel(app: AppHandle, token: String) -> Result<(), String> {
    blocking(app, move |app| {
        recap::cancel(app, &token);
        Ok(())
    })
    .await
}

/// Puts the file on the clipboard.
#[tauri::command]
pub async fn recap_copy(app: AppHandle, token: String) -> Result<(), String> {
    blocking(app, move |app| {
        recap::copy(&app.state::<AppState>(), &token, &|files| {
            clipper_core::clipboard::copy_files(files).map_err(|e| {
                tracing::warn!("file of an evening not copied: {e}");
                tr("error.sessions.picture_not_copied", &[])
            })
        })
    })
    .await
}

/// Saves the file where the user says, in Videos at first. Answers its path,
/// `None` when cancelled.
#[tauri::command]
pub async fn recap_save(app: AppHandle, token: String) -> Result<Option<String>, String> {
    blocking(app, move |app| {
        let file = recap::made(&app.state::<AppState>(), &token)?;
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        save_as(app, &name, app.path().video_dir().ok(), |path| {
            std::fs::copy(&file, path).map(drop)
        })
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests {
    use std::process::Command;

    use super::*;
    use crate::commands::editor::tests::master;
    use crate::commands::testing::{Recorder, indexed, state_with_library, write_png};

    /// A library with `a.mp4` (2 s, with a Game track), `b.mp4` (the same
    /// with its Mix alone) and `c.png`; the ids in this order.
    pub(crate) fn library(temp: &Path) -> (AppState, [i64; 3]) {
        clipper_core::init().unwrap();
        let dir = temp.join("lib").join("Game");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(master(), dir.join("a.mp4")).unwrap();
        let out = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(master())
            .args(["-map", "0:v", "-map", "0:a:0", "-c", "copy"])
            .arg(dir.join("b.mp4"))
            .output()
            .unwrap();
        assert!(out.status.success());
        write_png(&dir.join("c.png"));
        let state = state_with_library(temp, &temp.join("lib"));
        let ids: Vec<i64> = indexed(&state).iter().map(|item| item.id).collect();
        (state, ids.try_into().unwrap())
    }

    fn ask(id: i64, at_ms: u64) -> SoundAsk {
        SoundAsk {
            id,
            start_ms: Some(0),
            length_ms: 1_000,
            at_ms,
        }
    }

    #[test]
    fn an_extract_is_its_count_then_each_frame_with_its_length() {
        let temp = tempfile::tempdir().unwrap();
        let (state, [clip, ..]) = library(temp.path());
        // By default, too: the clip is shorter than what the default skips.
        for start in [Some(500), None] {
            let packed = recap_extract_impl(&state, clip, start, 200, (30, 1), 160).unwrap();
            let number = |at: usize| u32::from_le_bytes(packed[at..at + 4].try_into().unwrap());
            assert_eq!(number(0), 6);
            let mut at = 4;
            for _ in 0..6 {
                let length = number(at) as usize;
                let jpeg = &packed[at + 4..at + 4 + length];
                assert_eq!(clipper_edit::jpeg_size(jpeg), Some((160, 90)));
                at += 4 + length;
            }
            assert_eq!(at, packed.len());
        }
    }

    #[test]
    fn an_extract_out_of_bounds_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let (state, [clip, _, shot]) = library(temp.path());
        let ask = |id, length, fps, width| recap_extract_impl(&state, id, None, length, fps, width);
        for (length, fps, width) in [
            (5_001, (30, 1), 640),
            (0, (30, 1), 640),
            (1_000, (31, 1), 640),
            (1_000, (30, 0), 640),
            (1_000, (-30, -1), 640),
            (1_000, (30, 1), 1_281),
            (1_000, (30, 1), 0),
        ] {
            assert_eq!(
                ask(clip, length, fps, width),
                Err(invalid()),
                "{length} {fps:?} {width}"
            );
        }
        assert!(ask(999, 1_000, (30, 1), 640).is_err());
        assert!(ask(shot, 1_000, (30, 1), 640).is_err());
    }

    #[test]
    fn a_clip_whose_file_is_gone_is_told_without_its_path() {
        let temp = tempfile::tempdir().unwrap();
        let (state, [clip, ..]) = library(temp.path());
        std::fs::remove_file(temp.path().join("lib").join("Game").join("a.mp4")).unwrap();
        let extract = recap_extract_impl(&state, clip, Some(0), 200, (30, 1), 160).unwrap_err();
        assert_eq!(extract, missing(Path::new("a.mp4")));
        let sound = recap_sound_impl(&state, &[ask(clip, 0)], false, 1_000).unwrap_err();
        assert_eq!(sound, extract);
        assert!(sound.contains("a.mp4") && !sound.contains("lib"), "{sound}");
        // It does not hide the voices of the others.
        assert_eq!(recap_voices_impl(&state, &[clip]), vec![clip]);
    }

    #[test]
    fn the_sound_is_a_file_the_page_plays_and_nothing_is_left() {
        let temp = tempfile::tempdir().unwrap();
        let (state, [a, b, _]) = library(temp.path());
        let bytes = recap_sound_impl(&state, &[ask(a, 0), ask(b, 1_000)], true, 2_500).unwrap();
        assert_eq!(&bytes[4..8], b"ftyp");
        assert_eq!(std::fs::read_dir(&state.recap_dir).unwrap().count(), 0);

        let too_many = [ask(a, 0); 7];
        assert_eq!(
            recap_sound_impl(&state, &too_many, false, 1_000),
            Err(invalid())
        );
        assert_eq!(recap_sound_impl(&state, &[], false, 60_001), Err(invalid()));
        let long = SoundAsk {
            length_ms: 5_001,
            ..ask(a, 0)
        };
        assert_eq!(
            recap_sound_impl(&state, &[long], false, 1_000),
            Err(invalid())
        );
        assert_eq!(
            recap_sound_impl(&state, &[ask(a, 2_000)], false, 1_000),
            Err(invalid())
        );
    }

    #[test]
    fn the_clips_without_a_game_track_are_told() {
        let temp = tempfile::tempdir().unwrap();
        let (state, [a, b, shot]) = library(temp.path());
        assert_eq!(recap_voices_impl(&state, &[a, b, shot, 999]), vec![b]);
    }

    #[test]
    fn the_look_and_the_sound_are_saved_and_told() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_library(temp.path(), &temp.path().join("lib"));
        let events = Recorder::default();
        let set = |look, sound| session_recap_set_impl(&state, &events, look, sound);
        set(SessionLook::Skyline, false).unwrap();
        let saved = load_config(&state.paths).unwrap();
        assert_eq!(saved.sessions.look, SessionLook::Skyline);
        assert!(!saved.sessions.recap_sound);
        assert_eq!(lock(&state.config).as_ref().unwrap(), &saved);
        assert_eq!(
            events.payloads(CONFIG_CHANGED)[0]["sessions"]["look"],
            "skyline"
        );
        // The same again: nothing is written nor told.
        set(SessionLook::Skyline, false).unwrap();
        assert_eq!(events.names().len(), 1);
        // The file changed by hand meanwhile: it is not written over.
        std::fs::write(state.paths.config_file(), "feedback_sound = false\n").unwrap();
        assert_eq!(set(SessionLook::Film, true), Err(config_stale()));
    }
}
