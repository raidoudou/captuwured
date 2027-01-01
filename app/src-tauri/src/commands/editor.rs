//! Commands of the editor page: open it on a clip, load the clip (its
//! session: [`crate::editor`]), save or reset its edit settings, compute the
//! plan of an export, make the preview proxy.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

use clipper_core::CoreError;
use clipper_core::engine::EngineAction;
use clipper_core::library::{EDITED_WORD, clean_name};
use clipper_core::screenshot::{decode_png, png_size};
use clipper_core::settings::{Codec, Track};
use clipper_edit::{
    Container, EditError, EditState, ExportPlan, FormatKind, ImageEditState, ImageOutput,
    ImageStamp, Look, LookError, LookValues, MAX_LOOK_BYTES, MAX_PRESET_BYTES, Overlay,
    OverlayContent, Preset, PresetError, PresetFile, SourceInfo, SourceStamp, analyze,
    builtin_looks, builtin_presets, delete_look, delete_look_file, delete_preset, export,
    export_edited_image, extract_track, filmstrip, import_look, import_preset,
    load_looks_reserving, load_presets, make_proxy, parse_look, plan_export, preview_edited_image,
    save_look, save_preset, tidy_saved, waveform,
};
use clipper_library::{LibraryError, MediaItem, MediaKind, rename_no_replace};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;
use windows::Win32::System::Threading::{THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_LOWEST};

use super::{CommandError, Events, blocking, send, titled};
use crate::editor::{
    self, EDITOR_LOAD, EDITOR_PROXY_PROGRESS, EditFile, EditorLoad, EditorSession, PREVIEW_WIDTH,
    ProxyProgress, SessionMedia,
};
use crate::exports::{self, BufferWatch, ExportEnv, ExportJob, Exporter, Priority};
use crate::i18n::{self, tr};
use crate::state::{AppState, lock};
use crate::windows::{self as app_windows, MAIN, Page};
use crate::words;

/// Slices of the waveform of a track.
const WAVEFORM_BUCKETS: usize = 1000;

/// Pictures of the filmstrip, and their height in pixels.
const FILMSTRIP_PICTURES: usize = 12;
const FILMSTRIP_HEIGHT: u32 = 72;

/// Least progress of the proxy between two events.
const PROXY_PROGRESS_STEP: f32 = 0.01;

/// The `code` of the error of an `editor_load` overtaken by « Éditer » on
/// another clip: the window ignores it.
pub(crate) const EDITOR_OVERTAKEN: &str = "editor_overtaken";

/// The `code` of the error of an `editor_load` asked for a screenshot: the
/// window loads it in the screenshot editor (`image_editor_load`).
pub(crate) const EDITOR_IMAGE: &str = "editor_image";

/// The `code` of the error of a screenshot edit whose copy would be larger
/// than allowed ([`clipper_edit::MAX_IMAGE_SIDE`]).
pub(crate) const IMAGE_TOO_LARGE: &str = "image_too_large";

/// The `code` of the error of an `image_editor_export` whose copy is written
/// but did not take the place of the screenshot, as asked.
pub(crate) const NOT_REPLACED: &str = "not_replaced";

fn not_in_library() -> String {
    tr("error.media_gone", &[])
}

fn only_clips() -> String {
    tr("error.editor.only_clips", &[])
}

fn not_open() -> String {
    tr("error.editor.not_open", &[])
}

/// The load of a clip overtaken by « Éditer » on another clip
/// ([`EDITOR_OVERTAKEN`]).
fn overtaken_error() -> CommandError {
    CommandError::coded(EDITOR_OVERTAKEN, tr("error.editor.overtaken", &[]))
}

fn editor_closed() -> String {
    tr("error.editor.closed", &[])
}

fn proxy_cancelled() -> String {
    tr("error.editor.proxy_canceled", &[])
}

pub(crate) fn invalid_name() -> String {
    tr("error.invalid_name", &[])
}

/// The key of the name of the built-in preset `builtin`: the plain one of
/// its format, or the one for Discord (it has a size limit).
fn builtin_preset_key(builtin: &Preset) -> &'static str {
    match (builtin.format, builtin.max_size_mb.is_some()) {
        (FormatKind::Original, false) => "preset.original",
        (FormatKind::VerticalCrop, false) => "preset.vertical_crop",
        (FormatKind::VerticalBlur, false) => "preset.vertical_blur",
        (FormatKind::Original, true) => "preset.discord.original",
        (FormatKind::VerticalCrop, true) => "preset.discord.vertical_crop",
        (FormatKind::VerticalBlur, true) => "preset.discord.vertical_blur",
    }
}

/// `name` as the window shows it: a built-in preset in the language in
/// use, any other as it is. `clipper_edit` gives the built-in presets
/// fixed names, which an edit keeps (`EditState::preset`).
pub(crate) fn preset_shown(name: &str) -> String {
    builtin_presets()
        .into_iter()
        .find(|builtin| builtin.name == name)
        .map_or_else(
            || name.to_owned(),
            |builtin| tr(builtin_preset_key(&builtin), &[]),
        )
}

/// Whether `name` (case aside, like `clipper_edit` compares names) is that
/// of the built-in preset `builtin`: its own name, or its name in any
/// language, a pack's included.
fn names_builtin(builtin: &Preset, name: &str) -> bool {
    let name = name.to_lowercase();
    builtin.name.to_lowercase() == name
        || i18n::every_text(builtin_preset_key(builtin))
            .iter()
            .any(|shown| shown.to_lowercase() == name)
}

/// Whether `name` is a built-in preset's, in any language. A user preset of
/// such a name would be taken for the built-in one: it is left out
/// ([`presets`]) and its import refused.
fn is_builtin_name(name: &str) -> bool {
    builtin_presets()
        .iter()
        .any(|builtin| names_builtin(builtin, name))
}

/// `name`, sent back by a window, as `clipper_edit` names it: a built-in
/// preset under its name in any language (case aside) becomes its own name.
/// No user preset has such a name ([`is_builtin_name`]).
///
/// For Task 5: the names `clipper_edit` gives the built-in presets must stay
/// frozen: saved edits keep them (`EditState::preset`) and must keep
/// resolving here.
pub(crate) fn preset_known(name: &str) -> String {
    builtin_presets()
        .into_iter()
        .find(|builtin| names_builtin(builtin, name))
        .map_or_else(|| name.to_owned(), |builtin| builtin.name)
}

/// `presets` as the window shows them ([`preset_shown`]).
pub(crate) fn presets_shown(mut presets: Vec<Preset>) -> Vec<Preset> {
    for preset in &mut presets {
        preset.name = preset_shown(&preset.name);
    }
    presets
}

/// `edit` as the window shows it: its preset by [`preset_shown`].
pub(crate) fn edit_shown(mut edit: EditState) -> EditState {
    edit.preset = edit.preset.as_deref().map(preset_shown);
    edit
}

/// `edit` sent by a window, its preset as `clipper_edit` names it.
fn edit_known(mut edit: EditState) -> EditState {
    edit.preset = edit.preset.as_deref().map(preset_known);
    edit
}

/// What `editor_load` answers: the clip, what the window plays and shows of
/// it, and its edit settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EditorView {
    pub item: MediaItem,
    /// Length of the clip: the end of its own clock.
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    /// Frame rate, `(numerator, denominator)`.
    pub fps: (i32, i32),
    /// `None`: a codec the app does not encode.
    pub codec: Option<Codec>,
    /// The clip itself, for the (muted) `<video>`.
    pub source_url: String,
    /// One JPEG of [`FILMSTRIP_PICTURES`] pictures side by side; `404` when
    /// it could not be made.
    pub filmstrip_url: String,
    /// The audio tracks of the clip the editor knows, in the order Mix, Jeu,
    /// Voix, Micro.
    pub tracks: Vec<TrackView>,
    /// The settings saved for the clip, else the raw clip.
    pub state: EditState,
    /// What the user is told when the saved settings had to change.
    pub warning: Option<String>,
    pub presets: Vec<Preset>,
}

/// One audio track of the clip loaded.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrackView {
    pub track: Track,
    /// The track alone (`.m4a`), for an `<audio>`.
    pub url: String,
    /// [`WAVEFORM_BUCKETS`] levels from 0 to 255 over the length of the clip.
    pub waveform: Vec<u8>,
}

fn open_failed(e: impl std::fmt::Display) -> String {
    titled(&tr("error.editor.open_failed", &[]), e)
}

fn library_error(e: LibraryError) -> String {
    match e {
        LibraryError::NotFound(_) => not_in_library(),
        other => titled(&tr("error.library.read", &[]), other),
    }
}

/// The media `id` of the index, clip or screenshot.
fn media(state: &AppState, id: i64) -> Result<MediaItem, String> {
    state
        .with_library(|library| library.get(id))?
        .map_err(library_error)
}

/// The clip `id` of the index; a screenshot is refused.
pub(crate) fn clip(state: &AppState, id: i64) -> Result<MediaItem, String> {
    let item = media(state, id)?;
    if item.kind != MediaKind::Clip {
        return Err(only_clips());
    }
    Ok(item)
}

/// The screenshot `id` of the index; a clip is refused.
fn screenshot(state: &AppState, id: i64) -> Result<MediaItem, String> {
    let item = media(state, id)?;
    if item.kind != MediaKind::Screenshot {
        return Err(tr("error.image_editor.only_screenshots", &[]));
    }
    Ok(item)
}

/// `(clip, analysis)` of the session, which must be that of the clip `id`.
fn session_of(state: &AppState, id: i64) -> Result<(std::path::PathBuf, SourceInfo), String> {
    lock(&state.editor)
        .session
        .as_ref()
        .filter(|session| session.media_id == id)
        .and_then(|session| Some((session.source.clone(), session.clip()?.0.clone())))
        .ok_or_else(not_open)
}

/// `edit`, sent by the window for the clip `id`, made on the clip as the
/// session loaded it: its `source` is the session's, whatever the window
/// sent; its preset named as `clipper_edit` names it ([`preset_known`]).
fn of_session(state: &AppState, id: i64, mut edit: EditState) -> Result<EditState, String> {
    edit.source = session_stamp(state, id)?;
    Ok(edit_known(edit))
}

/// The clip as the session of the media `id` loaded it.
fn session_stamp(state: &AppState, id: i64) -> Result<SourceStamp, String> {
    lock(&state.editor)
        .session
        .as_ref()
        .filter(|session| session.media_id == id)
        .and_then(|session| Some(session.clip()?.1))
        .ok_or_else(not_open)
}

/// Whether the editor was asked to show another clip than `id` since.
fn overtaken(state: &AppState, id: i64) -> bool {
    lock(&state.editor)
        .pending
        .is_some_and(|pending| pending != id)
}

fn has_mix(info: &SourceInfo) -> bool {
    info.tracks.iter().any(|track| track.track == Track::Mix)
}

/// The user's presets: `%APPDATA%\Captuwured\presets`.
fn presets_dir(state: &AppState) -> std::path::PathBuf {
    state.paths.dir.join("presets")
}

/// The presets an export may use ([`load_presets`]); the files left out are
/// logged, once per file and reason ([`note_rejected_preset`]): the presets
/// are read again at every `editor_plan`. A user preset named as a built-in
/// one in any language ([`is_builtin_name`]) is left out too. The built-in
/// presets for Discord get the size limit of the settings (« Partage »),
/// the one of « Copier pour Discord ».
fn presets(state: &AppState) -> Vec<Preset> {
    let dir = presets_dir(state);
    let (mut presets, errors) = load_presets(&dir);
    for (path, why) in errors {
        note_rejected_preset(&path, &why.to_string());
    }
    let builtins = builtin_presets().len();
    let own = presets.split_off(builtins.min(presets.len()));
    let limit = lock(&state.config)
        .as_ref()
        .map_or(clipper_edit::DISCORD_SIZE_MB, |config| {
            config.share.discord_limit_mib
        });
    for builtin in &mut presets {
        if builtin.max_size_mb.is_some() {
            builtin.max_size_mb = Some(limit.max(1));
        }
    }
    for preset in own {
        if is_builtin_name(&preset.name) {
            let why = format!("the name \"{}\" is that of a built-in preset", preset.name);
            note_rejected_preset(&dir, &why);
        } else {
            presets.push(preset);
        }
    }
    presets
}

/// The name of the preset file `file` when it is that of a built-in preset
/// in some language ([`is_builtin_name`]). A file that cannot be read or is
/// no preset: `None`, `import_preset` says why.
fn builtin_name_in(file: &Path) -> Option<String> {
    // A larger file is not read.
    if std::fs::metadata(file).map_or(true, |meta| meta.len() > MAX_PRESET_BYTES) {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let preset = clipper_edit::parse_preset(&text).ok()?;
    is_builtin_name(&preset.name).then_some(preset.name)
}

/// Says once per process that the preset file `path` is left out for
/// `why` (a new reason is said again). `true`: it was said now.
fn note_rejected_preset(path: &Path, why: &str) -> bool {
    note_rejected("preset", path, why)
}

/// Says once per process that the `kind` file (`preset`, `look`) `path` is
/// left out for `why` (a new reason is said again). `true`: it was said now.
fn note_rejected(kind: &'static str, path: &Path, why: &str) -> bool {
    use std::collections::HashSet;
    use std::sync::{Mutex, PoisonError};
    type Noted = HashSet<(&'static str, std::path::PathBuf, String)>;
    static NOTED: Mutex<Option<Noted>> = Mutex::new(None);
    let first = NOTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashSet::new)
        .insert((kind, path.to_path_buf(), why.to_owned()));
    if first {
        tracing::warn!("{kind} {} left out: {why}", path.display());
    }
    first
}

/// « Éditer » on the media `id`, a clip or a screenshot: it becomes the
/// media the editor page is to show. The caller then opens the window and
/// tells it.
pub(crate) fn editor_open_impl(state: &AppState, id: i64) -> Result<(), String> {
    media(state, id)?;
    let mut slot = lock(&state.editor);
    slot.pending = Some(id);
    slot.generation += 1;
    Ok(())
}

/// The clip the editor page is to show: asked by the page when it mounts.
pub(crate) fn editor_pending_impl(state: &AppState) -> Option<i64> {
    lock(&state.editor).pending
}

/// The window leaves the editor page, which showed (or loaded) the clip
/// `id`: as when its window closed, nothing is pending any more and its
/// session closes; an export goes on. Unless « Éditer » asked for another
/// clip meanwhile: that one stays, its load closes the old session. Blocks:
/// not for the UI thread.
pub(crate) fn editor_leave_impl(state: &AppState, id: Option<i64>) {
    if lock(&state.editor).pending == id {
        editor::window_closed(state);
    }
}

/// Loads the clip `id` in the editor: the session of the clip shown before
/// is closed (its folder deleted), then the clip is analysed, its tracks
/// are extracted and drawn, its filmstrip is made, on a thread below normal
/// priority. Blocks (a few hundred milliseconds): not for the UI thread.
/// A load overtaken by « Éditer » on another clip fails with the code
/// [`EDITOR_OVERTAKEN`]; a screenshot, with the code [`EDITOR_IMAGE`]
/// (nothing is closed: the window loads it with `image_editor_load`).
pub(crate) fn editor_load_impl(state: &AppState, id: i64) -> Result<EditorView, CommandError> {
    // A load overtaken by « Éditer » on another clip: what the window shows
    // (or is about to load) stays.
    if overtaken(state, id) {
        return Err(overtaken_error());
    }
    if media(state, id).is_ok_and(|item| item.kind == MediaKind::Screenshot) {
        return Err(CommandError::coded(
            EDITOR_IMAGE,
            tr("error.editor.is_screenshot", &[]),
        ));
    }
    // Whatever comes next, the editor no longer shows the previous clip.
    editor::close_session(state);
    let item = clip(state, id)?;
    let saved = state
        .with_library(|library| library.edit(id))?
        .map_err(library_error)?;
    let presets = presets_shown(presets(state));
    let token = editor::new_token();
    let dir = state.editor_dir.join(&token);
    let built = std::fs::create_dir_all(&dir)
        .map_err(open_failed)
        .and_then(|()| {
            editor::in_background(
                "clipper-app-editor-load",
                THREAD_PRIORITY_BELOW_NORMAL,
                || build(item, saved.as_deref(), presets, token, &dir),
            )
            // The thread itself failed (not started, panicked): in English.
            .map_err(open_failed)?
        });
    let (session, mut view) = match built {
        Ok(built) => built,
        Err(message) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(message.into());
        }
    };
    view.state = edit_shown(view.state);
    install(state, id, session)?;
    Ok(view)
}

/// `session`, loaded for the media `id`, becomes the session of the editor,
/// unless the editor was asked meanwhile for another media (overtaken) or
/// left: then it is closed.
fn install(state: &AppState, id: i64, session: EditorSession) -> Result<(), CommandError> {
    let replaced = {
        let mut slot = lock(&state.editor);
        // Not a new generation: a window destroyed while this clip loaded
        // has already closed what there was (`window_closed_since`).
        match slot.pending {
            Some(pending) if pending == id => Ok(slot.session.replace(session)),
            // « Éditer » on another clip while this one loaded: the window
            // shows that one.
            Some(_) => Err((session, overtaken_error())),
            // The page left, or the window is gone, while the clip loaded: nobody
            // would close this session.
            None => Err((session, CommandError::from(editor_closed()))),
        }
    };
    match replaced {
        Ok(previous) => {
            // Two loads at once: the first to end gives way.
            if let Some(previous) = previous {
                previous.close();
            }
            Ok(())
        }
        Err((session, why)) => {
            session.close();
            Err(why)
        }
    }
}

