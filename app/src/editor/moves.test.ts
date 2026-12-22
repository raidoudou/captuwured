import { describe, expect, it } from 'vitest'

import fixture from '../lib/fixtures/frame-moves.json'
import type { EditState, FrameKey } from '../lib/types'
import { centerAt, fixFrame, frameAt, keyAt, placeKey, removeKey } from './moves'

const state = (frame_keys: FrameKey[], kind: 'vertical_crop' | 'vertical_blur' = 'vertical_crop') =>
  ({
    start_ms: 0,
    end_ms: 10_000,
    source: { duration_ms: 10_000 },
    format: kind === 'vertical_crop' ? { kind, center_x: 0.4 } : { kind },
    frame_keys,
  }) as unknown as EditState
const key = (at_ms: number, center_x: number): FrameKey => ({ at_ms, center_x })

describe('the vertical frame that moves', () => {
  it('is where the export cuts', () => {
    expect(fixture.centers.length).toBeGreaterThan(50)
    for (const [ms, center] of fixture.centers) expect(centerAt(fixture.keys, ms)).toBeCloseTo(center, 9)
    expect(centerAt([], 0)).toBeNull()
  })

  it('takes a position, in order, or moves the one that is there', () => {
    const one = placeKey(state([]), 4_000.4, 0.5)
    expect(one.frame_keys).toEqual([key(4_000, 0.5)])
    const two = placeKey(one, 1_000, 0.2)
    expect(two.frame_keys).toEqual([key(1_000, 0.2), key(4_000, 0.5)])
    // A picture away: the same position.
    expect(placeKey(two, 4_016, 0.7).frame_keys).toEqual([key(1_000, 0.2), key(4_000, 0.7)])
    expect(placeKey(two, 4_000, 0.5)).toBe(two)
    expect(placeKey(two, NaN, 0.5)).toBe(two)
    expect(placeKey(two, 99_000, 0.5).frame_keys[2]).toEqual(key(10_000, 0.5))
    const full = state(Array.from({ length: 200 }, (_, i) => key(i * 45, 0.5)))
    expect(placeKey(full, 9_900, 0.1)).toBe(full)
  })

  it('finds and removes the one under the playhead', () => {
    const s = state([key(1_000, 0.2), key(4_000, 0.5)])
    expect(keyAt(s, 3_990)).toEqual(key(4_000, 0.5))
    expect(keyAt(s, 2_000)).toBeNull()
    expect(removeKey(s, 4_000).frame_keys).toEqual([key(1_000, 0.2)])
    expect(removeKey(s, 2_000)).toBe(s)
    // The last one removed: the frame stays there.
    expect(removeKey(state([key(1_000, 0.2)]), 1_000)).toMatchObject({ frame_keys: [], format: { center_x: 0.2 } })
  })

  it('stands still again where it is', () => {
    const s = fixFrame(state([key(1_000, 0.2), key(3_000, 0.8)]), 2_000)
    expect(s.frame_keys).toEqual([])
    expect(s.format).toEqual({ kind: 'vertical_crop', center_x: 0.5 })
  })

  it('is drawn at the moment shown', () => {
    const keys = [key(1_000, 0.2), key(3_000, 0.8)]
    expect(frameAt(state(keys), 3_000)).toEqual({ kind: 'vertical_crop', center_x: 0.8 })
    expect(frameAt(state([]), 3_000)).toEqual({ kind: 'vertical_crop', center_x: 0.4 })
    expect(frameAt(state(keys, 'vertical_blur'), 3_000)).toEqual({ kind: 'vertical_blur' })
  })
})
