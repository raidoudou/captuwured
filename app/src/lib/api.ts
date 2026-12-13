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

import type {
  Config,
  DeleteResult,
  EditorLoad,
  EditorView,
  EditState,
  EngineRequest,
  EngineStatus,
  ExportEvent,
  ExportPlan,
  GameCount,
  GameProfile,
  HotkeyConfig,
  LibraryChange,
  LibraryQuery,
  LibraryRescan,
  LibrarySelect,
  MediaItem,
  MoveProgress,
  MoveReport,
  Preset,
  ProfileOverrides,
  ProfilesView,
  ProxyProgress,
  SettingsView,
  WindowKind,
} from './types'

/// Stops listening to an event.
export type Unlisten = () => void

/// What `api.ts` needs of a backend: Tauri, or the fake one.
export interface Backend {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T>
  listen<T>(event: string, callback: (payload: T) => void): Promise<Unlisten>
  thumbUrl(item: MediaItem): string
  /// The folder picker of Windows; `null` when cancelled.
  pickFolder(title: string, start: string | null): Promise<string | null>
  /// The file picker of Windows, `.exe` only; `null` when cancelled.
  pickExe(title: string): Promise<string | null>
}

/// Whether the page runs in a Tauri window.
export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

const tauriBackend: Backend = {
  invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    return invoke<T>(command, args)
  },
  listen<T>(event: string, callback: (payload: T) => void): Promise<Unlisten> {
    return listen<T>(event, (e) => callback(e.payload))
  },
  /// `http://thumb.localhost/<id>-<mtime_ms>` under WebView2.
  thumbUrl(item: MediaItem): string {
    return convertFileSrc(`${item.id}-${item.mtime_ms}`, 'thumb')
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
      filters: [{ name: 'Programmes', extensions: ['exe'] }],
    })
    return typeof picked === 'string' ? picked : null
  },
}

let fakeBackend: Backend | undefined
let loading: Promise<Backend> | undefined

/// What a production page outside the app answers.
const OUTSIDE_THE_APP = "Raidtech Clipper : cette page ne fonctionne que dans l'application"

/// The backend, loaded once. The fake one only exists in development:
/// `import.meta.env.DEV` is `false` in a production build, so the import of
/// `mock.ts` is removed from the bundle.
function backend(): Promise<Backend> {
  if (isTauri()) return Promise.resolve(tauriBackend)
  if (import.meta.env.DEV) {
    loading ??= import('./mock').then((mock) => (fakeBackend = mock.mockBackend))
    return loading
  }
  return Promise.reject(OUTSIDE_THE_APP)
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return (await backend()).invoke<T>(command, args)
}

async function on<T>(event: string, callback: (payload: T) => void): Promise<Unlisten> {
  return (await backend()).listen<T>(event, callback)
}

// Library. Argument names are in camelCase: Tauri maps them to the
// snake_case parameters of the commands.

export const libraryList = (query: LibraryQuery = {}) => call<MediaItem[]>('library_list', { query })
export const libraryGames = () => call<GameCount[]>('library_games')
export const libraryRename = (id: number, name: string) => call<MediaItem>('library_rename', { id, name })
/// To the recycle bin, never deleted for good.
export const libraryDelete = (ids: number[]) => call<DeleteResult>('library_delete', { ids })
/// The file selected in the Explorer; without `id`, the library folder.
export const libraryReveal = (id: number | null = null) => call<void>('library_reveal', { id })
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
export const openWindow = (kind: WindowKind) => call<void>('open_window', { kind })

// Editor.

/// « Éditer »: opens the editor window on the clip `id`, or shows it again
/// with that clip (`onEditorLoad`). Rejects for a screenshot.
export const editorOpen = (id: number) => call<void>('editor_open', { id })
/// For the editor page when it loads: the clip it was opened for.
export const editorPending = () => call<number | null>('editor_pending')
/// Loads the clip in the editor (a few hundred milliseconds). The files of
/// the clip loaded before are deleted and its URLs answer 404.
export const editorLoad = (id: number) => call<EditorView>('editor_load', { id })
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
/// déjà en cours » or « Ce nom n'est pas valide ».
export const editorExport = (id: number, state: EditState, preset: string, name: string) =>
  call<string>('editor_export', { id, state, preset, name })
/// Stops the export that runs: it ends `cancelled`, without a toast.
export const editorExportCancel = () => call<void>('editor_export_cancel')
/// Stops the buffer if it records (an export `waiting` for it), never starts it.
export const editorPauseBuffer = () => call<void>('editor_pause_buffer')
/// « Afficher dans la bibliothèque »: opens the library window and selects
/// the media `id` in it (`onLibrarySelect`).
export const libraryShow = (id: number) => call<void>('library_show', { id })
/// For the library page when it mounts: the media `libraryShow` asked it to select (once), else `null`.
export const libraryPendingSelect = () => call<number | null>('library_pending_select')

// Events.

export const onEditorLoad = (callback: (load: EditorLoad) => void) => on<EditorLoad>('editor-load', callback)
export const onEditorProxyProgress = (callback: (progress: ProxyProgress) => void) =>
  on<ProxyProgress>('editor-proxy-progress', callback)
export const onEditorExport = (callback: (event: ExportEvent) => void) =>
  on<ExportEvent>('editor-export', callback)
export const onLibrarySelect = (callback: (select: LibrarySelect) => void) =>
  on<LibrarySelect>('library-select', callback)

export const onEngineStatus = (callback: (status: EngineStatus) => void) =>
  on<EngineStatus>('engine-status', callback)
export const onLibraryChanged = (callback: (change: LibraryChange) => void) =>
  on<LibraryChange>('library-changed', callback)
export const onConfigChanged = (callback: (config: Config) => void) =>
  on<Config>('config-changed', callback)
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

/// URL of the thumbnail of `item` (`thumb` protocol). The items come from
/// the backend, which is loaded by then.
export function thumbUrl(item: MediaItem): string {
  return isTauri() ? tauriBackend.thumbUrl(item) : (fakeBackend?.thumbUrl(item) ?? '')
}
