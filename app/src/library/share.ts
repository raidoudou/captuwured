// Sharing in the library, without the page: the key `P`, the « Partager
// vers… » menu, the badge of a card and the lines of the « Partages » panel.

import type { IconName } from '../lib/Icon.svelte'
import { formatNumber, intl, t, tn } from '../lib/i18n.svelte'
import type {
  Config,
  MediaItem,
  MediaKind,
  ShareBatch,
  ShareDestination,
  ShareItem,
  ShareManyResult,
  ShareStage,
  ShareStartResult,
} from '../lib/types'

type Media = Pick<MediaItem, 'id' | 'kind'>

/// Tries of a share before it fails (`MAX_ATTEMPTS` of `src-tauri/src/shares.rs`).
export const SHARE_MAX_ATTEMPTS = 8

/// The stages of a share not over yet.
export const OPEN_STAGES: readonly ShareStage[] = ['pending', 'copying', 'uploading', 'linking', 'publishing']

export const isOpen = (stage: ShareStage) => OPEN_STAGES.includes(stage)

/// The destination whose title and visibility are asked first
/// (`YoutubeDialog`).
export const YOUTUBE = 'youtube'

/// The built-in ShareX uploader, always offered.
const CATBOX = 'sxcu:catbox.moe'

/// `P` (Shift or not, no other modifier): the media selected, clips or
/// screenshots, to share (several: together); else `null`. A key held
/// shares once.
export function shareShortcut(
  event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'altKey' | 'metaKey' | 'repeat'>,
  selection: readonly Media[],
): number[] | null {
  if (event.repeat) return null
  if (event.key.toLowerCase() !== 'p' || event.ctrlKey || event.altKey || event.metaKey) return null
  return selection.length ? selection.map((m) => m.id) : null
}

/// What « Partager (n) » needs: the core (`shareStartMany`,
/// `shareAcceptPublic`) and the « fichier public » dialog.
export interface ShareManyDeps {
  start: (ids: number[], destination: string | null, publicVideo: boolean | null) => Promise<ShareManyResult>
  acceptPublic: (name: string) => Promise<void>
  confirmPublic: (name: string) => Promise<boolean>
}

/// « Partager (n) »: the media `ids` together, as `requestShare` does for
/// one (the « fichier public » warning asked once for them all). `null`:
/// the user declined.
export async function requestShareMany(
  ids: number[],
  destination: string | null,
  deps: ShareManyDeps,
  publicVideo: boolean | null = null,
): Promise<ShareManyResult | null> {
  const first = await deps.start(ids, destination, publicVideo)
  if (first.kind !== 'needs_public_ok' || first.name === null) return first
  if (!(await deps.confirmPublic(first.name))) return null
  await deps.acceptPublic(first.name)
  return deps.start(ids, destination, publicVideo)
}

/// Files of a Discord message (`DISCORD_PER_MESSAGE` of
/// `src-tauri/src/shares/batch.rs`).
export const DISCORD_PER_MESSAGE = 10

/// What the library says once a batch is over: its text, and what its
/// button does (`next`: the next Discord files, `album`: a catbox.moe
/// album of its links; `null`: no button).
export function batchNotice(batch: ShareBatch): { text: string; action: 'next' | 'album' | null; label: string | null } {
  const parts: string[] = []
  if (!batch.done) {
    parts.push(t('library.notice.batch_none'))
  } else if (batch.album_url) {
    parts.push(t('library.notice.album_copied', { url: batch.album_url }))
  } else if (batch.links.length) {
    parts.push(tn('library.notice.batch_links', batch.links.length))
  } else if (batch.files_copied) {
    parts.push(
      batch.files > DISCORD_PER_MESSAGE
        ? t('library.notice.batch_files_part', {
            from: formatNumber(Math.max(1, batch.files_copied - DISCORD_PER_MESSAGE + 1)),
            to: formatNumber(batch.files_copied),
            total: formatNumber(batch.files),
          })
        : tn('library.notice.batch_files', batch.files),
    )
  }
  if (batch.done && batch.failed) parts.push(tn('library.notice.batch_failed', batch.failed))
  const text = parts.join(' · ')
  if (batch.files && batch.files_copied < batch.files) {
    const from = batch.files_copied + 1
    const to = Math.min(batch.files_copied + DISCORD_PER_MESSAGE, batch.files)
    return {
      text,
      action: 'next',
      // A single message holds them all: no range to tell.
      label:
        batch.files <= DISCORD_PER_MESSAGE
          ? t('library.notice.batch_copy_files')
          : t('library.notice.batch_next', {
              from: formatNumber(from),
              to: formatNumber(to),
              total: formatNumber(batch.files),
            }),
    }
  }
  if (batch.album && !batch.album_url) return { text, action: 'album', label: t('library.notice.album') }
  return { text, action: null, label: null }
}

/// The icon of a destination.
export const destinationIcon = (destination: string): IconName =>
  destination === 'fireshare' ? 'cloud' : destination === 'discord' ? 'copy' : destination === YOUTUBE ? 'film' : 'share'

