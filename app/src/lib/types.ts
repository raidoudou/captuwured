// The JSON the core sends and receives: copies of the Rust structures
// serialized (crates `clipper-core`, `clipper-library`, app `src-tauri`).
// Kept in step by the contract test: `src-tauri/src/commands/contract.rs`
// writes `fixtures/*.json`, `contract.test.ts` checks them against these
// types. A Rust `Option` is `| null`, except in `ProfileOverrides`, whose
// unset keys are left out (`?:`).

/// `MediaKind`.
export type MediaKind = 'clip' | 'screenshot'

/// `clipper_edit::ImageFormat`: the formats a screenshot is exported to
/// (« Exporter en… »; the PNG stays the original).
export type ImageFormat = 'jpeg' | 'webp'

/// `UploadStatus` (Plan 6; always `none` before).
export type UploadStatus = 'none' | 'queued' | 'uploading' | 'done' | 'failed'

/// `ShownToast` (`toasts.rs`): a card of the notification window.
export interface ShownToast {
  id: number
  title: string
  body: string
  /// It tells an error.
  error: boolean
  /// The clip or screenshot announced, once indexed.
  item: MediaItem | null
  /// Announces a clip or a screenshot (`item` may not be there yet).
  media: boolean
  /// The session it tells (`Your session`): its button opens it.
  session: string | null
  /// The executable just taken for a game: a button says it is not one.
  not_game: string | null
  /// The game recorded, or the one of the media; `null` for the desktop.
  /// Its icon may come later, or never (a protected process).
  game: { name: string; icon: ExeIcon | null } | null
  /// How long the card stays, in ms (`lifetime` of `toasts.rs`).
  lifetime_ms: number
}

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
  /// Starred by the user.
  favourite: boolean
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
  /// The favourites alone.
  favourites?: boolean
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

/// `AssignResult` of `library_assign_game`: the media now in the game, and
/// those left where they were.
export interface AssignResult {
  moved: MediaItem[]
  kept: KeptMedia[]
}

/// `Cover`: the image the user picked for a game (`coverUrl`).
export interface Cover {
  key: string
  mtime_ms: number
}

/// `ExeIcon`: the icon of a game's .exe, 64 px (`exeIconUrl`).
export interface ExeIcon {
  key: string
  mtime_ms: number
}

/// `GameTile` of `library_game_tiles`: a tile of the page Jeux. `latest`:
/// its latest clip, else its latest screenshot. A game with a profile and
/// no media has a tile too (`count` 0). `exe`: the executable of its
/// profile; `icon`: that executable's icon, once extracted.
export interface GameTile {
  game: string
  count: number
  bytes: number
  latest: MediaItem | null
  cover: Cover | null
  exe: string | null
  icon: ExeIcon | null
}

/// `SessionGame`: a game of a session, with its icon once extracted.
export interface SessionGame {
  game: string
  icon: ExeIcon | null
}

/// `SessionLook`: how a session is told.
export type SessionLook = 'film' | 'skyline' | 'polaroids'

/// `SoundAsk`: a clip in the sound of an evening, `length_ms` of it from
/// `start_ms` (`null`: where its extract starts by default), at `at_ms`.
export interface SoundAsk {
  id: number
  start_ms: number | null
  length_ms: number
  at_ms: number
}

/// `FileKind`: what an evening is made into, besides an image.
export type RecapKind = 'video' | 'gif'

/// `RecapEvent`, the event `session-recap`: where the file of an evening is.
export interface RecapEvent {
  token: string
  phase: 'waiting' | 'running' | 'done' | 'failed' | 'cancelled'
  /// Of the encoding, from 0 to 1.
  progress: number
  /// Size of the file, once done.
  bytes: number | null
  /// Whether it is under the limit of Discord, once done.
  fits: boolean | null
  error: string | null
}

/// `SessionSummary`: an evening of play in the list of the page Sessions.
/// Times are local, `YYYY-MM-DD HH:MM:SS`.
export interface SessionSummary {
  /// Its start: it changes when its first media is deleted (`session_get`
  /// still finds it).
  id: string
  start: string
  end: string
  /// Time played; `null` when it was not recorded.
  seconds: number | null
  /// In the order they were played.
  games: SessionGame[]
  clips: number
  screenshots: number
  /// Up to 4 of its captures, spread over it.
  covers: MediaItem[]
}

/// `Stretch`: a part of a session spent on one game.
export interface SessionStretch {
  game: string
  start: string
  end: string
  /// `false`: known from its media only.
  recorded: boolean
}

/// `SessionDetail`: a session with all it holds.
export interface SessionDetail extends SessionSummary {
  stretches: SessionStretch[]
  /// Oldest first, without the copies.
  media: MediaItem[]
  /// The ids of the edited, vertical and Discord copies of its media.
  copies: number[]
}

