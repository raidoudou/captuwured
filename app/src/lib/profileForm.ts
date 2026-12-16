// The game profiles of the settings window. A key a game profile leaves out
// is inherited: from `[profile]` of `config.toml`, else from the built-in
// values. The editor shows each key as inherited (with the value it gets)
// or set for this game; what is sent back is the profile's own keys only.

import { formatBufferLength, stem } from './format'
import { formatNumber, t, tn } from './i18n.svelte'
import { DEFAULT_PROFILE } from './settingsForm'
import { destinationLabel, publicWarning } from './shareForm'
import type { GameProfile, ProfileOverrides, Track, UploadWhen } from './types'

/// A key of a profile.
export type Field = keyof ProfileOverrides

/// Where the value of a key comes from: the game profile, or the default
/// (`[profile]`, or the built-in value when `[profile]` leaves it out too).
export type Provenance = 'game' | 'default'

/// The share keys (Plan 6), which `Config::default()` leaves out. The editor
/// shows them in their own group (`SHARE_ROWS`).
export const SHARE_FIELDS = [
  'upload_auto',
  'upload_screenshots',
  'share_destination',
  'upload_when',
  'fireshare_public',
  'share_strip_voice',
] as const satisfies readonly Field[]
type ShareField = (typeof SHARE_FIELDS)[number]

/// `Profile::builtin()`: `DEFAULT_PROFILE` (checked against the contract
/// fixture) plus the share keys. `share_destination` has no built-in value:
/// unset, a share goes to `share.default_destination`.
export const BUILTIN: Required<Omit<ProfileOverrides, 'share_destination'>> &
  Pick<ProfileOverrides, 'share_destination'> = {
  ...DEFAULT_PROFILE,
  tracks: [...DEFAULT_PROFILE.tracks],
  upload_auto: false,
  upload_screenshots: false,
  share_destination: undefined,
  upload_when: 'limited',
  fireshare_public: false,
  share_strip_voice: false,
}

// The labels below are getters: read in a template or a `$derived`, they
// follow a change of language (a text computed at module load would not).

/// The keys the editor shows, in its order.
export const FIELDS: readonly { field: Exclude<Field, ShareField>; label: string; description?: string }[] = [
  {
    field: 'auto_buffer',
    get label() {
      return t('profile.field.auto_buffer')
    },
  },
  {
    field: 'buffer_seconds',
    get label() {
      return t('profile.field.buffer_seconds')
    },
  },
  {
    field: 'resolution',
    get label() {
      return t('profile.field.resolution')
    },
  },
  {
    field: 'fps',
    get label() {
      return t('profile.field.fps')
    },
  },
  {
    field: 'bitrate_mbps',
    get label() {
      return t('profile.field.bitrate')
    },
  },
  {
    field: 'codec',
    get label() {
      return t('profile.field.codec')
    },
  },
  {
    field: 'tracks',
    get label() {
      return t('profile.field.tracks')
    },
  },
  {
    field: 'mic',
    get label() {
      return t('profile.field.mic')
    },
  },
  {
    field: 'voice',
    get label() {
      return t('profile.field.voice')
    },
  },
  {
    field: 'hotsampling_factor',
    get label() {
      return t('profile.field.hotsampling_factor')
    },
    get description() {
      return t('profile.field.hotsampling_factor.description')
    },
  },
]

/// The « Share » group of the editor, in its order (mockup, section 3).
export const SHARE_ROWS: readonly { field: ShareField; label: string; description?: string }[] = [
  {
    field: 'upload_auto',
    get label() {
      return t('profile.field.upload_auto')
    },
    get description() {
      return t('profile.field.upload_auto.description')
    },
  },
  {
    field: 'upload_screenshots',
    get label() {
      return t('profile.field.upload_screenshots')
    },
  },
  {
    field: 'share_destination',
    get label() {
      return t('profile.field.share_destination')
    },
  },
  {
    field: 'upload_when',
    get label() {
      return t('profile.field.upload_when')
    },
    get description() {
      return t('profile.field.upload_when.description')
    },
  },
  {
    field: 'fireshare_public',
    get label() {
      return t('profile.field.fireshare_public')
    },
  },
  {
    field: 'share_strip_voice',
    get label() {
      return t('profile.field.share_strip_voice')
    },
    get description() {
      return t('profile.field.share_strip_voice.description')
    },
  },
]

/// The choices of « When to upload during a game ».
export const UPLOAD_WHEN: readonly { value: UploadWhen; label: string }[] = [
  {
    value: 'limited',
    get label() {
      return t('profile.upload_when.limited')
    },
  },
  {
    value: 'after_game',
    get label() {
      return t('profile.upload_when.after_game')
    },
  },
  {
    value: 'now',
    get label() {
      return t('profile.upload_when.now')
    },
  },
]

/// `[profile]` as the games inherit it: its destination, else that of
/// `[share]` (`default_destination`). `[profile]` itself never gets one
/// from the window. Known limit: once `[profile]` sets one, a game can pick
/// another destination but not « that of `[share]` » again.
export function withShareDefault(base: ProfileOverrides, defaultDestination: string): ProfileOverrides {
  return { ...base, share_destination: base.share_destination ?? defaultDestination }
}

