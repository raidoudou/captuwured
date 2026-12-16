// The form of the settings window, and the way back to a `Config`: only
// what the form changed is written, every other key of the file (a key of
// `[profile]` left out, an AV1 codec, a value the form does not show) stays
// as it was.

import { applyShareForm, rebaseShare, toShareForm, validateShare, type ShareForm } from './shareForm'
import type { Codec, Config, HotkeyConfig, ProfileOverrides, Resolution, Theme, Track } from './types'

/// `Track::ALL` with the titles of `Track::title`, in MP4 order.
export const TRACKS: readonly { track: Track; title: string }[] = [
  { track: 'mix', title: 'Mix' },
  { track: 'game', title: 'Jeu' },
  { track: 'voice', title: 'Voix' },
  { track: 'mic', title: 'Micro' },
  { track: 'gvm', title: 'Jeu + Voix + Micro' },
]

/// The values of `Profile::builtin()` (the `[profile]` of the model, checked
/// against the contract fixture): shown for a key `[profile]` leaves out.
export const DEFAULT_PROFILE = {
  auto_buffer: true,
  bitrate_mbps: 'auto',
  buffer_seconds: 120,
  codec: 'hevc',
  fps: 60,
  hotsampling_factor: 2,
  mic: true,
  resolution: 'native',
  tracks: TRACKS.map((t) => t.track),
  voice: true,
} as const satisfies ProfileOverrides

/// A hotkey as the settings show it: its combination, or « Aucun » for the
/// enlarged screenshot left without one (empty; the others always have one).
export function hotkeyText(hotkeys: HotkeyConfig, which: keyof HotkeyConfig): string {
  return hotkeys[which].trim() || 'Aucun'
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
  if (!exe) return { error: "Aucun nom d'exécutable." }
  if (exclude.some((x) => x.toLowerCase() === exe.toLowerCase())) return { error: `${exe} est déjà dans la liste.` }
  return { list: [...exclude, exe] }
}

export const RESOLUTIONS: readonly { value: Resolution; label: string }[] = [
  { value: 'native', label: "Native (celle de l'écran)" },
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
  /// `system` or a language code (`en`, `fr`, a pack's).
  language: string
  /// `null`: the default folder.
  library_dir: string | null
  autostart: boolean
  /// Only meant with a new `library_dir`; unticked by default.
  moveFiles: boolean
  feedback_sound: boolean
  clipboard: boolean
  hotkeys: HotkeyConfig
  // `[profile]`, every value known.
  auto_buffer: boolean
  buffer_seconds: number
  resolution: Resolution
  fps: number
  bitrateAuto: boolean
  bitrateMbps: number
  codec: Codec
  tracks: { track: Track; title: string; on: boolean }[]
  mic: boolean
  voice: boolean
  /// For the enlarged screenshot hotkey.
  hotsampling_factor: number
  /// Executables never taken for a game.
  exclude: string[]
  /// Partage: `[share]` and the default Fireshare visibility. No secret.
  share: ShareForm
}

export function toForm(config: Config, autostart = false): SettingsForm {
  const p = { ...DEFAULT_PROFILE, ...config.profile }
  return {
    theme: config.ui.theme,
    language: config.ui.language,
    library_dir: config.library_dir,
    autostart,
    moveFiles: false,
    feedback_sound: config.feedback_sound,
    clipboard: config.screenshots.clipboard,
    hotkeys: { ...config.hotkeys },
    auto_buffer: p.auto_buffer,
    buffer_seconds: p.buffer_seconds,
    resolution: p.resolution,
    fps: p.fps,
    bitrateAuto: p.bitrate_mbps === 'auto',
    bitrateMbps: p.bitrate_mbps === 'auto' ? DEFAULT_MBPS : p.bitrate_mbps,
    codec: p.codec,
    tracks: TRACKS.map((t) => ({ ...t, on: p.tracks.includes(t.track) })),
    mic: p.mic,
    voice: p.voice,
    hotsampling_factor: p.hotsampling_factor,
    exclude: [...config.detection.exclude],
    share: toShareForm(config),
  }
}

const sameTracks = (a: SettingsForm, b: SettingsForm) => a.tracks.every((t, i) => t.on === b.tracks[i].on)

const sameBitrate = (a: SettingsForm, b: SettingsForm) =>
  a.bitrateAuto === b.bitrateAuto && (a.bitrateAuto || a.bitrateMbps === b.bitrateMbps)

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
    'hotsampling_factor',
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
    ui: { ...base.ui, theme: form.theme, language: form.language },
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

const BOUNDS = {
  buffer_seconds: [1, 3600, 'Entre 1 et 3600 secondes.'],
  fps: [1, 240, 'Entre 1 et 240 images par seconde.'],
  bitrate_mbps: [1, 1000, 'Entre 1 et 1000 Mbit/s.'],
  hotsampling_factor: [2, 4, 'Un facteur de 2 à 4.'],
} as const

/// The checks of `ProfileOverrides::validate` (same bounds), in French, by
/// key: only the keys `o` sets are checked. For the default profile here and
/// the game profiles.
export function validateOverrides(o: Partial<ProfileOverrides>): Record<string, string> {
  const errors: Record<string, string> = {}
  for (const [key, [min, max, message]] of Object.entries(BOUNDS)) {
    if (!(key in o)) continue
    const value = o[key as keyof typeof BOUNDS]
    if (value === 'auto') continue
    if (typeof value !== 'number' || !Number.isInteger(value) || value < min || value > max) errors[key] = message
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
      hotsampling_factor: form.hotsampling_factor,
    }),
  }
}

/// Above this, the memory of the buffer is worth a warning.
const LARGE_BUFFER_BYTES = 2e9

/// `Le buffer occupera environ 3 Go de mémoire` above 2 Go (powers of 1 000,
/// as `formatBytes`); `null` up to there.
export function estimateWarning(bytes: number): string | null {
  if (bytes <= LARGE_BUFFER_BYTES) return null
  const gigabytes = String(Math.round(bytes / 1e8) / 10).replace('.', ',')
  return `Le buffer occupera environ ${gigabytes} Go de mémoire`
}