/// The session of the clip `item` in the (empty) folder `dir`, and what the
/// window is told of it.
fn build(
    item: MediaItem,
    saved: Option<&str>,
    presets: Vec<Preset>,
    token: String,
    dir: &Path,
) -> Result<(EditorSession, EditorView), String> {
    let source = item.path.clone();
    let info = analyze(&source).map_err(open_failed)?;
    let stamp = editor::stamp(&source, &info).map_err(open_failed)?;
    if stamp.duration_ms == 0 {
        return Err(open_failed("the clip has no duration"));
    }
    let session = EditorSession {
        media_id: item.id,
        token,
        dir: dir.to_path_buf(),
        source,
        media: SessionMedia::Clip {
            info: info.clone(),
            stamp,
        },
        proxy_cancel: Default::default(),
    };
    let (source, info) = (&session.source, &info);

    let mut found = info.tracks.clone();
    found.sort_by_key(|track| Track::ALL.iter().position(|known| *known == track.track));
    let mut tracks = Vec::with_capacity(found.len());
    for track in found {
        let file = EditFile::Track(track.stream_index);
        // Under its name only once whole: the protocol never serves half a
        // track.
        let part = dir.join(format!("{}.part", file.name()));
        extract_track(source, track.stream_index, &part).map_err(open_failed)?;
        std::fs::rename(&part, session.path(file)).map_err(open_failed)?;
        tracks.push(TrackView {
            track: track.track,
            url: session.url(file),
            waveform: waveform(source, track.stream_index, WAVEFORM_BUCKETS)
                .map_err(open_failed)?,
        });
    }

    // Decoration: a clip whose pictures cannot be decoded here still opens.
    match filmstrip(source, FILMSTRIP_PICTURES, FILMSTRIP_HEIGHT) {
        Ok(jpeg) => std::fs::write(session.path(EditFile::Filmstrip), jpeg).map_err(open_failed)?,
        Err(e) => tracing::warn!("no filmstrip for {}: {e}", source.display()),
    }

    let fresh = || EditState::new(stamp, has_mix(info));
    let (state, warning) = match saved.map(serde_json::from_str::<EditState>) {
        None => (fresh(), None),
        Some(Ok(mut saved)) => {
            tidy_saved(&mut saved.overlays, &mut saved.look_name);
            let (fitted, moved) = saved.fit(stamp);
            let warning = moved.then(|| tr("error.editor.source_changed", &[]));
            // `fit` may leave less than the least an edit keeps.
            match fitted.validate() {
                Ok(state) => (state, warning),
                Err(e) => {
                    tracing::warn!("edit settings of media {} reset: {e}", item.id);
                    (fresh(), Some(tr("error.editor.settings_reset", &[])))
                }
            }
        }
        Some(Err(e)) => {
            tracing::warn!("edit settings of media {} unreadable: {e}", item.id);
            (fresh(), Some(tr("error.editor.settings_reset", &[])))
        }
    };

    let view = EditorView {
        item,
        duration_ms: stamp.duration_ms,
        width: info.width,
        height: info.height,
        fps: info.fps,
        codec: info.codec,
        source_url: session.url(EditFile::Source),
        filmstrip_url: session.url(EditFile::Filmstrip),
        tracks,
        state,
        warning,
        presets,
    };
    Ok((session, view))
}

/// Saves the edit settings of the clip `id`, loaded in the editor, made
/// consistent ([`EditState::validate`]); settings that cannot be are
/// refused with the reason.
pub(crate) fn editor_save_impl(state: &AppState, id: i64, edit: EditState) -> Result<(), String> {
    let edit = of_session(state, id, edit)?;
    clip(state, id)?;
    let edit = edit.validate().map_err(|e| words::edit(&e))?;
    let json = serde_json::to_string(&edit)
        .map_err(|e| titled(&tr("error.settings.not_saved", &[]), e))?;
    state
        .with_library(|library| library.set_edit(id, Some(&json)))?
        .map_err(library_error)
}

/// « Tout réinitialiser »: the saved settings of the clip `id`, loaded in
/// the editor, are cleared; answers the raw clip.
pub(crate) fn editor_reset_impl(state: &AppState, id: i64) -> Result<EditState, String> {
    let (_, info) = session_of(state, id)?;
    let stamp = session_stamp(state, id)?;
    state
        .with_library(|library| library.set_edit(id, None))?
        .map_err(library_error)?;
    Ok(edit_shown(EditState::new(stamp, has_mix(&info))))
}

/// What an export of `edit` with the preset named `preset` would write,
/// for the clip `id` loaded in the editor.
pub(crate) fn editor_plan_impl(
    state: &AppState,
    id: i64,
    edit: &EditState,
    preset: &str,
) -> Result<ExportPlan, String> {
    let (_, info) = session_of(state, id)?;
    let edit = &of_session(state, id, edit.clone())?;
    // Its name now: the clip may have been renamed since it was loaded.
    let item = clip(state, id)?;
    // Read again: a preset file may have been added or changed since.
    let wanted = preset_known(preset);
    let preset = presets(state)
        .into_iter()
        .find(|known| known.name == wanted)
        .ok_or_else(|| tr("error.editor.unknown_preset", &[("name", &preset)]))?;
    let stem = item
        .path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    plan_export(edit, &info, &preset, &stem, &edited_word()).map_err(|e| words::edit(&e))
}

/// The word of the name of an edited copy in the language in use
/// (`<name> (edited)`): a word a file name can hold, or the English one.
pub(crate) fn edited_word() -> String {
    let word = tr("export.edited_word", &[]);
    match clean_name(&word) {
        Some(clean) if clean == word && !word.contains(['(', ')']) => word,
        _ => EDITED_WORD.to_owned(),
    }
}

/// An export plan as the window sees it: its warnings in words.
#[derive(Debug, Clone, Serialize)]
pub struct PlanView {
    #[serde(flatten)]
    pub plan: ExportPlan,
    pub warnings: Vec<String>,
}

impl PlanView {
    pub(crate) fn of(plan: ExportPlan) -> PlanView {
        let warnings = plan.warnings.iter().map(words::plan_warning).collect();
        PlanView { plan, warnings }
    }
}

/// The first of `stem`, `stem (2)`, `stem (3)`… that names no `.<ext>`
/// (nor its `.part`) in `dir`: the name the copy will have, unless another
/// file takes it meanwhile (the writer then numbers it again).
fn free_stem(dir: &Path, stem: &str, ext: &str) -> String {
    let free = |candidate: &str| {
        !dir.join(format!("{candidate}.{ext}")).exists()
            && !dir.join(format!("{candidate}.{ext}.part")).exists()
    };
    (1u32..=1000)
        .map(|n| {
            if n == 1 {
                stem.to_owned()
            } else {
                format!("{stem} ({n})")
            }
        })
        .find(|candidate| free(candidate))
        .unwrap_or_else(|| stem.to_owned())
}

/// Starts the export of `edit` of the clip `id`, loaded in the editor,
/// with the preset named `preset`, as `<name>.<extension of its container>`
/// (` (2)`… when taken) in the folder of the clip. The plan is that of
/// [`editor_plan_impl`], with `name` (cleaned, numbered when taken) in place
/// of its `file_stem`. Only an MP4 copy is added to the library.
/// Returns that name once the export is in the queue of the exports
/// ([`exports::enqueue`], before the share copies that wait): it tells
/// where it is with [`crate::exports::EDITOR_EXPORT`], and goes on when the
/// editor closes. Refused while another export of the editor runs or waits.
///
/// With overlays (and a picture), the layer the window sent
/// ([`editor_overlay_put_impl`]) is drawn over the pictures: a copy of it,
/// deleted once the export ended. A layer missing or of another size than
/// the copy is refused with the code [`OVERLAY_SIZE`].
///
/// With `replace`, an MP4 copy then takes the place of the clip
/// ([`exports::replace_original`]): `name` is not read, and the name returned
/// is that of the clip. Another container never replaces it.
pub(crate) fn editor_export_impl(
    env: Arc<dyn ExportEnv>,
    exporter: Arc<dyn Exporter>,
    id: i64,
    edit: &EditState,
    preset: &str,
    name: &str,
    replace: bool,
) -> Result<String, CommandError> {
    let state = env.app_state();
    let mut plan = editor_plan_impl(state, id, edit, preset)?;
    let index = plan.container == Container::Mp4;
    let replace = replace && index;
    let asked = if replace {
        // Until it takes the place of the clip.
        plan.file_stem.clone()
    } else {
        clean_name(name).ok_or_else(invalid_name)?
    };
    let (_, info) = session_of(state, id)?;
    // Where it is now: it may have been renamed since it was loaded.
    let item = clip(state, id)?;
    let out_dir = item
        .path
        .parent()
        .ok_or_else(|| titled(&tr("error.export.failed", &[]), "the clip has no folder"))?
        .to_path_buf();
    // Numbered now rather than by the writer: the window and the log tell
    // the name of the file written.
    plan.file_stem = free_stem(&out_dir, &asked, plan.container.extension());
    let stem = match item.path.file_stem() {
        Some(stem) if replace => stem.to_string_lossy().into_owned(),
        _ => plan.file_stem.clone(),
    };
    let created = std::fs::metadata(&item.path)
        .and_then(|meta| meta.created())
        .ok();
    // An M4A has no picture to draw on.
    let layer = if plan.has_video && !edit.overlays.is_empty() {
        Some(overlay_copy(state, id, plan.width, plan.height)?)
    } else {
        None
    };
    plan.overlay = layer.clone();
    let on_end = layer.clone().map(|copy| -> exports::OnEnd {
        Box::new(move |_| {
            if let Err(e) = std::fs::remove_file(&copy) {
                tracing::warn!("overlay layer {} not deleted: {e}", copy.display());
            }
        })
    });
    let queued = exports::enqueue(
        Arc::clone(&env),
        exporter,
        ExportJob {
            media_id: id,
            source: item.path,
            info,
            plan,
            out_dir,
            created,
            priority: Priority::Editor,
            index,
            replace,
            on_end,
        },
    );
    if let Err(e) = queued {
        // Refused: its end is never told.
        if let Some(copy) = layer {
            let _ = std::fs::remove_file(copy);
        }
        return Err(e.into());
    }
    Ok(stem)
}

/// « Importer un préréglage »: the preset file `picked` (`None`: the picker
/// was cancelled) copied into the user's presets without overwriting any
/// ([`import_preset`]); answers the presets read again. An invalid file, or
/// a name already taken, is refused with the reason and not copied.
pub(crate) fn editor_import_preset_impl(
    state: &AppState,
    picked: Option<&Path>,
) -> Result<Vec<Preset>, String> {
    if let Some(file) = picked {
        let not_imported = || tr("error.editor.preset_not_imported", &[]);
        if let Some(name) = builtin_name_in(file) {
            return Err(titled(
                &not_imported(),
                tr("error.editor.preset_name_taken", &[("name", &name)]),
            ));
        }
        import_preset(&presets_dir(state), file)
            .map_err(|e| titled(&not_imported(), words::preset(&e)))?;
    }
    Ok(presets_shown(presets(state)))
}

/// « Save as a preset »: `file`, in the user's presets ([`save_preset`]);
/// answers the presets read again. One that is not valid, or whose name is
/// taken (a built-in preset's in any language included), is refused with
/// the reason.
pub(crate) fn editor_save_preset_impl(
    state: &AppState,
    file: &PresetFile,
) -> Result<Vec<Preset>, String> {
    let not_saved = |e: &PresetError| {
        titled(
            &tr("error.editor.preset_not_saved", &[]),
            match e {
                PresetError::EmptyName => tr("error.look.empty_name", &[]),
                e => words::preset(e),
            },
        )
    };
    let name = file.name.trim();
    if !name.is_empty() && is_builtin_name(name) {
        return Err(not_saved(&PresetError::NameTaken(name.into())));
    }
    save_preset(&presets_dir(state), file).map_err(|e| not_saved(&e))?;
    Ok(presets_shown(presets(state)))
}

/// Deletes the user's preset `name` (its file goes to the recycle bin);
/// answers the presets read again. A built-in preset is never deleted.
pub(crate) fn editor_delete_preset_impl(
    state: &AppState,
    name: &str,
) -> Result<Vec<Preset>, String> {
    delete_preset(&presets_dir(state), name).map_err(|e| {
        titled(
            &tr("error.editor.preset_not_deleted", &[]),
            words::preset(&e),
        )
    })?;
    Ok(presets_shown(presets(state)))
}

// Looks.

/// The key of the label of the built-in look named `name` (its name in
/// `clipper_edit`, frozen in English: edits keep it in `look_name`).
fn builtin_look_key(name: &str) -> Option<&'static str> {
    match name {
        "Neutral" => Some("look.neutral"),
        "Vivid" => Some("look.vivid"),
        "Cinema" => Some("look.cinema"),
        "Cold" => Some("look.cold"),
        "Warm" => Some("look.warm"),
        "Black and white" => Some("look.black_and_white"),
        _ => None,
    }
}

/// Whether `name` (trimmed, case aside) is that of a built-in look: its own
/// name, or its label in any language. A user look of such a name would be
/// taken for the built-in one: it is left out ([`looks_list_impl`]), and
/// refused when saved or imported.
fn is_builtin_look_name(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    builtin_looks().iter().any(|look| {
        look.name.to_lowercase() == name
            || builtin_look_key(&look.name).is_some_and(|key| {
                i18n::every_text(key)
                    .iter()
                    .any(|label| label.to_lowercase() == name)
            })
    })
}

/// A look as the window gets it: `name` is what an edit keeps
/// (`EditState::look_name`), `label` what is shown (a built-in look's in the
/// language in use).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LookView {
    pub name: String,
    pub label: String,
    pub builtin: bool,
    pub values: LookValues,
}

impl LookView {
    pub(crate) fn of(look: Look) -> LookView {
        let label = builtin_look_key(&look.name)
            .filter(|_| look.builtin)
            .map_or_else(|| look.name.clone(), |key| tr(key, &[]));
        LookView {
            name: look.name,
            label,
            builtin: look.builtin,
            values: look.values,
        }
    }
}

/// A file of the looks folder that is not listed as a look: its file name
/// and why, in the language in use. It can only be deleted by that name
/// (`look_file_delete`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LookLeftOut {
    pub file: String,
    pub reason: String,
}

/// What `looks_list` answers: the built-in looks, then the user's own, and
/// the files of the looks folder left out.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LooksView {
    pub looks: Vec<LookView>,
    pub left_out: Vec<LookLeftOut>,
}

/// The user's looks: `%APPDATA%\Captuwured\looks`.
fn looks_dir(state: &AppState) -> std::path::PathBuf {
    state.paths.dir.join("looks")
}

/// The looks to choose from ([`load_looks_reserving`]): a user look named
/// as a built-in one in any language ([`is_builtin_look_name`]) is left out
/// as any file that is no look. The files left out are logged once per file
/// and reason, and listed with the reason for the panel to offer deleting
/// them.
pub(crate) fn looks_list_impl(state: &AppState) -> LooksView {
    let dir = looks_dir(state);
    let (looks, errors) = load_looks_reserving(&dir, &is_builtin_look_name);
    let mut left_out = Vec::new();
    for (path, why) in errors {
        note_rejected("look", &path, &why.to_string());
        // The folder itself, when it cannot be read, is no file to delete.
        if path.parent() == Some(dir.as_path())
            && let Some(file) = path.file_name()
        {
            left_out.push(LookLeftOut {
                file: file.to_string_lossy().into_owned(),
                reason: words::look(&why),
            });
        }
    }
    LooksView {
        looks: looks.into_iter().map(LookView::of).collect(),
        left_out,
    }
}

/// `error` of a look, under the title of `key` (« The look wasn't saved »…).
fn look_refused(key: &str, error: &LookError) -> CommandError {
    titled(&tr(key, &[]), words::look(error)).into()
}

/// « Save as a look »: the sliders `values` under `name` (trimmed) in the
/// user's looks. Refused with the reason: a name empty, taken, or a
/// built-in look's in any language; a slider out of its range.
pub(crate) fn look_save_impl(
    state: &AppState,
    name: &str,
    values: LookValues,
) -> Result<LookView, CommandError> {
    let name = name.trim();
    let not_saved = |error: &LookError| look_refused("error.look.not_saved", error);
    if !name.is_empty() && is_builtin_look_name(name) {
        return Err(not_saved(&LookError::NameBuiltin(name.into())));
    }
    save_look(&looks_dir(state), name, &values)
        .map(LookView::of)
        .map_err(|e| not_saved(&e))
}

/// The name of the look file `file` when it is that of a built-in look in
/// some language ([`is_builtin_look_name`]). A file that cannot be read or
/// is no look: `None`, `import_look` says why.
fn builtin_look_name_in(file: &Path) -> Option<String> {
    // A larger file is not read.
    if std::fs::metadata(file).map_or(true, |meta| meta.len() > MAX_LOOK_BYTES) {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let look = parse_look(&text).ok()?;
    is_builtin_look_name(&look.name).then_some(look.name)
}

/// « Import a look »: the look file `picked` (`None`: the picker was
/// cancelled) copied into the user's looks without overwriting any
/// ([`import_look`]); answers the look. An invalid file, or a name taken
/// (a built-in look's in any language included), is refused with the
/// reason and not copied.
pub(crate) fn look_import_impl(
    state: &AppState,
    picked: Option<&Path>,
) -> Result<Option<LookView>, CommandError> {
    let Some(file) = picked else {
        return Ok(None);
    };
    let not_imported = |error: &LookError| look_refused("error.look.not_imported", error);
    if let Some(name) = builtin_look_name_in(file) {
        return Err(not_imported(&LookError::NameBuiltin(name)));
    }
    import_look(&looks_dir(state), file)
        .map(|look| Some(LookView::of(look)))
        .map_err(|e| not_imported(&e))
}

/// Deletes the user look `name` (its file goes to the recycle bin); a
/// built-in look, under any of its names, is never deleted.
pub(crate) fn look_delete_impl(state: &AppState, name: &str) -> Result<(), CommandError> {
    let name = name.trim();
    let not_deleted = |error: &LookError| look_refused("error.look.not_deleted", error);
    if is_builtin_look_name(name) {
        return Err(not_deleted(&LookError::NameBuiltin(name.into())));
    }
    delete_look(&looks_dir(state), name).map_err(|e| not_deleted(&e))
}

/// Deletes the file `file` of the looks folder, one left out of the looks
/// ([`LooksView::left_out`]): it goes to the recycle bin. Only a `.toml`
/// file name of that folder is taken.
pub(crate) fn look_file_delete_impl(state: &AppState, file: &str) -> Result<(), CommandError> {
    delete_look_file(&looks_dir(state), file)
        .map_err(|e| look_refused("error.look.file_not_deleted", &e))
}

// Overlays.

/// The `code` of the error of an `editor_export` whose overlay layer is
/// missing or not of the size of the copy: the window draws it again at
/// the size of the plan, sends it, and asks again.
pub(crate) const OVERLAY_SIZE: &str = "overlay_size";

/// The largest overlay layer the window may send.
pub(crate) const MAX_OVERLAY_LAYER_BYTES: u64 = 64 * 1024 * 1024;

/// The largest logo image that may be added or read.
const MAX_OVERLAY_IMAGE_BYTES: u64 = 16 * 1024 * 1024;

/// An image of the overlays: its file name (what an overlay keeps) and its
/// content as a `data:` URL, for the window to draw it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OverlayImage {
    pub file: String,
    pub data_url: String,
}