/// The ShareX host whose « fichier public » warning is to be accepted
/// before the game sends to it on its own (clips or captures); else `null`.
/// `base`: `withShareDefault`.
export function autoPublicWarning(
  base: ProfileOverrides,
  game: ProfileOverrides,
  publicOk: readonly string[],
): string | null {
  const auto = effective('upload_auto', base, game).value || effective('upload_screenshots', base, game).value
  return publicWarning(effective('share_destination', base, game).value, auto, publicOk)
}

/// The value `field` takes for the game, and where it comes from.
export function effective<F extends Field>(
  field: F,
  base: ProfileOverrides,
  game: ProfileOverrides,
): { value: Required<ProfileOverrides>[F]; from: Provenance } {
  const own = game[field]
  if (own !== undefined) return { value: own as Required<ProfileOverrides>[F], from: 'game' }
  const inherited = base[field]
  return { value: (inherited ?? BUILTIN[field]) as Required<ProfileOverrides>[F], from: 'default' }
}

/// `game` without `field`: inherited again.
export function setInherited(game: ProfileOverrides, field: Field): ProfileOverrides {
  const { [field]: _, ...rest } = game
  return rest
}

/// `game` with `field` set for this game.
export function setValue<F extends Field>(
  game: ProfileOverrides,
  field: F,
  value: Required<ProfileOverrides>[F],
): ProfileOverrides {
  return { ...game, [field]: Array.isArray(value) ? [...value] : value }
}

/// `game` with each of `fields` set for this game: those it inherits take
/// the value they had (nothing changes until the user edits one).
export function customizeAll(
  base: ProfileOverrides,
  game: ProfileOverrides,
  fields: readonly Field[],
): ProfileOverrides {
  return fields.reduce(
    (o, field) => (o[field] === undefined ? setValue(o, field, effective(field, base, o).value) : o),
    game,
  )
}

/// Whether two profiles set the same keys to the same values.
export function sameOverrides(a: ProfileOverrides, b: ProfileOverrides): boolean {
  const text = (o: ProfileOverrides) =>
    JSON.stringify(Object.entries(o).sort(([x], [y]) => x.localeCompare(y)))
  return text(a) === text(b)
}

const CODECS = { hevc: 'HEVC', h264: 'H.264', av1: 'AV1' } as const
const yesNo = (on: boolean) => (on ? t('common.yes') : t('common.no'))

/// The name of an audio track.
export function trackLabel(track: Track): string {
  switch (track) {
    case 'mix':
      return t('profile.track.mix')
    case 'game':
      return t('profile.track.game')
    case 'voice':
      return t('profile.track.voice')
    case 'mic':
      return t('profile.track.mic')
    case 'gvm':
      return t('profile.track.gvm')
  }
  return track
}

/// A value, in the language in use (`60 fps`, `3 min`, `Auto`).
export function formatValue<F extends Field>(field: F, value: Required<ProfileOverrides>[F]): string {
  const v = value as Required<ProfileOverrides>[Field]
  switch (field) {
    case 'buffer_seconds':
      return formatBufferLength(v as number)
    case 'resolution':
      return v === 'native' ? t('profile.value.native') : String(v)
    case 'fps':
      return t('profile.value.fps', { fps: formatNumber(v as number) })
    case 'bitrate_mbps':
      return v === 'auto' ? t('profile.value.auto') : t('profile.value.mbps', { rate: formatNumber(v as number) })
    case 'codec':
      return CODECS[v as keyof typeof CODECS] ?? String(v)
    case 'tracks': {
      const tracks = v as ProfileOverrides['tracks'] & object
      if (tracks.length === 0) return t('profile.value.no_track')
      if (tracks.length === 1) return trackLabel(tracks[0])
      return tn('profile.value.tracks', tracks.length)
    }
    case 'hotsampling_factor':
      return `×${v}`
    case 'share_destination':
      return destinationLabel(String(v))
    case 'upload_when':
      return UPLOAD_WHEN.find((w) => w.value === v)?.label ?? String(v)
    case 'fireshare_public':
      return v ? t('profile.value.public') : t('profile.value.private')
    default:
      return yesNo(v as boolean)
  }
}

/// A warning of `profiles_list`: the profile file it names and the reason
/// (English detail); `file` is `null` when it names no `.toml`.
export function splitWarning(warning: string): { file: string | null; name: string | null; reason: string } {
  const m = /^(.*?\.toml): ([\s\S]*)$/i.exec(warning)
  if (!m) return { file: null, name: null, reason: warning }
  return { file: m[1], name: m[1].split(/[\\/]/).pop()!, reason: m[2] }
}

/// The name of the game: the one of the profile, else the executable.
export function displayName(profile: GameProfile): string {
  return profile.name?.trim() || stem(profile.exe)
}

/// The profile of `exe` (case ignored, as the engine matches executables).
export function findProfile(profiles: GameProfile[], exe: string | null): GameProfile | undefined {
  if (!exe) return undefined
  const wanted = exe.toLowerCase()
  return profiles.find((p) => p.exe.toLowerCase() === wanted)
}
