// The form of the settings window, and the way back to a `Config`: only
// what the form changed is written, every other key of the file (a key of
// `[profile]` left out, an AV1 codec, a value the form does not show) stays
// as it was.

import { formatNumber, t } from './i18n.svelte'
import { applyShareForm, rebaseShare, toShareForm, validateShare, type ShareForm } from './shareForm'
import type { AudioDevice, CleaningRules,
Codec, Config, HotkeyConfig, ProfileOverrides, Resolution, Style, Theme, Track } from './types'

/// A track and its title in the language in use (a getter: it follows a
/// change of language).
const track = (id: Track, title: () => string): { readonly track: Track; readonly title: string } => ({
  track: id,
  get title() {
    return title()
  },
})

/// `Track::ALL` with the titles of `Track::title`, in MP4 order.
export const TRACKS: readonly { readonly track: Track; readonly title: string }[] = [
  track('mix', () => t('profile.track.mix')),
  track('game', () => t('profile.track.game')),
  track('voice', () => t('profile.track.voice')),
  track('mic', () => t('profile.track.mic')),
  track('gvm', () => t('profile.track.gvm')),
]

/// The title of a track, in the language in use.
export function trackTitle(id: Track): string {
  return TRACKS.find((x) => x.track === id)?.title ?? id
}

/// The values of `Profile::builtin()` (the `[profile]` of the model, checked
/// against the contract fixture): shown for a key `[profile]` leaves out.
export const DEFAULT_PROFILE = {
  auto_buffer: true,
  bitrate_mbps: 'auto',
  buffer_seconds: 30,
  codec: 'hevc',
  fps: 60,
  mic: true,
  resolution: 'native',
  tracks: TRACKS.map((x) => x.track),
  voice: true,
} as const satisfies ProfileOverrides

/// The enlarged screenshot hotkeys and their factor, in `Config::hotkeys`
/// order.
export const HOTSAMPLE_KEYS = [
  { key: 'hotsample_x2', factor: 2 },
  { key: 'hotsample_x3', factor: 3 },
  { key: 'hotsample_x4', factor: 4 },
] as const satisfies readonly { key: keyof HotkeyConfig; factor: number }[]

/// Whether `which` is an enlarged screenshot hotkey: one that may be left
/// empty.
export function isHotsampleKey(which: keyof HotkeyConfig): boolean {
  return HOTSAMPLE_KEYS.some((x) => x.key === which)
}

/// A hotkey as the settings show it: its combination, or « None » for an
/// enlarged screenshot left without one (empty; the others always have one).
export function hotkeyText(hotkeys: HotkeyConfig, which: keyof HotkeyConfig): string {
  return hotkeys[which].trim() || t('settings.hotkeys.none')
}

/// The bitrate shown when « Auto » is turned off and none was set.
export const DEFAULT_MBPS = 50

/// The choices of « Images par seconde » (the value of the file is added
/// when it is another one).
export const FPS_CHOICES = [30, 60, 90, 120, 144, 180]

/// `exclude` with the executable of `path` (its file name: a path or a
/// name alone), or why not: empty, or already there whatever the case.
export function addExclusion(exclude: readonly string[], path: string): { list: string[] } | { error: string } {
  const exe = path.trim().split(/[\\/]/).pop()!.trim()
  if (!exe) return { error: t('settings.detection.error.no_name') }
  if (exclude.some((x) => x.toLowerCase() === exe.toLowerCase()))
    return { error: t('settings.detection.error.already', { exe }) }
  return { list: [...exclude, exe] }
}

/// The resolutions offered; « Native » is a getter, in the language in use.
export const RESOLUTIONS: readonly { readonly value: Resolution; readonly label: string }[] = [
  {
    value: 'native',
    get label() {
      return t('settings.recording.resolution.native')
    },
  },
  { value: '2160p', label: '2160p' },
  { value: '1440p', label: '1440p' },
  { value: '1080p', label: '1080p' },
  { value: '900p', label: '900p' },
  { value: '720p', label: '720p' },
]