/// The destination of the default profile (a game may set its own): only
/// the « par défaut » hint of the menu; the core resolves the real one.
export const defaultDestination = (config: Config | null): string | null =>
  config ? (config.profile.share_destination ?? config.share.default_destination) : null

/// What « Partager » needs: the core (`shareStart` or `editorShare`,
/// `shareAcceptPublic`) and the « fichier public » dialog.
export interface ShareDeps {
  /// `publicVideo`: Fireshare, public or private whatever the profile says
  /// (`null`: as it says).
  start: (id: number, destination: string | null, publicVideo: boolean | null) => Promise<ShareStartResult>
  acceptPublic: (name: string) => Promise<void>
  /// The dialog « Ce fichier sera public sur <name> »: `true` to share.
  confirmPublic: (name: string) => Promise<boolean>
}

/// « Partager » `id` to `destination` (`null`: that of its profile),
/// `publicVideo` for Fireshare (`null`: as its profile says). The core
/// decides: when it refuses for a ShareX host whose warning is not accepted
/// (`needs_public_ok`), the user is asked for that host; accepted, it is
/// saved and the share asked again. `null`: the user declined.
export async function requestShare(
  id: number,
  destination: string | null,
  deps: ShareDeps,
  publicVideo: boolean | null = null,
): Promise<ShareStartResult | null> {
  const first = await deps.start(id, destination, publicVideo)
  if (first.kind !== 'needs_public_ok' || first.name === null) return first
  if (!(await deps.confirmPublic(first.name))) return null
  await deps.acceptPublic(first.name)
  return deps.start(id, destination, publicVideo)
}

/// What the window says when « Partager » goes to a destination not
/// configured (`needs_setup`): the share settings are opened.
export const setupNotice = (name: string | null) =>
  name ? t('shares.setup_needed.named', { name }) : t('shares.setup_needed')

/// An entry of « Partager vers… ».
export interface DestinationEntry {
  id: string
  label: string
  /// Fireshare: the video made public (`true`) or left private (`false`);
  /// `null`: another destination.
  public: boolean | null
  /// Already shared there: checked.
  done: boolean
  /// On the right: `par défaut`, `public` (ShareX hosts) or nothing.
  hint: string | null
}

/// The entries of « Partager vers… »: the destinations configured, plus
/// Discord and catbox.moe, which need nothing. Fireshare comes twice, its
/// visibility chosen here: « Fireshare · publique » and « Fireshare ·
/// privée ». `defaultId`: the default destination, said as such (for
/// Fireshare, on the visibility of the default profile, `defaultPublic`).
/// `only`: the type of the media when it is alone; YouTube is for one clip,
/// connected or not (its dialog starts with the connection).
export function menuFor(
  destinations: readonly ShareDestination[],
  defaultId: string | null = null,
  defaultPublic = false,
  only: MediaKind | null = null,
): DestinationEntry[] {
  return destinations
    .filter((d) => (d.id === YOUTUBE ? only === 'clip' : d.configured || d.id === 'discord' || d.id === CATBOX))
    .flatMap((d): DestinationEntry[] => {
      if (d.id === 'fireshare') {
        return [true, false].map((pub) => ({
          id: d.id,
          label: `${d.label} · ${pub ? t('shares.visibility.public') : t('shares.visibility.private')}`,
          public: pub,
          done: d.done,
          hint: d.id === defaultId && pub === defaultPublic ? t('shares.menu.default') : null,
        }))
      }
      return [
        {
          id: d.id,
          label: d.id === 'discord' || d.id === YOUTUBE ? t(`shares.destination.${d.id}`) : d.label,
          public: null,
          done: d.done,
          hint: d.id === defaultId ? t('shares.menu.default') : d.id.startsWith('sxcu:') ? t('shares.menu.public') : null,
        },
      ]
    })
}

/// The badge of a card: `up` (« Envoi… », with the progress of its upload
/// when known; « En attente » while it waits for the game to end), `ok`
/// (« Partagé ») or `ko` (« Échec »).
export interface Badge {
  tone: 'up' | 'ok' | 'ko'
  label: string
  /// From 0 to 1; `null`: not sending yet, or not known.
  progress: number | null
}

/// What the card of `item` shows: a share of it in progress in `shares`
/// first (it comes before the media is updated), else its `upload_status`.
export function badgeFor(item: Pick<MediaItem, 'id' | 'upload_status'>, shares: readonly ShareItem[]): Badge | null {
  const open = shares.find((s) => s.media_id === item.id && isOpen(s.stage))
  if (open?.waits_for_game || open?.waits_for_account) return { tone: 'up', label: t('shares.stage.pending'), progress: null }
  if (open || item.upload_status === 'queued' || item.upload_status === 'uploading') {
    return { tone: 'up', label: t('shares.badge.sending'), progress: open?.stage === 'uploading' ? open.progress : null }
  }
  if (item.upload_status === 'done') return { tone: 'ok', label: t('shares.stage.done'), progress: null }
  if (item.upload_status === 'failed') return { tone: 'ko', label: t('shares.stage.failed'), progress: null }
  return null
}

