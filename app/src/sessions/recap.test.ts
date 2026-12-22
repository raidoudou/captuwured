import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import type { MediaItem, SessionDetail } from '../lib/types'
import { FakeContext } from './looks/fakeCanvas'
import { timing, type Scene } from './looks/story'
import type { PictureTheme } from './picture'
import { defaultStart, inTurn, kept, moving, sendFrames, soundParts } from './recap'

const item = (id: number, kind: 'clip' | 'screenshot' = 'clip', duration_ms: number | null = 60_000): MediaItem =>
  ({ id, kind, taken_at: `2026-12-20 21:0${id}:00`, game: 'Hades', name: 'x', duration_ms }) as MediaItem

const theme: PictureTheme = {
  back: ['#111111'],
  surface: '#222222',
  text: '#ffffff',
  muted: '#888888',
  tones: ['#1', '#2', '#3', '#4'],
  font: 'sans-serif',
  display: 'sans-serif',
}

function scene(shown: Scene['shown'], over: Partial<Scene> = {}): Scene {
  const session = {
    id: '2026-12-20 21:00:00',
    start: '2026-12-20 21:00:00',
    end: '2026-12-20 22:00:00',
    seconds: 3600,
    games: [{ game: 'Hades', icon: null }],
    clips: shown.length,
    screenshots: 0,
    covers: [],
    stretches: [{ game: 'Hades', start: '2026-12-20 21:00:00', end: '2026-12-20 22:00:00', recorded: true }],
    media: shown.map((s) => s.item),
    copies: [],
  } as unknown as SessionDetail
  return { session, shown, theme, pace: 'gif', width: 640, height: 360, ...over }
}

/// Lets what is ready run.
const settle = () => new Promise<void>((resolve) => setImmediate(resolve))

describe('the frames sent', () => {
  let made = 0
  beforeEach(() => {
    made = 0
    vi.stubGlobal(
      'OffscreenCanvas',
      class {
        constructor(
          readonly width: number,
          readonly height: number,
        ) {}
        getContext = () => new FakeContext()
        convertToBlob = async ({ type }: { type: string }) => {
          expect(type).toBe('image/jpeg')
          return new Blob([new Uint8Array([made++])])
        }
      },
    )
    const never = () => {
      throw new Error('a hidden window stops it')
    }
    vi.stubGlobal('requestAnimationFrame', never)
    vi.stubGlobal('setTimeout', never)
  })
  afterEach(() => vi.unstubAllGlobals())

  const still = (id: number) => ({ item: item(id), image: () => null })

  it('are all those of the story, in their order', async () => {
    const s = scene([still(1), still(2)])
    const sent: [number, number][] = []
    const done: number[] = []
    await sendFrames({
      look: 'film',
      scene: s,
      fps: [25, 2],
      send: async (index, jpeg) => void sent.push([index, jpeg[0]]),
      cancelled: () => false,
      progress: (n) => done.push(n),
    })
    const count = Math.round(timing(2, 'gif').length * 12.5)
    expect(sent).toEqual(Array.from({ length: count }, (_, i) => [i, i]))
    expect(done[done.length - 1]).toBe(1)
    expect(done).toEqual([...done].sort((a, b) => a - b))
  })

  it('go one at a time, the next one drawn meanwhile', async () => {
    let free: () => void = () => {}
    let flying = 0
    let most = 0
    const all = sendFrames({
      look: 'skyline',
      scene: scene([still(1)]),
      fps: [25, 2],
      send: () => {
        most = Math.max(most, ++flying)
        return new Promise<void>((resolve) => (free = () => (flying--, resolve())))
      },
      cancelled: () => false,
      progress: () => {},
    })
    await settle()
    // The app takes them in their order only.
    expect(flying).toBe(1)
    expect(made).toBe(2)
    let over = false
    void all.then(() => (over = true))
    while (!over) {
      free()
      await settle()
    }
    expect(most).toBe(1)
  })

  it('stop at once when cancelled', async () => {
    let sent = 0
    await sendFrames({
      look: 'film',
      scene: scene([still(1)]),
      fps: [25, 2],
      send: async () => void sent++,
      cancelled: () => sent >= 3,
      progress: () => {},
    })
    expect(sent).toBeLessThanOrEqual(4)
    expect(made).toBeLessThanOrEqual(5)
  })

  it('leave when it is over, even if a drawing never ends', async () => {
    let end: () => void = () => {}
    let over = false
    const all = sendFrames({
      look: 'film',
      scene: scene([{ ...still(1), ready: () => new Promise(() => {}) }]),
      fps: [25, 2],
      send: async () => {},
      cancelled: () => over,
      ended: new Promise<void>((resolve) => (end = resolve)),
      progress: () => {},
    }).then(() => 'left')
    await settle()
    over = true
    end()
    await settle()
    expect(await Promise.race([all, settle().then(() => 'stuck')])).toBe('left')
  })

  it('stop on the first the app refuses', async () => {
    const all = sendFrames({
      look: 'film',
      scene: scene([still(1)]),
      fps: [25, 2],
      send: async (index) => {
        if (index === 2) throw 'refused'
      },
      cancelled: () => false,
      progress: () => {},
    })
    await expect(all).rejects.toBe('refused')
    expect(made).toBeLessThanOrEqual(5)
  })

  it('wait for the picture of a clip at their time', async () => {
    const asked: number[] = []
    await sendFrames({
      look: 'film',
      scene: scene([{ ...still(1), ready: async (at) => void asked.push(at) }]),
      fps: [25, 2],
      send: async () => {},
      cancelled: () => false,
      progress: () => {},
    })
    // Before its turn its first picture, after it the last one.
    expect(asked[0]).toBe(0)
    expect(asked[asked.length - 1]).toBeCloseTo(0.8)
    expect(asked.some((at) => at > 0.3 && at < 0.5)).toBe(true)
  })
})

