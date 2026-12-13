// What the export panel says of the plan of the core: why Rapide is greyed,
// how much more the fast copy keeps, the tracks of the copy. The front never
// moves cuts to keyframes itself: the gap is read from the plan.

import type { Codec, EditState, ExportPlan, Preset } from '../lib/types'
import { keptMs } from './edit'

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

/// A refusal of the core: a French sentence, then its detail (often English).
export function refusal(sentence: string, detail: unknown): string {
  return `${sentence} : ${String(detail)}`
}
