import { describe, expect, it } from 'vitest'

import keptRangesCases from '../lib/fixtures/kept-ranges.json'
import type { EditState } from '../lib/types'
import { keptRanges } from './edit'
import {
  formatClock,
  lengthChange,
  msToX,
  nextKept,
  outputMs,
  outputMsIn,
  planRanges,
  type Ranges,
  rulerTicks,
  speedAtIn,
  totalMs,
  xToMs,
} from './timeline'

/// The state of the mockup: start at 12 s, 48 s to 65 s removed, 2 min.
const mockup = (keptRangesCases as unknown as { state: EditState }[])[0].state

describe('msToX and xToMs', () => {
  it('are each other’s inverse', () => {
    for (const ms of [0, 12_000, 60_000, 119_999, 120_000]) {
      expect(xToMs(msToX(ms, 800, 120_000), 800, 120_000)).toBe(ms)
    }
    for (const x of [0, 80, 400, 800]) expect(msToX(xToMs(x, 800, 120_000), 800, 120_000)).toBeCloseTo(x, 6)
  })

  it('stay in the clip', () => {
    expect(xToMs(-20, 800, 120_000)).toBe(0)
    expect(xToMs(900, 800, 120_000)).toBe(120_000)
    expect(msToX(60_000, 800, 0)).toBe(0)
    expect(xToMs(100, 0, 120_000)).toBe(0)
  })
})

describe('after the cuts', () => {
  it('outputMs counts only what is kept before', () => {
    expect(outputMs(mockup, 70_000)).toBe(41_000)
    expect(outputMs(mockup, 5_000)).toBe(0)
    expect(outputMs(mockup, 50_000)).toBe(36_000)
    expect(outputMs(mockup, 120_000)).toBe(91_000)
  })

  it('nextKept gives the next position kept', () => {
    expect(nextKept(mockup, 50_000)).toBe(65_000)
    expect(nextKept(mockup, 5_000)).toBe(12_000)
    expect(nextKept(mockup, 20_000)).toBe(20_000)
    expect(nextKept(mockup, 120_000)).toBeNull()
  })

  it('counts the time of the copy at the speed of each piece', () => {
    const spans = [{ from: 65_000, to: 120_000, speed: 2 }]
    expect(outputMsIn(keptRanges(mockup), 70_000, spans)).toBe(36_000 + 2_500)
    expect(totalMs(keptRanges(mockup), spans)).toBe(36_000 + 27_500)
    expect(totalMs(keptRanges(mockup))).toBe(91_000)
    expect(speedAtIn(spans, 70_000)).toBe(2)
    expect(speedAtIn(spans, 20_000)).toBe(1)
    expect(speedAtIn(spans, 120_000)).toBe(1)
  })

  it('says what changed the length of the copy: cuts, speeds, or both', () => {
    const whole: Ranges = [[0, 120_000]]
    const fast = [{ from: 65_000, to: 120_000, speed: 2 }]
    expect(lengthChange(whole, [], 120_000)).toBeNull()
    expect(lengthChange(keptRanges(mockup), [], 120_000)).toBe('cuts')
    expect(lengthChange(whole, fast, 120_000)).toBe('speed')
    expect(lengthChange(keptRanges(mockup), fast, 120_000)).toBe('cuts_speed')
    // A speed on a piece that is removed changes nothing.
    expect(lengthChange(keptRanges(mockup), [{ from: 48_000, to: 65_000, speed: 2 }], 120_000)).toBe('cuts')
    expect(lengthChange([[0, 60_000]], [{ from: 60_000, to: 120_000, speed: 0.5 }], 120_000)).toBe('cuts')
  })

  it('the plan of the core is read in ms', () => {
    expect(
      planRanges([
        [12_000_000, 48_000_000],
        [65_000_500, 100_000_000],
      ]),
    ).toEqual([
      [12_000, 48_000],
      [65_000.5, 100_000],
    ])
  })
})

describe('display', () => {
  it('writes a position to the tenth of a second', () => {
    expect(formatClock(31_400)).toBe('0:31.4')
    expect(formatClock(91_000)).toBe('1:31.0')
    expect(formatClock(0)).toBe('0:00.0')
    expect(formatClock(3_725_960)).toBe('1:02:06.0')
    expect(formatClock(-5)).toBe('0:00.0')
  })

  it('puts round ticks on the ruler', () => {
    expect(rulerTicks(120_000, 7)).toEqual([0, 20_000, 40_000, 60_000, 80_000, 100_000, 120_000])
    expect(rulerTicks(30_000, 7)).toEqual([0, 5_000, 10_000, 15_000, 20_000, 25_000, 30_000])
    expect(rulerTicks(0, 7)).toEqual([0])
    // Zoomed: those of the part shown, to the tenth.
    expect(rulerTicks(120_000, 7, 61_500, 64_500)).toEqual([61_500, 62_000, 62_500, 63_000, 63_500, 64_000, 64_500])
  })
})
