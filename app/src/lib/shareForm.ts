// The « Partage » section of the settings window: `[share]` of
// `config.toml` and the default Fireshare visibility (`fireshare_public` of
// `[profile]`). Never a secret: the token, the password and the header
// values of the uploaders go straight to `shareSetSecret`, and the core only
// says whether each one is saved.

import type { Config, ProfileOverrides, SxcuPreview, UploaderView } from './types'

export interface ShareForm {
  /// `fireshare`, `discord` or `sxcu:<name>`.
  default_destination: string
  /// `''`: none.
  fireshare_url: string
  /// `''`: none (no account: the videos stay private).
  fireshare_user: string
  /// `fireshare_public` of `[profile]`, inherited by every game.
  fireshare_public: boolean
  discord_limit_mib: number
  upload_limit_mbps: number
}

/// The fields of `ShareForm`.
const KEYS = [
  'default_destination',
  'fireshare_url',
  'fireshare_user',
  'fireshare_public',
  'discord_limit_mib',
  'upload_limit_mbps',
] as const satisfies readonly (keyof ShareForm)[]

export function toShareForm(config: Config): ShareForm {
  return {
    default_destination: config.share.default_destination,
    fireshare_url: config.share.fireshare_url ?? '',
    fireshare_user: config.share.fireshare_user ?? '',
    fireshare_public: config.profile.fireshare_public ?? false,
    discord_limit_mib: config.share.discord_limit_mib,
    upload_limit_mbps: config.share.upload_limit_mbps,
  }
}

/// `base` with the values of `form`: `[share]` (the warnings accepted,
/// `public_ok`, stay as they are) and `fireshare_public` of `[profile]`,
/// written only once changed.
export function applyShareForm(form: ShareForm, base: Config): Config {
  const profile: ProfileOverrides = { ...base.profile }
  if (form.fireshare_public !== toShareForm(base).fireshare_public) profile.fireshare_public = form.fireshare_public
  return {
    ...base,
    profile,
    share: {
      ...base.share,
      default_destination: form.default_destination,
      fireshare_url: form.fireshare_url.trim() || null,
      fireshare_user: form.fireshare_user.trim() || null,
      discord_limit_mib: form.discord_limit_mib,
      upload_limit_mbps: form.upload_limit_mbps,
    },
  }
}

export function isShareDirty(form: ShareForm, saved: ShareForm): boolean {
  return KEYS.some((key) => form[key] !== saved[key])
}

/// The edits of `form` (from `before`) put on `after`, field by field.
export function rebaseShare(form: ShareForm, before: ShareForm, after: ShareForm): ShareForm {
  const next = { ...after }
  for (const key of KEYS) if (form[key] !== before[key]) Object.assign(next, { [key]: form[key] })
  return next
}

/// The checks of `ShareConfig::validate`, in French, by field.
export function validateShare(form: ShareForm): Record<string, string> {
  const errors: Record<string, string> = {}
  const url = urlError(form.fireshare_url.trim())
  if (url) errors.fireshare_url = url
  const limit = form.discord_limit_mib
  if (typeof limit !== 'number' || !Number.isInteger(limit) || limit < 1 || limit > 2048) {
    errors.discord_limit_mib = 'Entre 1 et 2048 Mio.'
  }
  const cap = form.upload_limit_mbps
  if (typeof cap !== 'number' || !Number.isFinite(cap) || cap < 0.1 || cap > 1000) {
    errors.upload_limit_mbps = 'Entre 0,1 et 1000 Mo/s.'
  }
  return errors
}