/// `PeriodKind`: a week goes from Monday to Sunday.
export type PeriodKind = 'week' | 'month' | 'year'

/// `PeriodGame`: what was done of one game in a period.
export interface PeriodGame {
  game: string
  /// `null`: none of its time was recorded.
  seconds: number | null
  clips: number
  screenshots: number
  /// Never seen before, while other games were.
  new: boolean
  icon: ExeIcon | null
}

/// `Bucket`: a bar of the chart of a period, a day or a month of a year.
export interface PeriodBucket {
  /// First and last day, `YYYY-MM-DD`.
  start: string
  end: string
  seconds: number
  captures: number
  /// The game most played in it.
  game: string | null
}

/// `PeriodRecap`: the recap of a week, a month or a year.
export interface PeriodRecap {
  kind: PeriodKind
  /// First and last day, `YYYY-MM-DD`.
  from: string
  to: string
  /// The nearest day with something in it before and after it.
  previous: string | null
  next: string | null
  /// Time played; `null` when none was recorded.
  seconds: number | null
  /// The first day whose time was recorded, when it is after `from`.
  played_since: string | null
  /// Days with a play or a capture.
  days: number
  /// The most played first.
  games: PeriodGame[]
  clips: number
  screenshots: number
  favourites: number
  /// The hour of the day most played.
  hour: number | null
  chart: PeriodBucket[]
  /// Its session most played.
  biggest: SessionSummary | null
  /// Up to 60 of its captures, oldest first, the favourites among them.
  media: MediaItem[]
}

/// `AppUpdate` of `app_update_get` / `app_update_check` and of the event
/// `app-update`: a newer version of the app, announced by its latest release.
export interface AppUpdate {
  version: string
  /// The version running.
  current: string
  /// The notes of the release (Markdown), when it has some.
  notes: string | null
}

/// `UpdateProgress` of the event `app-update-progress`: the download of the
/// update, `downloaded` bytes of `total` when known.
export interface UpdateProgress {
  downloaded: number
  total: number | null
}

/// `AudioDevice`: a microphone or an output, by the ID Windows gives it.
export interface AudioDevice {
  id: string
  name: string
}

/// `AudioDevicesView` of `audio_devices`: those plugged in now, by name.
export interface AudioDevicesView {
  inputs: AudioDevice[]
  outputs: AudioDevice[]
}

/// `RunningProgram` of `running_programs`: a program with a window. The
/// game the engine follows comes first, `current`.
export interface RunningProgram {
  exe: string
  title: string
  current: boolean
  icon: ExeIcon | null
}

/// `DeleteResult` of `library_delete`.
export interface DeleteResult {
  deleted: number[]
  kept: KeptMedia[]
  /// What `library_undelete` takes them back with; `null`: it cannot.
  undo: number | null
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
export type Resolution = 'native' | '720p' | '900p' | '1080p' | '1440p' | '2160p'

/// `Bitrate`: `"auto"` or whole Mbit/s.
export type Bitrate = 'auto' | number

/// `Theme`: one of the four themes the app ships, `auto` (not chosen
/// yet; the app chooses it at its first launch), or an installed theme
/// add-on in one of its modes.
export type BuiltinTheme = 'auto' | 'system-light' | 'system-dark' | 'captuwured-light' | 'captuwured-dark'
export type AddonTheme = `addon:${string}:${'light' | 'dark'}`
export type Theme = BuiltinTheme | AddonTheme

/// `Style`: the style (skin) of the windows: Windows 11, built in, or an
/// installed style add-on.
export type Style = 'windows11' | `addon:${string}`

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
  /// Share every saved clip automatically.
  upload_auto?: boolean
  /// Share every screenshot automatically.
  upload_screenshots?: boolean
  /// `fireshare`, `discord` or `sxcu:<name>`; unset everywhere: `share.default_destination`.
  share_destination?: string
  upload_when?: UploadWhen
  /// Fireshare videos made public once sent.
  fireshare_public?: boolean
  /// Share copies without the voice and the mic (game track only).
  share_strip_voice?: boolean
}

/// `UploadWhen`: what an upload does while a game runs (capped, waits for
/// the end of the game, full speed).
export type UploadWhen = 'limited' | 'after_game' | 'now'

/// `ShareConfig`: `[share]` of `config.toml`. Never a secret.
export interface ShareConfig {
  /// `fireshare`, `discord` or `sxcu:<name>`.
  default_destination: string
  /// `http(s)://…`.
  fireshare_url: string | null
  fireshare_user: string | null
  /// Discord's file size limit, MiB (1 to 2048).
  discord_limit_mib: number
  /// Upload cap while a game runs, MB/s (0.1 to 1000).
  upload_limit_mbps: number
  /// `.sxcu` uploaders whose "public file" warning was accepted.
  public_ok: string[]
  /// Kept by the core alone (the windows ask `youtubeStatus` and
  /// `youtubeDraft`): the name of the channel, and who could see the last
  /// video, never public.
  youtube_channel: string | null
  youtube_visibility: 'unlisted' | 'private' | null
}