/// The settings of the window: `config.toml`, plus « Démarrer avec Windows »
/// (the Registry) and « Déplacer les fichiers existants », which go to
/// `settings_save` beside the `Config`.
export interface SettingsForm {
  theme: Theme
  /// `windows11` or a style add-on kept after its trial (Appearance).
  style: Style
  /// `system` or a language code (`en`, `fr`, a pack's).
  language: string
  /// `[ui] anti_uwu`: the app calls itself CaptuuuRed.
  antiUwu: boolean
  /// `null`: the default folder.
  library_dir: string | null
  autostart: boolean
  /// Only meant with a new `library_dir`; unticked by default.
  moveFiles: boolean
  feedback_sound: boolean
  clipboard: boolean
  /// `[sessions]`: keep the play time, announce the session.
  playTime: boolean
  sessionNotify: boolean
  /// `[cleaning]`: what the assistant looks for.
  cleaning: CleaningRules
  /// `[remote] enabled`: the other devices of this PC may ask for clips.
  remote: boolean
  /// `[addons] check_updates`: the store read once a day at start.
  checkUpdates: boolean
  hotkeys: HotkeyConfig
  // `[profile]`, every value known.
  auto_buffer: boolean
  buffer_seconds: number
  resolution: Resolution
  fps: number
  bitrateAuto: boolean
  bitrateMbps: number
  codec: Codec
  /// The title of a track is `trackTitle(track)`: not kept in the form, so
  /// that it follows the language.
  tracks: { track: Track; on: boolean }[]
  mic: boolean
  voice: boolean
  /// `[audio]`: the microphone recorded, and where the app plays the clips;
  /// `null`: the default one of Windows.
  audioInput: AudioDevice | null
  audioOutput: AudioDevice | null
  /// Executables never taken for a game.
  exclude: string[]
  /// Partage: `[share]` and the default Fireshare visibility. No secret.
  share: ShareForm
}

/// A device of `[audio]`; its ID stands for a name that is not there.
export function deviceOf(id: string | null, name: string | null): AudioDevice | null {
  return id ? { id, name: name ?? id } : null
}

export function toForm(config: Config, autostart = false): SettingsForm {
  const p = { ...DEFAULT_PROFILE, ...config.profile }
  return {
    theme: config.ui.theme,
    style: config.ui.style,
    language: config.ui.language,
    antiUwu: config.ui.anti_uwu,
    library_dir: config.library_dir,
    autostart,
    moveFiles: false,
    feedback_sound: config.feedback_sound,
    clipboard: config.screenshots.clipboard,
    playTime: config.sessions.play_time,
    sessionNotify: config.sessions.notify,
    cleaning: { ...config.cleaning },
    remote: config.remote.enabled,
    checkUpdates: config.addons.check_updates,
    hotkeys: { ...config.hotkeys },
    auto_buffer: p.auto_buffer,
    buffer_seconds: p.buffer_seconds,
    resolution: p.resolution,
    fps: p.fps,
    bitrateAuto: p.bitrate_mbps === 'auto',
    bitrateMbps: p.bitrate_mbps === 'auto' ? DEFAULT_MBPS : p.bitrate_mbps,
    codec: p.codec,
    tracks: TRACKS.map((x) => ({ track: x.track, on: p.tracks.includes(x.track) })),
    mic: p.mic,
    voice: p.voice,
    audioInput: deviceOf(config.audio.input, config.audio.input_name),
    audioOutput: deviceOf(config.audio.output, config.audio.output_name),
    exclude: [...config.detection.exclude],
    share: toShareForm(config),
  }
}

const sameTracks = (a: SettingsForm, b: SettingsForm) => a.tracks.every((t, i) => t.on === b.tracks[i].on)

const sameBitrate = (a: SettingsForm, b: SettingsForm) =>
  a.bitrateAuto === b.bitrateAuto && (a.bitrateAuto || a.bitrateMbps === b.bitrateMbps)

/// `[audio]` with the devices of `form`, once changed.
function audioOf(form: SettingsForm, before: SettingsForm, base: Config['audio']): Config['audio'] {
  const audio = { ...base }
  if (form.audioInput?.id !== before.audioInput?.id) {
    audio.input = form.audioInput?.id ?? null
    audio.input_name = form.audioInput?.name ?? null
  }
  if (form.audioOutput?.id !== before.audioOutput?.id) {
    audio.output = form.audioOutput?.id ?? null
    audio.output_name = form.audioOutput?.name ?? null
  }
  return audio
}

