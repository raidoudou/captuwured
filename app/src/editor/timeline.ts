// The maths of the timeline: positions on screen, positions after the cuts,
// the ruler. Times in ms unless said otherwise.

import type { EditState } from '../lib/types'
import { keptRanges } from './edit'

/// Kept parts of the clip, `[from, to]` in ms, sorted.
export type Ranges = readonly (readonly [number, number])[]

/// The x of `ms` on a timeline `width` px wide for a clip of `duration` ms.
export function msToX(ms: number, width: number, duration: number): number {
  return duration > 0 ? (ms / duration) * width : 0
}

/// The position under `x`, in whole ms, inside the clip.
export function xToMs(x: number, width: number, duration: number): number {
  if (width <= 0) return 0
  return Math.round(Math.min(duration, Math.max(0, (x / width) * duration)))
}

/// A part of the clip played at another speed than 1 (a piece, in source
/// ms).
export interface SpeedSpan {
  from: number
  to: number
  speed: number
}

/// The speed at `ms` (1 outside every span).
export function speedAtIn(spans: readonly SpeedSpan[], ms: number): number {
  return spans.find((s) => ms >= s.from && ms < s.to)?.speed ?? 1
}

/// How long `[from, to]` of the source lasts in the copy, at the speeds of
/// `spans`.
function playedMs(from: number, to: number, spans: readonly SpeedSpan[]): number {
  let out = to - from
  for (const s of spans) {
    const overlap = Math.min(to, s.to) - Math.max(from, s.from)
    if (overlap > 0) out += overlap / s.speed - overlap
  }
  return out
}

/// Where `sourceMs` falls in the copy: what is kept before it, at the speed
/// of each piece.
export function outputMsIn(ranges: Ranges, sourceMs: number, spans: readonly SpeedSpan[] = []): number {
  let out = 0
  for (const [from, to] of ranges) {
    if (sourceMs >= to) out += playedMs(from, to, spans)
    else if (sourceMs > from) out += playedMs(from, sourceMs, spans)
  }
  return out
}

/// The next kept position from `ms` (itself when kept), `null` after the
/// last kept part.
export function nextKeptIn(ranges: Ranges, ms: number): number | null {
  for (const [from, to] of ranges) {
    if (ms < from) return from
    if (ms < to) return ms
  }
  return null
}

/// Length of the copy, at the speed of each piece.
export function totalMs(ranges: Ranges, spans: readonly SpeedSpan[] = []): number {
  return ranges.reduce((sum, [from, to]) => sum + playedMs(from, to, spans), 0)
}

/// What makes the copy last otherwise than the clip (`durationMs`): pieces
/// cut, speeds on kept pieces, both, or nothing (`null`).
export type LengthChange = 'cuts' | 'speed' | 'cuts_speed'

export function lengthChange(ranges: Ranges, spans: readonly SpeedSpan[], durationMs: number): LengthChange | null {
  const kept = totalMs(ranges)
  const cut = kept !== durationMs
  const sped = totalMs(ranges, spans) !== kept
  if (cut && sped) return 'cuts_speed'
  if (cut) return 'cuts'
  return sped ? 'speed' : null
}

export const outputMs = (s: EditState, sourceMs: number) => outputMsIn(keptRanges(s), sourceMs)
export const nextKept = (s: EditState, ms: number) => nextKeptIn(keptRanges(s), ms)

/// The `segments_us` of an export plan, in ms.
export function planRanges(segments_us: readonly [number, number][]): [number, number][] {
  return segments_us.map(([from, to]) => [from / 1000, to / 1000])
}

/// The parts of `[0, duration]` that are not in `ranges` (what the copy
/// leaves out).
export function gaps(ranges: Ranges, duration: number): [number, number][] {
  const out: [number, number][] = []
  let at = 0
  for (const [from, to] of ranges) {
    if (from > at) out.push([at, Math.min(from, duration)])
    at = Math.max(at, to)
  }
  if (at < duration) out.push([at, duration])
  return out
}

const pad = (n: number) => String(n).padStart(2, '0')

/// `0:31.4`, `1:02:06.0`: a position to the tenth of a second.
export function formatClock(ms: number): string {
  const tenths = Math.max(0, Math.round(ms / 100))
  const total = Math.floor(tenths / 10)
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = `${pad(total % 60)}.${tenths % 10}`
  return hours > 0 ? `${hours}:${pad(minutes)}:${seconds}` : `${minutes}:${seconds}`
}

const STEPS = [100, 200, 500, 1_000, 2_000, 5_000, 10_000, 15_000, 20_000, 30_000, 60_000, 120_000, 300_000, 600_000, 900_000, 1_800_000]

/// Round positions for the ruler, at most `max` of them, in the part shown
/// (`from` to `to`, the whole clip without them).
export function rulerTicks(duration: number, max: number, from = 0, to = duration): number[] {
  if (duration <= 0 || max < 2) return [0]
  const step = STEPS.find((s) => (to - from) / s <= max - 1) ?? STEPS[STEPS.length - 1]
  const ticks: number[] = []
  for (let t = Math.ceil(from / step) * step; t <= to; t += step) ticks.push(t)
  return ticks
}
