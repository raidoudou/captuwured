import { afterEach, describe, expect, it } from 'vitest'

import { speak } from '../lib/testLanguage'
import type { MediaItem, SessionDetail, SessionStretch, SessionSummary } from '../lib/types'
import { bars, byMonth, localMs, playedText, pointLabel, points } from './sessions'

let nextId = 1
const media = (taken_at: string, kind: 'clip' | 'screenshot' = 'clip'): MediaItem =>
  ({ id: nextId++, taken_at, kind, game: 'Hades', name: 'x' }) as MediaItem

const stretch = (game: string, start: string, end: string, recorded = true): SessionStretch => ({ game, start, end, recorded })

function detail(start: string, end: string, items: MediaItem[], stretches: SessionStretch[] = []): SessionDetail {
  return { id: start, start, end, seconds: null, games: [], clips: 0, screenshots: 0, covers: [], stretches, media: items, copies: [] }
}

afterEach(() => speak('en'))

describe('the timeline of a session', () => {
  it('goes on past midnight', () => {
    const session = detail('2026-12-20 23:00:00', '2026-12-21 01:00:00', [
      media('2026-12-20 23:00:00'),
      media('2026-12-20 23:59:00'),
      media('2026-12-21 00:30:00'),
      media('2026-12-21 01:00:00'),
    ])
    const lefts = points(session, 1000).map((p) => p.left)
    expect(lefts[0]).toBe(0)
    expect(lefts[3]).toBe(100)
    expect(lefts).toEqual([...lefts].sort((a, b) => a - b))
    expect(lefts[2]).toBe(75)
  })

  it('merges the points closer than 14 px', () => {
    // 1000 s on 1000 px: a second is a pixel.
    const at = (s: string) => `2026-12-20 21:${s}`
    const near = detail(at('00:00'), at('16:40'), [media(at('01:40')), media(at('01:45'))])
    expect(points(near, 1000).map((p) => p.items.length)).toEqual([2])
    const apart = detail(at('00:00'), at('16:40'), [media(at('01:40')), media(at('02:00'))])
    expect(points(apart, 1000).map((p) => p.items.length)).toEqual([1, 1])
  })

  it('keeps every media once, whatever the width', () => {
    const items = Array.from({ length: 40 }, (_, n) => media(`2026-12-20 21:${String(n).padStart(2, '0')}:00`))
    const session = detail(items[0].taken_at, items[39].taken_at, items)
    for (const width of [0, 100, 700]) {
      expect(points(session, width).flatMap((p) => p.items.map((i) => i.id))).toEqual(items.map((i) => i.id))
    }
  })

  it('a session of a single moment has its points in the middle', () => {
    const when = '2026-12-20 21:00:00'
    const session = detail(when, when, [media(when), media(when)], [stretch('Hades', when, when)])
    expect(points(session, 1000).map((p) => p.left)).toEqual([50])
    expect(bars(session)).toEqual([{ game: 'Hades', left: 0, width: 100, tone: 0, recorded: true }])
  })

  it('a game keeps its colour in all its bars', () => {
    const session = detail(
      '2026-12-20 20:00:00',
      '2026-12-20 22:00:00',
      [],
      [
        stretch('Hades', '2026-12-20 20:00:00', '2026-12-20 20:30:00'),
        stretch('Celeste', '2026-12-20 20:30:00', '2026-12-20 21:00:00', false),
        stretch('Hades', '2026-12-20 21:00:00', '2026-12-20 22:00:00'),
      ],
    )
    expect(bars(session)).toEqual([
      { game: 'Hades', left: 0, width: 25, tone: 0, recorded: true },
      { game: 'Celeste', left: 25, width: 25, tone: 1, recorded: false },
      { game: 'Hades', left: 50, width: 50, tone: 0, recorded: true },
    ])
  })

  it('names its points', () => {
    const one = { left: 0, items: [media('2026-12-20 21:40:00')] }
    const shot = { left: 0, items: [media('2026-12-20 21:40:00', 'screenshot')] }
    const many = { left: 0, items: [one.items[0], shot.items[0], one.items[0]] }
    speak('fr')
    expect(pointLabel(one)).toBe('Clip, 21:40')
    expect(pointLabel(shot)).toBe('Capture, 21:40')
    expect(pointLabel(many)).toBe('3 médias, 21:40')
  })
})

describe('the list of the sessions', () => {
  it('is cut by month, in the order given', () => {
    const list = ['2026-12-20 21:00:00', '2026-12-01 21:00:00', '2026-11-30 21:00:00', '2025-12-02 21:00:00'].map(
      (id) => ({ id, start: id }) as SessionSummary,
    )
    expect(byMonth(list).map((g) => [g.month, g.sessions.length])).toEqual([
      ['2026-12', 2],
      ['2026-11', 1],
      ['2025-12', 1],
    ])
  })

  it('writes the time played', () => {
    expect(playedText(2 * 3600 + 43 * 60 + 12)).toBe('2 h 43 min')
    expect(playedText(3600 + 5 * 60)).toBe('1 h 05 min')
    expect(playedText(12 * 60)).toBe('12 min')
    expect(playedText(40)).toBeNull()
    expect(playedText(null)).toBeNull()
  })

  it('reads local times on one base', () => {
    expect(localMs('2026-12-21 00:00:00') - localMs('2026-12-20 23:59:59')).toBe(1000)
  })
})