describe('the pictures of an extract', () => {
  const frames = [0, 1, 2, 3].map((n) => new Blob([new Uint8Array(n + 1)]))
  const closed: number[] = []
  const decode = async (blob: Blob) => ({ width: blob.size, height: 1, close: () => closed.push(blob.size - 1) }) as unknown as ImageBitmap
  const shows = (m: ReturnType<typeof moving>) => (m.image()?.width ?? 0) - 1

  it('are those of the time asked, the last one held', async () => {
    const m = moving(frames, [2, 1], decode)
    expect(m.image()).toBeNull()
    for (const [at, index] of [[0, 0], [0.49, 0], [0.5, 1], [1.5, 3], [9, 3], [0, 0]]) {
      await m.ready(at)
      expect(shows(m)).toBe(index)
    }
  })

  it('are decoded one at a time, for the last time asked', async () => {
    const seen: number[] = []
    const m = moving(frames, [2, 1], (blob) => (seen.push(blob.size - 1), decode(blob)))
    await Promise.all([m.ready(0), m.ready(0.5), m.ready(1), m.ready(1.5)])
    expect(seen).toEqual([0, 3])
    expect(shows(m)).toBe(3)
  })

  it('are given back once replaced', async () => {
    closed.length = 0
    const m = moving(frames, [2, 1], decode)
    await m.ready(0)
    await m.ready(1)
    expect(closed).toEqual([0])
    m.close()
    expect(closed).toEqual([0, 2])
    expect(m.image()).toBeNull()
  })
})

describe('what is read of the clips', () => {
  it('is read one at a time, without what is no longer wanted', async () => {
    const read = inTurn()
    const begun: number[] = []
    let free: () => void = () => {}
    let wanted = 0
    const ask = (n: number) => {
      wanted = n
      return read(() => (begun.push(n), new Promise<number>((resolve) => (free = () => resolve(n)))), () => wanted === n)
    }
    // An arrow held on the slider.
    const all = [1, 2, 3, 4, 5].map(ask)
    wanted = 1
    await settle()
    wanted = 5
    expect(begun).toEqual([1])
    free()
    await settle()
    expect(begun).toEqual([1, 5])
    free()
    expect(await Promise.all(all)).toEqual([1, null, null, null, 5])
  })

  it('goes on after one that failed', async () => {
    const read = inTurn()
    const failed = read(() => Promise.reject(new Error('gone')), () => true)
    const next = read(async () => 2, () => true)
    await expect(failed).rejects.toThrow('gone')
    expect(await next).toBe(2)
  })
})

describe('the sound asked', () => {
  it('has each clip at its turn, and no screenshot', () => {
    const shown = [
      { item: item(1), startMs: 12_000 },
      { item: item(2, 'screenshot', null), startMs: null },
      { item: item(3), startMs: null },
    ]
    expect(soundParts(shown, 'video')).toEqual([
      { id: 1, start_ms: 12_000, length_ms: 1500, at_ms: 1200 },
      { id: 3, start_ms: null, length_ms: 1500, at_ms: 4200 },
    ])
  })
})

describe('the choice', () => {
  it('loses the media that are gone', () => {
    const ids = [1, 2, 3]
    expect(kept(ids, [item(1), item(3)])).toEqual([1, 3])
    // Nothing gone: the same one, nothing is drawn again.
    expect(kept(ids, [item(3), item(2), item(1)])).toBe(ids)
  })

  it('takes the extract 2 s before the end of the clip, as the app', () => {
    expect(defaultStart(60_000, 1500)).toBe(56_500)
    expect(defaultStart(3_000, 1500)).toBe(0)
    expect(defaultStart(1_000, 1500)).toBe(0)
  })
})