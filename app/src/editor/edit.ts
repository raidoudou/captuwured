// The edit model of the front: pure functions that give a new `EditState`
// (never change the one given), and the history of Annuler / Rétablir.
// Same rules as `clipper-edit/src/model.rs` (kept parts, points inside the
// clip, gains 0..2, at least 100 ms kept): `edit.test.ts` reads the cases the
// core writes (`fixtures/kept-ranges.json`).
//
// A function that refuses a change (it would keep less than 100 ms, the
// value is not a number…) gives back the very state it was given: callers
// compare with `===` to know nothing changed.

import { t } from '../lib/i18n.svelte'
import type { AudioEdit, AudioMode, EditFormat, EditState, Quality, Track, TrackGain } from '../lib/types'

/// What must stay of a clip, as `MIN_KEPT_MS` of the core.
export const MIN_KEPT_MS = 100

/// A track whose volume can be set (the « Jeu + Voix + Micro » one never is).
export type GainTrack = 'mix' | 'game' | 'voice' | 'mic'

/// The tracks of « Pistes séparées ».
export const SEPARATE_TRACKS: readonly GainTrack[] = ['game', 'voice', 'mic']

/// A piece of the clip between two cut points (or the start, or the end).
export interface Piece {
  from: number
  to: number
  removed: boolean
}

/// The cut points inside `(start_ms, end_ms)`, sorted, without duplicates.
function points(s: EditState): number[] {
  return [...new Set(s.splits_ms.filter((p) => p > s.start_ms && p < s.end_ms))].sort((a, b) => a - b)
}

/// The pieces of the clip, from `start_ms` to `end_ms`, in order.
export function pieces(s: EditState): Piece[] {
  const bounds = [s.start_ms, ...points(s), s.end_ms]
  const out: Piece[] = []
  for (let i = 0; i + 1 < bounds.length; i++) {
    const [from, to] = [bounds[i], bounds[i + 1]]
    if (from < to) out.push({ from, to, removed: s.removed_ms.includes(from) })
  }
  return out
}

/// The kept parts `[from, to]` in ms, sorted, touching pieces merged.
export function keptRanges(s: EditState): [number, number][] {
  const kept: [number, number][] = []
  for (const { from, to, removed } of pieces(s)) {
    if (removed) continue
    const last = kept[kept.length - 1]
    if (last && last[1] === from) last[1] = to
    else kept.push([from, to])
  }
  return kept
}

/// Total kept length, in ms.
export function keptMs(s: EditState): number {
  return keptRanges(s).reduce((sum, [from, to]) => sum + (to - from), 0)
}

/// The points kept inside the clip, the removed pieces that still start on
/// `start_ms` or a point (as `tidy_cuts` of the core).
function tidy(s: EditState): EditState {
  const splits_ms = points(s)
  const starts = new Set([s.start_ms, ...splits_ms])
  const removed_ms = [...new Set(s.removed_ms.filter((r) => starts.has(r)))].sort((a, b) => a - b)
  return { ...s, splits_ms, removed_ms }
}

/// `next` when it keeps enough of the clip, else `s` (refused).
function enough(s: EditState, next: EditState): EditState {
  return keptMs(next) >= MIN_KEPT_MS ? next : s
}

const whole = (ms: number) => Math.round(ms)

/// The index of the piece under `ms` (the end belongs to the last piece),
/// `null` outside the clip as cut.
export function pieceAt(s: EditState, ms: number): number | null {
  const list = pieces(s)
  const i = list.findIndex((p) => ms >= p.from && ms < p.to)
  if (i >= 0) return i
  return list.length > 0 && ms === s.end_ms ? list.length - 1 : null
}

/// « Début ici »: the clip starts at `ms`. The first piece keeps its state:
/// removed if the piece the start lands in was (or, moved earlier, if the
/// first piece was).
export function setStart(s: EditState, ms: number): EditState {
  if (!Number.isFinite(ms)) return s
  const start = Math.min(Math.max(0, whole(ms)), s.end_ms - MIN_KEPT_MS)
  if (start === s.start_ms || start < 0) return s
  let firstRemoved: boolean
  if (start < s.start_ms) {
    firstRemoved = s.removed_ms.includes(s.start_ms)
  } else {
    const i = pieceAt(s, start)
    firstRemoved = i !== null && pieces(s)[i].removed
  }
  const removed = s.removed_ms.filter((r) => r !== s.start_ms)
  if (firstRemoved) removed.push(start)
  return enough(s, tidy({ ...s, start_ms: start, removed_ms: removed }))
}

/// « Fin ici »: the clip ends at `ms`.
export function setEnd(s: EditState, ms: number): EditState {
  if (!Number.isFinite(ms)) return s
  const end = Math.max(Math.min(s.source.duration_ms, whole(ms)), s.start_ms + MIN_KEPT_MS)
  if (end === s.end_ms || end > s.source.duration_ms) return s
  return enough(s, tidy({ ...s, end_ms: end }))
}

/// « Couper ici »: a point at `ms`. Nothing outside `(start, end)` or on a
/// point already there; a removed piece split gives two removed pieces.
export function splitAt(s: EditState, ms: number): EditState {
  if (!Number.isFinite(ms)) return s
  const at = whole(ms)
  if (at <= s.start_ms || at >= s.end_ms || s.splits_ms.includes(at)) return s
  const i = pieceAt(s, at)
  const removed = i !== null && pieces(s)[i].removed ? [...s.removed_ms, at] : s.removed_ms
  return tidy({ ...s, splits_ms: [...s.splits_ms, at], removed_ms: removed })
}

