// The front's only way to the core: one typed function per Tauri command,
// one subscription per event. Outside Tauri (`npm run dev` in a browser),
// everything goes to the fake backend of `mock.ts`, which only exists in
// development builds (never in the app's bundle).
//
// Errors are French messages ready to be shown (the rejected value of the
// promise is a string).

import { convertFileSrc, invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'

// `i18n.svelte` imports this module too: `t` is only called inside
// functions, never while the modules load.
import { framesOf } from './frames'
import { t } from './i18n.svelte'

import type {
  AppNavigate,
  AppUpdate,
  AssignResult,
  AudioDevicesView,
  FileInstallPreview,
  InstalledAddon,
  InstalledView,
  StoreView,
  ThemeChoice,
  RecapEvent,
  RecapKind,
  SoundAsk,
  StyleChoice,
  StyleCssView,
  ThemeTokensView,
  CommandError,
  Config,
  Cover,
  DeleteResult,
  EditorLoad,
  EditorView,
  ImageEditState,
  ImageEditorView,
  ImageExport,
  EditState,
  EngineRequest,
  EngineStatus,
  ExeIcon,
  ExportEvent,
  ExportPlan,
  FireshareTest,
  GameCount,
  GameProfile,
  GameTile,
  HotkeyConfig,
  ImageFormat,
  LanguageView,
  LibraryChange,
  LibraryQuery,
  LibraryRescan,
  LibrarySelect,
  LooksView,
  LookValues,
  LookView,
  MediaItem,
  MoveProgress,
  MoveReport,
  OverlayImage,
  Page,
  CleaningRules,
  CleaningSuggestion,
  PeriodKind,
  PeriodRecap,
  Preset,
  PresetFile,
  ProfileOverrides,
  ProfilesView,
  ProxyProgress,
  RunningProgram,
  SessionDetail,
  SessionLook,
  SessionSelect,
  SessionSummary,
  SecretKey,
  SettingsView,
  ShareDestination,
  SoundChoice,
  VideoMeta,
  YoutubeDraft,
  YoutubePage,
  YoutubeStatus,
  ShareItem,
  ShareSettingsView,
  ShareBatch,
  ShareManyResult,
  ShareStartResult,
  ShownToast,
  SxcuPreview,
  UploaderView,
  UpdateProgress,
} from './types'

/// The arguments of a command: named, or a raw body (ditor_overlay_put).
export type InvokeArgs = Record<string, unknown> | Uint8Array

/// Stops listening to an event.
export type Unlisten = () => void

/// What `api.ts` needs of a backend: Tauri, or the fake one.
export interface Backend {
  invoke<T>(command: string, args?: InvokeArgs, headers?: Record<string, string>): Promise<T>
  listen<T>(event: string, callback: (payload: T) => void): Promise<Unlisten>
  thumbUrl(item: MediaItem): string
  pictureUrl(item: MediaItem): string
  coverUrl(cover: Cover): string
  exeIconUrl(icon: ExeIcon): string
  /// The folder picker of Windows; `null` when cancelled.
  pickFolder(title: string, start: string | null): Promise<string | null>
  /// The file picker of Windows, `.exe` only; `null` when cancelled.
  pickExe(title: string): Promise<string | null>
  /// The file picker of Windows, `.sxcu` only; `null` when cancelled.
  pickSxcu(title: string): Promise<string | null>
  /// The file picker of Windows, `.cwaddon` only; `null` when cancelled.
  pickAddon(title: string): Promise<string | null>
  /// The file picker of Windows, PNG, JPEG and WebP images; `null` when
  /// cancelled.
  pickImage(title: string): Promise<string | null>
}

/// Whether the page runs in a Tauri window.
export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

const tauriBackend: Backend = {
  invoke<T>(command: string, args?: InvokeArgs, headers?: Record<string, string>): Promise<T> {
    return invoke<T>(command, args, headers && { headers })
  },
  listen<T>(event: string, callback: (payload: T) => void): Promise<Unlisten> {
    return listen<T>(event, (e) => callback(e.payload))
  },
  /// `http://thumb.localhost/<id>-<mtime_ms>` under WebView2.
  thumbUrl(item: MediaItem): string {
    return convertFileSrc(`${item.id}-${item.mtime_ms}`, 'thumb')
  },
  /// `http://thumb.localhost/picture/<id>-<mtime_ms>`.
  pictureUrl(item: MediaItem): string {
    return convertFileSrc(`picture/${item.id}-${item.mtime_ms}`, 'thumb')
  },
  /// `http://thumb.localhost/cover/<key>-<mtime_ms>`.
  coverUrl(cover: Cover): string {
    return convertFileSrc(`cover/${cover.key}-${cover.mtime_ms}`, 'thumb')
  },
  /// `http://thumb.localhost/exe-icon/<key>-<mtime_ms>`.
  exeIconUrl(icon: ExeIcon): string {
    return convertFileSrc(`exe-icon/${icon.key}-${icon.mtime_ms}`, 'thumb')
  },
  async pickImage(title: string): Promise<string | null> {
    const picked = await open({
      directory: false,
      multiple: false,
      title,
      filters: [{ name: t('app.picker.images'), extensions: ['png', 'jpg', 'jpeg', 'webp'] }],
    })
    return typeof picked === 'string' ? picked : null
  },
  /// Dialog plugin (`dialog:allow-open`).
  async pickFolder(title: string, start: string | null): Promise<string | null> {
    const picked = await open({ directory: true, multiple: false, title, defaultPath: start ?? undefined })
    return typeof picked === 'string' ? picked : null
  },
  async pickExe(title: string): Promise<string | null> {
    const picked = await open({
      directory: false,
      multiple: false,
      title,
      filters: [{ name: t('app.picker.programs'), extensions: ['exe'] }],
    })
    return typeof picked === 'string' ? picked : null
  },
  async pickSxcu(title: string): Promise<string | null> {
    const picked = await open({
      directory: false,
      multiple: false,
      title,
      filters: [{ name: t('app.picker.sxcu'), extensions: ['sxcu'] }],
    })
    return typeof picked === 'string' ? picked : null
  },
  async pickAddon(title: string): Promise<string | null> {
    const picked = await open({
      directory: false,
      multiple: false,
      title,
      filters: [{ name: t('app.picker.cwaddon'), extensions: ['cwaddon'] }],
    })
    return typeof picked === 'string' ? picked : null
  },
}

let fakeBackend: Backend | undefined
let loading: Promise<Backend> | undefined

/// What a production page outside the app answers (read when asked: in the
/// language in use, English outside the app).
const outsideTheApp = () => t('app.outside')

/// The backend, loaded once. The fake one only exists in development:
/// `import.meta.env.DEV` is `false` in a production build, so the import of
/// `mock.ts` is removed from the bundle.
function backend(): Promise<Backend> {
  if (isTauri()) return Promise.resolve(tauriBackend)
  if (import.meta.env.DEV) {
    loading ??= import('./mock').then((mock) => (fakeBackend = mock.mockBackend))
    return loading
  }
  return Promise.reject(outsideTheApp())
}

async function call<T>(command: string, args?: InvokeArgs, headers?: Record<string, string>): Promise<T> {
  return (await backend()).invoke<T>(command, args, headers)
}

/// Code of an `editor_load` overtaken by « Éditer » on another clip: not an
/// error, the load of that clip is the one that counts.
export const EDITOR_OVERTAKEN = 'editor_overtaken'

function isCommandError(e: unknown): e is CommandError {
  return typeof e === 'object' && e !== null && 'message' in e && 'code' in e
}

/// The code of the error `e` of a command: `null` when it has none (a
/// plain message).
export function errorCode(e: unknown): string | null {
  return isCommandError(e) ? e.code : null
}

/// The text of the error `e` of a command, to show.
export function errorText(e: unknown): string {
  return isCommandError(e) ? e.message : String(e)
}

async function on<T>(event: string, callback: (payload: T) => void): Promise<Unlisten> {
  return (await backend()).listen<T>(event, callback)
}

// Library. Argument names are in camelCase: Tauri maps them to the
// snake_case parameters of the commands.

export const libraryList = (query: LibraryQuery = {}) => call<MediaItem[]>('library_list', { query })
export const libraryGames = () => call<GameCount[]>('library_games')
/// The tiles of the page Jeux, by name.
export const libraryGameTiles = () => call<GameTile[]>('library_game_tiles')
/// The image `path` (PNG, JPEG, WebP, 10 Mo at most) becomes the cover of`n/// `game` (a copy). Rejects with the French reason.
export const librarySetCover = (game: string, path: string) => call<Cover>('library_set_cover', { game, path })
/// The tile of `game` shows its latest media again.
export const libraryClearCover = (game: string) => call<void>('library_clear_cover', { game })
/// The evenings of play, most recent first.
export const sessionsList = () => call<SessionSummary[]>('sessions_list')
/// The session `id`, or the one around it when its start has changed;
/// `null`: it is gone.
/// `end`: the end of the session already shown, to find what is left of
/// it after its first media are deleted.
export const sessionGet = (id: string, end?: string) =>
  call<SessionDetail | null>('session_get', { id, end: end ?? null })
/// The recap of the period of `day` (`YYYY-MM-DD`; none: the last one), of
/// the nearest one when it is empty; `null`: nothing was ever played.
export const periodRecap = (kind: PeriodKind, day: string | null) => call<PeriodRecap | null>('period_recap', { kind, day })
/// Shows the window on the session `id` (`onSessionSelect`).
export const sessionShow = (id: string) => call<void>('session_show', { id })
/// For the window when it mounts: the session `sessionShow` asked it to show (once), else `null`.
export const sessionPending = () => call<string | null>('session_pending')
/// The picture of a session (a PNG of 1600 x 900) on the clipboard.
export const sessionPictureCopy = (png: Uint8Array) => call<void>('session_picture_copy', png)
/// The same in a file the user names, `day` (`YYYY-MM-DD`) in the name
/// proposed. Resolves to its path, `null` when cancelled.
export const sessionPictureSave = (png: Uint8Array, day: string) =>
  call<string | null>('session_picture_save', png, { 'session-day': day })
/// Keeps the look of the sessions and whether their video has sound.
export const sessionRecapSet = (look: SessionLook, sound: boolean) => call<void>('session_recap_set', { look, sound })
/// The frames of an extract of a clip (JPEG), `startMs` `null`: where it
/// starts by default.
export const recapExtract = async (id: number, startMs: number | null, lengthMs: number, fps: [number, number], width: number) =>
  framesOf(await call<ArrayBuffer>('recap_extract', { id, startMs, lengthMs, fps, width }))
/// The sound of an evening (M4A), for its preview.
export const recapSound = (parts: SoundAsk[], voices: boolean, totalMs: number) =>
  call<ArrayBuffer>('recap_sound', { parts, voices, totalMs })
/// The clips of `ids` without a Game track: silent without the voices.
export const recapVoices = (ids: number[]) => call<number[]>('recap_voices', { ids })
/// Starts the file of an evening: `frames` frames (JPEG, 1280 x 720 at 30/s
/// for a video, 640 x 360 at 12.5/s for a GIF) are to be sent in order. Resolves
/// to its token.
export const recapStart = (kind: RecapKind, frames: number, sound: SoundAsk[], voices: boolean, day: string) =>
  call<string>('recap_start', { kind, frames, sound, voices, day })
export const recapFrame = (token: string, index: number, jpeg: Uint8Array) =>
  call<void>('recap_frame', jpeg, { 'recap-token': token, 'recap-index': String(index) })
/// Every frame is sent: the file is made (`onSessionRecap`).
export const recapFinish = (token: string) => call<void>('recap_finish', { token })
export const recapCancel = (token: string) => call<void>('recap_cancel', { token })
/// The file on the clipboard.
export const recapCopy = (token: string) => call<void>('recap_copy', { token })
/// The file where the user says. Resolves to its path, `null` when cancelled.
export const recapSave = (token: string) => call<string | null>('recap_save', { token })
/// Erases the time played recorded so far (the media stay).
export const playsErase = () => call<void>('plays_erase')
export const libraryRename = (id: number, name: string) => call<MediaItem>('library_rename', { id, name })
/// Puts `ids` in the favourites, or takes them out (`on` false): those found,
/// as they are now (also told by `library-changed`).
export const librarySetFavourite = (ids: number[], on: boolean) => call<MediaItem[]>('library_set_favourite', { ids, on })
/// To the recycle bin, never deleted for good.
/// What `rules` propose to remove, the heaviest first; nothing when
/// `cleaningStop` came meanwhile.
export const cleaningFind = (rules: CleaningRules) => call<CleaningSuggestion[]>('cleaning_find', { rules })
export const cleaningStop = () => call<void>('cleaning_stop')
/// To the recycle bin, but the favourites and what is being shared.
export const cleaningRemove = (ids: number[]) => call<DeleteResult>('cleaning_remove', { ids })
export const libraryDelete = (ids: number[]) => call<DeleteResult>('library_delete', { ids })
/// « Undo » of a deletion (its `undo`): the files out of the recycle bin,
/// with their edit, their shares and their star; they come as `added` of
/// `library-changed` too. Rejects when some stayed in the bin, the others
/// back all the same.
export const libraryUndelete = (undo: number) => call<MediaItem[]>('library_undelete', { undo })
/// Ctrl+C: the files themselves on the clipboard. Resolves to how many.
export const libraryCopyFiles = (ids: number[]) => call<number>('library_copy_files', { ids })
/// « Attribuer à un jeu » (moved to its folder; see `AssignResult`).
export const libraryAssignGame = (ids: number[], game: string) =>
  call<AssignResult>('library_assign_game', { ids, game })
/// The file selected in the Explorer; without `id`, the library folder.
export const libraryReveal = (id: number | null = null) => call<void>('library_reveal', { id })
/// A file of the library folder (a copy exported, not indexed) selected in
/// the Explorer; a path outside the library is refused.
export const libraryRevealPath = (path: string) => call<void>('library_reveal_path', { path })
/// « Exporter en… »: a JPEG or WebP copy of the screenshot `id` beside it
/// (not indexed). Resolves to the path written.
export const libraryExportImage = (id: number, format: ImageFormat) =>
  call<string>('library_export_image', { id, format })
/// The file in its default application.
export const libraryOpen = (id: number) => call<void>('library_open', { id })
/// To call when the library window opens (catches up a lost event). While
/// the library moves to another folder it does nothing and says so with
/// `skipped` (show it; the move ends with `library-changed` + `reset`).
export const libraryRescan = () => call<LibraryRescan>('library_rescan')

// Settings.

export const settingsGet = () => call<SettingsView>('settings_get')
/// Returns once applied and written; a move of the files goes on after
/// (`onMoveProgress`, `onMoveDone`). Refused when `config.toml` was changed
/// outside the app since it was read (`stale` of the view): `settingsReload`
/// first.
export const settingsSave = (config: Config, autostart: boolean, moveFiles: boolean) =>
  call<SettingsView>('settings_save', { config, autostart, moveFiles })
/// `config.toml` put aside as `config.toml.bak-YYYYMMDD-HHMMSS`, the model
/// written instead.
export const settingsReset = () => call<SettingsView>('settings_reset')
/// `config.toml` read again (fixed or changed by hand): `error` says why
/// when it still cannot be read; otherwise the engine takes it, as after a
/// reset. Rejects, once the engine was given the file, when the engine
/// refused it or when the library cannot follow its folder: the settings
/// are those of the file all the same (`config-changed` was sent).
export const settingsReload = () => call<SettingsView>('settings_reload')
/// Bytes of memory the buffer would take, for the main screen.
export const bufferEstimate = (profile: ProfileOverrides, game: ProfileOverrides | null = null) =>
  call<number>('buffer_estimate', { profile, game })
export const openConfigFile = () => call<void>('open_config_file')
/// Puts in the clipboard what a problem report needs: the version of the
/// app, Windows, the graphics cards and their encoders.
export const diagnosticCopy = () => call<void>('diagnostic_copy')
/// The language in use, its catalog (English behind it) and the languages
/// to choose from.
export const languageGet = () => call<LanguageView>('language_get')

// Game profiles.

export const profilesList = () => call<ProfilesView>('profiles_list')
/// `exe` may be a full path (file picker): only its file name is kept.
export const profileAdd = (exe: string, name: string | null = null) =>
  call<GameProfile>('profile_add', { exe, name })
/// Written to the file of its `exe`, whatever its `file` says.
export const profileSave = (profile: GameProfile) => call<GameProfile>('profile_save', { profile })
/// The file goes to the recycle bin.
export const profileDelete = (exe: string) => call<void>('profile_delete', { exe })

// Hotkeys.

/// Rejects with the reason (English, names the key) when invalid or used twice.
export const hotkeysCheck = (hotkeys: HotkeyConfig) => call<void>('hotkeys_check', { hotkeys })
/// `true` while the hotkey picker listens; `false` when it ends.
export const hotkeysSuspend = (suspended: boolean) => call<void>('hotkeys_suspend', { suspended })

// Engine and windows.

export const engineRequest = (action: EngineRequest) => call<void>('engine_request', { action })
export const engineStatus = () => call<EngineStatus>('engine_status')
/// The newer version found at start or by the last check, if any.
export const appUpdateGet = () => call<AppUpdate | null>('app_update_get')
/// Reads the latest release now; the newer version, if any.
export const appUpdateCheck = () => call<AppUpdate | null>('app_update_check')
/// Downloads the update found and installs it: the app closes, and the
/// installer starts the new version.
export const appUpdateInstall = () => call<void>('app_update_install')
/// The programs that have a window, the detected game first (« Jeux en
/// cours » of the exclusions).
export const runningPrograms = () => call<RunningProgram[]>('running_programs')
/// The audio devices plugged in now.
export const audioDevices = () => call<AudioDevicesView>('audio_devices')
/// Lets the page see the audio outputs (`enumerateDevices`), to play on one.
export const audioOutputAllow = () => call<void>('audio_output_allow')
/// Shows the window on `page` (every page asks through the core: the`n/// window follows `onAppNavigate`, whoever asked).
export const openPage = (page: Page) => call<void>('open_window', { page })
/// For the window when it mounts: the page asked before it listened, once.
export const appPendingPage = () => call<Page | null>('app_pending_page')

// Editor.

/// « Éditer »: opens the editor window on the media `id` (a clip or a
/// screenshot), or shows it again with it (`onEditorLoad`).
export const editorOpen = (id: number) => call<void>('editor_open', { id })
/// For the editor page when it loads: the clip it was opened for.
export const editorPending = () => call<number | null>('editor_pending')
/// The editor page is left (« Fermer », another page) while it showed the
/// clip `id`: its session closes, unless another clip was asked meanwhile.
export const editorLeave = (id: number | null) => call<void>('editor_leave', { id })
/// Loads the clip in the editor (a few hundred milliseconds). The files of
/// the clip loaded before are deleted and its URLs answer 404. A screenshot
/// rejects with the code `EDITOR_IMAGE`: load it with `imageEditorLoad`.
export const editorLoad = (id: number) => call<EditorView>('editor_load', { id })
/// Code of an `editor_load` of a screenshot.
export const EDITOR_IMAGE = 'editor_image'

/// Loads the screenshot `id` in the editor (closes the session shown
/// before). Saved settings that no longer fit are reset (`warning`).
export const imageEditorLoad = (id: number) => call<ImageEditorView>('image_editor_load', { id })
/// Saves the edit settings of the screenshot; rejects with the reason.
export const imageEditorSave = (id: number, state: ImageEditState) =>
  call<void>('image_editor_save', { id, state })
/// « Reset all »: clears the saved settings, answers the raw screenshot.
export const imageEditorReset = (id: number) => call<ImageEditState>('image_editor_reset', { id })
/// The exact preview of `state` (crop, zones, look, size; not the overlays,
/// the page draws them): the URL of a JPEG at most 1 600 px wide, a new one
/// at each call (the ones before answer 404).
export const imageEditorPreview = (id: number, state: ImageEditState) =>
  call<string>('image_editor_preview', { id, state })
/// Writes the copy beside the screenshot (`<name> (edited).png`…): a PNG is
/// indexed and answered as a media, a JPEG or a WebP by its path. With
/// overlays, the layer sent by `editorOverlayPut` (of the size of the copy)
/// is drawn over it, else rejects with `OVERLAY_SIZE`; a copy over 16 384 px
/// a side rejects with `IMAGE_TOO_LARGE`. `replace`: a PNG then takes the
/// place of the screenshot (the original in the recycle bin), which is to be
/// loaded again; written but not in its place: `NOT_REPLACED`.
export const imageEditorExport = (id: number, state: ImageEditState, replace = false) =>
  call<ImageExport>('image_editor_export', { id, state, replace })
export const NOT_REPLACED = 'not_replaced'
/// Code of an `image_editor_export` whose copy would be too large.
export const IMAGE_TOO_LARGE = 'image_too_large'
/// Saves the edit settings of the clip; rejects with the reason when they
/// are not valid (less than 100 ms kept…).
export const editorSave = (id: number, state: EditState) => call<void>('editor_save', { id, state })
/// « Tout réinitialiser »: clears the saved settings, answers the raw clip.
export const editorReset = (id: number) => call<EditState>('editor_reset', { id })
/// What an export of `state` with the preset named `preset` would write.
export const editorPlan = (id: number, state: EditState, preset: string) =>
  call<ExportPlan>('editor_plan', { id, state, preset })
/// « Importer… »: the file picker of Windows (`.toml`), the file copied
/// among the user's presets (never over another); resolves with every
/// preset, read again (cancelled: as they are). Rejects with the reason for
/// an invalid file or a name already taken.
export const editorImportPreset = () => call<Preset[]>('editor_import_preset')
/// « Save as a preset »: resolves with every preset, read again. Rejects
/// with the reason (name empty or taken, a value out of range…).
export const editorSavePreset = (file: PresetFile) => call<Preset[]>('editor_save_preset', { file })
/// Deletes a preset of the user (to the recycle bin): every preset, read
/// again.
export const editorDeletePreset = (name: string) => call<Preset[]>('editor_delete_preset', { name })
/// The URL of the preview proxy (a copy the window can play when it cannot
/// play the clip itself), made at the first call of a load: it answers when
/// the proxy is ready, which may take longer than the clip lasts
/// (`onEditorProxyProgress`). Rejects when the editor closes or loads
/// another clip meanwhile.
export const editorProxy = (id: number) => call<string>('editor_proxy', { id })
/// Starts the export of `state` with the preset named `preset`, as
/// `<name>.mp4` beside the clip (` (2)`… when taken). Answers once started,
/// with the name the copy is to have (cleaned, ` (2)`… when taken; without
/// `.mp4`); the rest comes as `onEditorExport`. Rejects with « Un export est
/// déjà en cours » or « Ce nom n'est pas valide », as a `CommandError`
/// (`errorText`). With overlays, the layer sent by `editorOverlayPut` is
/// drawn over the pictures: a layer missing or not of the plan's
/// `width`×`height` rejects with the code `OVERLAY_SIZE` (draw it again at
/// that size, send it, ask again).
/// `replace`: an MP4 then takes the place of the clip, whose name it has (the
/// original in the recycle bin); the clip is to be loaded again.
export const editorExport = (id: number, state: EditState, preset: string, name: string, replace = false) =>
  call<string>('editor_export', { id, state, preset, name, replace })
/// Code of an `editor_export` whose overlay layer is missing or of another
/// size than the copy.
export const OVERLAY_SIZE = 'overlay_size'
/// Stops the export that runs: it ends `cancelled`, without a toast.
export const editorExportCancel = () => call<void>('editor_export_cancel')
/// Stops the buffer if it records (an export `waiting` for it), never starts it.
export const editorPauseBuffer = () => call<void>('editor_pause_buffer')
/// The overlay layer of the clip loaded (a PNG of the size of the copy, at
/// most 64 MiB), sent as raw bytes for the exports to come; `null` removes it.
/// Rejects with a `CommandError` without a code (not a PNG, too large).
export const editorOverlayPut = (png: Uint8Array | null) =>
  call<void>('editor_overlay_put', png ?? new Uint8Array(0))

/// The looks: the built-in ones (labels in the language in use), then the
/// user's own.
export const looksList = () => call<LooksView>('looks_list')
/// « Save as a look »: rejects with the reason as a `CommandError` (name
/// empty, taken, a built-in look's in any language; a slider out of range).
export const lookSave = (name: string, values: LookValues) => call<LookView>('look_save', { name, values })
/// « Import a look »: the file picker of Windows (`.toml`); `null` when
/// cancelled. Rejects with the reason (a `CommandError`) for an invalid file
/// or a name taken.
export const lookImport = () => call<LookView | null>('look_import')
/// Deletes the user look `name` (to the recycle bin); a built-in look is
/// refused (a `CommandError`).
export const lookDelete = (name: string) => call<void>('look_delete', { name })
/// Deletes a file of the looks folder left out of the looks (`left_out` of
/// `looksList`), by its file name: it goes to the Recycle Bin.
export const lookFileDelete = (file: string) => call<void>('look_file_delete', { file })
/// « Logo »: the file picker of Windows (PNG, at most 16 MiB), the image
/// copied among the overlay images; `null` when cancelled.
export const overlayImageAdd = () => call<OverlayImage | null>('overlay_image_add')
/// The overlay image `file` as a `data:` URL; a name with a path is refused.
export const overlayImageRead = (file: string) => call<string>('overlay_image_read', { file })
/// « Afficher dans la bibliothèque »: opens the library window and selects
/// the media `id` in it (`onLibrarySelect`).
export const libraryShow = (id: number) => call<void>('library_show', { id })
/// For the library page when it mounts: the media `libraryShow` asked it to select (once), else `null`.
export const libraryPendingSelect = () => call<number | null>('library_pending_select')

// The notification window (`toasts.rs`).

/// The cards to show, as the page loads (then `onToasts`).
export const toastList = () => call<ShownToast[]>('toast_list')
/// The card `id` goes (its time is up, or it was closed).
export const toastDismiss = (id: number) => call<void>('toast_dismiss', { id })
/// The cards take `height` CSS pixels (0: none, the window hides).
export const toastLayout = (height: number) => call<void>('toast_layout', { height })
/// Every card, oldest first, whenever one comes, goes or gets its media.
export const onToasts = (callback: (cards: ShownToast[]) => void) => on<ShownToast[]>('toasts-changed', callback)
/// `true`: the mouse is held by a game, the clicks go through the window.
export const onToastPassive = (callback: (passive: boolean) => void) => on<boolean>('toast-passive', callback)

// Shares.

/// « Partager »: the media `id` to `destination` (`null`: that of its
/// profile), by hand. `publicVideo`: Fireshare, made public or left private
/// whatever the profile says (`null`: as it says). `already_done`: nothing
/// sent, the link (Discord: the copy) is on the clipboard again;
/// `needs_setup`: the destination is to be configured. The rest comes as
/// `onShareChanged`.
export const shareStart = (id: number, destination: string | null = null, publicVideo: boolean | null = null) =>
  call<ShareStartResult>('share_start', { id, destination, public: publicVideo })
/// « Partager (n) »: the media `ids` to `destination` (`null`: that of the
/// profile of each), by hand, as one batch: its end comes as
/// `onShareBatchDone`, its links (or its Discord files) on the clipboard.
export const shareStartMany = (ids: number[], destination: string | null = null, publicVideo: boolean | null = null) =>
  call<ShareManyResult>('share_start_many', { ids, destination, public: publicVideo })
/// « Copier les suivants »: the next 10 Discord files of the batch `batch`.
export const shareBatchCopyNext = (batch: number) => call<ShareBatch>('share_batch_copy_next', { batch })
/// « Créer un album »: an anonymous catbox.moe album of the links of the
/// batch `batch`, put on the clipboard and returned.
export const shareBatchAlbum = (batch: number) => call<string>('share_batch_album', { batch })
/// « Partager » of the editor: its export `copyId` (`ExportEvent.copy_id`),
/// as it is when it fits, to the destination of its profile.
export const editorShare = (copyId: number) => call<ShareStartResult>('editor_share', { copyId })
/// Stops an open share (nothing when it is over).
export const shareCancel = (shareId: number) => call<void>('share_cancel', { shareId })
/// Starts a failed or cancelled share again; one that waits is tried now.
export const shareRetry = (shareId: number) => call<void>('share_retry', { shareId })
/// The `limit` shares last changed (500 at most), most recent first.
export const sharesList = (limit = 100) => call<ShareItem[]>('shares_list', { limit })
/// « Effacer l'historique » (`history`: every share over; the open ones
/// stay) or « Retirer les indisponibles » (`unavailable`: failed, cancelled,
/// or whose file is gone). The ids removed; also sent as `onSharesCleared`
/// when there are some.
export const sharesClear = (which: 'history' | 'unavailable') => call<number[]>('shares_clear', { which })
/// « Copier le lien » of the media `id`: put on the clipboard and returned.
export const shareCopyLink = (id: number) => call<string>('share_copy_link', { id })
/// The destinations of the share menu; with `id`, whether that media is
/// already shared to each.
export const shareDestinations = (id: number | null = null) =>
  call<ShareDestination[]>('share_destinations', { id })
export const shareSettings = () => call<ShareSettingsView>('share_settings')
/// Saves a secret in the Windows Credential Manager (`null` or `''`: forgets
/// it). Any key but those of `SecretKey` with a known uploader and field is refused.
export const shareSetSecret = (key: SecretKey, value: string | null) =>
  call<void>('share_set_secret', { key, value })
/// The connection test of the saved Fireshare settings (token, then account).
export const shareTestFireshare = () => call<FireshareTest>('share_test_fireshare')
/// What importing the `.sxcu` `path` would do (name, host, secret field
/// names), nothing written: shown before « Importer ».
export const sharePreviewSxcu = (path: string) => call<SxcuPreview>('share_preview_sxcu', { path })
/// Imports a `.sxcu` (`pickSxcu`); an uploader of the same name is replaced.
export const shareImportSxcu = (path: string) => call<UploaderView>('share_import_sxcu', { path })
/// Removes an imported uploader, its file and its secrets.
export const shareRemoveUploader = (name: string) => call<void>('share_remove_uploader', { name })
/// The « fichier public » warning of the uploader `name` is accepted (saved
/// in `share.public_ok`, `config-changed`).
export const shareAcceptPublic = (name: string) => call<void>('share_accept_public', { name })

/// Where the YouTube account is. `refresh`: Google is asked for a fresh
/// access first, so that one it ended is known now.
export const youtubeStatus = (refresh = false) => call<YoutubeStatus>('youtube_status', { refresh })
/// Opens the browser on the sign-in of Google (again, while it waits); its
/// end comes as `onYoutubeChanged`.
export const youtubeConnect = () => call<YoutubeStatus>('youtube_connect')
/// Gives up the sign-in in progress.
export const youtubeCancel = () => call<YoutubeStatus>('youtube_cancel')
/// Gives the access back; the videos not sent yet are cancelled.
export const youtubeDisconnect = () => call<YoutubeStatus>('youtube_disconnect')
/// What the dialog of the clip `id` starts with.
export const youtubeDraft = (id: number) => call<YoutubeDraft>('youtube_draft', { id })
/// Sends the clip `id`; the rest comes as `onShareChanged`.
export const youtubeSend = (id: number, meta: VideoMeta, sound: SoundChoice | null) =>
  call<ShareStartResult>('youtube_send', { id, meta, sound })
/// Opens a page of YouTube or of Captuwured in the browser.
export const youtubeLink = (page: YoutubePage) => call<void>('youtube_link', { page })

// Add-ons.

/// Add-ons › Installed. Reads nothing online: the updates are those of the
/// store as last read.
export const addonsInstalled = () => call<InstalledView>('addons_installed')
/// Add-ons › Store, read now. Fails with the code `addons.unreachable`
/// (offline) or `addons.signature` (a list not signed by Captuwured).
export const addonsStore = () => call<StoreView>('addons_store')
/// Installs or updates `id` from the store (checked against its list).
export const addonInstall = (id: string) => call<InstalledAddon>('addon_install', { id })
/// Installs every update of the store; those installed.
export const addonsUpdateAll = () => call<InstalledAddon[]>('addons_update_all')
/// Removes `id`. Its theme in use: back to the default theme; its
/// language in use: English; its uploader: its secrets forgotten.
export const addonRemove = (id: string) => call<void>('addon_remove', { id })
/// What installing the `.cwaddon` file `path` would do; nothing installed.
export const addonInspectFile = (path: string) => call<FileInstallPreview>('addon_inspect_file', { path })
/// Installs the `.cwaddon` file `path` (« Not verified »).
export const addonInstallFile = (path: string, sha256: string) =>
  call<InstalledAddon>('addon_install_file', { path, sha256 })
/// The colours of the theme add-on `id`, light or dark.
export const addonThemeTokens = (id: string, dark: boolean) =>
  call<ThemeTokensView>('addon_theme_tokens', { id, dark })
/// The theme add-ons installed, for Settings › Appearance.
export const addonsThemes = () => call<ThemeChoice[]>('addons_themes')
export const addonsStyles = () => call<StyleChoice[]>('addons_styles')
export const addonStyleCss = (id: string) => call<StyleCssView>('addon_style_css', { id })
/// The page's health check found the style `id` hiding part of the app:
/// the core saves Windows 11 when it was the saved style, and says so.
export const styleBroken = (id: string) => call<void>('style_broken', { id })

// Events.

export const onEditorLoad = (callback: (load: EditorLoad) => void) => on<EditorLoad>('editor-load', callback)
/// The window is asked to show a page (tray, « Éditer », a link of a page…).
export const onAppNavigate = (callback: (navigate: AppNavigate) => void) =>
  on<AppNavigate>('app-navigate', callback)
export const onEditorProxyProgress = (callback: (progress: ProxyProgress) => void) =>
  on<ProxyProgress>('editor-proxy-progress', callback)
export const onEditorExport = (callback: (event: ExportEvent) => void) =>
  on<ExportEvent>('editor-export', callback)
export const onLibrarySelect = (callback: (select: LibrarySelect) => void) =>
  on<LibrarySelect>('library-select', callback)
export const onSessionSelect = (callback: (select: SessionSelect) => void) =>
  on<SessionSelect>('session-select', callback)
/// Where the file of an evening is.
export const onSessionRecap = (callback: (event: RecapEvent) => void) => on<RecapEvent>('session-recap', callback)
/// A share changed (asked, progress, stage, done…).
export const onShareChanged = (callback: (item: ShareItem) => void) => on<ShareItem>('share-changed', callback)
/// The YouTube account changed.
export const onYoutubeChanged = (callback: (status: YoutubeStatus) => void) =>
  on<YoutubeStatus>('youtube-changed', callback)
/// A batch of shares is over (« Partager (n) »).
export const onShareBatchDone = (callback: (batch: ShareBatch) => void) => on<ShareBatch>('share-batch-done', callback)
/// The add-ons installed or their updates changed (the badge).
export const onAddonsChanged = (callback: (view: InstalledView) => void) =>
  on<InstalledView>('addons-changed', callback)
/// Shares removed (`sharesClear`): their ids.
export const onSharesCleared = (callback: (ids: number[]) => void) =>
  on<{ ids: number[] }>('shares-cleared', ({ ids }) => callback(ids))

export const onEngineStatus = (callback: (status: EngineStatus) => void) =>
  on<EngineStatus>('engine-status', callback)
export const onLibraryChanged = (callback: (change: LibraryChange) => void) =>
  on<LibraryChange>('library-changed', callback)
export const onConfigChanged = (callback: (config: Config) => void) =>
  on<Config>('config-changed', callback)
/// A newer version of the app was found (at start, or by `appUpdateCheck`).
export const onAppUpdate = (callback: (update: AppUpdate) => void) => on<AppUpdate>('app-update', callback)
/// The download of the update (`appUpdateInstall`).
export const onAppUpdateProgress = (callback: (progress: UpdateProgress) => void) =>
  on<UpdateProgress>('app-update-progress', callback)
/// The language of the app changed (Settings, `config.toml` read again):
/// its catalog. Followed by `startLanguage` of `i18n.svelte.ts`.
export const onLanguageChanged = (callback: (view: LanguageView) => void) =>
  on<LanguageView>('language-changed', callback)
export const onMoveProgress = (callback: (progress: MoveProgress) => void) =>
  on<MoveProgress>('library-move-progress', callback)
export const onMoveDone = (callback: (report: MoveReport) => void) =>
  on<MoveReport>('library-move-done', callback)

/// The folder picker of Windows, opened on `start`; `null` when cancelled.
export async function pickFolder(title: string, start: string | null = null): Promise<string | null> {
  return (await backend()).pickFolder(title, start)
}

/// The file picker of Windows for a game's `.exe`; `null` when cancelled.
export async function pickExe(title: string): Promise<string | null> {
  return (await backend()).pickExe(title)
}

/// The file picker of Windows for a ShareX uploader (`.sxcu`); `null` when cancelled.
export async function pickSxcu(title: string): Promise<string | null> {
  return (await backend()).pickSxcu(title)
}

/// The file picker of Windows for an add-on (`.cwaddon`); `null` when cancelled.
export async function pickAddonFile(title: string): Promise<string | null> {
  return (await backend()).pickAddon(title)
}

/// URL of the thumbnail of `item` (`thumb` protocol). The items come from
/// the backend, which is loaded by then.
export function coverUrl(cover: Cover): string {
  return isTauri() ? tauriBackend.coverUrl(cover) : (fakeBackend?.coverUrl(cover) ?? '')
}

/// URL of the icon of a game's .exe (`thumb` protocol).
export function exeIconUrl(icon: ExeIcon): string {
  return isTauri() ? tauriBackend.exeIconUrl(icon) : (fakeBackend?.exeIconUrl(icon) ?? '')
}

export async function pickImage(title: string): Promise<string | null> {
  return (await backend()).pickImage(title)
}

/// A media 960 pixels wide at most, that a canvas may draw and read.
export function pictureUrl(item: MediaItem): string {
  return isTauri() ? tauriBackend.pictureUrl(item) : (fakeBackend?.pictureUrl(item) ?? '')
}

export function thumbUrl(item: MediaItem): string {
  return isTauri() ? tauriBackend.thumbUrl(item) : (fakeBackend?.thumbUrl(item) ?? '')
}
