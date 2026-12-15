// The game profiles of the settings window. A key a game profile leaves out
// is inherited: from `[profile]` of `config.toml`, else from the built-in
// values. The editor shows each key as inherited (with the value it gets)
// or set for this game; what is sent back is the profile's own keys only.

import { formatBufferLength, stem } from './format'
import { DEFAULT_PROFILE, TRACKS } from './settingsForm'
import { destinationLabel, publicWarning } from './shareForm'
import type { GameProfile, ProfileOverrides, UploadWhen } from './types'

/// A key of a profile.
export type Field = keyof ProfileOverrides

/// Where the value of a key comes from: the game profile, or the default
/// (`[profile]`, or the built-in value when `[profile]` leaves it out too).
export type Provenance = 'jeu' | 'défaut'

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

/// The keys the editor shows, in its order.
export const FIELDS: readonly { field: Exclude<Field, ShareField>; label: string; description?: string }[] = [
  { field: 'auto_buffer', label: 'Buffer automatique' },
  { field: 'buffer_seconds', label: 'Durée du buffer' },
  { field: 'resolution', label: 'Résolution' },
  { field: 'fps', label: 'Images par seconde' },
  { field: 'bitrate_mbps', label: 'Débit' },
  { field: 'codec', label: 'Codec' },
  { field: 'tracks', label: 'Pistes audio' },
  { field: 'mic', label: 'Micro' },
  { field: 'voice', label: 'Voix' },
  {
    field: 'hotsampling_factor',
    label: 'Facteur de la capture agrandie',
    description: 'Utilisé par la touche de capture agrandie. ×3 et ×4 peuvent faire planter certains jeux.',
  },
]

/// The « Partage » group of the editor, in its order (mockup, section 3).
export const SHARE_ROWS: readonly { field: ShareField; label: string; description?: string }[] = [
  {
    field: 'upload_auto',
    label: 'Envoyer chaque clip automatiquement',
    description: 'Le lien arrive dans le presse-papier sans autre geste.',
  },
  { field: 'upload_screenshots', label: 'Envoyer chaque capture automatiquement' },
  { field: 'share_destination', label: 'Destination' },
  {
    field: 'upload_when',
    label: "Moment de l'envoi pendant la partie",
    description: '« Débit limité » protège votre ping.',
  },
  { field: 'fireshare_public', label: 'Visibilité sur Fireshare' },
  {
    field: 'share_strip_voice',
    label: 'Retirer ma voix et mon micro',
    description: 'La copie envoyée garde seulement le son du jeu.',
  },
]

/// The choices of « Moment de l'envoi pendant la partie ».
export const UPLOAD_WHEN: readonly { value: UploadWhen; label: string }[] = [
  { value: 'limited', label: 'Débit limité' },
  { value: 'after_game', label: 'Après la partie' },
  { value: 'now', label: 'Tout de suite' },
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
    case 'share_destination':
      return destinationLabel(String(v))
    case 'upload_when':
      return UPLOAD_WHEN.find((w) => w.value === v)?.label ?? String(v)
    case 'fireshare_public':
      return v ? 'Publique' : 'Privée'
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
