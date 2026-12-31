import { describe, expect, it } from 'vitest'

import { panBy, reveal, stepFrames, whole, zoomBy, zoomOf } from './zoom'

const MINUTE = 60_000

describe('the part of the clip shown', () => {
  it('zooms around a position, which stays in place', () => {
    const half = zoomBy(whole(MINUTE), MINUTE, 2, 20_000)
    expect(half).toEqual({ from: 10_000, to: 40_000 })
    expect(zoomOf(half, MINUTE)).toBe(2)
    // 20 s: a third of the width before and after.
    expect(zoomBy(half, MINUTE, 0.5, 20_000)).toEqual(whole(MINUTE))
  })

  it('stays inside the clip, and no closer than a second', () => {
    expect(zoomBy(whole(MINUTE), MINUTE, 2, MINUTE)).toEqual({ from: 30_000, to: MINUTE })
    const close = zoomBy(whole(MINUTE), MINUTE, 1e6, 0)
    expect(close).toEqual({ from: 0, to: 1000 })
    expect(zoomBy(whole(400), 400, 2, 200)).toEqual(whole(400))
  })

  it('moves without going past the ends', () => {
    const shown = { from: 10_000, to: 20_000 }
    expect(panBy(shown, MINUTE, 5_000)).toEqual({ from: 15_000, to: 25_000 })
    expect(panBy(shown, MINUTE, -50_000)).toEqual({ from: 0, to: 10_000 })
    expect(panBy(shown, MINUTE, 90_000)).toEqual({ from: 50_000, to: MINUTE })
  })

  it('follows the playhead only when it leaves', () => {
    const shown = { from: 10_000, to: 20_000 }
    expect(reveal(shown, MINUTE, 20_000)).toBe(shown)
    expect(reveal(shown, MINUTE, 20_100)).toEqual({ from: 19_100, to: 29_100 })
    expect(reveal(shown, MINUTE, 0)).toEqual({ from: 0, to: 10_000 })
  })
})

describe('stepFrames', () => {
  const frameAt = (ms: number, fps: number) => Math.floor((ms * fps) / 1000)

  it('goes through every frame, both ways', () => {
    for (const fps of [30, 60, 144]) {
      let at = 0
      for (let n = 1; n < 40; n++) {
        at = stepFrames(at, 1, [fps, 1], 10_000)
        expect(frameAt(at, fps)).toBe(n)
      }
      for (let n = 38; n >= 0; n--) {
        at = stepFrames(at, -1, [fps, 1], 10_000)
        expect(frameAt(at, fps)).toBe(n)
      }
    }
  })

  it('reads a position a hair before its frame as that frame', () => {
    // Frame 2 at 60 fps, as the player tells it: 33.333 ms.
    expect(stepFrames(33.333, 1, [60, 1], 10_000)).toBe(51)
  })

  it('stops at the first and at the last frame', () => {
    expect(stepFrames(5, -1, [60, 1], 1000)).toBe(0)
    expect(stepFrames(1000, 1, [60, 1], 1000)).toBe(984)
    expect(stepFrames(500, 1, [0, 0], 1000)).toBe(500)
  })
})