/// `base` with the values of `form`. A key of `[profile]` is only written
/// when the form changed it, so a key the file leaves out stays out.
export function fromForm(form: SettingsForm, base: Config): Config {
  const before = toForm(base)
  const profile: ProfileOverrides = { ...base.profile }
  const keys = [
    'auto_buffer',
    'buffer_seconds',
    'resolution',
    'fps',
    'codec',
    'mic',
    'voice',
  ] as const
  for (const key of keys) {
    if (form[key] !== before[key]) Object.assign(profile, { [key]: form[key] })
  }
  if (!sameBitrate(form, before)) profile.bitrate_mbps = form.bitrateAuto ? 'auto' : form.bitrateMbps
  if (!sameTracks(form, before)) profile.tracks = form.tracks.filter((t) => t.on).map((t) => t.track)
  // `[share]`, and `fireshare_public` of `[profile]` once changed.
  const shared = applyShareForm(form.share, { ...base, profile })
  return {
    ...shared,
    library_dir: form.library_dir,
    feedback_sound: form.feedback_sound,
    hotkeys: { ...form.hotkeys },
    screenshots: { ...base.screenshots, clipboard: form.clipboard },
    detection: { ...base.detection, exclude: [...form.exclude] },
    audio: audioOf(form, before, base.audio),
    sessions: { ...base.sessions, play_time: form.playTime, notify: form.sessionNotify },
    cleaning: { ...form.cleaning },
    remote: { ...base.remote, enabled: form.remote },
    ui: { ...base.ui, theme: form.theme, style: form.style, language: form.language, anti_uwu: form.antiUwu },
    addons: { ...base.addons, check_updates: form.checkUpdates },
  }
}

/// The settings changed elsewhere while `form` was being edited: the edits
/// (what `form` changed from `before`, the settings it was opened with) put
/// on `after`, the settings now saved. What the user did not touch takes
/// the new value. Plain objects (snapshots), not reactive state.
export function rebase(form: SettingsForm, before: SettingsForm, after: SettingsForm): SettingsForm {
  const next = structuredClone(after)
  for (const key of Object.keys(form) as (keyof SettingsForm)[]) {
    if (key === 'hotkeys') {
      for (const which of Object.keys(form.hotkeys) as (keyof HotkeyConfig)[]) {
        if (form.hotkeys[which] !== before.hotkeys[which]) next.hotkeys[which] = form.hotkeys[which]
      }
    } else if (key === 'share') {
      next.share = rebaseShare(form.share, before.share, after.share)
    } else if (key === 'tracks') {
      form.tracks.forEach((track, i) => {
        if (track.on !== before.tracks[i].on) next.tracks[i].on = track.on
      })
    } else if (JSON.stringify(form[key]) !== JSON.stringify(before[key])) {
      Object.assign(next, { [key]: structuredClone(form[key]) })
    }
  }
  return next
}

/// A new library folder: « Déplacer les fichiers existants » starts unticked.
export function withLibraryDir(form: SettingsForm, dir: string): SettingsForm {
  return { ...form, library_dir: dir, moveFiles: false }
}

/// Whether `form` differs from the settings saved. The box « Déplacer les
/// fichiers existants » alone is no change: it goes with a new folder.
export function isDirty(form: SettingsForm, saved: SettingsForm): boolean {
  const comparable = ({ moveFiles: _, ...rest }: SettingsForm) => JSON.stringify(rest)
  return comparable(form) !== comparable(saved)
}

/// The bounds of `ProfileOverrides::validate`, and the text that says them
/// (called when the check runs: in the language in use).
const BOUNDS = {
  buffer_seconds: [1, 3600, () => t('settings.error.buffer_seconds', { min: 1, max: 3600 })],
  fps: [1, 240, () => t('settings.error.fps', { min: 1, max: 240 })],
  bitrate_mbps: [1, 1000, () => t('settings.error.bitrate', { min: 1, max: 1000 })],
} as const

/// The checks of `ProfileOverrides::validate` (same bounds), in the language
/// in use, by key: only the keys `o` sets are checked. For the default
/// profile here and the game profiles.
export function validateOverrides(o: Partial<ProfileOverrides>): Record<string, string> {
  const errors: Record<string, string> = {}
  for (const [key, [min, max, message]] of Object.entries(BOUNDS)) {
    if (!(key in o)) continue
    const value = o[key as keyof typeof BOUNDS]
    if (value === 'auto') continue
    if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max) errors[key] = message()
  }
  return errors
}

/// The errors of the form, by field (keys of `[profile]`).
export function validate(form: SettingsForm): Record<string, string> {
  return {
    ...validateShare(form.share),
    ...validateOverrides({
      buffer_seconds: form.buffer_seconds,
      fps: form.fps,
      bitrate_mbps: form.bitrateAuto ? 'auto' : form.bitrateMbps,
    }),
  }
}

/// Above this, the memory of the buffer is worth a warning.
const LARGE_BUFFER_BYTES = 2e9

/// `The buffer will use about 2.5 GB of memory` above 2 GB (powers of
/// 1 000, as `formatBytes`); `null` up to there.
export function estimateWarning(bytes: number): string | null {
  if (bytes <= LARGE_BUFFER_BYTES) return null
  return t('settings.recording.buffer.large', { size: formatNumber(Math.round(bytes / 1e8) / 10) })
}