/// `check_fireshare_url` of the core: `http(s)://`, a host, no user name
/// or password, no whitespace. `null`: fine (an empty address included).
function urlError(url: string): string | null {
  if (url === '') return null
  const scheme = /^https?:\/\//i.exec(url)?.[0]
  if (!scheme) return 'Une adresse en https:// (ou http://).'
  const authority = url.slice(scheme.length).split(/[/?#]/)[0]
  if (authority.includes('@')) return "Sans identifiant ni mot de passe dans l'adresse."
  if (/\s/.test(url)) return "L'adresse ne doit pas contenir d'espace."
  const host = authority.replace(/:[^:\]]*$/, '')
  if (host === '') return `Il manque le nom du serveur après ${scheme.toLowerCase()}.`
  return null
}

/// An address in `http://`: the token and the password would cross the
/// network in clear.
export const httpWarning = (url: string) => url.trim().toLowerCase().startsWith('http://')

/// The Discord limits offered (verified on docs.discord.com, Task 7).
export const DISCORD_LIMITS: readonly { value: number; label: string }[] = [
  { value: 20, label: 'Gratuit (20 Mio)' },
  { value: 50, label: '50 Mio (Nitro Basic, boost niveau 2)' },
  { value: 100, label: '100 Mio (boost niveau 3)' },
  { value: 500, label: '500 Mio (Nitro)' },
]

/// `DISCORD_LIMITS`, plus the value of the file when it is another one.
export function discordLimitOptions(current: number): { value: number; label: string }[] {
  if (DISCORD_LIMITS.some((o) => o.value === current) || !Number.isFinite(current)) return [...DISCORD_LIMITS]
  return [...DISCORD_LIMITS, { value: current, label: `${current} Mio` }].sort((a, b) => a.value - b.value)
}

/// The built-in ShareX uploader.
export const CATBOX = 'sxcu:catbox.moe'

/// A destination, as the settings show it.
export function destinationLabel(destination: string): string {
  if (destination === 'fireshare') return 'Fireshare'
  if (destination === 'discord') return 'Copier pour Discord'
  return destination.startsWith('sxcu:') ? destination.slice(5) : destination
}

/// The destinations to pick from: Fireshare, Discord, catbox.moe, then the
/// uploaders imported. `current`, when it names an uploader removed since,
/// is kept (said as such) so the field shows what the file has.
export function destinationOptions(uploaders: readonly string[], current: string): { value: string; label: string }[] {
  const options = ['fireshare', 'discord', CATBOX, ...uploaders.map((name) => `sxcu:${name}`)].map((value) => ({
    value,
    label: destinationLabel(value),
  }))
  if (!options.some((o) => o.value === current)) {
    options.push({ value: current, label: `${destinationLabel(current)} (introuvable)` })
  }
  return options
}

/// The ShareX host whose « fichier public » warning is to be accepted
/// before `destination` takes the automatic uploads (`auto`); else `null`.
export function publicWarning(destination: string | undefined, auto: boolean, publicOk: readonly string[]): string | null {
  if (!auto || !destination?.startsWith('sxcu:')) return null
  const name = destination.slice(5)
  return publicOk.includes(name) ? null : name
}

/// The secret fields of an uploader not saved now (to fill in).
export const missingSecrets = (uploader: Pick<UploaderView, 'secrets' | 'secrets_saved'>) =>
  uploader.secrets.filter((field) => !uploader.secrets_saved.includes(field))

/// What the import dialog says of a `.sxcu`, before anything is written.
export function previewLines(preview: SxcuPreview): { where: string; secrets: string; warning: string | null } {
  const body = preview.body === 'multipart' ? 'formulaire (multipart)' : 'fichier brut'
  const count = preview.secrets.length
  const secrets =
    count === 0
      ? 'Aucun secret.'
      : `${count} ${count > 1 ? 'secrets' : 'secret'} (${preview.secrets.join(', ')}) ${count > 1 ? 'iront' : 'ira'} dans le Gestionnaire d'identification de Windows, jamais dans un fichier.`
  const warning = preview.builtin
    ? `${preview.name} est déjà fourni par l'application : changez le champ Name du fichier .sxcu pour l'importer sous un autre nom.`
    : preview.replaces
      ? `L'uploader ${preview.name} déjà importé sera remplacé, avec ses secrets.`
      : null
  return { where: `${preview.method} ${preview.host} · ${body}`, secrets, warning }
}

/// What « Importer un .sxcu… » needs: the file picker, the preview of the
/// core, the dialog (`true`: « Importer ») and the import.
export interface ImportDeps {
  pick: () => Promise<string | null>
  preview: (path: string) => Promise<SxcuPreview>
  confirm: (preview: SxcuPreview, path: string) => Promise<boolean>
  import: (path: string) => Promise<UploaderView>
}

export type ImportOutcome =
  | { kind: 'cancelled' }
  | { kind: 'refused'; preview: SxcuPreview }
  | { kind: 'imported'; uploader: UploaderView }

/// Pick a `.sxcu`, show what its import would do, import it only once
/// confirmed. Named like catbox.moe: shown, never imported. Errors (a file
/// the core cannot read) go to the caller.
export async function importSxcu(deps: ImportDeps): Promise<ImportOutcome> {
  const path = await deps.pick()
  if (!path) return { kind: 'cancelled' }
  const preview = await deps.preview(path)
  const confirmed = await deps.confirm(preview, path)
  if (preview.builtin) return { kind: 'refused', preview }
  if (!confirmed) return { kind: 'cancelled' }
  return { kind: 'imported', uploader: await deps.import(path) }
}