// The evening as a video or a GIF: its frames drawn and sent to the app,
// the extracts of its clips, and the sound asked for them.

import type { MediaItem, RecapKind, SoundAsk } from '../lib/types'
import { LOOKS, type Look } from './looks'
import { atOf, timing, type Pace, type Scene } from './looks/story'
import type { Loaded } from './picture'

/// Frames a second: `[numerator, denominator]`.
export type Fps = [number, number]

/// What the app expects of each kind (`FileKind` of `recap.rs`).
export const FORMATS: Record<RecapKind, { width: number; height: number; fps: Fps }> = {
  video: { width: 1280, height: 720, fps: [30, 1] },
  gif: { width: 640, height: 360, fps: [25, 2] },
}

/// Of the frames sent (docs/benchmarks/2026-12-recap-frames.md).
const QUALITY = 0.92

/// How long after what it is about a clip is saved, in ms (`AFTER_MS` of
/// `recap.rs`).
const AFTER_MS = 2000

/// Runs what is given one at a time. What is no longer `wanted` when its turn
/// comes is not run: it answers `null`.
export function inTurn() {
  let last: Promise<unknown> = Promise.resolve()
  return <T>(work: () => Promise<T>, wanted: () => boolean): Promise<T | null> => {
    const mine = last.then(() => (wanted() ? work() : null))
    last = mine.catch(() => {})
    return mine
  }
}

/// Waits for the pictures of `scene` at `t`.
export async function ready(scene: Scene, t: number): Promise<void> {
  await Promise.all(scene.shown.map((shown, i) => shown.ready?.(atOf(scene, i, t))))
}

/// Draws every frame of `scene` and sends it, one after the other (the app
/// takes them in their order only); the next one is drawn meanwhile. No
/// clock of the page: they stop in a window that is minimised. `ended`: it
/// is over, whatever a drawing that never comes back. `progress`: from 0 to 1.
export async function sendFrames(o: Sending & { ended?: Promise<unknown> }): Promise<void> {
  await Promise.race([sendAll(o), o.ended ?? new Promise(() => {})])
}

type Sending = {
  look: Look
  scene: Scene
  fps: Fps
  send: (index: number, jpeg: Uint8Array) => Promise<void>
  cancelled: () => boolean
  progress: (done: number) => void
}

async function sendAll(o: Sending): Promise<void> {
  const { look, scene, fps } = o
  const count = frameCount(scene, fps)
  const canvas = new OffscreenCanvas(scene.width, scene.height)
  const g = canvas.getContext('2d')
  if (!g) throw new Error('no 2D canvas')
  let flying: Promise<void> = Promise.resolve()
  for (let index = 0; index < count; index++) {
    const t = (index * fps[1]) / fps[0]
    await ready(scene, t)
    LOOKS[look](g, scene, t)
    const blob = await canvas.convertToBlob({ type: 'image/jpeg', quality: QUALITY })
    const jpeg = new Uint8Array(await blob.arrayBuffer())
    await flying
    if (o.cancelled()) return
    flying = o.send(index, jpeg).then(() => o.progress((index + 1) / count))
    // Told when it is awaited, not as an error of the page.
    flying.catch(() => {})
  }
  await flying
}

export function frameCount(scene: Scene, [num, den]: Fps): number {
  return Math.round((timing(scene.shown.length, scene.pace).length * num) / den)
}

/// The pictures of an extract, decoded one at a time as they are asked (all
/// of them would fill the memory). `image`: the last one decoded.
export function moving(frames: Blob[], [num, den]: Fps, decode: (frame: Blob) => Promise<ImageBitmap> = createImageBitmap) {
  let held: { index: number; bitmap: ImageBitmap } | null = null
  let wanted = 0
  let running: Promise<void> | null = null
  let closed = false

  async function run() {
    try {
      while (!closed && held?.index !== wanted) {
        const index = wanted
        const bitmap = await decode(frames[index])
        held?.bitmap.close()
        held = { index, bitmap }
      }
      if (closed) release()
    } finally {
      running = null
    }
  }
  function release() {
    held?.bitmap.close()
    held = null
  }

  return {
    image: (): Loaded | null => held && { source: held.bitmap, width: held.bitmap.width, height: held.bitmap.height },
    /// Waits for the picture `at` seconds of the extract.
    ready(at: number): Promise<void> {
      wanted = Math.min(frames.length - 1, Math.max(0, Math.floor((at * num) / den + 1e-6)))
      if (!running && !closed && held?.index !== wanted) running = run()
      return running ?? Promise.resolve()
    },
    close() {
      closed = true
      if (!running) release()
    },
  }
}

/// The clips of `shown` in the sound, each at its turn; `startMs` `null`:
/// where its extract starts by default.
export function soundParts(shown: { item: MediaItem; startMs: number | null }[], pace: Pace): SoundAsk[] {
  const { intro, turn } = timing(shown.length, pace)
  return shown.flatMap(({ item, startMs }, i) =>
    item.kind === 'clip'
      ? [{ id: item.id, start_ms: startMs, length_ms: Math.round(turn * 1000), at_ms: Math.round((intro + i * turn) * 1000) }]
      : [],
  )
}

/// `ids` without those that are no longer in `media`; the same array when
/// none is gone.
export function kept(ids: number[], media: MediaItem[]): number[] {
  const left = ids.filter((id) => media.some((item) => item.id === id))
  return left.length === ids.length ? ids : left
}

/// Where the extract of a clip starts by default (`default_start_ms`).
export function defaultStart(durationMs: number, lengthMs: number): number {
  return Math.max(0, durationMs - AFTER_MS - lengthMs)
}