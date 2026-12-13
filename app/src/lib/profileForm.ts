// The game profiles of the settings window. A key a game profile leaves out
// is inherited: from `[profile]` of `config.toml`, else from the built-in
// values. The editor shows each key as inherited (with the value it gets)
// or set for this game; what is sent back is the profile's own keys only.

import { formatBufferLength, stem } from './format'
import { DEFAULT_PROFILE, TRACKS } from './settingsForm'
import type { GameProfile, ProfileOverrides } from './types'

/// A key of a profile.
export type Field = keyof ProfileOverrides

/// Where the value of a key comes from: the game profile, or the default
/// (`[profile]`, or the built-in value when `[profile]` leaves it out too).
export type Provenance = 'jeu' | 'défaut'

/// `Profile::builtin()`: `DEFAULT_PROFILE` (checked against the contract
/// fixture) plus `upload_auto`, which `Config::default()` leaves out.
export const BUILTIN: Required<ProfileOverrides> = {
  ...DEFAULT_PROFILE,
  tracks: [...DEFAULT_PROFILE.tracks],
  upload_auto: false,
}

/// The keys the editor shows, in its order. `upload_auto` (Plan 6) is not
/// one: a file that has it keeps it.
export const FIELDS: readonly { field: Exclude<Field, 'upload_auto'>; label: string }[] = [
  { field: 'auto_buffer', label: 'Buffer automatique' },
  { field: 'buffer_seconds', label: 'Durée du buffer' },
  { field: 'resolution', label: 'Résolution' },
  { field: 'fps', label: 'Images par seconde' },
  { field: 'bitrate_mbps', label: 'Débit' },
  { field: 'codec', label: 'Codec' },
  { field: 'tracks', label: 'Pistes audio' },
  { field: 'mic', label: 'Micro' },
  { field: 'voice', label: 'Voix' },
  { field: 'hotsampling', label: 'Screenshots agrandis (hotsampling)' },
  { field: 'hotsampling_factor', label: 'Facteur du hotsampling' },
]

/// The value `field` takes for the game, and where it comes from.
export function effective<F extends Field>(
  field: F,
  base: ProfileOverrides,
  game: ProfileOverrides,
): { value: Required<ProfileOverrides>[F]; from: Provenance } {
  const own = game[field]
  if (own !== undefined) return { value: own as Required<ProfileOverrides>[F], from: 'jeu' }
  const inherited = base[field]
  return { value: (inherited ?? BUILTIN[field]) as Required<ProfileOverrides>[F], from: 'défaut' }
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

/// Whether two profiles set the same keys to the same values.
export function sameOverrides(a: ProfileOverrides, b: ProfileOverrides): boolean {
  const text = (o: ProfileOverrides) =>
    JSON.stringify(Object.entries(o).sort(([x], [y]) => x.localeCompare(y)))
  return text(a) === text(b)
}

const CODECS = { hevc: 'HEVC', h264: 'H.264', av1: 'AV1' } as const
const yesNo = (on: boolean) => (on ? 'Oui' : 'Non')

/// A value, in French (`60 i/s`, `3 min`, `Auto`).
export function formatValue<F extends Field>(field: F, value: Required<ProfileOverrides>[F]): string {
  const v = value as Required<ProfileOverrides>[Field]
  switch (field) {
    case 'buffer_seconds':
      return formatBufferLength(v as number)
    case 'resolution':
      return v === 'native' ? 'Native' : String(v)
    case 'fps':
      return `${v} i/s`
    case 'bitrate_mbps':
      return v === 'auto' ? 'Auto' : `${v} Mbit/s`
    case 'codec':
      return CODECS[v as keyof typeof CODECS] ?? String(v)
    case 'tracks': {
      const tracks = v as ProfileOverrides['tracks'] & object
      if (tracks.length === 0) return 'Aucune piste'
      if (tracks.length === 1) return TRACKS.find((t) => t.track === tracks[0])?.title ?? tracks[0]
      return `${tracks.length} pistes`
    }
    case 'hotsampling_factor':
      return `×${v}`
    default:
      return yesNo(v as boolean)
  }
}

/// One chip of the list of profiles: what the game changes, in short.
function chip(field: Field, value: Required<ProfileOverrides>[Field]): string | null {
  switch (field) {
    case 'auto_buffer':
      return value ? 'Buffer auto' : 'Buffer manuel'
    case 'buffer_seconds':
      return `Durée ${formatValue(field, value as number)}`
    case 'bitrate_mbps':
      return value === 'auto' ? 'Débit auto' : `Débit ${formatValue(field, value as number)}`
    case 'mic':
      return value ? 'Avec micro' : 'Sans micro'
    case 'voice':
      return value ? 'Avec voix' : 'Sans voix'
    case 'hotsampling':
      return value ? 'Hotsampling' : 'Sans hotsampling'
    case 'hotsampling_factor':
      return `Hotsampling ${formatValue(field, value as number)}`
    case 'upload_auto':
      return null
    default:
      // `field` and `value` go together (a key and its value).
      return formatValue(field, value as never)
  }
}

/// What `game` changes from the default, in the order of the editor.
export function chips(game: ProfileOverrides): string[] {
  return FIELDS.flatMap(({ field }) => {
    const value = game[field]
    const text = value === undefined ? null : chip(field, value)
    return text ? [text] : []
  })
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

/// One or two letters for the badge of the game.
export function initials(profile: GameProfile): string {
  const words = displayName(profile)
    .split(/[\s_\-.]+/)
    .filter(Boolean)
  const letters = words.length > 1 ? words[0][0] + words[1][0] : (words[0] ?? '?').slice(0, 2)
  return letters.toUpperCase()
}

/// The profile of `exe` (case ignored, as the engine matches executables).
export function findProfile(profiles: GameProfile[], exe: string | null): GameProfile | undefined {
  if (!exe) return undefined
  const wanted = exe.toLowerCase()
  return profiles.find((p) => p.exe.toLowerCase() === wanted)
}