/// The images of the overlays: `%APPDATA%\Captuwured\overlays`.
fn overlays_dir(state: &AppState) -> std::path::PathBuf {
    state.paths.dir.join("overlays")
}

/// Whether `file` may name an image of the overlays: as an overlay of an
/// edit accepts it ([`Overlay::validate`]), never a path.
fn is_overlay_image_name(file: &str) -> bool {
    Overlay {
        content: OverlayContent::Image { file: file.into() },
        x: 0.5,
        y: 0.5,
        width: 0.5,
        opacity: 1.0,
    }
    .validate()
    .is_ok()
}

/// `bytes` in standard base64, with padding.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn png_data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64(png))
}

/// The bytes of the image `path`, refused (its size read first) when larger
/// than [`MAX_OVERLAY_IMAGE_BYTES`].
fn read_overlay_image(path: &Path) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path)
        .map_err(|e| words::io(e.kind()))?
        .len();
    if size > MAX_OVERLAY_IMAGE_BYTES {
        let max = MAX_OVERLAY_IMAGE_BYTES / (1024 * 1024);
        return Err(tr("error.overlay.image_too_large", &[("max", &max)]));
    }
    std::fs::read(path).map_err(|e| words::io(e.kind()))
}

/// The name an image picked as `file` is stored under: its own, `.png`,
/// made one [`is_overlay_image_name`] accepts (no `..`).
fn overlay_image_name(file: &Path) -> String {
    let mut stem = file
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace(':', "_");
    while stem.contains("..") {
        stem = stem.replace("..", ".");
    }
    let stem = stem.trim().trim_end_matches(['.', ' ']);
    let stem = if stem.is_empty() { "logo" } else { stem };
    format!("{stem}.png")
}

/// Writes `bytes` as `asked`, or ` (2)`, ` (3)`… when that name is taken
/// (never over a file): through a `.part` file, then renamed. `Err`: why,
/// in the language of the app.
fn write_free(asked: &Path, bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    for _ in 0..100 {
        let (path, part) = clipper_core::library::reserve_path(asked).map_err(|e| match e {
            CoreError::Io(e) => words::io(e.kind()),
            other => other.to_string(),
        })?;
        match std::fs::write(&part, bytes).and_then(|()| rename_no_replace(&part, &path)) {
            Ok(()) => return Ok(path),
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                // Taken between the reservation and the rename: the next.
                if e.kind() != std::io::ErrorKind::AlreadyExists {
                    return Err(words::io(e.kind()));
                }
            }
        }
    }
    Err(words::io(std::io::ErrorKind::AlreadyExists))
}

/// « Logo »: the PNG `picked` (`None`: the picker was cancelled), at most
/// [`MAX_OVERLAY_IMAGE_BYTES`], copied into the images of the overlays
/// under its name (` (2)`… when taken); answers its name and content.
pub(crate) fn overlay_image_add_impl(
    state: &AppState,
    picked: Option<&Path>,
) -> Result<Option<OverlayImage>, CommandError> {
    let Some(file) = picked else {
        return Ok(None);
    };
    let not_added =
        |why: String| CommandError::from(titled(&tr("error.overlay.image_not_added", &[]), why));
    let png = read_overlay_image(file).map_err(not_added)?;
    if let Err(error) = decode_png(&png) {
        return Err(not_added(match error {
            CoreError::PngTooLarge { .. } => {
                let max = clipper_core::screenshot::MAX_PNG_PIXELS / 1_000_000;
                tr("error.overlay.image_too_many_pixels", &[("max", &max)])
            }
            CoreError::OutOfMemory { .. } => tr("error.image.no_memory_to_open", &[]),
            _ => tr("error.overlay.image_not_png", &[]),
        }));
    }
    let dir = overlays_dir(state);
    std::fs::create_dir_all(&dir).map_err(|e| not_added(words::io(e.kind())))?;
    let path = write_free(&dir.join(overlay_image_name(file)), &png).map_err(not_added)?;
    Ok(Some(OverlayImage {
        file: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        data_url: png_data_url(&png),
    }))
}

/// The image `file` of the overlays as a `data:` URL. A name that is not
/// that of a file of the folder (a path, `..`, a drive, a stream) is
/// refused.
pub(crate) fn overlay_image_read_impl(
    state: &AppState,
    file: &str,
) -> Result<String, CommandError> {
    if !is_overlay_image_name(file) {
        return Err(tr("error.overlay.image_name", &[("name", &file)]).into());
    }
    read_overlay_image(&overlays_dir(state).join(file))
        .map(|png| png_data_url(&png))
        .map_err(|why| titled(&tr("error.overlay.image_unreadable", &[]), why).into())
}

/// Whether the PNG `png` is RGBA (colour type 6 in its `IHDR`), as the
/// canvas of the window draws the overlay layer.
fn is_rgba_png(png: &[u8]) -> bool {
    const RGBA: u8 = 6;
    png_size(png).is_some() && png.get(25) == Some(&RGBA)
}

/// The overlay layer drawn by the window (a PNG of the size of the copy,
/// at most [`MAX_OVERLAY_LAYER_BYTES`]), kept in the folder of the session
/// for the exports to come; an empty `png` removes it.
pub(crate) fn editor_overlay_put_impl(state: &AppState, png: &[u8]) -> Result<(), CommandError> {
    let path = lock(&state.editor)
        .session
        .as_ref()
        .map(EditorSession::overlay_layer)
        .ok_or_else(not_open)?;
    let not_saved = |e: std::io::Error| {
        CommandError::from(titled(
            &tr("error.overlay.layer_not_saved", &[]),
            words::io(e.kind()),
        ))
    };
    if png.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(not_saved(e)),
            _ => Ok(()),
        };
    }
    if png.len() as u64 > MAX_OVERLAY_LAYER_BYTES {
        let max = MAX_OVERLAY_LAYER_BYTES / (1024 * 1024);
        return Err(tr("error.overlay.layer_too_large", &[("max", &max)]).into());
    }
    let invalid = tr("error.overlay.layer_invalid", &[]);
    if let Err(error) = decode_png(png) {
        tracing::warn!("overlay layer refused: {error}");
        return Err(match error {
            CoreError::PngTooLarge { .. } => {
                titled(&invalid, tr("error.image.too_large_to_open", &[]))
            }
            CoreError::OutOfMemory { .. } => {
                titled(&invalid, tr("error.image.no_memory_to_open", &[]))
            }
            _ => invalid,
        }
        .into());
    }
    // Laid over the pictures by its alpha: an RGB layer would hide them.
    if !is_rgba_png(png) {
        return Err(titled(&invalid, tr("error.overlay.layer_not_rgba", &[])).into());
    }
    let part = path.with_extension("png.part");
    let written = std::fs::write(&part, png).and_then(|()| std::fs::rename(&part, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written.map_err(not_saved)
}

/// A copy of the overlay layer of the session of the clip `id`, for an
/// export of `width`×`height`: in the editor folder beside the sessions,
/// so that an export that goes on once the editor is closed still finds
/// it; the caller deletes it once the export ended. A layer missing or of
/// another size (drawn before the crop, the format or the preset changed):
/// [`OVERLAY_SIZE`], never a stretched layer.
fn overlay_copy(
    state: &AppState,
    id: i64,
    width: u32,
    height: u32,
) -> Result<std::path::PathBuf, CommandError> {
    let layer = lock(&state.editor)
        .session
        .as_ref()
        .filter(|session| session.media_id == id)
        .map(EditorSession::overlay_layer)
        .ok_or_else(not_open)?;
    let stale = || CommandError::coded(OVERLAY_SIZE, tr("error.overlay.size", &[]));
    let failed = |e: std::io::Error| titled(&tr("error.export.failed", &[]), words::io(e.kind()));
    let png = match std::fs::read(&layer) {
        Ok(png) => png,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(stale()),
        Err(e) => return Err(failed(e).into()),
    };
    if png_size(&png) != Some((width, height)) || !is_rgba_png(&png) {
        return Err(stale());
    }
    let asked = state
        .editor_dir
        .join(format!("overlay-{}.png", editor::new_token()));
    // Through a `.part` file, then renamed: never a half-written layer.
    write_free(&asked, &png)
        .map_err(|why| CommandError::from(titled(&tr("error.export.failed", &[]), why)))
}

// The screenshot editor.

/// What `image_editor_load` answers: the screenshot, its picture and its
/// edit settings.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImageEditorView {
    pub id: i64,
    /// Its file name.
    pub name: String,
    /// Its size in pixels: what the crop and the blur zones are in.
    pub width: u32,
    pub height: u32,
    /// The whole screenshot, unedited, as a JPEG at most
    /// [`PREVIEW_WIDTH`] wide: what the crop and the zones are drawn on.
    pub url: String,
    /// The settings saved for the screenshot, else the raw screenshot.
    pub state: ImageEditState,
    /// The looks to choose: the built-in ones, then the user's.
    pub looks: Vec<LookView>,
    /// The game and the local time of the capture (`YYYY-MM-DD HH:MM:SS`),
    /// for the overlay « game and date ».
    pub game: String,
    pub taken_at: String,
    /// What the user is told when the saved settings had to be reset.
    pub warning: Option<String>,
}

/// What `image_editor_export` answers: the PNG copy as the library indexed
/// it, or the path of a copy the library does not index (a JPEG, a WebP, a
/// PNG out of the library folder).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ImageExport {
    Indexed(MediaItem),
    Written(String),
}

fn image_not_open() -> String {
    tr("error.image_editor.not_open", &[])
}

fn image_open_failed(e: impl std::fmt::Display) -> String {
    titled(&tr("error.image_editor.open_failed", &[]), e)
}

/// `(screenshot, stamp)` of the session, which must be that of the
/// screenshot `id`.
fn image_session(state: &AppState, id: i64) -> Result<(std::path::PathBuf, ImageStamp), String> {
    lock(&state.editor)
        .session
        .as_ref()
        .filter(|session| session.media_id == id)
        .and_then(|session| Some((session.source.clone(), session.screenshot()?)))
        .ok_or_else(image_not_open)
}

/// What identifies the screenshot at `path` now: its length, its date, and
/// its size read in the header of the PNG (nothing decoded).
fn image_stamp(path: &Path) -> Result<ImageStamp, String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).map_err(|e| words::io(e.kind()))?;
    let mut header = Vec::with_capacity(64);
    std::fs::File::open(path)
        .and_then(|file| file.take(64).read_to_end(&mut header))
        .map_err(|e| words::io(e.kind()))?;
    let (width, height) = png_size(&header).ok_or_else(|| tr("error.image.not_png", &[]))?;
    Ok(ImageStamp {
        bytes: meta.len(),
        mtime_ms: editor::mtime_ms(&meta),
        width,
        height,
    })
}

/// Why a screenshot cannot be edited as asked, in words: the kinds the user
/// can act on translated, the others (technical, English) as they are.
fn image_words(error: &EditError) -> String {
    match error {
        EditError::Core(CoreError::PngTooLarge { .. }) => tr("error.image.too_large_to_open", &[]),
        EditError::Core(CoreError::OutOfMemory { .. }) => tr("error.image.no_memory_to_open", &[]),
        EditError::Core(CoreError::Screenshot(_)) => tr("error.image.not_png", &[]),
        other => words::edit(other),
    }
}

/// `error` of a preview or an export of a screenshot, for the page: a stale
/// or missing overlay layer with the code [`OVERLAY_SIZE`] (the page draws
/// it again), a copy too large with [`IMAGE_TOO_LARGE`], the others under
/// the title of `title_key`.
fn image_error(title_key: &str, error: EditError) -> CommandError {
    match error {
        EditError::OverlaySize { .. } | EditError::OverlayMissing { .. } => {
            CommandError::coded(OVERLAY_SIZE, words::edit(&error))
        }
        EditError::TooLarge { .. } => CommandError::coded(IMAGE_TOO_LARGE, words::edit(&error)),
        other => titled(&tr(title_key, &[]), image_words(&other)).into(),
    }
}

/// Loads the screenshot `id` in the editor: the session shown before is
/// closed, then the whole screenshot is made a JPEG the page draws on, on a
/// thread below normal priority. Saved settings made on a screenshot of
/// another size, or that are no longer valid, are reset (and the user
/// told). Blocks: not for the UI thread. A load overtaken by « Éditer » on
/// another media fails with the code [`EDITOR_OVERTAKEN`].
pub(crate) fn image_editor_load_impl(
    state: &AppState,
    id: i64,
) -> Result<ImageEditorView, CommandError> {
    if overtaken(state, id) {
        return Err(overtaken_error());
    }
    editor::close_session(state);
    let item = screenshot(state, id)?;
    let saved = state
        .with_library(|library| library.edit(id))?
        .map_err(library_error)?;
    let looks = looks_list_impl(state).looks;
    let token = editor::new_token();
    let dir = state.editor_dir.join(&token);
    let built = std::fs::create_dir_all(&dir)
        .map_err(image_open_failed)
        .and_then(|()| {
            editor::in_background(
                "clipper-app-image-load",
                THREAD_PRIORITY_BELOW_NORMAL,
                || build_image(item, saved.as_deref(), looks, token, &dir),
            )
            .map_err(image_open_failed)?
        });
    let (session, view) = match built {
        Ok(built) => built,
        Err(message) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(message.into());
        }
    };
    install(state, id, session)?;
    Ok(view)
}

/// The session of the screenshot `item` in the (empty) folder `dir`, and
/// what the window is told of it.
fn build_image(
    item: MediaItem,
    saved: Option<&str>,
    looks: Vec<LookView>,
    token: String,
    dir: &Path,
) -> Result<(EditorSession, ImageEditorView), String> {
    let stamp = image_stamp(&item.path).map_err(image_open_failed)?;
    let session = EditorSession {
        media_id: item.id,
        token,
        dir: dir.to_path_buf(),
        source: item.path.clone(),
        media: SessionMedia::Screenshot { stamp, previews: 0 },
        proxy_cancel: Default::default(),
    };
    let whole = ImageEditState::new(stamp);
    preview_edited_image(
        &item.path,
        &whole,
        PREVIEW_WIDTH,
        &session.path(EditFile::Screenshot),
    )
    .map_err(|e| image_open_failed(image_words(&e)))?;

    let reset = || Some(tr("error.image_editor.settings_reset", &[]));
    let (state, warning) = match saved.map(serde_json::from_str::<ImageEditState>) {
        None => (whole, None),
        Some(Ok(mut saved)) => {
            // The crop and the zones are in pixels: kept while the size is.
            let same_size =
                (saved.source.width, saved.source.height) == (stamp.width, stamp.height);
            saved.source = stamp;
            tidy_saved(&mut saved.overlays, &mut saved.look_name);
            match saved.validate() {
                Ok(()) if same_size => (saved, None),
                Ok(()) => {
                    tracing::warn!(
                        "edit settings of screenshot {} reset: its size changed",
                        item.id
                    );
                    (whole, reset())
                }
                Err(e) => {
                    tracing::warn!("edit settings of screenshot {} reset: {e}", item.id);
                    (whole, reset())
                }
            }
        }
        Some(Err(e)) => {
            tracing::warn!("edit settings of screenshot {} unreadable: {e}", item.id);
            (whole, reset())
        }
    };

    let view = ImageEditorView {
        id: item.id,
        name: item.name,
        width: stamp.width,
        height: stamp.height,
        url: session.url(EditFile::Screenshot),
        state,
        looks,
        game: item.game,
        taken_at: item.taken_at,
        warning,
    };
    Ok((session, view))
}

/// Saves the edit settings of the screenshot `id`, loaded in the editor
/// (in the same table as a clip's); settings that cannot be carried out
/// are refused with the reason.
pub(crate) fn image_editor_save_impl(
    state: &AppState,
    id: i64,
    mut edit: ImageEditState,
) -> Result<(), CommandError> {
    let (_, stamp) = image_session(state, id)?;
    edit.source = stamp;
    screenshot(state, id)?;
    edit.validate().map_err(|e| words::edit(&e))?;
    let json = serde_json::to_string(&edit)
        .map_err(|e| titled(&tr("error.settings.not_saved", &[]), e))?;
    state
        .with_library(|library| library.set_edit(id, Some(&json)))?
        .map_err(library_error)?;
    Ok(())
}

/// « Reset all »: the saved settings of the screenshot `id`, loaded in the
/// editor, are cleared; answers the raw screenshot.
pub(crate) fn image_editor_reset_impl(
    state: &AppState,
    id: i64,
) -> Result<ImageEditState, CommandError> {
    let (_, stamp) = image_session(state, id)?;
    state
        .with_library(|library| library.set_edit(id, None))?
        .map_err(library_error)?;
    Ok(ImageEditState::new(stamp))
}