/// « Retirer ce passage » / « Rétablir ce passage ». Refused when less than
/// 100 ms would stay.
export function toggleRemoved(s: EditState, piece: number): EditState {
  const p = pieces(s)[piece]
  if (!p) return s
  const removed_ms = p.removed ? s.removed_ms.filter((r) => r !== p.from) : [...s.removed_ms, p.from]
  return enough(s, tidy({ ...s, removed_ms }))
}

function setTrack(s: EditState, track: GainTrack, change: Partial<TrackGain>): EditState {
  const audio: AudioEdit = { ...s.audio, [track]: { ...s.audio[track], ...change } }
  if (track !== 'mix') audio.mode = 'separate'
  return { ...s, audio }
}

/// The volume of a track, from 0 to 2. Touching Jeu, Voix or Micro goes to
/// « Pistes séparées ».
export function setGain(s: EditState, track: GainTrack, gain: number): EditState {
  if (!Number.isFinite(gain)) return s
  return setTrack(s, track, { gain: Math.min(2, Math.max(0, gain)) })
}

/// Mutes a track or not; same rule of mode as `setGain`.
export function setMuted(s: EditState, track: GainTrack, muted: boolean): EditState {
  return setTrack(s, track, { muted })
}

export function setAudioMode(s: EditState, mode: AudioMode): EditState {
  return s.audio.mode === mode ? s : { ...s, audio: { ...s.audio, mode } }
}

/// The format. A preset belongs to a format: another kind of format goes
/// back to its built-in preset (`preset: null`).
export function setFormat(s: EditState, format: EditFormat): EditState {
  if (JSON.stringify(s.format) === JSON.stringify(format)) return s
  return format.kind === s.format.kind ? { ...s, format } : { ...s, format, preset: null }
}

/// The preset of the export (`null`: the built-in one of the format).
export function setPreset(s: EditState, preset: string | null): EditState {
  return s.preset === preset ? s : { ...s, preset }
}

export function setQuality(s: EditState, quality: Quality): EditState {
  return s.quality === quality ? s : { ...s, quality }
}

/// The mode actually heard with the tracks the clip has: no Jeu, Voix nor
/// Micro → « Son d'origine »; no Mix → « Pistes séparées ».
export function activeMode(mode: AudioMode, present: readonly Track[]): AudioMode {
  const hasMix = present.includes('mix')
  const hasSeparate = SEPARATE_TRACKS.some((t) => present.includes(t))
  if (!hasSeparate) return 'original'
  if (!hasMix) return 'separate'
  return mode
}

/// The gain of each track present, as the player applies it: the tracks of
/// the other mode and the muted ones at 0.
export function effectiveGains(audio: AudioEdit, present: readonly Track[]): Partial<Record<GainTrack, number>> {
  const mode = activeMode(audio.mode, present)
  const gains: Partial<Record<GainTrack, number>> = {}
  for (const track of present) {
    if (track === 'gvm') continue
    const heard = mode === 'original' ? track === 'mix' : track !== 'mix'
    const { gain, muted } = audio[track]
    gains[track] = heard && !muted ? gain : 0
  }
  return gains
}

const ASPECTS: [string, number][] = [
  ['32:9', 32 / 9],
  ['21:9', 64 / 27],
  ['16:9', 16 / 9],
  ['16:10', 16 / 10],
  ['3:2', 3 / 2],
  ['4:3', 4 / 3],
  ['5:4', 5 / 4],
  ['1:1', 1],
  ['9:16', 9 / 16],
]

/// `21:9`, `16:9`… within 2 % (3440×1440 and 2560×1080 are both « 21:9 »),
/// else the size.
export function aspectName(width: number, height: number): string {
  if (width <= 0 || height <= 0) return ''
  const ratio = width / height
  const near = ASPECTS.find(([, r]) => Math.abs(ratio - r) / r <= 0.02)
  return near ? near[0] : `${width}×${height}`
}

/// The label of the preview: `Original 21:9`, `Vertical 9:16 · crop`…
export function formatTag(format: EditFormat, width: number, height: number): string {
  switch (format.kind) {
    case 'original':
      return format.crop
        ? t('editor.format.tag.cropped', { aspect: aspectName(format.crop.w, format.crop.h) })
        : t('editor.format.tag.original', { aspect: aspectName(width, height) }).trim()
    case 'vertical_crop':
      return t('editor.format.tag.vertical_crop')
    case 'vertical_blur':
      return t('editor.format.tag.vertical_blur')
  }
}

/// Annuler / Rétablir: the last 100 states (the present included).
export class History<T> {
  static readonly LIMIT = 100
  #states: T[]
  #at = 0

  constructor(initial: T) {
    this.#states = [initial]
  }

  get present(): T {
    return this.#states[this.#at]
  }

  get canUndo(): boolean {
    return this.#at > 0
  }

  get canRedo(): boolean {
    return this.#at < this.#states.length - 1
  }

  /// A new state: what could be redone is forgotten.
  push(state: T): void {
    this.#states = this.#states.slice(0, this.#at + 1)
    this.#states.push(state)
    if (this.#states.length > History.LIMIT) this.#states.splice(0, this.#states.length - History.LIMIT)
    this.#at = this.#states.length - 1
  }

  /// The present state changed again (one more step of the same arrow key):
  /// one entry for the whole series. What could be redone is forgotten.
  replace(state: T): void {
    this.#states = this.#states.slice(0, this.#at + 1)
    this.#states[this.#at] = state
  }

  undo(): T {
    if (this.canUndo) this.#at--
    return this.present
  }

  redo(): T {
    if (this.canRedo) this.#at++
    return this.present
  }

  /// Another clip, or « Tout réinitialiser »: a history of one state.
  reset(state: T): void {
    this.#states = [state]
    this.#at = 0
  }
}
