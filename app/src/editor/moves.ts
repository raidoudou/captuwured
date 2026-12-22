// The vertical frame that moves: positions set at moments of the clip
// (`frame_keys`), and where the frame is between them. `centerAt` is
// `center_at` of `clipper-edit/src/moves.rs` (`moves.test.ts` reads the
// cases the core writes): what is drawn is what is exported.
//
// As in `edit.ts`, a change refused gives back the very state it was given.

import type { EditFormat, EditState, FrameKey } from '../lib/types'

/// The most positions an edit may have, as `MAX_FRAME_KEYS` of the core.
export const MAX_FRAME_KEYS = 200

/// The playhead this near a position is on it (it stops on a picture).
export const NEAR_MS = 40

/// The centre of the frame at `ms` of the clip; `null` without positions.
export function centerAt(keys: readonly FrameKey[], ms: number): number | null {
  if (keys.length === 0) return null
  const last = keys[keys.length - 1]
  if (ms <= keys[0].at_ms) return keys[0].center_x
  if (ms >= last.at_ms) return last.center_x
  const i = keys.findIndex((key) => key.at_ms > ms) - 1
  const [from, to] = [keys[i], keys[i + 1]]
  const length = to.at_ms - from.at_ms
  const u = (ms - from.at_ms) / length
  const leave = slope(keys, i) * length
  const arrive = slope(keys, i + 1) * length
  const change = to.center_x - from.center_x
  const bend = 3 * change - 2 * leave - arrive
  const twist = leave + arrive - 2 * change
  return from.center_x + u * (leave + u * (bend + u * twist))
}

/// How fast the frame goes through the position `i`, per ms.
function slope(keys: readonly FrameKey[], i: number): number {
  if (i === 0 || i + 1 >= keys.length) return 0
  const span = (n: number) => keys[n + 1].at_ms - keys[n].at_ms
  const speed = (n: number) => (keys[n + 1].center_x - keys[n].center_x) / span(n)
  const [before, after] = [speed(i - 1), speed(i)]
  if (before * after <= 0) return 0
  const near = 2 * span(i) + span(i - 1)
  const far = span(i) + 2 * span(i - 1)
  return (near + far) / (near / before + far / after)
}

/// The position the playhead at `ms` is on, the nearest one.
export function keyAt(s: EditState, ms: number): FrameKey | null {
  const away = (key: FrameKey) => Math.abs(key.at_ms - ms)
  const near = (s.frame_keys ?? []).filter((key) => away(key) <= NEAR_MS)
  return near.sort((a, b) => away(a) - away(b))[0] ?? null
}

/// The frame centred on `center` at `ms`: the position there moved, or a new
/// one.
export function placeKey(s: EditState, ms: number, center: number): EditState {
  if (!Number.isFinite(ms) || !Number.isFinite(center)) return s
  const there = keyAt(s, ms)
  if (there?.center_x === center) return s
  const keys = (s.frame_keys ?? []).filter((key) => key !== there)
  if (keys.length >= MAX_FRAME_KEYS) return s
  const at_ms = there?.at_ms ?? Math.round(Math.min(s.source.duration_ms, Math.max(0, ms)))
  keys.push({ at_ms, center_x: Math.min(1, Math.max(0, center)) })
  return { ...s, frame_keys: keys.sort((a, b) => a.at_ms - b.at_ms) }
}

/// The position at `at_ms` removed. After the last one, the frame stays
/// where it was.
export function removeKey(s: EditState, at_ms: number): EditState {
  const all = s.frame_keys ?? []
  const keys = all.filter((key) => key.at_ms !== at_ms)
  if (keys.length === all.length) return s
  return keys.length > 0 ? { ...s, frame_keys: keys } : fixFrame(s, at_ms)
}

/// Every position removed: the frame stands still where it is at `ms`.
export function fixFrame(s: EditState, ms: number): EditState {
  return { ...s, format: frameAt(s, ms), frame_keys: [] }
}

/// The format with its vertical frame where it is at `ms`.
export function frameAt(s: EditState, ms: number): EditFormat {
  const center_x = s.format.kind === 'vertical_crop' ? centerAt(s.frame_keys ?? [], ms) : null
  return center_x === null ? s.format : { kind: 'vertical_crop', center_x }
}