/// A preview of the screenshot `id` asked for: its number, given when it is
/// asked (before waiting for the work lock, so the numbers follow the
/// order of the questions), and where it goes.
struct PreviewSlot {
    n: u32,
    token: String,
    source: std::path::PathBuf,
    stamp: ImageStamp,
    path: std::path::PathBuf,
    url: String,
    dir: std::path::PathBuf,
}

/// Numbers the next preview of the screenshot `id`, loaded in the editor.
fn reserve_preview(state: &AppState, id: i64) -> Result<PreviewSlot, CommandError> {
    let mut slot = lock(&state.editor);
    let session = slot
        .session
        .as_mut()
        .filter(|session| session.media_id == id)
        .ok_or_else(image_not_open)?;
    let SessionMedia::Screenshot { stamp, previews } = &mut session.media else {
        return Err(image_not_open().into());
    };
    let (n, stamp) = (*previews, *stamp);
    *previews += 1;
    let file = EditFile::Preview(n);
    Ok(PreviewSlot {
        n,
        token: session.token.clone(),
        source: session.source.clone(),
        stamp,
        path: session.path(file),
        url: session.url(file),
        dir: session.dir.clone(),
    })
}

/// Makes the preview `slot` of `edit`, one at a time; the previews
/// numbered before it are deleted, never one after it (a later question
/// may have been answered first).
fn make_preview(
    state: &AppState,
    slot: PreviewSlot,
    mut edit: ImageEditState,
) -> Result<String, CommandError> {
    edit.source = slot.stamp;
    // One at a time; the session does not delete its folder meanwhile.
    let _working = editor::proxy_work();
    let open = lock(&state.editor)
        .session
        .as_ref()
        .is_some_and(|session| session.token == slot.token);
    if !open {
        return Err(image_not_open().into());
    }
    let failed = "error.image_editor.preview_failed";
    let (source, path) = (&slot.source, &slot.path);
    editor::in_background(
        "clipper-app-image-preview",
        THREAD_PRIORITY_BELOW_NORMAL,
        || preview_edited_image(source, &edit, PREVIEW_WIDTH, path),
    )
    .map_err(|e| titled(&tr(failed, &[]), e))?
    .map_err(|e| image_error(failed, e))?;
    if let Ok(entries) = std::fs::read_dir(&slot.dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if let Some(EditFile::Preview(older)) = name.to_str().and_then(EditFile::parse)
                && older < slot.n
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    Ok(slot.url)
}

/// The exact preview of `edit` of the screenshot `id`, loaded in the
/// editor: a JPEG of the copy at most [`PREVIEW_WIDTH`] wide, without its
/// overlays (the page draws them), made on a thread below normal priority.
/// Answers its URL, a new one at each call (`preview-<n>.jpg`, numbered as
/// asked); the previews asked before it are deleted. Blocks: not for the UI
/// thread.
pub(crate) fn image_editor_preview_impl(
    state: &AppState,
    id: i64,
    edit: ImageEditState,
) -> Result<String, CommandError> {
    let slot = reserve_preview(state, id)?;
    make_preview(state, slot, edit)
}

/// Writes the copy of the screenshot `id`, loaded in the editor, edited as
/// `edit` says, beside it ([`export_edited_image`]: `<name> (edited).png`,
/// ` (2)`… when taken), on a thread below normal priority. A PNG copy is
/// dated as the screenshot and indexed (answered as a media); a JPEG or a
/// WebP is not (its path is answered). With overlays, the layer the window
/// sent ([`editor_overlay_put_impl`], at most [`MAX_OVERLAY_LAYER_BYTES`])
/// is drawn over it: a layer missing or of another size than the copy is
/// refused with the code [`OVERLAY_SIZE`]; a copy too large with
/// [`IMAGE_TOO_LARGE`]. A screenshot changed since it was loaded is
/// refused. Blocks: not for the UI thread.
///
/// With `replace`, a PNG copy then takes the place of the screenshot
/// ([`exports::replace_original`]), answered as a media; when it could not,
/// it stays beside it, indexed, and the error has the code [`NOT_REPLACED`].
pub(crate) fn image_editor_export_impl(
    env: &dyn ExportEnv,
    id: i64,
    mut edit: ImageEditState,
    replace: bool,
) -> Result<ImageExport, CommandError> {
    let state = env.app_state();
    let (_, stamp) = image_session(state, id)?;
    edit.source = stamp;
    // Where it is now: it may have been renamed since it was loaded.
    let item = screenshot(state, id)?;
    if image_stamp(&item.path).ok() != Some(stamp) {
        return Err(tr("error.image_editor.source_changed", &[]).into());
    }
    // The session does not delete its folder (the layer) meanwhile.
    let working = editor::proxy_work();
    let layer = lock(&state.editor)
        .session
        .as_ref()
        .filter(|session| session.media_id == id && session.screenshot().is_some())
        .map(EditorSession::overlay_layer)
        .ok_or_else(image_not_open)?;
    let layer = if edit.overlays.is_empty() {
        None
    } else {
        match std::fs::metadata(&layer) {
            Ok(meta) if meta.len() > MAX_OVERLAY_LAYER_BYTES => {
                let max = MAX_OVERLAY_LAYER_BYTES / (1024 * 1024);
                return Err(tr("error.overlay.layer_too_large", &[("max", &max)]).into());
            }
            Ok(_) => Some(layer),
            // Not sent yet: the export says so (`overlay_size`).
            Err(_) => None,
        }
    };
    let created = std::fs::metadata(&item.path)
        .and_then(|meta| meta.created())
        .ok();
    let edited = edited_word();
    let failed = "error.image.export";
    let written = editor::in_background(
        "clipper-app-image-export",
        THREAD_PRIORITY_BELOW_NORMAL,
        || export_edited_image(&item.path, &edit, layer.as_deref(), &edited),
    )
    .map_err(|e| titled(&tr(failed, &[]), e))?
    .map_err(|e| {
        tracing::warn!("export of screenshot {} failed: {e}", item.path.display());
        image_error(failed, e)
    })?;
    tracing::info!(
        "screenshot {} exported as {}",
        item.path.display(),
        written.display()
    );
    // Replacing closes the session, which waits for it.
    drop(working);
    if replace && edit.output == ImageOutput::Png {
        return match exports::replace_original(env, id, &written, created) {
            Ok(item) => Ok(ImageExport::Indexed(item)),
            Err(detail) => {
                exports::index(env, &written, created);
                Err(CommandError::coded(
                    NOT_REPLACED,
                    exports::not_replaced(&written, &detail),
                ))
            }
        };
    }
    if edit.output == ImageOutput::Png
        && let Some(copy) = exports::index(env, &written, created)
        && let Ok(Ok(copy)) = state.with_library(|library| library.get(copy))
    {
        return Ok(ImageExport::Indexed(copy));
    }
    Ok(ImageExport::Written(written.to_string_lossy().into_owned()))
}

/// Makes a preview proxy ([`make_proxy`], or a fake in the tests).
pub(crate) type MakeProxy<'a> = &'a (
        dyn Fn(&Path, &SourceInfo, &Path, &AtomicBool, &mut dyn FnMut(f32)) -> Result<(), EditError>
            + Sync
    );

/// The URL of the preview proxy of the clip `id` loaded in the editor,
/// made now if this session has none yet: on a thread at the lowest
/// priority, its progress sent as [`EDITOR_PROXY_PROGRESS`]. The session
/// closing (window closed, another clip loaded) cancels it. Like a precise
/// export, it waits for the buffer to stop when two AMF sessions cannot run
/// together ([`crate::exports::AMF_SHARED`]). Blocks for the whole
/// encoding: for Tauri's blocking pool.
pub(crate) fn editor_proxy_impl(
    state: &AppState,
    events: &dyn Events,
    buffer: &dyn BufferWatch,
    id: i64,
    make: MakeProxy<'_>,
) -> Result<String, String> {
    let (source, info, out, url, cancel) = lock(&state.editor)
        .session
        .as_ref()
        .filter(|session| session.media_id == id)
        .and_then(|session| {
            Some((
                session.source.clone(),
                session.clip()?.0.clone(),
                session.path(EditFile::Proxy),
                session.url(EditFile::Proxy),
                session.proxy_cancel.clone(),
            ))
        })
        .ok_or_else(not_open)?;
    // One proxy at a time; the session does not delete its folder
    // meanwhile.
    let _working = editor::proxy_work();
    if cancel.load(Ordering::SeqCst) {
        return Err(proxy_cancelled());
    }
    // Asked twice (the first request was still encoding): made once.
    if out.is_file() {
        return Ok(url);
    }
    if !state.exports.wait_for_amf(buffer, &cancel, || {
        tracing::info!("preview proxy waits for the buffer to stop")
    }) {
        return Err(proxy_cancelled());
    }
    let made = std::thread::scope(|scope| {
        let (sender, progress) = mpsc::channel::<f32>();
        let (source, info, out, cancel) = (&source, &info, &out, &cancel);
        let worker = std::thread::Builder::new()
            .name("clipper-app-editor-proxy".into())
            .spawn_scoped(scope, move || {
                editor::set_priority(THREAD_PRIORITY_LOWEST);
                make(source, info, out, cancel, &mut |done| {
                    let _ = sender.send(done);
                })
            })
            .map_err(|e| EditError::Invalid(format!("thread not started: {e}")))?;
        // The events leave from this thread: until the worker is done and
        // its sender dropped.
        let mut sent = f32::NEG_INFINITY;
        for done in progress {
            if done >= sent + PROXY_PROGRESS_STEP || (done >= 1.0 && sent < 1.0) {
                sent = done;
                send(
                    events,
                    EDITOR_PROXY_PROGRESS,
                    &ProxyProgress { progress: done },
                );
            }
        }
        worker
            .join()
            .unwrap_or_else(|_| Err(EditError::Invalid("the proxy thread panicked".into())))
    });
    match made {
        Ok(()) => Ok(url),
        Err(EditError::Cancelled) => Err(proxy_cancelled()),
        Err(e) => Err(titled(&tr("error.editor.proxy_failed", &[]), e)),
    }
}

/// « Éditer » of the library: the window shows the editor page on the clip
/// `id`. A page already mounted is told with [`EDITOR_LOAD`]; one mounting
/// asks `editor_pending`.
#[tauri::command]
pub async fn editor_open(app: AppHandle, id: i64) -> Result<(), String> {
    blocking(app, move |app| {
        editor_open_impl(&app.state::<AppState>(), id)?;
        app_windows::open(app, Page::Editor)
            .map_err(|e| titled(&tr("error.window_not_opened", &[]), e))?;
        send(app, EDITOR_LOAD, &EditorLoad { id });
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn editor_pending(app: AppHandle) -> Result<Option<i64>, String> {
    Ok(editor_pending_impl(&app.state::<AppState>()))
}

/// The page leaves the editor (« Fermer », another page): see
/// [`editor_leave_impl`].
#[tauri::command]
pub async fn editor_leave(app: AppHandle, id: Option<i64>) -> Result<(), String> {
    blocking(app, move |app| {
        editor_leave_impl(&app.state::<AppState>(), id);
        Ok(())
    })
    .await
}

/// A page that left, or a window closed, while the clip loaded: the load
/// finds nothing pending and is not installed ([`editor_load_impl`]).
#[tauri::command]
pub async fn editor_load(app: AppHandle, id: i64) -> Result<EditorView, CommandError> {
    blocking(app, move |app| {
        editor_load_impl(&app.state::<AppState>(), id)
    })
    .await
}

#[tauri::command]
pub async fn editor_save(app: AppHandle, id: i64, state: EditState) -> Result<(), String> {
    blocking(app, move |app| {
        editor_save_impl(&app.state::<AppState>(), id, state)
    })
    .await
}

#[tauri::command]
pub async fn editor_reset(app: AppHandle, id: i64) -> Result<EditState, String> {
    blocking(app, move |app| {
        editor_reset_impl(&app.state::<AppState>(), id)
    })
    .await
}

#[tauri::command]
pub async fn editor_plan(
    app: AppHandle,
    id: i64,
    state: EditState,
    preset: String,
) -> Result<PlanView, String> {
    blocking(app, move |app| {
        editor_plan_impl(&app.state::<AppState>(), id, &state, &preset).map(PlanView::of)
    })
    .await
}

/// The file picker of Windows (`.toml`, over the window), then
/// [`editor_import_preset_impl`]; cancelled: the presets as they are.
#[tauri::command]
pub async fn editor_import_preset(app: AppHandle) -> Result<Vec<Preset>, String> {
    blocking(app, |app| {
        let mut dialog = app
            .dialog()
            .file()
            .set_title(tr("preset.import.title", &[]))
            .add_filter(tr("preset.import.filter", &[]), &["toml"]);
        if let Some(window) = app.get_webview_window(MAIN.label) {
            dialog = dialog.set_parent(&window);
        }
        let picked = match dialog.blocking_pick_file() {
            Some(file) => Some(
                file.into_path()
                    .map_err(|e| titled(&tr("error.editor.preset_not_imported", &[]), e))?,
            ),
            None => None,
        };
        editor_import_preset_impl(&app.state::<AppState>(), picked.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn editor_save_preset(app: AppHandle, file: PresetFile) -> Result<Vec<Preset>, String> {
    blocking(app, move |app| {
        editor_save_preset_impl(&app.state::<AppState>(), &file)
    })
    .await
}

#[tauri::command]
pub async fn editor_delete_preset(app: AppHandle, name: String) -> Result<Vec<Preset>, String> {
    blocking(app, move |app| {
        editor_delete_preset_impl(&app.state::<AppState>(), &name)
    })
    .await
}

/// The file picker of Windows over the main window, one file of the
/// extensions `extensions`; `None` when cancelled.
fn pick_file(
    app: &AppHandle,
    title: String,
    filter: String,
    extensions: &[&str],
) -> Result<Option<std::path::PathBuf>, String> {
    let mut dialog = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter(filter, extensions);
    if let Some(window) = app.get_webview_window(MAIN.label) {
        dialog = dialog.set_parent(&window);
    }
    dialog
        .blocking_pick_file()
        .map(|file| file.into_path().map_err(|e| e.to_string()))
        .transpose()
}

#[tauri::command]
pub async fn looks_list(app: AppHandle) -> Result<LooksView, String> {
    blocking(app, |app| Ok(looks_list_impl(&app.state::<AppState>()))).await
}

#[tauri::command]
pub async fn look_save(
    app: AppHandle,
    name: String,
    values: LookValues,
) -> Result<LookView, CommandError> {
    blocking(app, move |app| {
        look_save_impl(&app.state::<AppState>(), &name, values)
    })
    .await
}

/// The file picker of Windows (`.toml`), then [`look_import_impl`];
/// cancelled: `None`.
#[tauri::command]
pub async fn look_import(app: AppHandle) -> Result<Option<LookView>, CommandError> {
    blocking(app, |app| {
        let picked = pick_file(
            app,
            tr("look.import.title", &[]),
            tr("look.import.filter", &[]),
            &["toml"],
        )
        .map_err(|e| CommandError::from(titled(&tr("error.look.not_imported", &[]), e)))?;
        look_import_impl(&app.state::<AppState>(), picked.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn look_delete(app: AppHandle, name: String) -> Result<(), CommandError> {
    blocking(app, move |app| {
        look_delete_impl(&app.state::<AppState>(), &name)
    })
    .await
}

#[tauri::command]
pub async fn look_file_delete(app: AppHandle, file: String) -> Result<(), CommandError> {
    blocking(app, move |app| {
        look_file_delete_impl(&app.state::<AppState>(), &file)
    })
    .await
}

/// The file picker of Windows (`.png`), then [`overlay_image_add_impl`];
/// cancelled: `None`.
#[tauri::command]
pub async fn overlay_image_add(app: AppHandle) -> Result<Option<OverlayImage>, CommandError> {
    blocking(app, |app| {
        let picked = pick_file(
            app,
            tr("overlay.image.title", &[]),
            tr("overlay.image.filter", &[]),
            &["png"],
        )
        .map_err(|e| CommandError::from(titled(&tr("error.overlay.image_not_added", &[]), e)))?;
        overlay_image_add_impl(&app.state::<AppState>(), picked.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn overlay_image_read(app: AppHandle, file: String) -> Result<String, CommandError> {
    blocking(app, move |app| {
        overlay_image_read_impl(&app.state::<AppState>(), &file)
    })
    .await
}

/// The overlay layer as the raw body of the request (a `Uint8Array` on the
/// page side), then [`editor_overlay_put_impl`].
#[tauri::command]
pub async fn editor_overlay_put(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<(), CommandError> {
    let png: Vec<u8> = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.clone(),
        // A body sent as JSON: an array of bytes.
        tauri::ipc::InvokeBody::Json(value) => {
            serde_json::from_value(value.clone()).map_err(|e| {
                tracing::warn!("overlay layer refused: {e}");
                CommandError::from(tr("error.overlay.layer_invalid", &[]))
            })?
        }
    };
    blocking(app, move |app| {
        editor_overlay_put_impl(&app.state::<AppState>(), &png)
    })
    .await
}

/// Answers once the proxy is made (it may take longer than the clip
/// lasts), on Tauri's blocking pool; the progress comes as events.
#[tauri::command]
pub async fn editor_proxy(app: AppHandle, id: i64) -> Result<String, String> {
    blocking(app, move |app| {
        let state = app.state::<AppState>();
        editor_proxy_impl(&state, app, &state.host, id, &make_proxy)
    })
    .await
}

/// Answers once the export has started (its plan made), with the name the
/// copy is to have (without `.mp4`); the rest comes as `editor-export`
/// events.
#[tauri::command]
pub async fn editor_export(
    app: AppHandle,
    id: i64,
    state: EditState,
    preset: String,
    name: String,
    replace: bool,
) -> Result<String, CommandError> {
    blocking(app, move |app| {
        let env: Arc<dyn ExportEnv> = Arc::new(app.clone());
        editor_export_impl(env, Arc::new(export), id, &state, &preset, &name, replace)
    })
    .await
}

/// Stops the export of the editor, if any (running, or waiting behind a
/// share copy): it ends with an `editor-export` event `cancelled`, without
/// a toast. The share copies go on.
#[tauri::command]
pub async fn editor_export_cancel(app: AppHandle) -> Result<(), String> {
    app.state::<AppState>().exports.cancel();
    Ok(())
}

/// « Mettre le buffer en pause »: stops the buffer if it records (an export
/// waits for it), never starts it.
#[tauri::command]
pub async fn editor_pause_buffer(app: AppHandle) -> Result<(), String> {
    blocking(app, |app| {
        let host = &app.state::<AppState>().host;
        exports::pause_buffer(host, || host.request(EngineAction::PauseBuffer))
    })
    .await
}

#[tauri::command]
pub async fn image_editor_load(app: AppHandle, id: i64) -> Result<ImageEditorView, CommandError> {
    blocking(app, move |app| {
        image_editor_load_impl(&app.state::<AppState>(), id)
    })
    .await
}

#[tauri::command]
pub async fn image_editor_save(
    app: AppHandle,
    id: i64,
    state: ImageEditState,
) -> Result<(), CommandError> {
    blocking(app, move |app| {
        image_editor_save_impl(&app.state::<AppState>(), id, state)
    })
    .await
}

#[tauri::command]
pub async fn image_editor_reset(app: AppHandle, id: i64) -> Result<ImageEditState, CommandError> {
    blocking(app, move |app| {
        image_editor_reset_impl(&app.state::<AppState>(), id)
    })
    .await
}

#[tauri::command]
pub async fn image_editor_preview(
    app: AppHandle,
    id: i64,
    state: ImageEditState,
) -> Result<String, CommandError> {
    blocking(app, move |app| {
        image_editor_preview_impl(&app.state::<AppState>(), id, state)
    })
    .await
}

/// Answers once the copy is written (a screenshot takes a second at most).
#[tauri::command]
pub async fn image_editor_export(
    app: AppHandle,
    id: i64,
    state: ImageEditState,
    replace: bool,
) -> Result<ImageExport, CommandError> {
    blocking(app, move |app| {
        image_editor_export_impl(app, id, state, replace)
    })
    .await
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::OnceLock;
    use std::time::Duration;

    use clipper_edit::{AudioMode, Format, ImageScale, Quality, builtin_presets};
    use tauri::http::StatusCode;

    use super::*;
    use crate::commands::testing::{Recorder, indexed, state_with_library, write_png};
    use crate::edit_protocol::edit_response;

    /// A buffer that tells whether it records, as the test says.
    pub(crate) struct FakeBuffer(pub AtomicBool);

    impl BufferWatch for FakeBuffer {
        fn buffer_running(&self) -> bool {
            self.0.load(Ordering::SeqCst)
        }
    }

    static NO_BUFFER: FakeBuffer = FakeBuffer(AtomicBool::new(false));

    /// A test clip made once by the `ffmpeg` of the `PATH` (libx264: for the
    /// test sources only): 320×180, 30 fps, 2 s, one keyframe per second,
    /// the tracks Mix (a tone), Jeu (another), Micro (silence) and « Jeu +
    /// Voix + Micro ».
    pub(crate) fn master() -> &'static Path {
        static MASTER: OnceLock<PathBuf> = OnceLock::new();
        MASTER.get_or_init(|| {
            let path = tempfile::Builder::new()
                .prefix("clipper-app-editor-")
                .tempdir()
                .unwrap()
                .keep()
                .join("master.mp4");
            let tone = |hz: u32| format!("aevalsrc=exprs=0.5*sin(2*PI*{hz}*t):sample_rate=48000");
            let silence = "anullsrc=sample_rate=48000:channel_layout=mono".to_string();
            let mut command = Command::new("ffmpeg");
            command.args(["-v", "error", "-y", "-f", "lavfi", "-t", "2", "-i"]);
            command.arg("testsrc2=size=320x180:rate=30");
            let sounds = [
                ("Mix", tone(440)),
                ("Jeu", tone(220)),
                ("Micro", silence),
                ("Jeu + Voix + Micro", tone(330)),
            ];
            for (_, sound) in &sounds {
                command.args(["-f", "lavfi", "-t", "2", "-i", sound]);
            }
            command.args(["-map", "0:v"]);
            for input in 1..=sounds.len() {
                command.args(["-map", &format!("{input}:a")]);
            }
            command.args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
            ]);
            command.args([
                "-bf",
                "0",
                "-g",
                "30",
                "-keyint_min",
                "30",
                "-sc_threshold",
                "0",
            ]);
            command.args(["-c:a", "aac", "-b:a", "96k"]);
            for (index, (title, _)) in sounds.iter().enumerate() {
                command.arg(format!("-metadata:s:a:{index}"));
                command.arg(format!("title={title}"));
            }
            let out = command
                .arg(&path)
                .output()
                .expect("failed to run ffmpeg (is it on PATH?)");
            assert!(
                out.status.success(),
                "ffmpeg could not write the test clip: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            path
        })
    }

    /// A library with the clips `names` (copies of [`master`]) and one
    /// screenshot, in the game folder `Jeu`: `(state, clips, screenshot)`.
    fn library(temp: &Path, names: &[&str]) -> (AppState, Vec<MediaItem>, MediaItem) {
        clipper_core::init().unwrap();
        let root = temp.join("lib");
        std::fs::create_dir_all(root.join("Jeu")).unwrap();
        for name in names {
            std::fs::copy(master(), root.join("Jeu").join(name)).unwrap();
        }
        write_png(&root.join("Jeu").join("shot.png"));
        let state = state_with_library(temp, &root);
        let (clips, shots): (Vec<_>, Vec<_>) = indexed(&state)
            .into_iter()
            .partition(|item| item.kind == MediaKind::Clip);
        assert_eq!(clips.len(), names.len());
        (state, clips, shots.into_iter().next().unwrap())
    }

    /// « Éditer » on the media `id` (refused for some: the load says why),
    /// then its load, as the window does.
    fn load(state: &AppState, id: i64) -> Result<EditorView, String> {
        let _ = editor_open_impl(state, id);
        editor_load_impl(state, id).map_err(|e| e.message)
    }

    fn session_dir(state: &AppState) -> PathBuf {
        lock(&state.editor).session.as_ref().unwrap().dir.clone()
    }

    /// The path of `url` (`http://edit.localhost/<token>/<file>`).
    fn path_of(url: &str) -> &str {
        url.strip_prefix("http://edit.localhost").unwrap()
    }

    #[test]
    fn a_clip_is_loaded_with_its_tracks_and_its_files() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let view = load(&state, clips[0].id).unwrap();

        assert_eq!(view.item, clips[0]);
        assert_eq!((view.width, view.height), (320, 180));
        assert_eq!(view.fps, (30, 1));
        assert_eq!(view.codec, Some(Codec::H264));
        assert!(
            (1_950..=2_100).contains(&view.duration_ms),
            "{}",
            view.duration_ms
        );
        assert_eq!(view.warning, None);
        assert_eq!(view.presets, presets_shown(builtin_presets()));
        let names: Vec<&str> = view.presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Original",
                "Vertical · crop",
                "Vertical · blurred background",
                "Original · Discord",
                "Vertical · crop · Discord",
                "Vertical · blurred background · Discord"
            ]
        );

        // The raw clip.
        let fresh = &view.state;
        assert_eq!((fresh.start_ms, fresh.end_ms), (0, view.duration_ms));
        assert_eq!(fresh.source.duration_ms, view.duration_ms);
        assert_eq!(fresh.source.bytes, clips[0].bytes);
        assert_eq!(fresh.source.mtime_ms, clips[0].mtime_ms);
        assert_eq!(fresh.audio.mode, AudioMode::Original);
        assert_eq!(fresh.format, Format::Original { crop: None });

        // Mix, Jeu, Micro: « Jeu + Voix + Micro » is never shown.
        let kinds: Vec<Track> = view.tracks.iter().map(|track| track.track).collect();
        assert_eq!(kinds, [Track::Mix, Track::Game, Track::Mic]);
        let dir = session_dir(&state);
        let token = dir.file_name().unwrap().to_str().unwrap().to_owned();
        assert_eq!(dir.parent().unwrap(), state.editor_dir);
        let urls: Vec<&str> = view.tracks.iter().map(|track| track.url.as_str()).collect();
        assert_eq!(
            urls,
            [1, 2, 3].map(|stream| format!("http://edit.localhost/{token}/track-{stream}.m4a"))
        );
        for track in &view.tracks {
            assert_eq!(track.waveform.len(), 1000);
            let served = edit_response(&state, path_of(&track.url), Some("bytes=0-"));
            assert_eq!(served.status(), StatusCode::PARTIAL_CONTENT);
            assert_eq!(served.headers()["content-type"], "audio/mp4");
            assert_eq!(&served.body()[4..8], b"ftyp", "an MP4");
        }
        let peak = |track: usize| *view.tracks[track].waveform.iter().max().unwrap();
        assert!((120..=135).contains(&peak(0)), "Mix: {}", peak(0));
        assert_eq!(peak(2), 0, "Micro is silent");
        // Nothing half written is left.
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(
            files,
            ["filmstrip.jpg", "track-1.m4a", "track-2.m4a", "track-3.m4a"]
        );

        assert_eq!(
            view.source_url,
            format!("http://edit.localhost/{token}/source")
        );
        let source = edit_response(&state, path_of(&view.source_url), Some("bytes=0-99"));
        assert_eq!(source.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            source.body(),
            &std::fs::read(&clips[0].path).unwrap()[..100]
        );
        let strip = edit_response(&state, path_of(&view.filmstrip_url), None);
        assert_eq!(strip.status(), StatusCode::OK);
        assert_eq!(strip.headers()["content-type"], "image/jpeg");
        assert_eq!(&strip.body()[..2], [0xFF, 0xD8], "a JPEG");
    }

    #[test]
    fn a_new_session_replaces_and_deletes_the_old_one() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4", "b.mp4"]);
        let first = load(&state, clips[0].id).unwrap();
        let first_dir = session_dir(&state);
        assert!(first_dir.is_dir());

        let second = load(&state, clips[1].id).unwrap();
        let second_dir = session_dir(&state);
        assert_ne!(first_dir, second_dir);
        assert!(!first_dir.exists(), "the folder of the first session");
        assert!(second_dir.is_dir());
        assert_eq!(second.item, clips[1]);
        let old = edit_response(&state, path_of(&first.source_url), None);
        assert_eq!(old.status(), StatusCode::NOT_FOUND);
        let new = edit_response(&state, path_of(&second.source_url), Some("bytes=0-9"));
        assert_eq!(new.status(), StatusCode::PARTIAL_CONTENT);
        // The commands of the first clip are refused; nothing was written
        // to the clips.
        assert_eq!(
            editor_reset_impl(&state, clips[0].id).unwrap_err(),
            not_open()
        );
        for clip in &clips {
            assert_eq!(
                std::fs::read(&clip.path).unwrap(),
                std::fs::read(master()).unwrap()
            );
        }

        // A load that fails leaves no session and no folder (999 was
        // indexed when « Éditer » was clicked, and is gone since).
        lock(&state.editor).pending = Some(999);
        let gone = editor_load_impl(&state, 999).unwrap_err();
        assert_eq!(gone.message, "This media is no longer in the library");
        assert_eq!(gone.code, None);
        assert!(lock(&state.editor).session.is_none());
        assert!(!second_dir.exists());
        let left = std::fs::read_dir(&state.editor_dir).unwrap().count();
        assert_eq!(left, 0);
    }

    /// « Éditer » on the screenshot `id`, then its load, as the window does.
    fn load_image(state: &AppState, id: i64) -> Result<ImageEditorView, CommandError> {
        let _ = editor_open_impl(state, id);
        image_editor_load_impl(state, id)
    }

    #[test]
    fn editor_open_accepts_a_screenshot_now() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, shot) = library(temp.path(), &["a.mp4"]);
        load(&state, clips[0].id).unwrap();
        let clip_dir = session_dir(&state);

        // « Éditer » takes it, the page is told to load it.
        editor_open_impl(&state, shot.id).unwrap();
        assert_eq!(editor_pending_impl(&state), Some(shot.id));
        // The clip editor sends it to the screenshot editor, by a code,
        // without closing anything.
        let error = editor_load_impl(&state, shot.id).unwrap_err();
        assert_eq!(error.code, Some(EDITOR_IMAGE));
        assert!(clip_dir.is_dir());

        let view = image_editor_load_impl(&state, shot.id).unwrap();
        assert!(!clip_dir.exists(), "the session of the clip is closed");
        assert_eq!((view.id, view.name.as_str()), (shot.id, "shot.png"));
        assert_eq!((view.width, view.height), (64, 36));
        assert_eq!(
            (view.game.as_str(), view.taken_at.as_str()),
            (shot.game.as_str(), shot.taken_at.as_str())
        );
        assert_eq!(view.warning, None);
        assert_eq!(view.looks, looks_list_impl(&state).looks);
        let stamp = ImageStamp {
            bytes: shot.bytes,
            mtime_ms: shot.mtime_ms,
            width: 64,
            height: 36,
        };
        assert_eq!(view.state, ImageEditState::new(stamp));
        // The whole screenshot, as a JPEG the page can draw on.
        let token = session_dir(&state)
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        assert_eq!(
            view.url,
            format!("http://edit.localhost/{token}/screenshot.jpg")
        );
        let served = edit_response(&state, path_of(&view.url), None);
        assert_eq!(served.status(), StatusCode::OK);
        assert_eq!(served.headers()["content-type"], "image/jpeg");
        assert_eq!(&served.body()[..2], [0xFF, 0xD8], "a JPEG");
        // Its source is the PNG itself.
        let source = edit_response(&state, &format!("/{token}/source"), None);
        assert_eq!(source.status(), StatusCode::OK);
        assert_eq!(source.headers()["content-type"], "image/png");

        // The commands of the clip editor refuse the screenshot, and the
        // other way round.
        assert_eq!(editor_reset_impl(&state, shot.id).unwrap_err(), not_open());
        assert_eq!(
            load_image(&state, clips[0].id).unwrap_err().message,
            "Only screenshots open in the screenshot editor"
        );
        assert_eq!(
            editor_open_impl(&state, 999).unwrap_err(),
            "This media is no longer in the library"
        );
        crate::i18n::set_language("fr");
        assert_eq!(
            editor_open_impl(&state, 999).unwrap_err(),
            "Ce média n'est plus dans la bibliothèque"
        );
        crate::i18n::set_language("en");
    }

    #[test]
    fn an_image_state_saved_reads_back() {
        let temp = tempfile::tempdir().unwrap();
        let (state, _, shot) = library(temp.path(), &[]);
        let view = load_image(&state, shot.id).unwrap();
        let mut edit = view.state.clone();
        edit.crop = Some(clipper_edit::Rect {
            x: 4,
            y: 2,
            w: 40,
            h: 30,
        });
        edit.blurs = vec![clipper_edit::Rect {
            x: 10,
            y: 10,
            w: 12,
            h: 8,
        }];
        edit.look = builtin_looks()[2].values;
        edit.look_name = Some("Cinema".into());
        edit.scale = ImageScale::Half;
        edit.output = ImageOutput::Webp;
        // The source the window sends is not trusted.
        let mut sent = edit.clone();
        sent.source.bytes = 1;
        image_editor_save_impl(&state, shot.id, sent).unwrap();
        assert_eq!(load_image(&state, shot.id).unwrap().state, edit);

        // Refused with the reason, nothing saved.
        let mut wrong = edit.clone();
        wrong.blurs = vec![wrong.blurs[0]; 17];
        let refused = image_editor_save_impl(&state, shot.id, wrong).unwrap_err();
        assert!(refused.message.contains("17 blur zones"), "{refused}");
        assert_eq!(load_image(&state, shot.id).unwrap().state, edit);

        // The exact preview: a JPEG of the copy, each one a new URL, the
        // older ones deleted.
        let first = image_editor_preview_impl(&state, shot.id, edit.clone()).unwrap();
        let second = image_editor_preview_impl(&state, shot.id, edit.clone()).unwrap();
        assert_ne!(first, second);
        assert!(second.ends_with("/preview-1.jpg"), "{second}");
        let served = edit_response(&state, path_of(&second), None);
        assert_eq!(served.status(), StatusCode::OK);
        let size = clipper_edit::image_output_size(&edit).unwrap();
        assert_eq!(size, (20, 15));
        assert_eq!(&served.body()[..2], [0xFF, 0xD8], "a JPEG");
        assert_eq!(
            edit_response(&state, path_of(&first), None).status(),
            StatusCode::NOT_FOUND
        );
        // Another screenshot's state: refused like a clip's.
        assert_eq!(
            image_editor_preview_impl(&state, 999, edit.clone())
                .unwrap_err()
                .message,
            "This screenshot isn't open in the Editor"
        );

        // « Reset all »: the raw screenshot, the saved settings cleared.
        let raw = image_editor_reset_impl(&state, shot.id).unwrap();
        assert_eq!(raw, view.state);
        assert_eq!(load_image(&state, shot.id).unwrap().state, view.state);

        // Saved again, then the screenshot changes size: the settings are
        // reset, and the user told.
        image_editor_save_impl(&state, shot.id, edit.clone()).unwrap();
        let bigger = clipper_core::screenshot::BgraImage {
            width: 80,
            height: 40,
            data: vec![90; 80 * 40 * 4],
        };
        std::fs::write(
            &shot.path,
            clipper_core::screenshot::encode_png(&bigger).unwrap(),
        )
        .unwrap();
        let again = load_image(&state, shot.id).unwrap();
        assert_eq!((again.width, again.height), (80, 40));
        assert_eq!(again.state.crop, None);
        assert_eq!(again.state.source.width, 80);
        assert_eq!(
            again.warning.as_deref(),
            Some("The saved settings no longer fit this screenshot: they were reset.")
        );
    }

    #[test]
    fn an_older_preview_finishing_last_keeps_the_newer_one() {
        let temp = tempfile::tempdir().unwrap();
        let (state, _, shot) = library(temp.path(), &[]);
        let view = load_image(&state, shot.id).unwrap();
        // Asked in this order, made in the other.
        let older = reserve_preview(&state, shot.id).unwrap();
        let newer = reserve_preview(&state, shot.id).unwrap();
        assert_eq!((older.n, newer.n), (0, 1));
        let newer_url = make_preview(&state, newer, view.state.clone()).unwrap();
        let older_url = make_preview(&state, older, view.state.clone()).unwrap();
        assert!(newer_url.ends_with("/preview-1.jpg"), "{newer_url}");
        assert_eq!(
            edit_response(&state, path_of(&newer_url), None).status(),
            StatusCode::OK,
            "the newer preview is still there"
        );
        // The next one cleans both.
        let next = image_editor_preview_impl(&state, shot.id, view.state.clone()).unwrap();
        assert!(next.ends_with("/preview-2.jpg"), "{next}");
        for gone in [&older_url, &newer_url] {
            assert_eq!(
                edit_response(&state, path_of(gone), None).status(),
                StatusCode::NOT_FOUND
            );
        }
        // A session closed meanwhile: refused, nothing written.
        let late = reserve_preview(&state, shot.id).unwrap();
        crate::editor::close_session(&state);
        assert_eq!(
            make_preview(&state, late, view.state).unwrap_err().message,
            "This screenshot isn't open in the Editor"
        );
    }

    #[test]
    fn an_image_export_is_indexed_when_png() {
        let temp = tempfile::tempdir().unwrap();
        let (state, _, shot) = library(temp.path(), &[]);
        let view = load_image(&state, shot.id).unwrap();
        let env = QuietEnv {
            state,
            events: Recorder::default(),
        };
        let mut edit = view.state.clone();
        edit.blurs = vec![clipper_edit::Rect {
            x: 0,
            y: 0,
            w: 20,
            h: 20,
        }];

        // A PNG: indexed, told to the library, answered as a media.
        let ImageExport::Indexed(copy) =
            image_editor_export_impl(&env, shot.id, edit.clone(), false).unwrap()
        else {
            panic!("a PNG copy is indexed");
        };
        assert_eq!(copy.name, "shot (edited).png");
        assert_eq!(copy.kind, MediaKind::Screenshot);
        assert_eq!(copy.path, shot.path.with_file_name("shot (edited).png"));
        assert!(
            crate::commands::testing::indexed(&env.state)
                .iter()
                .any(|item| item.id == copy.id)
        );
        assert_eq!(env.events.payloads(crate::state::LIBRARY_CHANGED).len(), 1);
        assert_eq!(
            serde_json::to_value(ImageExport::Indexed(copy.clone())).unwrap()["name"],
            "shot (edited).png"
        );

        // A JPEG: written beside it, its path answered, not indexed.
        edit.output = ImageOutput::Jpeg;
        let written = image_editor_export_impl(&env, shot.id, edit.clone(), false).unwrap();
        let path = shot.path.with_file_name("shot (edited).jpg");
        assert_eq!(
            written,
            ImageExport::Written(path.to_string_lossy().into_owned())
        );
        assert_eq!(
            serde_json::to_value(&written).unwrap(),
            serde_json::json!(path.to_string_lossy())
        );
        assert!(path.is_file());
        assert_eq!(env.events.payloads(crate::state::LIBRARY_CHANGED).len(), 1);

        // With overlays: the layer the window drew, exactly the size of the
        // copy (64×36 halved), else `overlay_size`.
        edit.output = ImageOutput::Png;
        edit.scale = ImageScale::Half;
        edit.overlays = vec![Overlay {
            content: OverlayContent::GameDate,
            x: 0.5,
            y: 0.9,
            width: 0.3,
            opacity: 1.0,
        }];
        let stale = |result: Result<ImageExport, CommandError>| {
            assert_eq!(result.unwrap_err().code, Some(OVERLAY_SIZE));
        };
        stale(image_editor_export_impl(&env, shot.id, edit.clone(), false));
        editor_overlay_put_impl(&env.state, &layer(64, 36)).unwrap();
        stale(image_editor_export_impl(&env, shot.id, edit.clone(), false));
        editor_overlay_put_impl(&env.state, &layer(32, 18)).unwrap();
        let ImageExport::Indexed(layered) =
            image_editor_export_impl(&env, shot.id, edit.clone(), false).unwrap()
        else {
            panic!("a PNG copy is indexed");
        };
        assert_eq!(layered.name, "shot (edited) (2).png");
        assert_eq!((layered.width, layered.height), (Some(32), Some(18)));

        // The screenshot changed since it was loaded: refused.
        std::fs::write(&shot.path, layer(64, 36)).unwrap();
        let changed = image_editor_export_impl(&env, shot.id, edit.clone(), false).unwrap_err();
        assert_eq!(
            changed.message,
            "The screenshot changed since it was opened: open it again"
        );
    }

    #[test]
    fn an_image_export_replaces_the_screenshot_when_asked() {
        let temp = tempfile::tempdir().unwrap();
        let (state, _, shot) = library(temp.path(), &[]);
        let view = load_image(&state, shot.id).unwrap();
        let env = QuietEnv {
            state,
            events: Recorder::default(),
        };
        let original = std::fs::read(&shot.path).unwrap();
        let bin = crate::commands::testing::bin_of(&env.state);
        let mut edit = view.state.clone();
        edit.scale = ImageScale::Half;

        // A JPEG never takes the place of a PNG.
        edit.output = ImageOutput::Jpeg;
        let copy = image_editor_export_impl(&env, shot.id, edit.clone(), true).unwrap();
        assert!(matches!(copy, ImageExport::Written(_)));
        assert!(!bin.exists());

        edit.output = ImageOutput::Png;
        image_editor_save_impl(&env.state, shot.id, edit.clone()).unwrap();
        let ImageExport::Indexed(item) =
            image_editor_export_impl(&env, shot.id, edit.clone(), true).unwrap()
        else {
            panic!("a PNG copy is indexed");
        };
        assert_eq!((item.id, &item.path), (shot.id, &shot.path));
        assert_eq!((item.width, item.height), (Some(32), Some(18)));
        assert_eq!(
            std::fs::read(bin.join(shot.path.file_name().unwrap())).unwrap(),
            original
        );
        assert!(!shot.path.with_file_name("shot (edited).png").exists());
        // Opened again: the new picture, nothing to apply twice.
        let again = load_image(&env.state, shot.id).unwrap();
        assert_eq!((again.width, again.height), (32, 18));
        assert_eq!(again.state.scale, ImageScale::Original);

        // Being shared: the copy stays beside it.
        env.state
            .with_library(|library| library.add_share(shot.id, "fireshare", "{}", true))
            .unwrap()
            .unwrap();
        let error = image_editor_export_impl(&env, shot.id, again.state, true).unwrap_err();
        assert_eq!(error.code, Some(NOT_REPLACED));
        assert!(shot.path.with_file_name("shot (edited).png").is_file());
    }

    #[test]
    fn a_file_that_is_not_a_clip_does_not_open() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        // Replaced since it was indexed.
        std::fs::write(&clips[0].path, b"not an mp4").unwrap();
        let error = load(&state, clips[0].id).unwrap_err();
        assert!(
            error.starts_with("The clip couldn't be opened: "),
            "{error}"
        );
        assert!(lock(&state.editor).session.is_none());
        assert_eq!(std::fs::read_dir(&state.editor_dir).unwrap().count(), 0);
    }

    #[test]
    fn saved_settings_come_back() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let view = load(&state, id).unwrap();
        let mut edit = view.state.clone();
        edit.start_ms = 200;
        edit.end_ms = 1_800;
        edit.splits_ms = vec![600, 900];
        edit.removed_ms = vec![600];
        edit.format = Format::VerticalCrop { center_x: 0.25 };
        edit.audio.mode = AudioMode::Separate;
        edit.audio.game.gain = 1.5;
        edit.audio.mic.muted = true;
        edit.quality = Quality::Precise;
        // The window names the built-in presets in its language; the edit
        // keeps the name `clipper_edit` gives them.
        edit.preset = Some("Vertical · crop".into());
        editor_save_impl(&state, id, edit.clone()).unwrap();
        let kept: EditState = serde_json::from_str(
            &state
                .with_library(|library| library.edit(id))
                .unwrap()
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            kept.preset.as_deref(),
            Some(
                clipper_edit::builtin_preset(clipper_edit::FormatKind::VerticalCrop)
                    .name
                    .as_str()
            )
        );

        let again = load(&state, id).unwrap();
        assert_eq!(again.state, edit);
        // In French, the same preset under its French name.
        crate::i18n::set_language("fr");
        let french = load(&state, id).unwrap();
        assert_eq!(french.state.preset.as_deref(), Some("Vertical · rognage"));
        assert_eq!(french.presets[2].name, "Vertical · fond flou");
        crate::i18n::set_language("en");
        assert_eq!(again.warning, None);

        // « Tout réinitialiser »: the raw clip, now and at the next load.
        let reset = editor_reset_impl(&state, id).unwrap();
        assert_eq!(reset, view.state);
        assert_eq!(load(&state, id).unwrap().state, view.state);

        assert_eq!(editor_save_impl(&state, 999, edit).unwrap_err(), not_open());
    }

    #[test]
    fn an_invalid_state_is_not_saved() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let view = load(&state, id).unwrap();
        let saved = || {
            state
                .with_library(|library| library.edit(id))
                .unwrap()
                .unwrap()
        };

        // Less than 100 ms kept.
        let mut short = view.state.clone();
        short.splits_ms = vec![50];
        short.removed_ms = vec![50];
        assert_eq!(
            editor_save_impl(&state, id, short.clone()).unwrap_err(),
            "At least 100 ms of the clip must be kept"
        );
        crate::i18n::set_language("fr");
        assert_eq!(
            editor_save_impl(&state, id, short).unwrap_err(),
            "Il faut garder au moins 100 ms du clip"
        );
        crate::i18n::set_language("en");
        assert_eq!(saved(), None);
        // Beyond the clip.
        let mut long = view.state.clone();
        long.end_ms += 1;
        let error = editor_save_impl(&state, id, long).unwrap_err();
        assert!(error.contains("do not fit a clip"), "{error}");
        assert_eq!(saved(), None);

        // What is saved is the state made consistent.
        let mut untidy = view.state.clone();
        untidy.splits_ms = vec![900, 600, 900, 5_000_000];
        untidy.audio.game.gain = 7.0;
        editor_save_impl(&state, id, untidy).unwrap();
        let tidy: EditState = serde_json::from_str(&saved().unwrap()).unwrap();
        assert_eq!(tidy.splits_ms, [600, 900]);
        assert_eq!(tidy.audio.game.gain, 2.0);
    }

    #[test]
    fn the_source_sent_by_the_window_is_not_trusted() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let view = load(&state, id).unwrap();
        // The window says the clip lasts a minute, and cuts past its end.
        let mut forged = view.state.clone();
        forged.source.duration_ms = 60_000;
        forged.source.bytes += 1;
        forged.end_ms = 30_000;
        let error = editor_save_impl(&state, id, forged.clone()).unwrap_err();
        assert!(error.contains("do not fit a clip"), "{error}");
        assert!(editor_plan_impl(&state, id, &forged, "Original").is_err());

        // Within the clip: saved with the source of the session.
        forged.end_ms = 1_500;
        editor_save_impl(&state, id, forged.clone()).unwrap();
        let saved: EditState = serde_json::from_str(
            &state
                .with_library(|library| library.edit(id))
                .unwrap()
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(saved.source, view.state.source);
        assert_eq!(saved.end_ms, 1_500);
        editor_plan_impl(&state, id, &forged, "Original").unwrap();
    }

    #[test]
    fn settings_that_no_longer_fit_the_clip_are_brought_back_or_reset() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let view = load(&state, id).unwrap();
        let save_raw = |edit: &EditState| {
            let json = serde_json::to_string(edit).unwrap();
            state
                .with_library(|library| library.set_edit(id, Some(&json)))
                .unwrap()
                .unwrap();
        };

        // Made on a longer version of the file: brought back, and said.
        let mut longer = view.state.clone();
        longer.source.duration_ms = 60_000;
        longer.end_ms = 60_000;
        longer.splits_ms = vec![1_000, 30_000];
        longer.removed_ms = vec![30_000];
        save_raw(&longer);
        let fitted = load(&state, id).unwrap();
        assert_eq!(fitted.state.end_ms, view.duration_ms);
        assert_eq!(fitted.state.splits_ms, [1_000]);
        assert_eq!(fitted.state.removed_ms, [0u64; 0]);
        assert_eq!(fitted.state.source, view.state.source);
        assert_eq!(
            fitted.warning.as_deref(),
            Some("The clip changed since the last edit: the cuts past its end were brought back.")
        );

        // What `fit` leaves keeps less than 100 ms: the raw clip.
        let mut nothing = view.state.clone();
        nothing.source.duration_ms = 60_000;
        nothing.end_ms = 60_000;
        nothing.splits_ms = vec![50];
        nothing.removed_ms = vec![50];
        save_raw(&nothing);
        let reset = load(&state, id).unwrap();
        assert_eq!(reset.state, view.state);
        assert_eq!(
            reset.warning.as_deref(),
            Some("The saved settings no longer fit this clip: they were reset.")
        );

        // Not the JSON of an edit.
        state
            .with_library(|library| library.set_edit(id, Some("{\"version\": 99}")))
            .unwrap()
            .unwrap();
        let unreadable = load(&state, id).unwrap();
        assert_eq!(unreadable.state, view.state);
        assert_eq!(
            unreadable.warning.as_deref(),
            Some("The saved settings no longer fit this clip: they were reset.")
        );
    }

    #[test]
    fn the_plan_of_an_export_is_that_of_the_core() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let view = load(&state, id).unwrap();

        let mut edit = view.state.clone();
        edit.start_ms = 1_500;
        let plan = editor_plan_impl(&state, id, &edit, "Original").unwrap();
        assert_eq!(plan.quality, Quality::Fast);
        assert_eq!(plan.file_stem, "a (edited)");
        // Back to the keyframe of the second 1.
        assert_eq!(plan.segments_us[0].0, 1_000_000);
        assert_eq!(plan.start_extra_ms, 500);
        let titles: Vec<&str> = plan
            .audio
            .iter()
            .map(|track| track.title.as_str())
            .collect();
        assert_eq!(titles, ["Mix", "Game", "Mic"]);
        // A new copy takes the word of the language in use.
        crate::i18n::set_language("fr");
        let french_copy = editor_plan_impl(&state, id, &edit, "Original").unwrap();
        assert_eq!(french_copy.file_stem, "a (édité)");
        crate::i18n::set_language("en");

        edit.format = Format::VerticalBlur;
        let vertical =
            editor_plan_impl(&state, id, &edit, "Vertical · blurred background").unwrap();
        assert_eq!((vertical.width, vertical.height), (1080, 1920));
        assert_eq!(vertical.file_stem, "a (vertical)");
        // Under its name in another language (a window not yet switched).
        let french = editor_plan_impl(&state, id, &edit, "Vertical · fond flou").unwrap();
        assert_eq!(french, vertical);

        assert_eq!(
            editor_plan_impl(&state, id, &edit, "Unknown").unwrap_err(),
            "Unknown preset: Unknown"
        );
        // A preset of another format.
        let wrong = editor_plan_impl(&state, id, &edit, "Original").unwrap_err();
        assert!(wrong.contains("Original"), "{wrong}");
        assert_eq!(
            editor_plan_impl(&state, id + 100, &edit, "Original").unwrap_err(),
            not_open()
        );
    }

    #[test]
    fn a_user_preset_cannot_take_the_name_of_a_built_in_one_in_any_language() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let file = |name: &str| {
            format!("name = \"{name}\"\nformat = \"vertical_crop\"\nwidth = 720\nheight = 1280\n")
        };
        // Written by hand: left out, the built-in preset alone is offered.
        let dir = state.paths.dir.join("presets");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("crop.toml"), file("Vertical · crop")).unwrap();
        std::fs::write(dir.join("blur.toml"), file("vertical · FOND FLOU")).unwrap();
        let view = load(&state, clips[0].id).unwrap();
        let names: Vec<&str> = view.presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Original",
                "Vertical · crop",
                "Vertical · blurred background",
                "Original · Discord",
                "Vertical · crop · Discord",
                "Vertical · blurred background · Discord"
            ]
        );

        // Imported: refused, not copied.
        let picked = temp.path().join("picked.toml");
        std::fs::write(&picked, file("VERTICAL · CROP")).unwrap();
        assert_eq!(
            editor_import_preset_impl(&state, Some(&picked)).unwrap_err(),
            "The preset wasn't imported: the name “VERTICAL · CROP” is already taken"
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        crate::i18n::set_language("fr");
        std::fs::write(&picked, file("Vertical · blurred background")).unwrap();
        assert_eq!(
            editor_import_preset_impl(&state, Some(&picked)).unwrap_err(),
            "Le préréglage n'a pas été importé : le nom « Vertical · blurred background » est déjà pris"
        );
        crate::i18n::set_language("en");

        // A name of another language, any case, is the built-in preset.
        let blur = clipper_edit::builtin_preset(FormatKind::VerticalBlur).name;
        assert_eq!(preset_known("Vertical · fond flou"), blur);
        assert_eq!(preset_known("vertical · BLURRED background"), blur);
        assert_eq!(preset_known("TikTok"), "TikTok");
    }

    const TIKTOK: &str = "name = \"TikTok 60 s\"\nformat = \"vertical_crop\"\nwidth = 720\nheight = 1280\nmax_duration_s = 1\n";

    /// The built-in presets for Discord take the limit of the settings, and
    /// a plan made with one stays under it.
    #[test]
    fn the_presets_for_discord_follow_the_limit_of_the_settings() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let limits = |view: &[Preset]| -> Vec<Option<u32>> {
            view.iter().map(|preset| preset.max_size_mb).collect()
        };
        let view = load(&state, id).unwrap();
        let free = Some(clipper_core::config::DISCORD_FREE_LIMIT_MIB);
        assert_eq!(limits(&view.presets), [None, None, None, free, free, free]);

        lock(&state.config)
            .as_mut()
            .unwrap()
            .share
            .discord_limit_mib = 1;
        let presets = editor_import_preset_impl(&state, None).unwrap();
        assert_eq!(
            limits(&presets),
            [None, None, None, Some(1), Some(1), Some(1)]
        );
        // Under its name in the language in use, as the window sends it.
        let plan = editor_plan_impl(&state, id, &view.state, "Original · Discord").unwrap();
        assert!(!plan.fast_allowed);
        assert_eq!(plan.codec, Codec::H264);
        assert_eq!(plan.audio.len(), 1);
        let bits = (plan.video_bitrate_bps + plan.audio[0].bitrate_bps) * plan.duration_ms / 1000;
        assert!(bits <= 8 * 1024 * 1024, "{bits} bits");
        assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
    }

    #[test]
    fn the_user_presets_are_imported_without_overwriting_and_used() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let picked = temp.path().join("picked");
        std::fs::create_dir_all(&picked).unwrap();
        std::fs::write(picked.join("tiktok.toml"), TIKTOK).unwrap();
        let dir = state.paths.dir.join("presets");
        // A file of that name already there (another preset): kept.
        std::fs::create_dir_all(&dir).unwrap();
        let other = "name = \"Archive\"\nformat = \"original\"\n";
        std::fs::write(dir.join("tiktok.toml"), other).unwrap();

        // The picker cancelled: the presets as they are.
        let names = |presets: Vec<Preset>| -> Vec<String> {
            presets.into_iter().map(|preset| preset.name).collect()
        };
        assert_eq!(
            names(editor_import_preset_impl(&state, None).unwrap()),
            [
                "Original",
                "Vertical · crop",
                "Vertical · blurred background",
                "Original · Discord",
                "Vertical · crop · Discord",
                "Vertical · blurred background · Discord",
                "Archive"
            ]
        );
        let imported =
            editor_import_preset_impl(&state, Some(&picked.join("tiktok.toml"))).unwrap();
        assert_eq!(
            names(imported),
            [
                "Original",
                "Vertical · crop",
                "Vertical · blurred background",
                "Original · Discord",
                "Vertical · crop · Discord",
                "Vertical · blurred background · Discord",
                "Archive",
                "TikTok 60 s"
            ]
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("tiktok.toml")).unwrap(),
            other
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("tiktok (2).toml")).unwrap(),
            TIKTOK
        );
        // Twice: its name is taken.
        assert_eq!(
            editor_import_preset_impl(&state, Some(&picked.join("tiktok.toml"))).unwrap_err(),
            "The preset wasn't imported: the name “TikTok 60 s” is already taken"
        );

        // The editor offers them, and the plan uses them.
        let view = load(&state, id).unwrap();
        assert_eq!(view.presets.len(), builtin_presets().len() + 2);
        let mut edit = view.state.clone();
        edit.format = Format::VerticalCrop { center_x: 0.5 };
        let plan = editor_plan_impl(&state, id, &edit, "TikTok 60 s").unwrap();
        assert_eq!((plan.width, plan.height), (720, 1280));
        assert_eq!(
            PlanView::of(plan.clone()).warnings,
            ["Longer than 1 s: the platform may refuse the copy."]
        );
        crate::i18n::set_language("fr");
        assert_eq!(
            PlanView::of(plan).warnings,
            ["Plus long que 1 s : la plateforme refusera peut-être la copie."]
        );
        crate::i18n::set_language("en");
        // An invalid file: why, in the language in use.
        std::fs::write(
            picked.join("bad.toml"),
            "name = \"B\"\nformat = \"carré\"\n",
        )
        .unwrap();
        assert_eq!(
            editor_import_preset_impl(&state, Some(&picked.join("bad.toml"))).unwrap_err(),
            "The preset wasn't imported: format = \"carré\": choose original, vertical_crop or vertical_blur"
        );
    }

    #[test]
    fn a_rejected_preset_is_logged_once() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("bad.toml");
        assert!(note_rejected_preset(&path, "format = \"carré\""));
        assert!(!note_rejected_preset(&path, "format = \"carré\""));
        // Another reason, or another file: said.
        assert!(note_rejected_preset(&path, "file too large"));
        assert!(note_rejected_preset(
            &temp.path().join("other.toml"),
            "format = \"carré\""
        ));
    }

    /// A `make_proxy` that sends some progress and writes `out`.
    fn quick_proxy(
        _source: &Path,
        _info: &SourceInfo,
        out: &Path,
        _cancel: &AtomicBool,
        progress: &mut dyn FnMut(f32),
    ) -> Result<(), EditError> {
        for step in [0.0, 0.001, 0.002, 0.5, 0.504, 1.0] {
            progress(step);
        }
        std::fs::write(out, b"proxy")?;
        Ok(())
    }

    #[test]
    fn the_proxy_is_made_once_per_session() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let events = Recorder::default();
        assert_eq!(
            editor_proxy_impl(&state, &events, &NO_BUFFER, id, &quick_proxy).unwrap_err(),
            not_open()
        );
        load(&state, id).unwrap();
        let token = session_dir(&state)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();

        let url = editor_proxy_impl(&state, &events, &NO_BUFFER, id, &quick_proxy).unwrap();
        assert_eq!(url, format!("http://edit.localhost/{token}/proxy.mp4"));
        // Small steps are not sent.
        assert_eq!(
            events.payloads(EDITOR_PROXY_PROGRESS),
            [0.0, 0.5, 1.0].map(|progress| serde_json::json!({ "progress": progress }))
        );
        let served = edit_response(&state, path_of(&url), None);
        assert_eq!(served.status(), StatusCode::OK);
        assert_eq!(served.headers()["content-type"], "video/mp4");
        assert_eq!(served.body(), b"proxy");

        // Asked again: the same file, nothing made.
        let never: MakeProxy<'_> = &|_, _, _, _, _| panic!("made twice");
        assert_eq!(
            editor_proxy_impl(&state, &events, &NO_BUFFER, id, never).unwrap(),
            url
        );
        assert_eq!(events.payloads(EDITOR_PROXY_PROGRESS).len(), 3);

        // A proxy that fails says why, in French then in English.
        load(&state, id).unwrap();
        let failing: MakeProxy<'_> =
            &|_, _, _, _, _| Err(EditError::Ffmpeg("no h264_amf encoder".into()));
        assert_eq!(
            editor_proxy_impl(&state, &events, &NO_BUFFER, id, failing).unwrap_err(),
            "The preview copy failed: FFmpeg error: no h264_amf encoder"
        );
    }

    #[test]
    fn a_proxy_waits_for_the_buffer_when_amf_is_not_shared() {
        let temp = tempfile::tempdir().unwrap();
        let (mut state, clips, _) = library(temp.path(), &["a.mp4"]);
        state.exports = crate::exports::ExportJobs::new(false, Duration::from_millis(5));
        let id = clips[0].id;
        load(&state, id).unwrap();
        let buffer = FakeBuffer(AtomicBool::new(true));
        let made = AtomicBool::new(false);
        let watch = |_: &Path,
                     _: &SourceInfo,
                     out: &Path,
                     _: &AtomicBool,
                     _: &mut dyn FnMut(f32)|
         -> Result<(), EditError> {
            made.store(true, Ordering::SeqCst);
            std::fs::write(out, b"proxy")?;
            Ok(())
        };
        std::thread::scope(|scope| {
            let proxy = scope
                .spawn(|| editor_proxy_impl(&state, &Recorder::default(), &buffer, id, &watch));
            std::thread::sleep(Duration::from_millis(60));
            assert!(!made.load(Ordering::SeqCst), "not while the buffer runs");
            buffer.0.store(false, Ordering::SeqCst);
            assert!(proxy.join().unwrap().is_ok());
        });
        assert!(made.load(Ordering::SeqCst));

        // The editor closes while it waits: cancelled, nothing made.
        load(&state, id).unwrap();
        buffer.0.store(true, Ordering::SeqCst);
        made.store(false, Ordering::SeqCst);
        std::thread::scope(|scope| {
            let proxy = scope
                .spawn(|| editor_proxy_impl(&state, &Recorder::default(), &buffer, id, &watch));
            std::thread::sleep(Duration::from_millis(30));
            editor::window_closed(&state);
            assert_eq!(proxy.join().unwrap().unwrap_err(), proxy_cancelled());
        });
        assert!(!made.load(Ordering::SeqCst));
    }

    #[test]
    fn closing_the_window_cancels_the_proxy() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        editor_open_impl(&state, id).unwrap();
        editor_load_impl(&state, id).unwrap();
        let dir = session_dir(&state);
        let cancel = lock(&state.editor)
            .session
            .as_ref()
            .unwrap()
            .proxy_cancel
            .clone();

        let (started, wait_started) = mpsc::channel();
        let started = std::sync::Mutex::new(started);
        // A `make_proxy` that encodes until it is cancelled, its `.part`
        // file open meanwhile.
        let endless = move |_: &Path,
                            _: &SourceInfo,
                            out: &Path,
                            cancel: &AtomicBool,
                            progress: &mut dyn FnMut(f32)|
              -> Result<(), EditError> {
            let part = out.with_extension("mp4.part");
            let file = std::fs::File::create(&part)?;
            progress(0.0);
            lock(&started).send(()).unwrap();
            while !cancel.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            drop(file);
            std::fs::remove_file(&part)?;
            Err(EditError::Cancelled)
        };
        std::thread::scope(|scope| {
            let proxy = scope.spawn(|| {
                let events = Recorder::default();
                editor_proxy_impl(&state, &events, &NO_BUFFER, id, &endless)
            });
            wait_started.recv().unwrap();
            assert!(!cancel.load(Ordering::SeqCst));

            // The window is destroyed.
            editor::window_closed(&state);
            assert!(cancel.load(Ordering::SeqCst));
            assert_eq!(proxy.join().unwrap().unwrap_err(), proxy_cancelled());
        });
        assert!(!dir.exists(), "the folder of the session");
        assert!(lock(&state.editor).session.is_none());
        assert_eq!(editor_pending_impl(&state), None);
        let events = Recorder::default();
        assert_eq!(
            editor_proxy_impl(&state, &events, &NO_BUFFER, id, &quick_proxy).unwrap_err(),
            not_open()
        );
    }

    #[test]
    fn a_load_overtaken_by_another_clip_gives_way() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4", "b.mp4"]);
        // « Éditer » on b while a was about to load.
        editor_open_impl(&state, clips[1].id).unwrap();
        let overtaken = editor_load_impl(&state, clips[0].id).unwrap_err();
        assert_eq!(overtaken.code, Some(EDITOR_OVERTAKEN));
        assert_eq!(overtaken.message, "Another clip was opened in the Editor");
        assert!(lock(&state.editor).session.is_none());
        assert!(
            !state.editor_dir.exists() || state.editor_dir.read_dir().unwrap().count() == 0,
            "nothing made for a"
        );
        let view = editor_load_impl(&state, clips[1].id).unwrap();
        assert_eq!(view.item, clips[1]);
        let dir = session_dir(&state);

        // A load of a, late, once b is shown: b stays.
        assert_eq!(
            editor_load_impl(&state, clips[0].id).unwrap_err(),
            overtaken_error()
        );
        assert_eq!(session_dir(&state), dir);
        assert!(dir.is_dir());
        let source = edit_response(&state, path_of(&view.source_url), Some("bytes=0-9"));
        assert_eq!(source.status(), StatusCode::PARTIAL_CONTENT);
    }

    #[test]
    fn an_editor_opened_again_keeps_its_clip_when_the_old_window_is_gone() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4", "b.mp4"]);
        editor_open_impl(&state, clips[0].id).unwrap();
        editor_load_impl(&state, clips[0].id).unwrap();
        let dir = session_dir(&state);

        // The window is destroyed; « Éditer » (on the same clip, or on
        // another) opens a new one before the closing thread runs.
        for again in [clips[0].id, clips[1].id] {
            let destroyed = editor::generation(&state);
            editor_open_impl(&state, again).unwrap();
            editor::window_closed_since(&state, destroyed);
            assert_eq!(editor_pending_impl(&state), Some(again));
            assert_eq!(session_dir(&state), dir, "left to the next load");
        }

        // Nothing happened since: the session closes.
        let destroyed = editor::generation(&state);
        editor::window_closed_since(&state, destroyed);
        assert_eq!(editor_pending_impl(&state), None);
        assert!(lock(&state.editor).session.is_none());
        assert!(!dir.exists());
    }

    #[test]
    fn leaving_the_editor_closes_its_session_unless_another_clip_was_asked() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4", "b.mp4"]);
        let (a, b) = (clips[0].id, clips[1].id);
        editor_open_impl(&state, a).unwrap();
        editor_load_impl(&state, a).unwrap();
        let dir = session_dir(&state);

        // « Éditer » on b reached the core before the page left a: b stays.
        editor_open_impl(&state, b).unwrap();
        editor_leave_impl(&state, Some(a));
        assert_eq!(editor_pending_impl(&state), Some(b));
        assert_eq!(session_dir(&state), dir, "left to the load of b");

        // The page leaves b: the session closes, nothing is pending.
        editor_leave_impl(&state, Some(b));
        assert_eq!(editor_pending_impl(&state), None);
        assert!(lock(&state.editor).session.is_none());
        assert!(!dir.exists());

        // A load ending once the page left is not installed.
        editor_open_impl(&state, a).unwrap();
        editor_leave_impl(&state, Some(a));
        assert_eq!(
            editor_load_impl(&state, a).unwrap_err(),
            CommandError::from(editor_closed())
        );
        // An empty editor left: nothing to do.
        editor_leave_impl(&state, None);
        assert_eq!(editor_pending_impl(&state), None);
    }

    #[test]
    fn a_window_closed_while_its_clip_loads_leaves_no_session() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4", "b.mp4"]);
        let id = clips[0].id;
        load(&state, clips[1].id).unwrap();
        let old = session_dir(&state);
        editor_open_impl(&state, id).unwrap();

        // The page asks for the clip; the window is destroyed meanwhile:
        // its closing thread runs (generation read at `Destroyed`) while
        // the clip is being loaded, which then ends.
        let destroyed = editor::generation(&state);
        let loaded = std::thread::scope(|scope| {
            let loading = scope.spawn(|| editor_load_impl(&state, id));
            editor::window_closed_since(&state, destroyed);
            loading.join().unwrap()
        });
        // Whichever ran first, nothing stays open.
        if let Err(why) = &loaded {
            assert_eq!(why.message, editor_closed());
        }
        // A load that won the race was closed by the closing thread (same
        // generation); one that lost was not installed.
        assert_eq!(editor_pending_impl(&state), None);
        assert!(lock(&state.editor).session.is_none());
        assert!(!old.exists());
        assert!(
            !state.editor_dir.exists() || state.editor_dir.read_dir().unwrap().count() == 0,
            "every folder deleted"
        );

        // The same, in a fixed order: the load ends first, then the thread
        // of the window destroyed during it runs.
        editor_open_impl(&state, id).unwrap();
        let destroyed = editor::generation(&state);
        editor_load_impl(&state, id).unwrap();
        let dir = session_dir(&state);
        editor::window_closed_since(&state, destroyed);
        assert!(lock(&state.editor).session.is_none());
        assert!(!dir.exists());

        // A load that ends once the window is gone is not installed.
        assert_eq!(
            editor_load_impl(&state, id).unwrap_err().message,
            editor_closed()
        );
        assert!(lock(&state.editor).session.is_none());
        assert_eq!(state.editor_dir.read_dir().unwrap().count(), 0);
    }

    #[test]
    fn only_the_clip_loaded_has_its_settings_saved() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, shot) = library(temp.path(), &["a.mp4", "b.mp4"]);
        let view = load(&state, clips[0].id).unwrap();
        let saved = |id: i64| {
            state
                .with_library(|library| library.edit(id))
                .unwrap()
                .unwrap()
        };
        for id in [clips[1].id, shot.id, 999] {
            assert_eq!(
                editor_save_impl(&state, id, view.state.clone()).unwrap_err(),
                not_open(),
                "{id}"
            );
            if id != 999 {
                assert_eq!(saved(id), None);
            }
        }
        editor_save_impl(&state, clips[0].id, view.state.clone()).unwrap();
        assert!(saved(clips[0].id).is_some());
    }

    #[test]
    fn the_events_of_the_editor_have_these_json_names() {
        assert_eq!(
            serde_json::to_value(EditorLoad { id: 42 }).unwrap(),
            serde_json::json!({ "id": 42 })
        );
        assert_eq!(
            serde_json::to_value(ProxyProgress { progress: 0.5 }).unwrap(),
            serde_json::json!({ "progress": 0.5 })
        );
        assert_eq!(EDITOR_LOAD, "editor-load");
        assert_eq!(EDITOR_PROXY_PROGRESS, "editor-proxy-progress");
    }

    #[test]
    fn the_free_name_follows_the_extension() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("x.gif"), b"gif").unwrap();
        assert_eq!(free_stem(dir, "x", "gif"), "x (2)");
        assert_eq!(free_stem(dir, "x", "mp4"), "x");
        // A copy being written takes its name too.
        std::fs::write(dir.join("x.mkv.part"), b"mkv").unwrap();
        assert_eq!(free_stem(dir, "x", "mkv"), "x (2)");
        assert_eq!(free_stem(dir, "x", "webm"), "x");
        std::fs::write(dir.join("x (2).gif"), b"gif").unwrap();
        assert_eq!(free_stem(dir, "x", "gif"), "x (3)");
    }

    /// The app as an export of these tests sees it: no buffer, no toast.
    struct QuietEnv {
        state: AppState,
        events: Recorder<'static>,
    }

    impl ExportEnv for QuietEnv {
        fn app_state(&self) -> &AppState {
            &self.state
        }

        fn events(&self) -> &dyn Events {
            &self.events
        }

        fn toast(&self, _: crate::status::Toast) {}

        fn buffer(&self) -> &dyn BufferWatch {
            &NO_BUFFER
        }

        fn recycle(
            &self,
            paths: &[PathBuf],
        ) -> Result<clipper_library::RecycleReport, LibraryError> {
            crate::commands::testing::fake_recycle(&self.state, paths)
        }
    }

    /// A state with an empty library, for the commands that need no clip.
    fn bare_state(temp: &Path) -> AppState {
        clipper_core::init().unwrap();
        let root = temp.join("lib");
        std::fs::create_dir_all(&root).unwrap();
        state_with_library(temp, &root)
    }

    #[test]
    fn looks_list_has_the_builtins_translated_then_user_looks() {
        let temp = tempfile::tempdir().unwrap();
        let state = bare_state(temp.path());
        // No folder yet: the built-in looks alone.
        assert_eq!(looks_list_impl(&state).looks.len(), 6);
        let dir = state.paths.dir.join("looks");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("moody.toml"), "name = \"Moody\"\ncontrast = 0.3\n").unwrap();
        // Named as a built-in look in French: left out.
        std::fs::write(dir.join("froid.toml"), "name = \"Froid\"\n").unwrap();
        std::fs::write(dir.join("nb.toml"), "name = \"NOIR ET BLANC\"\n").unwrap();
        // Not a look: left out.
        std::fs::write(dir.join("bad.toml"), "name = \"Bad\"\ngrain = 3\n").unwrap();

        let view = looks_list_impl(&state);
        let shown: Vec<(&str, &str, bool)> = view
            .looks
            .iter()
            .map(|look| (look.name.as_str(), look.label.as_str(), look.builtin))
            .collect();
        assert_eq!(
            shown,
            [
                ("Neutral", "Neutral", true),
                ("Vivid", "Vivid", true),
                ("Cinema", "Cinema", true),
                ("Cold", "Cold", true),
                ("Warm", "Warm", true),
                ("Black and white", "Black and white", true),
                ("Moody", "Moody", false),
            ]
        );
        assert_eq!(view.looks[1].values, builtin_looks()[1].values);
        assert_eq!(view.looks[6].values.contrast, 0.3);
        // The files left out, each with its own name and the reason.
        let left_out: Vec<(&str, &str)> = view
            .left_out
            .iter()
            .map(|file| (file.file.as_str(), file.reason.as_str()))
            .collect();
        assert_eq!(
            left_out,
            [
                ("bad.toml", "grain: between 0 and 1"),
                ("froid.toml", "the name “Froid” is that of a built-in look"),
                (
                    "nb.toml",
                    "the name “NOIR ET BLANC” is that of a built-in look"
                ),
            ]
        );

        // In French: the labels change, the names stay those of the edits.
        crate::i18n::set_language("fr");
        let french = looks_list_impl(&state);
        let labels: Vec<&str> = french.looks.iter().map(|l| l.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Neutre",
                "Vif",
                "Cinéma",
                "Froid",
                "Chaud",
                "Noir et blanc",
                "Moody"
            ]
        );
        assert_eq!(french.looks[2].name, "Cinema");
        crate::i18n::set_language("en");

        assert_eq!(
            serde_json::to_value(&view.looks[6]).unwrap()["label"],
            "Moody"
        );
    }

    #[test]
    fn a_look_named_like_a_builtin_in_french_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let state = bare_state(temp.path());
        let dir = state.paths.dir.join("looks");
        let values = LookValues {
            contrast: 0.2,
            ..LookValues::default()
        };
        let files = || std::fs::read_dir(&dir).map_or(0, |entries| entries.count());

        assert_eq!(
            look_save_impl(&state, "Noir et blanc", values)
                .unwrap_err()
                .message,
            "The look wasn't saved: the name “Noir et blanc” is that of a built-in look"
        );
        assert_eq!(
            look_save_impl(&state, "  cinéma ", values)
                .unwrap_err()
                .message,
            "The look wasn't saved: the name “cinéma” is that of a built-in look"
        );
        assert_eq!(
            look_save_impl(&state, "VIVID", values).unwrap_err().message,
            "The look wasn't saved: the name “VIVID” is that of a built-in look"
        );
        let picked = temp.path().join("picked.toml");
        std::fs::write(&picked, "name = \"Chaud\"\nvibrance = 0.5\n").unwrap();
        assert_eq!(
            look_import_impl(&state, Some(&picked)).unwrap_err().message,
            "The look wasn't imported: the name “Chaud” is that of a built-in look"
        );
        assert_eq!(
            look_delete_impl(&state, "Neutre").unwrap_err().message,
            "The look wasn't deleted: the name “Neutre” is that of a built-in look"
        );
        crate::i18n::set_language("fr");
        assert_eq!(
            look_save_impl(&state, "Warm", values).unwrap_err().message,
            "Le look n'a pas été enregistré : le nom « Warm » est celui d'un look intégré"
        );
        crate::i18n::set_language("en");
        assert_eq!(files(), 0, "nothing written");

        // A free name is saved, listed, and taken from then on.
        let saved = look_save_impl(&state, "Moody", values).unwrap();
        assert_eq!(
            saved,
            LookView {
                name: "Moody".into(),
                label: "Moody".into(),
                builtin: false,
                values,
            }
        );
        assert_eq!(looks_list_impl(&state).looks.last(), Some(&saved));
        assert_eq!(
            look_save_impl(&state, "moody", values).unwrap_err().message,
            "The look wasn't saved: the name “moody” is already taken"
        );
        let wild = LookValues {
            grain: 2.0,
            ..values
        };
        assert_eq!(
            look_save_impl(&state, "Wild", wild).unwrap_err().message,
            "The look wasn't saved: grain: between 0 and 1"
        );
        assert_eq!(
            look_save_impl(&state, " ", values).unwrap_err().message,
            "The look wasn't saved: the name is empty"
        );

        // Imported under another name: copied and answered.
        std::fs::write(&picked, "name = \"Night\"\nexposure = -0.5\n").unwrap();
        let night = look_import_impl(&state, Some(&picked)).unwrap().unwrap();
        assert_eq!((night.name.as_str(), night.builtin), ("Night", false));
        assert_eq!(night.values.exposure, -0.5);
        assert_eq!(files(), 2);
        // The picker cancelled.
        assert_eq!(look_import_impl(&state, None).unwrap(), None);
        assert_eq!(
            look_delete_impl(&state, "Nothing").unwrap_err().message,
            "The look wasn't deleted: no look is named “Nothing”"
        );
    }

    #[test]
    fn only_a_file_of_the_looks_folder_is_deleted_by_its_file_name() {
        let temp = tempfile::tempdir().unwrap();
        let state = bare_state(temp.path());
        let dir = state.paths.dir.join("looks");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bad.toml"), "not a look").unwrap();
        std::fs::write(state.paths.dir.join("config.toml"), "").unwrap();
        for file in ["../config.toml", "..\\config.toml", "none.toml", ""] {
            assert_eq!(
                look_file_delete_impl(&state, file).unwrap_err().message,
                format!("The file wasn't deleted: the looks folder has no file “{file}”"),
            );
        }
        assert!(dir.join("bad.toml").is_file());
        assert!(state.paths.dir.join("config.toml").is_file());
    }

    #[test]
    fn an_overlay_image_name_with_a_path_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let state = bare_state(temp.path());
        let dir = state.paths.dir.join("overlays");
        write_png(&dir.join("logo.png"));
        write_png(&state.paths.dir.join("secret.png"));
        for bad in [
            "",
            "..",
            "../secret.png",
            "..\\secret.png",
            "a/logo.png",
            "C:secret.png",
            "logo.png:stream",
            "x\\..\\logo.png",
        ] {
            assert_eq!(
                overlay_image_read_impl(&state, bad).unwrap_err(),
                CommandError {
                    code: None,
                    message: format!("“{bad}” isn't the name of an overlay image"),
                },
                "{bad}"
            );
        }
        let logo = std::fs::read(dir.join("logo.png")).unwrap();
        assert_eq!(
            overlay_image_read_impl(&state, "logo.png").unwrap(),
            format!("data:image/png;base64,{}", base64(&logo))
        );
        let missing = overlay_image_read_impl(&state, "gone.png").unwrap_err();
        assert_eq!(missing.code, None);
        assert!(
            missing.message.starts_with("The image can't be read: "),
            "{missing}"
        );

        // Added: copied beside the others under a free name.
        let picked = temp.path().join("picked");
        write_png(&picked.join("logo.png"));
        let added = overlay_image_add_impl(&state, Some(&picked.join("logo.png")))
            .unwrap()
            .unwrap();
        assert_eq!(added.file, "logo (2).png");
        assert_eq!(
            added.data_url,
            overlay_image_read_impl(&state, "logo (2).png").unwrap()
        );
        // A name that would be refused once stored is made one.
        write_png(&picked.join("my..logo.PNG"));
        let dotted = overlay_image_add_impl(&state, Some(&picked.join("my..logo.PNG")))
            .unwrap()
            .unwrap();
        assert_eq!(dotted.file, "my.logo.png");
        // Not a PNG: refused, nothing copied.
        std::fs::write(picked.join("fake.png"), b"not a png").unwrap();
        assert_eq!(
            overlay_image_add_impl(&state, Some(&picked.join("fake.png"))).unwrap_err(),
            CommandError {
                code: None,
                message: "The image wasn't added: only PNG images can be used".into(),
            }
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        // A PNG of too many pixels: refused for its size, not as no PNG.
        let mut huge = std::fs::read(picked.join("logo.png")).unwrap();
        huge[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        huge[20..24].copy_from_slice(&100_000u32.to_be_bytes());
        std::fs::write(picked.join("huge.png"), &huge).unwrap();
        assert_eq!(
            overlay_image_add_impl(&state, Some(&picked.join("huge.png")))
                .unwrap_err()
                .message,
            "The image wasn't added: image too large: 268 million pixels at most"
        );
        crate::i18n::set_language("fr");
        assert_eq!(
            overlay_image_add_impl(&state, Some(&picked.join("huge.png")))
                .unwrap_err()
                .message,
            "L'image n'a pas été ajoutée : image trop grande : 268 millions de pixels au plus"
        );
        crate::i18n::set_language("en");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        assert_eq!(overlay_image_add_impl(&state, None).unwrap(), None);
    }

    #[test]
    fn base64_is_the_standard_one() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(&[0xFB, 0xFF, 0xBF]), "+/+/");
    }

    /// A PNG of `width`×`height` in `color`, 8 bits a channel.
    fn png_of(width: u32, height: u32, color: png::ColorType) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        let channels = color.samples() as u32;
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&vec![200; (width * height * channels) as usize])
            .unwrap();
        writer.finish().unwrap();
        out
    }

    /// An overlay layer, RGBA as the canvas of the window draws it.
    fn layer(width: u32, height: u32) -> Vec<u8> {
        png_of(width, height, png::ColorType::Rgba)
    }

    #[test]
    fn an_overlay_layer_of_the_wrong_size_is_refused_at_export() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let view = load(&state, id).unwrap();
        let session = session_dir(&state);
        let editor_dir = state.editor_dir.clone();
        let mut edit = view.state.clone();
        edit.quality = Quality::Precise;
        edit.overlays = vec![Overlay {
            content: OverlayContent::GameDate,
            x: 0.5,
            y: 0.9,
            width: 0.3,
            opacity: 1.0,
        }];
        // The plan tells the window the size to draw the layer at.
        let plan = editor_plan_impl(&state, id, &edit, "Original").unwrap();
        assert_eq!((plan.width, plan.height), (320, 180));
        let planned = serde_json::to_value(PlanView::of(plan)).unwrap();
        assert_eq!(
            (planned["width"].as_u64(), planned["height"].as_u64()),
            (Some(320), Some(180))
        );

        let env = Arc::new(QuietEnv {
            state,
            events: Recorder::default(),
        });
        // What the export was given as its layer.
        let given: Arc<std::sync::Mutex<Vec<Option<Vec<u8>>>>> = Arc::default();
        let seen = Arc::clone(&given);
        let copy = move |source: &Path,
                         _: &SourceInfo,
                         plan: &ExportPlan,
                         out_dir: &Path,
                         _: &AtomicBool,
                         _: &mut dyn FnMut(f32)|
              -> Result<std::path::PathBuf, EditError> {
            let layer = plan
                .overlay
                .as_ref()
                .map(|path| std::fs::read(path).unwrap());
            seen.lock().unwrap().push(layer);
            let path = out_dir.join(format!("{}.mp4", plan.file_stem));
            std::fs::copy(source, &path)?;
            Ok(path)
        };
        let exporter: Arc<dyn Exporter> = Arc::new(copy);
        let export = |edit: &EditState, name: &str| {
            let env_dyn: Arc<dyn ExportEnv> = Arc::clone(&env) as Arc<dyn ExportEnv>;
            let started = editor_export_impl(
                env_dyn,
                Arc::clone(&exporter),
                id,
                edit,
                "Original",
                name,
                false,
            );
            env.state.exports.join();
            started
        };
        let stale = |result: Result<String, CommandError>| {
            let error = result.unwrap_err();
            assert_eq!(error.code, Some(OVERLAY_SIZE), "{error:?}");
            assert_eq!(
                error.message,
                "The overlay layer doesn't fit the size of the copy any more"
            );
        };

        // No layer sent yet.
        stale(export(&edit, "none"));
        // A layer drawn for another size (before the format changed).
        editor_overlay_put_impl(&env.state, &layer(64, 36)).unwrap();
        assert!(session.join("overlay.png").is_file());
        stale(export(&edit, "small"));
        assert!(given.lock().unwrap().is_empty(), "nothing exported");

        // The layer of the right size: given to the export, on a copy that
        // is gone once it ended.
        let right = layer(320, 180);
        editor_overlay_put_impl(&env.state, &right).unwrap();
        export(&edit, "right").unwrap();
        assert_eq!(given.lock().unwrap().pop(), Some(Some(right.clone())));
        let left: Vec<_> = std::fs::read_dir(&editor_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left.len(), 1, "the session folder alone: {left:?}");

        // The crop changes after the layer was drawn: refused.
        let mut cropped = edit.clone();
        cropped.format = Format::Original {
            crop: Some(clipper_edit::Rect {
                x: 0,
                y: 0,
                w: 160,
                h: 90,
            }),
        };
        stale(export(&cropped, "cropped"));
        editor_overlay_put_impl(&env.state, &layer(160, 90)).unwrap();
        export(&cropped, "cropped").unwrap();

        // An M4A has no picture: no layer needed.
        editor_overlay_put_impl(&env.state, &[]).unwrap();
        assert!(
            !session.join("overlay.png").exists(),
            "an empty body removes it"
        );
        let mut sound = edit.clone();
        sound.container = Container::M4a;
        export(&sound, "sound").unwrap();
        assert_eq!(given.lock().unwrap().pop(), Some(None));
        // No overlay: no layer either.
        let mut plain = edit.clone();
        plain.overlays.clear();
        export(&plain, "plain").unwrap();
        assert_eq!(given.lock().unwrap().pop(), Some(None));

        // What is not a PNG, has no alpha, or is too large, is refused, in
        // words.
        assert_eq!(
            editor_overlay_put_impl(&env.state, b"not a png").unwrap_err(),
            CommandError {
                code: None,
                message: "The overlay layer isn't a valid PNG".into(),
            }
        );
        for color in [png::ColorType::Rgb, png::ColorType::GrayscaleAlpha] {
            let flat = png_of(320, 180, color);
            assert_eq!(
                editor_overlay_put_impl(&env.state, &flat).unwrap_err(),
                CommandError {
                    code: None,
                    message: "The overlay layer isn't a valid PNG: it isn't RGBA".into(),
                },
                "{color:?}"
            );
        }
        let huge = vec![0u8; (MAX_OVERLAY_LAYER_BYTES + 1) as usize];
        assert_eq!(
            editor_overlay_put_impl(&env.state, &huge).unwrap_err(),
            CommandError {
                code: None,
                message: "The overlay layer is too large (64 MiB at most)".into(),
            }
        );
        assert!(!session.join("overlay.png").exists());
    }

    #[test]
    fn only_mp4_copies_are_indexed() {
        let temp = tempfile::tempdir().unwrap();
        let (state, clips, _) = library(temp.path(), &["a.mp4"]);
        let id = clips[0].id;
        let view = load(&state, id).unwrap();
        let env = Arc::new(QuietEnv {
            state,
            events: Recorder::default(),
        });
        // Writes the clip as `<name>.mp4` whatever the container (as the
        // export does until it writes the others): only the flag of the job
        // decides whether it is indexed.
        let copy = |source: &Path,
                    _: &SourceInfo,
                    plan: &ExportPlan,
                    out_dir: &Path,
                    _: &AtomicBool,
                    _: &mut dyn FnMut(f32)|
         -> Result<std::path::PathBuf, EditError> {
            let path = out_dir.join(format!("{}.mp4", plan.file_stem));
            std::fs::copy(source, &path)?;
            Ok(path)
        };
        for (container, indexed) in [
            (Container::Mkv, false),
            (Container::Gif, false),
            (Container::Mp4, true),
        ] {
            let mut edit = view.state.clone();
            edit.container = container;
            let name = format!("{container:?}");
            let env_dyn: Arc<dyn ExportEnv> = Arc::clone(&env) as Arc<dyn ExportEnv>;
            editor_export_impl(env_dyn, Arc::new(copy), id, &edit, "Original", &name, false)
                .unwrap();
            env.state.exports.join();
            let done = env.events.payloads(exports::EDITOR_EXPORT).pop().unwrap();
            assert_eq!(done["phase"], "done", "{container:?}");
            assert_eq!(done["copy_id"].is_i64(), indexed, "{container:?}");
            let listed = crate::commands::testing::indexed(&env.state)
                .iter()
                .any(|item| item.name.starts_with(&name));
            assert_eq!(listed, indexed, "{container:?}");
        }
    }
}
