// What the export panel says of the plan of the core: why Rapide is greyed,
// how much more the fast copy keeps, the tracks of the copy. The front never
// moves cuts to keyframes itself: the gap is read from the plan.

import type { Codec, Container, EditState, ExportEvent, ExportPlan, Preset, ShareItem, ShareStartResult } from '../lib/types'
import { isOpen, setupNotice, shareStatus } from '../library/share'
import { keptMs } from './edit'
import { formatClock } from './timeline'

/// Below this, a gap is not worth saying (the plan rounds µs down to ms).
const NOTICEABLE_MS = 50

/// `400` → `0,4 s`, `12000` → `12 s`.
export function seconds(ms: number): string {
  const tenths = Math.round(ms / 100) / 10
  return `${String(tenths).replace('.', ',')} s`
}

/// The gap of the fast mode: the start moved back to its keyframe, and, when
/// a passage is removed, every restart too (each kept part starts on the
/// keyframe before it). Read from the plan: its length against the cuts asked.
export function fastGap(plan: ExportPlan, edit: EditState): string[] {
  if (plan.quality !== 'fast') return []
  const atStart = plan.start_extra_ms
  const inAll = Math.max(0, plan.duration_ms - keptMs(edit))
  const lines: string[] = []
  if (atStart >= NOTICEABLE_MS) lines.push(`+${seconds(atStart)} au début`)
  if (inAll - atStart >= NOTICEABLE_MS) {
    lines.push(`+${seconds(inAll)} en tout (chaque reprise part de l’image clé d’avant)`)
  }
  return lines
}

/// Why the core gives no fast export (`plan.fast_allowed` false), as
/// `plan_export` decides it.
export function fastRefusal(edit: EditState, preset: Preset | undefined, codec: Codec | null): string {
  if (edit.container === 'webm') return 'Le WebM est toujours réencodé en AV1.'
  if (edit.container === 'gif') return 'Un GIF est toujours recalculé.'
  if (edit.container === 'm4a') return 'L’audio seul est toujours réencodé.'
  if (edit.format.kind !== 'original') return 'Les formats verticaux sont toujours réencodés.'
  if (edit.format.crop) return 'Un rognage demande un réencodage.'
  if (preset && (preset.codec !== 'same' || preset.width || preset.height || preset.video_bitrate_bps)) {
    return 'Ce préréglage demande un réencodage.'
  }
  if (!codec) return 'Le codec de ce clip ne permet pas l’export rapide.'
  return 'Ce clip ne permet pas l’export rapide (images B, ou pas d’images clés lisibles).'
}

export function codecName(codec: Codec): string {
  return { h264: 'H.264', hevc: 'HEVC', av1: 'AV1' }[codec]
}

/// The « Fichier » choices of the export panel, MP4 (the default) first.
export const CONTAINERS: readonly { value: Container; label: string }[] = [
  { value: 'mp4', label: 'MP4' },
  { value: 'mkv', label: 'MKV' },
  { value: 'webm', label: 'WebM (AV1)' },
  { value: 'gif', label: 'GIF animé' },
  { value: 'm4a', label: 'Audio seul (M4A)' },
]

/// Highest frame rate of a GIF (`GIF_FPS` of `plan.rs`): a slower clip keeps its own.
const GIF_FPS = 15

/// The extension of a copy in `container`, without the dot.
export function extension(container: Container): string {
  return container
}

/// What the copy will be: `3440×1440 · HEVC · 1:11.0 · 3 pistes : Mix, Jeu,
/// Micro`; a GIF `480×200 · GIF · 15 i/s · sans son · 0:12.0`; the sound
/// alone `Audio seul · AAC · 0:42.0 · Mix`. The plan does not carry the frame
/// rate: a GIF's is that of the clip (`fps`, `[num, den]`) up to 15.
export function describeCopy(plan: ExportPlan, fps?: [number, number]): string {
  const clock = formatClock(plan.duration_ms)
  if (!plan.has_video) {
    const tracks = plan.audio.map((t) => t.title).join(', ')
    return `Audio seul · ${plan.audio_codec === 'opus' ? 'Opus' : 'AAC'} · ${clock} · ${tracks}`
  }
  const size = `${plan.width}×${plan.height}`
  if (plan.container === 'gif') {
    const [num, den] = fps ?? [GIF_FPS, 1]
    const rate = num > 0 && den > 0 && num < GIF_FPS * den ? Math.round((num / den) * 10) / 10 : GIF_FPS
    return `${size} · GIF · ${String(rate).replace('.', ',')} i/s · sans son · ${clock}`
  }
  return `${size} · ${codecName(plan.codec)} · ${clock} · ${describeTracks(plan)}`
}