/// `HotkeyConfig`, in the form `Alt+F10`.
export interface HotkeyConfig {
  clip: string
  screenshot: string
  toggle_buffer: string
  /// Screenshots 2, 3 or 4 times as large as the screen (hotsampling).
  /// Empty: no hotkey (only these three may be).
  hotsample_x2: string
  hotsample_x3: string
  hotsample_x4: string
}

/// `[cleaning]`: what the cleaning assistant proposes to remove. `old_months`
/// and `large_mb` (10^6 bytes): 0 when age, or size, does not count.
export interface CleaningRules {
  duplicates: boolean
  poor: boolean
  old_months: number
  large_mb: number
}

/// `Reason`: why a media is proposed. The first three are duplicates, and
/// `tiny`, `short` and `blank` poor ones.
export type CleaningReason = 'same_file' | 'same_moment' | 'alike' | 'old' | 'tiny' | 'short' | 'blank' | 'large'

/// `Suggestion` of `cleaning_find`.
export interface CleaningSuggestion {
  item: MediaItem
  reasons: CleaningReason[]
  /// The one to keep, of a duplicate.
  same_as: MediaItem | null
}

/// `Config`: `config.toml`. Payload of `config-changed`.
export interface Config {
  /// `null`: the default folder.
  library_dir: string | null
  feedback_sound: boolean
  hotkeys: HotkeyConfig
  screenshots: { clipboard: boolean }
  detection: { exclude: string[] }
  /// `[audio]`: the devices chosen (IDs), and their names when they were;
  /// `null`: the default ones of Windows. `input`: the microphone recorded;
  /// `output`: where the app plays the clips.
  audio: { input: string | null; input_name: string | null; output: string | null; output_name: string | null }
  /// The default profile, inherited by every game.
  profile: ProfileOverrides
  share: ShareConfig
  /// `language`: `system` (that of Windows) or a code (`en`, `fr`, a pack's).
  /// `style`: `windows11` (built in) or `addon:<id>`.
  /// `onboarded`: the welcome screens were seen or skipped (`false`: the
  /// window opens on them).
  /// `anti_uwu`: the app calls itself CaptuuuRed.
  ui: { theme: Theme; style: Style; language: string; anti_uwu: boolean; onboarded: boolean }
  /// `play_time`: keep when games run; `notify`: announce the session
  /// after the game; `look`: how a session is told; `recap_sound`: whether
  /// its video has the sound of the clips.
  sessions: { play_time: boolean; notify: boolean; look: SessionLook; recap_sound: boolean }
  cleaning: CleaningRules
  /// `[remote]`: the link of the other devices of this PC.
  remote: { enabled: boolean }
  /// `[addons]`: `catalogue` (a local folder read instead of the store) and
  /// `last_check` (`YYYY-MM-DD`) only when set.
  addons: { check_updates: boolean; catalogue?: string; last_check?: string }
}

/// `LanguageChoice`: a language of the Settings list.
export interface LanguageChoice {
  code: string
  /// Its own name (`English`, `Français`).
  name: string
}

