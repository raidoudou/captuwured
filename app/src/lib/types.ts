// The JSON the core sends and receives: copies of the Rust structures
// serialized (crates `clipper-core`, `clipper-library`, app `src-tauri`).
// Kept in step by the contract test: `src-tauri/src/commands/contract.rs`
// writes `fixtures/*.json`, `contract.test.ts` checks them against these
// types. A Rust `Option` is `| null`, except in `ProfileOverrides`, whose
// unset keys are left out (`?:`).

/// `MediaKind`.
export type MediaKind = 'clip' | 'screenshot'

/// `UploadStatus` (Plan 6; always `none` before).
export type UploadStatus = 'none' | 'queued' | 'uploading' | 'done' | 'failed'

/// `MediaItem`: one clip or screenshot of the index.
export interface MediaItem {
  id: number
  path: string
  /// File name, extension included.
  name: string
  /// Name of the game folder.
  game: string
  kind: MediaKind
  /// Local time, `"YYYY-MM-DD HH:MM:SS"`.
  taken_at: string
  duration_ms: number | null
  bytes: number
  width: number | null
  height: number | null
  hdr: boolean
  upload_status: UploadStatus
  share_url: string | null
  /// Modification time, ms since the Unix epoch (key of the thumbnail).
  mtime_ms: number
}

/// `LibraryQuery`: every field left out (or `null`) matches everything.
export interface LibraryQuery {
  game?: string | null
  kind?: MediaKind | null
  /// First day included, `"YYYY-MM-DD"`.
  from?: string | null
  /// Last day included, `"YYYY-MM-DD"`.
  to?: string | null
  /// Part of the file name, case ignored.
  search?: string | null
}

/// `GameCount`.
export interface GameCount {
  game: string
  count: number
}

/// `RescanReport`.
export interface RescanReport {
  added: MediaItem[]
  updated: MediaItem[]
  removed: number[]
  parts_deleted: number
  /// The library folder is missing (unplugged disk): nothing was removed.
  root_missing: boolean
  /// Rows of files left in an old folder, kept because their drive or
  /// network share cannot be reached now.
  kept_offline: number
  /// Game folders that could not be listed completely (their names): their
  /// rows were left alone, and no row was removed.
  incomplete: string[]
}

/// `LibraryRescan`: what `library_rescan` answers.
export interface LibraryRescan extends RescanReport {
  /// Nothing was done (the report is empty): the library is moving to
  /// another folder. It is read again at the end of the move
  /// (`library-changed` with `reset`).
  skipped: boolean
}

/// `LibraryChange`, payload of `library-changed`. `reset`: read the index
/// again (`added`, `updated`, `removed` are then empty).
export interface LibraryChange {
  added: MediaItem[]
  updated: MediaItem[]
  removed: number[]
  reset: boolean
  /// After a rescan: whether the library folder was found missing. `null`:
  /// the change does not come from a rescan (a file just saved), nothing
  /// is known of the folder.
  root_missing: boolean | null
}

/// `KeptMedia`: a media that did not go to the recycle bin.
export interface KeptMedia {
  id: number
  /// From Windows, in English (shown under a French title), or in French.
  reason: string
}

/// `DeleteResult` of `library_delete`.
export interface DeleteResult {
  deleted: number[]
  kept: KeptMedia[]
}

/// `Move`: a file of the library moved to the new folder.
export interface Move {
  id: number
  from: string
  to: string
}

/// `MoveProgress`, payload of `library-move-progress` (one per file).
export interface MoveProgress {
  done: number
  total: number
  current: string
  /// `null`: the file stayed where it was.
  moved: Move | null
}

/// `MoveReport`, payload of `library-move-done`.
export interface MoveReport {
  moved: Move[]
  /// `[path, reason]` of the files left in place.
  failed: [string, string][]
  /// Copied, but the source could not be deleted: the file is there twice.
  source_kept: string[]
}

/// `Codec`. `av1` is never offered, but kept when a file has it.
export type Codec = 'hevc' | 'h264' | 'av1'

/// `Track`, in MP4 order: Mix, Jeu, Voix, Micro, Jeu + Voix + Micro.
export type Track = 'mix' | 'game' | 'voice' | 'mic' | 'gvm'

/// `Resolution`: height of the encoded video.
export type Resolution = 'native' | '720p' | '1080p' | '1440p' | '2160p'

/// `Bitrate`: `"auto"` or whole Mbit/s.
export type Bitrate = 'auto' | number

/// `Theme`.
export type Theme = 'system' | 'light' | 'dark'

/// `ProfileOverrides`: what a profile sets; a key left out is inherited.
export interface ProfileOverrides {
  auto_buffer?: boolean
  buffer_seconds?: number
  resolution?: Resolution
  fps?: number
  bitrate_mbps?: Bitrate
  codec?: Codec
  tracks?: Track[]
  mic?: boolean
  voice?: boolean
  hotsampling?: boolean
  hotsampling_factor?: number
  /// Plan 6.
  upload_auto?: boolean
}

/// `HotkeyConfig`, in the form `Alt+F10`.
export interface HotkeyConfig {
  clip: string
  screenshot: string
  toggle_buffer: string
}

/// `Config`: `config.toml`. Payload of `config-changed`.
export interface Config {
  /// `null`: the default folder.
  library_dir: string | null
  feedback_sound: boolean
  hotkeys: HotkeyConfig
  screenshots: { clipboard: boolean }
  detection: { exclude: string[] }
  /// The default profile, inherited by every game.
  profile: ProfileOverrides
  ui: { theme: Theme }
}

/// `SettingsView` of `settings_get` / `settings_save` / `settings_reset`.
export interface SettingsView {
  /// `null` when `config.toml` cannot be read: no form then, `error` says
  /// why (offer `settingsReset` or `openConfigFile`).
  config: Config | null
  error: string | null
  config_file: string
  /// The folder in use (the default one when `library_dir` is `null`).
  library_dir: string
  autostart: boolean
  /// `config.toml` was changed outside the app since it was read: saving is
  /// refused until it is read again (offer `settingsReload`).
  stale: boolean
}

/// `GameProfile`: a file of `profiles\`. `file` is ignored when sent back.
export interface GameProfile {
  exe: string
  name: string | null
  overrides: ProfileOverrides
  file: string
}

/// `ProfilesView` of `profiles_list`.
export interface ProfilesView {
  profiles: GameProfile[]
  /// Files that could not be read (English detail).
  warnings: string[]
}

/// `BufferStatus`: the buffer that records.
export interface BufferStatus {
  /// As the engine names it (`Bureau (monitor 1)`): detail only.
  target: string
  width: number
  height: number
  fps: number
  codec: Codec
  bitrate_bps: number
  seconds: number
}

/// `EngineStatus`, payload of `engine-status`.
export interface EngineStatus {
  running: boolean
  /// Why the engine does not run (English detail).
  error: string | null
  game: string | null
  game_exe: string | null
  buffer: BufferStatus | null
  /// Recording settings wait for the next start of the buffer.
  pending_settings: boolean
}

/// What `engine_request` asks, as the hotkeys would.
export type EngineRequest = 'clip' | 'screenshot' | 'toggle_buffer'

/// A window of the app.
export type WindowKind = 'library' | 'settings'