/// The name of a stage, in the language in use.
export function stageLabel(stage: ShareStage): string {
  switch (stage) {
    case 'pending':
      return t('shares.stage.pending')
    case 'copying':
      return t('shares.stage.copying')
    case 'uploading':
      return t('shares.stage.uploading')
    case 'linking':
      return t('shares.stage.linking')
    case 'publishing':
      return t('shares.stage.publishing')
    case 'done':
      return t('shares.stage.done')
    case 'failed':
      return t('shares.stage.failed')
    case 'cancelled':
      return t('shares.stage.cancelled')
  }
}

/// The hour and minute of `ms`, local time, as the language writes them
/// (`9:04 PM`, `21:04` in French).
function clock(ms: number): string {
  return intl((code) => new Intl.DateTimeFormat(code, { timeStyle: 'short' })).format(new Date(ms))
}

/// What a line of the panel says of its share, and its color (`ok`, `ko`,
/// or `null`: the muted text).
export function shareStatus(share: ShareItem): { tone: 'ok' | 'ko' | null; text: string } {
  const { stage } = share
  if (isOpen(stage)) {
    // Held until the user signs in: no try is planned.
    if (share.waits_for_account) return { tone: null, text: t('shares.status.waits_for_account') }
    if (share.error && share.next_try_ms !== null) {
      return {
        tone: null,
        text: t('shares.status.retry_at', {
          error: share.error,
          time: clock(share.next_try_ms),
          attempt: share.attempts,
          max: SHARE_MAX_ATTEMPTS,
        }),
      }
    }
    // Held by `after_game`: nothing is sent before the game ends.
    if (share.waits_for_game) return { tone: null, text: t('shares.status.waits_for_game') }
    if (stage === 'copying' || stage === 'uploading') {
      const percent = formatNumber(Math.round(share.progress * 100) / 100, { style: 'percent' })
      return { tone: null, text: t('shares.status.progress', { stage: stageLabel(stage), percent }) }
    }
    return { tone: null, text: stageLabel(stage) }
  }
  if (stage === 'done') {
    if (share.destination === 'discord') return { tone: 'ok', text: t('shares.status.ready_to_paste') }
    const parts = [t('shares.stage.done'), share.public ? t('shares.visibility.public') : null, share.note, clock(share.updated_ms)]
    return { tone: 'ok', text: parts.filter(Boolean).join(' · ') }
  }
  if (stage === 'failed') {
    return { tone: 'ko', text: share.error ? t('shares.status.failed', { error: share.error }) : t('shares.stage.failed') }
  }
  return { tone: null, text: stageLabel(stage) }
}

/// `list` (most recent first) with `item` changed or added, `limit` at
/// most. An event older than the share known is ignored.
export function mergeShare(list: readonly ShareItem[], item: ShareItem, limit: number): ShareItem[] {
  const known = list.find((s) => s.id === item.id)
  if (known && known.updated_ms > item.updated_ms) return [...list]
  return [item, ...list.filter((s) => s.id !== item.id)].sort((a, b) => b.updated_ms - a.updated_ms).slice(0, limit)
}

/// The panel: « En cours », then « Récents », each in the order of `list`.
export function splitShares(list: readonly ShareItem[]): { open: ShareItem[]; recent: ShareItem[] } {
  return { open: list.filter((s) => isOpen(s.stage)), recent: list.filter((s) => !isOpen(s.stage)) }
}

/// What the buttons of the panel would remove from `list`: « Effacer
/// l'historique » every share over (`history`), « Retirer les
/// indisponibles » the failed and cancelled ones (`unavailable`; those whose
/// file is gone are known to the core only).
export function clearable(list: readonly ShareItem[]): { history: number; unavailable: number } {
  return {
    history: list.filter((s) => !isOpen(s.stage)).length,
    unavailable: list.filter((s) => s.stage === 'failed' || s.stage === 'cancelled').length,
  }
}

/// `list` without the shares `ids` (`shares_clear`, `shares-cleared`).
export function removeShares(list: readonly ShareItem[], ids: readonly number[]): ShareItem[] {
  const gone = new Set(ids)
  return list.filter((s) => !gone.has(s.id))
}

/// « Effacer l'historique » or « Retirer les indisponibles »: the shares
/// cleared (`clear`), dropped from the list shown (`drop`), then the list
/// read again (`reload`), so the shares beyond those shown come up. How
/// many went; a clear that fails rejects with its reason, nothing read.
export async function clearShares(
  clear: () => Promise<number[]>,
  drop: (ids: number[]) => void,
  reload: () => Promise<void>,
): Promise<number> {
  const ids = await clear()
  drop(ids)
  await reload()
  return ids.length
}

/// Where the focus goes once a clear of the panel is over: the first of
/// `buttons` (the one used first) still in the page and enabled, else
/// `heading`. The panel must keep the focus, or the library's shortcuts
/// (Suppr, E, P) would act behind it.
export function focusAfterClear<B extends { disabled: boolean; isConnected: boolean }, H>(
  buttons: readonly (B | undefined)[],
  heading: H,
): B | H {
  return buttons.find((b) => b && b.isConnected && !b.disabled) ?? heading
}
