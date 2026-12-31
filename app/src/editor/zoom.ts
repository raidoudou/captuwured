// The zoom of the timeline: the part of the clip it shows (the waveforms
// under it show the same one), and the steps of the playhead by frame.

/// The part of the clip shown, in ms.
export interface Shown {
  from: number
  to: number
}

/// The closest zoom: one second over the whole width.
export const MIN_SPAN_MS = 1000
/// One press of the buttons or of the keys, one notch of the wheel.
export const ZOOM_STEP = 2
export const WHEEL_STEP = 1.25

export const whole = (duration: number): Shown => ({ from: 0, to: duration })

/// How many times larger than the whole clip.
export function zoomOf(shown: Shown, duration: number): number {
  const span = shown.to - shown.from
  return span > 0 ? duration / span : 1
}

/// `span` ms of the clip starting at `from`, brought back inside it.
function place(from: number, span: number, duration: number): Shown {
  const start = Math.min(Math.max(0, from), Math.max(0, duration - span))
  return { from: start, to: start + span }
}

/// `factor` times closer (farther under 1); `at` stays where it is on
/// screen.
export function zoomBy(shown: Shown, duration: number, factor: number, at: number): Shown {
  const span = shown.to - shown.from
  const next = Math.min(duration, Math.max(Math.min(MIN_SPAN_MS, duration), span / factor))
  if (span <= 0 || next >= duration) return whole(duration)
  const anchor = Math.min(shown.to, Math.max(shown.from, at))
  return place(anchor - ((anchor - shown.from) / span) * next, next, duration)
}

/// The same zoom, `ms` later (earlier when negative).
export function panBy(shown: Shown, duration: number, ms: number): Shown {
  return place(shown.from + ms, shown.to - shown.from, duration)
}

/// The same zoom with `ms` in it: untouched when it is there already, else
/// the page where it is near the start (playback runs on through it).
export function reveal(shown: Shown, duration: number, ms: number): Shown {
  if (ms >= shown.from && ms <= shown.to) return shown
  const span = shown.to - shown.from
  return place(ms - span / 10, span, duration)
}

/// The position `count` frames after `ms` (before when negative), for a
/// clip of `fps` (a fraction): just after the start of the frame, so that
/// the player shows this one and not the one before.
export function stepFrames(ms: number, count: number, fps: readonly [number, number], duration: number): number {
  const rate = fps[1] > 0 ? fps[0] / fps[1] / 1000 : 0
  if (!(rate > 0)) return ms
  const last = Math.max(0, Math.ceil(duration * rate) - 1)
  // A position read from the player may be a hair before its frame.
  const now = Math.floor(ms * rate + 0.05)
  const next = Math.min(last, Math.max(0, now + count))
  return next === 0 ? 0 : Math.floor(next / rate) + 1
}