/// `3 pistes : Mix, Jeu, Micro`, `1 piste : Mix`, `sans son`.
export function describeTracks(plan: ExportPlan): string {
  const n = plan.audio.length
  if (n === 0) return 'sans son'
  return `${n} ${n > 1 ? 'pistes' : 'piste'} : ${plan.audio.map((t) => t.title).join(', ')}`
}

/// Whether two edits cut the clip the same way (the sound aside): the parts
/// a plan made for `a` are those of `b`.
export function sameCuts(a: EditState | null, b: EditState | null): boolean {
  if (!a || !b) return false
  if (a === b) return true
  const cuts = (s: EditState) => JSON.stringify({ ...s, audio: null })
  return cuts(a) === cuts(b)
}

/// Counts the `editor-export` events. The app starts its export thread before
/// `editor_export` answers, so a quick `done` or `failed` can come first: the
/// provisional « running » shown at the answer must not cover it.
export class ExportEvents {
  #count = 0

  /// An event came.
  seen(): void {
    this.#count++
  }

  /// Before `editor_export` is called.
  mark(): number {
    return this.#count
  }

  /// No event since `mark`: the provisional status may be shown.
  quietSince(mark: number): boolean {
    return this.#count === mark
  }
}

/// The copy « Partager » shares (`editor_share`): that of an export done,
/// once in the library; else `null` (nothing offered).
export function shareOffer(event: ExportEvent): number | null {
  return event.phase === 'done' ? event.copy_id : null
}

/// The share the banner follows after `share-changed` brought `item`: the
/// last changed of the copy `copyId` (that of the banner). An older event of
/// the share followed is ignored; a share of another copy is dropped.
export function followShare(current: ShareItem | null, item: ShareItem, copyId: number | null): ShareItem | null {
  if (copyId === null) return null
  const kept = current?.media_id === copyId ? current : null
  if (item.media_id !== copyId) return kept
  if (kept && kept.updated_ms > item.updated_ms) return kept
  return item
}

/// The line of the share under the banner: its text, its color (`ok`, `ko`,
/// or `null`: the muted text), the progress of its copy or upload (`null`:
/// no bar), and whether it can still be cancelled.
export interface ShareLine {
  tone: 'ok' | 'ko' | null
  text: string
  progress: number | null
  open: boolean
}

export function shareLine(share: ShareItem): ShareLine {
  const label = share.destination_label
  if (isOpen(share.stage)) {
    const waiting = share.error !== null && share.next_try_ms !== null
    const status = shareStatus(share).text
    const moving = !waiting && !share.waits_for_game && (share.stage === 'copying' || share.stage === 'uploading')
    return {
      tone: null,
      text: `Partage vers ${label} : ${waiting ? status : status.charAt(0).toLowerCase() + status.slice(1)}`,
      progress: moving ? share.progress : null,
      open: true,
    }
  }
  if (share.stage === 'done') {
    const text =
      share.destination === 'discord'
        ? 'Copie pour Discord prête à coller'
        : share.url
          ? [`Lien copié : ${share.url}`, share.public ? 'publique' : null, share.note].filter(Boolean).join(' · ')
          : `Partagé vers ${label}`
    return { tone: 'ok', text, progress: null, open: false }
  }
  if (share.stage === 'failed') {
    const text = share.error ? `Échec du partage vers ${label} : ${share.error}` : `Échec du partage vers ${label}`
    return { tone: 'ko', text, progress: null, open: false }
  }
  return { tone: null, text: `Partage vers ${label} annulé`, progress: null, open: false }
}

/// What « Partager » says when nothing was sent (`already_done`: the link,
/// for Discord the copy, is on the clipboard again; `needs_setup`: the
/// destination is to be configured, the share settings open); `null`
/// otherwise (the share is followed by its events, or the user declined).
export function shareAnswer(result: ShareStartResult | null): string | null {
  if (result?.kind === 'needs_setup') return setupNotice(result.name)
  if (result?.kind !== 'already_done') return null
  return result.url ? `Lien copié : ${result.url}` : 'Copie remise dans le presse-papier'
}

/// A refusal of the core: a French sentence, then its detail (often English).
export function refusal(sentence: string, detail: unknown): string {
  return `${sentence} : ${String(detail)}`
}