/// `LanguageView` of `language_get`; payload of `language-changed`.
export interface LanguageView {
  /// The language in use.
  code: string
  /// The language `system` stands for now.
  system: string
  /// English, French, then the packs.
  languages: LanguageChoice[]
  /// The texts of `code`, by key.
  catalog: Record<string, string>
  /// The English texts, for the keys `catalog` lacks.
  fallback: Record<string, string>
  /// « Anti-UwU »: the texts already have the other name (`appName`).
  anti_uwu: boolean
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

/// A page of the window. `editor` shown this way shows its clip, if any;
/// `editorOpen` shows it on a clip.
export type Page = 'library' | 'games' | 'sessions' | 'editor' | 'settings' | 'addons'

/// `AppNavigate`: the page the window is asked to show.
export interface AppNavigate {
  page: Page
}

// The editor (crate `clipper-edit`, commands `editor_*`).

/// `SourceStamp`: the version of the file an edit was made on.
export interface SourceStamp {
  bytes: number
  mtime_ms: number
  duration_ms: number
}

/// `Rect`, in pixels of the clip.
export interface Rect {
  x: number
  y: number
  w: number
  h: number
}

/// `Format`: the clip's own framing (cropped or not), a fixed 9:16 frame
/// cut out of it (`center_x` from 0 to 1 across the width), or the whole
/// image over a blurred copy of itself.
export type EditFormat =
  | { kind: 'original'; crop: Rect | null }
  | { kind: 'vertical_crop'; center_x: number }
  | { kind: 'vertical_blur' }

/// `FormatKind`.
export type FormatKind = EditFormat['kind']

/// `TrackGain`: `gain` from 0 to 2 (0 to 200 %).
export interface TrackGain {
  gain: number
  muted: boolean
}

/// `AudioMode`: « Son d'origine » (the Mix alone) or « Pistes séparées ».
export type AudioMode = 'original' | 'separate'

/// `AudioEdit`.
export interface AudioEdit {
  mode: AudioMode
  mix: TrackGain
  game: TrackGain
  voice: TrackGain
  mic: TrackGain
}

/// `Quality` of an export: packet copy, or re-encoding.
export type Quality = 'fast' | 'precise'

/// `LookValues`: the sliders of a look, each at its neutral value when it
/// changes nothing: `exposure` 0 (−2 to 2 stops), `contrast`, `saturation`
/// and `vibrance` 0 (−1 to 1), `temperature` 6500 (2000 to 12000 K),
/// `sharpness`, `vignette` and `grain` 0 (0 to 1).
export interface LookValues {
  exposure: number
  contrast: number
  saturation: number
  vibrance: number
  temperature: number
  sharpness: number
  vignette: number
  grain: number
}

/// `LookView`: a look to choose. `name` is what an edit keeps in
/// `look_name` (a built-in look's is English, whatever the language);
/// `label` is what is shown.
export interface LookView {
  name: string
  label: string
  builtin: boolean
  values: LookValues
}

/// `LookLeftOut`: a file of the looks folder that is no look to choose, by
/// its file name, with the reason in the language in use.
export interface LookLeftOut {
  file: string
  reason: string
}

/// `LooksView` of `looks_list`: the built-in looks, then the user's own, and
/// the files of the looks folder left out.
export interface LooksView {
  looks: LookView[]
  left_out: LookLeftOut[]
}

/// `OverlayImage`: an image of the overlays folder, by the file name an
/// overlay keeps, with its content as a `data:image/png;base64,` URL.
export interface OverlayImage {
  file: string
  data_url: string
}

/// `PieceSpeed`: the speed of the piece that starts at `start_ms`
/// (`start_ms` of the edit or a point of `splits_ms`): 0.25, 0.5, 0.75,
/// 1.5, 2, 3 or 4. A piece at speed 1 is not listed.
export interface PieceSpeed {
  start_ms: number
  speed: number
}

/// `OverlayContent`: a text (`font` one of Segoe UI, Segoe UI Black,
/// Bahnschrift, Consolas, Georgia, Impact; `color` a `#RRGGBB`; at most 200
/// characters), an image of the overlays folder by its file name, or the
/// name of the game and the date of the clip.
export type OverlayContent =
  | { kind: 'text'; text: string; font: string; bold: boolean; color: string; shadow: boolean }
  | { kind: 'image'; file: string }
  | { kind: 'game_date' }

/// `Overlay`: something drawn over the pictures of the copy. `x` and `y`
/// (0 to 1) are its centre in the output frame, `width` (0.02 to 1) its
/// width as a share of the frame's, `opacity` goes from 0 to 1.
export interface Overlay {
  content: OverlayContent
  x: number
  y: number
  width: number
  opacity: number
}

/// `EditState`: everything the user set on one clip (`version` is 1). The
/// clip from `start_ms` to `end_ms` is split at every point of `splits_ms`;
/// `removed_ms` lists the starts (`start_ms` or a point) of the pieces
/// taken out.
export interface EditState {
  version: number
  source: SourceStamp
  start_ms: number
  end_ms: number
  splits_ms: number[]
  removed_ms: number[]
  format: EditFormat
  audio: AudioEdit
  quality: Quality
  /// `null`: the built-in preset of the format.
  preset: string | null
  /// The core reads an edit saved before it could be chosen as `mp4`.
  container: Container
  /// The sliders of the look: what counts. Neutral in an edit saved before
  /// the looks (as every field below has its default there).
  look: LookValues
  /// Name of the look chosen, for the page; `null`: none.
  look_name: string | null
  /// Fades from and to black and silence: 0 (none), 250, 500, 1000 or 2000.
  fade_in_ms: number
  fade_out_ms: number
  /// Whether the loudness of the copy is normalised.
  normalize: boolean
  /// The pieces played at another speed than 1, sorted by `start_ms`.
  speeds: PieceSpeed[]
  /// At most 8.
  overlays: Overlay[]
  /// The positions of a vertical frame that moves, sorted by `at_ms`, at
  /// most 200; none: it stays at the `center_x` of the format.
  frame_keys: FrameKey[]
}

/// `FrameKey`: the centre of the vertical frame (0 to 1 across the width)
/// at a moment of the clip.
export interface FrameKey {
  at_ms: number
  center_x: number
}

/// `Container` of an exported copy: `mp4` (the default, the only one the
/// library indexes), `mkv`, `webm` (AV1 + Opus), `gif` (no sound) or `m4a`
/// (the sound alone).
export type Container = 'mp4' | 'mkv' | 'webm' | 'gif' | 'm4a'

/// `AudioCodec` of the tracks of a copy: Opus in a WebM, else AAC.
export type AudioCodec = 'aac' | 'opus'

/// `PresetCodec`: `same` is the codec of the clip.
export type PresetCodec = 'same' | 'h264' | 'hevc'

/// `PresetAudio`.
export type PresetAudio = 'all_tracks' | 'mix_only'

/// `Preset`: what an export produces, besides the edit. A `null` is
/// computed from the clip and the format. `max_duration_s` only warns
/// (`ExportPlan.warnings`). `max_size_mb`: the largest size of the copy, in
/// MiB (the bitrate, then the size of the pictures, follow it); the
/// built-in presets for Discord have the limit of the settings.
export interface Preset {
  name: string
  format: FormatKind
  width: number | null
  height: number | null
  codec: PresetCodec
  video_bitrate_bps: number | null
  max_duration_s: number | null
  max_size_mb: number | null
  audio: PresetAudio
  /// One of the user's: it may be deleted.
  own: boolean
}

/// `PresetFile`: a preset to save (`editor_save_preset`), as a preset file
/// is written; what is left out is that of the format's built-in preset.
export interface PresetFile {
  name: string
  format: FormatKind
  width?: number | null
  height?: number | null
  codec?: PresetCodec | null
  video_bitrate_mbps?: number | null
  max_duration_s?: number | null
  max_size_mb?: number | null
  audio?: 'mix' | 'all' | null
}

/// `OutTrack`: one audio track of an exported copy.
export interface OutTrack {
  title: string
  track: Track
  /// `[stream index, gain]` of the tracks of the clip summed.
  sources: [number, number][]
  default: boolean
}

/// `ExportPlan` of `editor_plan`: everything an export would write. Shown
/// as is: the front never moves cuts to keyframes itself.
export interface ExportPlan {
  /// The quality used: `precise` whenever fast is not allowed.
  quality: Quality
  fast_allowed: boolean
  /// `[from, to]` of the parts of the clip written, in µs; in fast mode,
  /// their starts moved back to keyframes.
  segments_us: [number, number][]
  /// How much earlier than asked the copy starts (fast mode).
  start_extra_ms: number
  /// Removed passages the fast mode keeps anyway (too short).
  removals_dropped: number
  duration_ms: number
  width: number
  height: number
  codec: Codec
  video_bitrate_bps: number
  video_filter: string
  /// Empty in a GIF.
  audio: OutTrack[]
  audio_codec: AudioCodec
  /// `false` for an M4A (`width` and `height` are then 0).
  has_video: boolean
  container: Container
  faststart: boolean
  /// Name of the copy, without ` (2)` and without extension.
  file_stem: string
  /// French, ready to be shown.
  warnings: string[]
}

/// `TrackView`: one audio track of the clip loaded in the editor.
export interface TrackView {
  track: Track
  /// The track alone, for an `<audio crossorigin="anonymous">`.
  url: string
  /// 1 000 levels from 0 to 255 over the length of the clip.
  waveform: number[]
}

/// `CommandError`: the error of a command that says what happened by a code
/// (`editor_load`, `editor_export`), with its text in the language in use.
/// Other commands fail with the text alone.
export interface CommandError {
  /// `null`: a plain error, to show.
  code: string | null
  message: string
}

/// `EditorView` of `editor_load`. The URLs (`edit` protocol) are those of
/// this load only: another `editor_load` makes them answer 404.
export interface EditorView {
  item: MediaItem
  duration_ms: number
  width: number
  height: number
  /// `[numerator, denominator]`.
  fps: [number, number]
  /// `null`: a codec the app does not encode.
  codec: Codec | null
  /// The clip itself, for the muted `<video>`.
  source_url: string
  /// 12 pictures side by side in one JPEG, 72 px high (404 if not made).
  filmstrip_url: string
  /// In the order Mix, Jeu, Voix, Micro; only those the clip has.
  tracks: TrackView[]
  state: EditState
  /// What to tell the user when the saved settings had to change.
  warning: string | null
  /// The built-in presets (one per format), then the user's own
  /// (`%APPDATA%\Captuwured\presets\*.toml`) by name.
  presets: Preset[]
}

// The screenshot editor (`image_edit` of `clipper-edit`, commands
// `image_editor_*`).

/// `ImageStamp`: the version of the screenshot an edit was made on, with
/// its size in pixels.
export interface ImageStamp {
  bytes: number
  mtime_ms: number
  width: number
  height: number
}

/// `ImageScale`: the size of the copy against the screenshot cropped.
export type ImageScale = 'original' | 'half' | 'third' | 'quarter' | 'double'

/// `ImageOutput`: the file of the copy (only a PNG is indexed).
export type ImageOutput = 'png' | 'jpeg' | 'webp'

/// `ImageEditState`: everything the user set on one screenshot (`version`
/// is 1). `crop` and `blurs` are in pixels of the screenshot; the overlays
/// are placed in the frame of the copy.
export interface ImageEditState {
  version: number
  source: ImageStamp
  crop: Rect | null
  /// At most 16, inside the screenshot.
  blurs: Rect[]
  look: LookValues
  look_name: string | null
  /// At most 8.
  overlays: Overlay[]
  scale: ImageScale
  output: ImageOutput
}

/// `ImageEditorView` of `image_editor_load`. `url` (`edit` protocol) is the
/// whole screenshot, unedited, as a JPEG at most 1 600 px wide: what the
/// crop and the zones are drawn on.
export interface ImageEditorView {
  id: number
  name: string
  width: number
  height: number
  url: string
  state: ImageEditState
  looks: LookView[]
  /// For the overlay « game and date ».
  game: string
  taken_at: string
  warning: string | null
}

/// What `image_editor_export` answers: the PNG copy as the library indexed
/// it, or the path of a copy it does not index (JPEG, WebP).
export type ImageExport = MediaItem | string

/// Payload of `editor-load`: the clip the editor window is to load.
export interface EditorLoad {
  id: number
}

/// Payload of `editor-proxy-progress`: from 0 to 1.
export interface ProxyProgress {
  progress: number
}

/// Where an export is: `waiting` for the buffer to stop (two AMF sessions
/// cannot run together), `running`, then `done`, `failed` or `cancelled`.
export type ExportPhase = 'waiting' | 'running' | 'done' | 'failed' | 'cancelled'

/// Payload of `editor-export`. One export at a time, for the whole app: it
/// goes on when the editor closes.
export interface ExportEvent {
  /// The clip exported (the original).
  media_id: number
  phase: ExportPhase
  /// From 0 to 1, never going back; 1 when done.
  progress: number
  /// The copy, once done.
  path: string | null
  /// The copy in the library, once done (`null`: not indexed yet).
  copy_id: number | null
  /// Why it failed (an English detail after the colon); once done, why the
  /// original that was to be replaced was not.
  error: string | null
  /// Once done: the copy took the place of the original (`copy_id` is then
  /// `media_id`).
  replaced: boolean
}

/// Payload of `session-select`: the session the window is to show.
export interface SessionSelect {
  id: string
}

/// Payload of `library-select`: the media the library window is to select.
export interface LibrarySelect {
  id: number
}

// The shares (commands `share_*`, `shares_list`, `editor_share`).

/// `ShareStage`: `pending` (asked), `copying` (its share copy waits or is
/// written), `uploading`, `linking` (Fireshare: waiting for the server to
/// publish it), `publishing` (Fireshare: made public), then `done`, `failed`
/// or `cancelled`.
export type ShareStage =
  | 'pending'
  | 'copying'
  | 'uploading'
  | 'linking'
  | 'publishing'
  | 'done'
  | 'failed'
  | 'cancelled'

/// `ShareItem`: a line of the « Partages » panel; payload of `share-changed`.
export interface ShareItem {
  id: number
  media_id: number
  /// File name of the media, extension included.
  media_name: string
  /// `fireshare`, `discord`, `youtube` or `sxcu:<name>`.
  destination: string
  /// As shown: `Fireshare`, `Discord` or the name of the uploader.
  destination_label: string
  stage: ShareStage
  /// From 0 to 1, within the stage.
  progress: number
  /// Why it failed, or why it waits for another try (French).
  error: string | null
  /// What to tell beside the link (the video stayed private…).
  note: string | null
  url: string | null
  attempts: number
  /// When it is tried again, ms since the Unix epoch.
  next_try_ms: number | null
  updated_ms: number
  /// A Fireshare video asked public that did not stay private.
  public: boolean
  /// Held until the game ends (`after_game`): its upload has not started.
  waits_for_game: boolean
  /// A video for YouTube, held until the user signs in again.
  waits_for_account: boolean
  /// Open and still possible to cancel: a video YouTube has whole is not.
  can_cancel: boolean
}

/// `StartKind` of a `ShareStartResult`.
export type ShareStartKind = 'queued' | 'already_done' | 'in_progress' | 'needs_public_ok' | 'needs_setup'

/// `ShareStartResult` of `share_start` and `editor_share`. `already_done`:
/// nothing was sent, the link (Discord: the copy) is on the clipboard again.
/// `needs_public_ok`: nothing asked, a ShareX host whose « fichier public »
/// warning is to be accepted first (`shareAcceptPublic(name)`), then the
/// share asked again. `needs_setup`: nothing asked, « Partager » goes to a
/// destination not configured (`name`): the share settings are opened.
export interface ShareStartResult {
  kind: ShareStartKind
  /// The share queued or in progress; `null` when already done or refused.
  share_id: number | null
  /// The link copied again (`already_done`, not Discord).
  url: string | null
  /// The uploader whose warning is to be accepted (`needs_public_ok`), or
  /// the destination to configure (`needs_setup`).
  name: string | null
}

/// `ShareManyResult`: what « Partager (n) » did. `queued`: one share per
/// media, as the batch `batch`, whose end comes as `onShareBatchDone`;
/// `needs_public_ok` and `needs_setup`: nothing asked, as for one media.
export interface ShareManyResult {
  kind: 'queued' | 'needs_public_ok' | 'needs_setup'
  batch: number | null
  /// How many shares it has.
  count: number
  name: string | null
}

/// `BatchView`: a batch of shares over (`share-batch-done`).
export interface ShareBatch {
  batch: number
  done: number
  /// Failed, cancelled or not asked.
  failed: number
  /// In the order of the selection; on the clipboard, one per line.
  links: string[]
  /// Files ready for Discord, and how many were copied so far (10 at a time).
  files: number
  files_copied: number
  /// Every link is a catbox.moe file: they can make an album.
  album: boolean
  album_url: string | null
}

/// `Phase` of the YouTube account. `absent`: a build without the key of
/// YouTube, where nothing of it shows; `waiting`: the browser is open on the
/// page of Google; `sign_in_again`: Google ended the access.
export type YoutubePhase = 'absent' | 'signed_out' | 'waiting' | 'connected' | 'sign_in_again'

/// `YoutubeStatus` of `youtube_status` and the other `youtube_*`; payload of
/// `youtube-changed`.
export interface YoutubeStatus {
  phase: YoutubePhase
  /// The name of the channel, known once a video was sent.
  channel: string | null
  /// How the last sign-in or the last disconnection failed.
  message: string | null
}

export type YoutubeVisibility = 'public' | 'unlisted' | 'private'

/// `SoundChoice`: the game, the voices and the microphone; the Mix, all the
/// sound of the PC; the game alone.
export type SoundChoice = 'voices' | 'everything' | 'game'

/// `YoutubeDraft` of `youtube_draft`: what the dialog of a clip starts with.
export interface YoutubeDraft {
  title: string
  description: string
  visibility: YoutubeVisibility
  /// Empty for a copy made by the app: it keeps its own sound.
  sounds: SoundChoice[]
  sound: SoundChoice | null
  /// The profile wants no voice, and the clip has no game track.
  sound_missing: boolean
  /// Over 15 minutes.
  long: boolean
}

/// `VideoMeta`: what is said of a video.
export interface VideoMeta {
  title: string
  description: string
  visibility: YoutubeVisibility
  made_for_kids: boolean
}

/// `YoutubePage`: the pages `youtube_link` opens in the browser.
export type YoutubePage = 'terms' | 'privacy'

/// `DestinationView`: a destination of the share menu.
export interface ShareDestination {
  /// `fireshare`, `discord`, `youtube` or `sxcu:<name>`.
  id: string
  label: string
  /// Usable now (Fireshare: address and token saved; YouTube: connected;
  /// uploader: its secrets).
  configured: boolean
  /// The media asked about is already shared there.
  done: boolean
  /// A ShareX uploader whose « fichier public » warning is to be accepted
  /// first (`shareAcceptPublic`).
  needs_public_ok: boolean
}

/// `UploaderView`: a ShareX uploader imported. Never a secret value.
export interface UploaderView {
  name: string
  /// Where it sends, without its query.
  url: string
  /// Names of its secret fields (`shareSetSecret('uploader/<name>/<field>', …)`).
  secrets: string[]
  /// Those of `secrets` saved in the Credential Manager now (names only).
  secrets_saved: string[]
  /// The name of the add-on it comes from (removed from Add-ons, not in
  /// Sharing); `null`: imported by hand.
  addon: string | null
}

/// `SxcuPreview` of `share_preview_sxcu`: what importing a `.sxcu` would
/// do, read without writing anything. Never a secret value.
export interface SxcuPreview {
  name: string
  /// Scheme and host only (`https://host[:port]`).
  host: string
  /// `POST` or `PUT`.
  method: string
  body: 'multipart' | 'binary'
  /// Names of the secret fields its import would save.
  secrets: string[]
  /// Named like the built-in catbox.moe: the import is refused.
  builtin: boolean
  /// An uploader of that name is imported already: replaced.
  replaces: boolean
}

/// `ShareSettingsView` of `share_settings`: whether each secret is saved,
/// never its value.
export interface ShareSettingsView {
  config: ShareConfig
  fireshare_token_set: boolean
  fireshare_password_set: boolean
  /// Imported, by name (catbox.moe is built in and not listed).
  uploaders: UploaderView[]
}

/// `TokenCheck`: what the check of the Fireshare token found.
export type TokenCheck =
  | { status: 'ok'; username: string; images_enabled: boolean }
  | { status: 'error'; message: string }

/// `LoginCheck`: the Fireshare account (`skipped`: no account, password or address).
export type LoginCheck = 'ok' | 'mfa' | 'bad' | 'skipped' | 'error'

/// `FireshareTest` of `share_test_fireshare`.
export interface FireshareTest {
  token: TokenCheck
  login: LoginCheck
  /// Why the login is not `ok` (French), when it was checked.
  message: string | null
}

/// Keys `shareSetSecret` takes: the Fireshare token and password, and the
/// secret fields of an imported uploader.
export type SecretKey = 'fireshare/token' | 'fireshare/password' | `uploader/${string}/${string}`


// Add-ons.

/// The types of add-on (`style` and `tool` are reserved: none yet).
export type AddonType = 'theme' | 'sharing' | 'language' | 'style' | 'tool'

/// Where an add-on installed came from: the store, or a file (« Not
/// verified », never updated from the store).
export type AddonOrigin = 'store' | 'file'

/// `InstalledItem`: an add-on installed, as Add-ons › Installed shows it.
export interface InstalledAddon {
  id: string
  /// In the language in use when the add-on has it.
  name: string
  type: AddonType
  version: string
  author: string
  description: string
  origin: AddonOrigin
  /// The newer version of the store (as last read), if any.
  update: string | null
  /// The theme or the language in use.
  in_use: boolean
  /// Something to know, in the language in use.
  note: string | null
  /// `http://thumb.localhost/addon/<id>@<version>`, if it has a preview.
  preview: string | null
}

/// `InstalledView` of `addons_installed`, and payload of `addons-changed`.
export interface InstalledView {
  addons: InstalledAddon[]
  /// How many have an update (the badge).
  updates: number
}

/// What the store offers for an add-on.
export type StoreAvailability = 'install' | 'installed' | 'update' | 'needs_app'

/// `StoreItem`: an add-on of the store.
export interface StoreAddon {
  id: string
  name: string
  type: AddonType
  version: string
  author: string
  description: string
  /// Of the download, in bytes.
  size: number
  /// `http://thumb.localhost/addon-store/<id>@<version>`, if any.
  preview: string | null
  availability: StoreAvailability
  /// The version of Captuwured it needs (`needs_app`).
  needs: string | null
}

/// `StoreView` of `addons_store`.
export interface StoreView {
  addons: StoreAddon[]
}

/// `FileInstallPreview` of `addon_inspect_file`: the file read and checked,
/// nothing installed.
export interface FileInstallPreview {
  id: string
  name: string
  type: AddonType
  version: string
  author: string
  description: string
  /// The add-on of that id installed now: the install replaces it.
  replaces: { name: string; version: string; origin: AddonOrigin } | null
  /// Of the file shown: `addon_install_file` installs it only if it is
  /// still that one.
  sha256: string
}

/// `ThemeTokensView` of `addon_theme_tokens`: the colours of one mode of a
/// theme add-on, over the built-in theme `base`.
export interface ThemeTokensView {
  base: 'system-light' | 'system-dark'
  tokens: Record<string, string>
}

/// `ThemeChoice` of `addons_themes`: a theme add-on and its modes.
export interface ThemeChoice {
  id: string
  name: string
  modes: { light: ThemeTokensView | null; dark: ThemeTokensView | null }
}

/// `StyleChoice` of `addons_styles`: a style add-on installed.
export interface StyleChoice {
  id: string
  name: string
  version: string
  /// Made for the style contract of this app: else it cannot be chosen.
  contract_ok: boolean
  /// `http://thumb.localhost/addon/<id>@<version>`, if it has a preview.
  preview: string | null
  /// It ships a matching theme (listed with the themes, same id).
  has_theme: boolean
  origin: AddonOrigin
}

/// `StyleCssView` of `addon_style_css`: its CSS, files pointed to
/// `http://thumb.localhost/style/<id>@<version>/`, all of it in `@layer style`.
export interface StyleCssView {
  id: string
  version: string
  css: string
}