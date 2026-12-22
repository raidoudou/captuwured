import { afterEach, describe, expect, it } from 'vitest'

import { speak } from '../lib/testLanguage'
import type { MediaItem, SessionDetail, SessionStretch, SessionSummary } from '../lib/types'
import { bars, byMonth, hung, localMs, playedText, pointLabel, points, sameEvening, SLOTS, within, zoomTo } from './sessions'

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

  it('merges what is closer than asked', () => {
    const at = (s: string) => `2026-12-20 21:${s}`
    const session = detail(at('00:00'), at('16:40'), [media(at('01:40')), media(at('02:40')), media(at('03:20'))])
    expect(points(session, 1000, 96).map((p) => p.items.length)).toEqual([2, 1])
    expect(points(session, 1000).map((p) => p.items.length)).toEqual([1, 1, 1])
  })

  it('the pictures never overlap nor leave the track, and keep every media', () => {
    for (const count of [1, 2, 9, 60]) {
      // Close at both ends, far in the middle.
      const minute = (n: number) => (n % 2 ? 179 - n : n)
      const times = Array.from({ length: count }, (_, n) => minute(n)).sort((a, b) => a - b)
      const items = times.map((m) => media(`2026-12-20 ${20 + Math.floor(m / 60)}:${String(m % 60).padStart(2, '0')}:00`))
      const session = detail('2026-12-20 20:00:00', '2026-12-20 22:59:00', items)
      for (const look of ['film', 'polaroids'] as const) {
        const { slot } = SLOTS[look]
        for (const width of [300, 600, 1200]) {
          const shown = hung(session, width, look)
          expect(shown.reduce((sum, p) => sum + p.items.length, 0)).toBe(count)
          let from = 0
          for (const { x } of shown) {
            expect(x - slot / 2).toBeGreaterThanOrEqual(from - 1e-6)
            from = x + slot / 2
          }
          expect(from).toBeLessThanOrEqual(width + 1e-6)
        }
      }
    }
  })

  it('a point stays at its time when nothing is in its way', () => {
    const at = (s: string) => `2026-12-20 21:${s}`
    const session = detail(at('00:00'), at('16:40'), [media(at('08:20'))])
    for (const look of ['film', 'skyline', 'polaroids'] as const) {
      expect(hung(session, 1000, look).map((p) => [p.left, p.x])).toEqual([[50, 500]])
    }
  })

  it('is the same evening while a media is left', () => {
    const [a, b, c] = [media('2026-12-20 21:00:00'), media('2026-12-20 21:10:00'), media('2026-12-20 21:20:00')]
    const session = detail('2026-12-20 21:00:00', '2026-12-20 21:20:00', [a, b, c])
    // The first one deleted: another start, another id.
    expect(sameEvening(session, detail('2026-12-20 21:10:00', '2026-12-20 21:20:00', [b, c]))).toBe(true)
    expect(sameEvening(session, detail('2026-12-19 21:00:00', '2026-12-19 21:20:00', [media('2026-12-19 21:00:00')]))).toBe(false)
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

  describe('nearer', () => {
    const at = (time: string) => `2026-12-20 ${time}`
    // Three in two minutes, among four hours.
    const near = [media(at('21:00:00')), media(at('21:01:00')), media(at('21:02:00'))]
    const session = detail(at('20:00:00'), '2026-12-21 00:00:00', [media(at('20:10:00')), ...near, media(at('23:00:00'))], [
      stretch('Celeste', at('20:00:00'), at('20:30:00')),
      stretch('Hades', at('20:30:00'), '2026-12-21 00:00:00'),
    ])

    it('a point of several opens on its media alone, apart', () => {
      for (const look of ['film', 'skyline', 'polaroids'] as const) {
        const group = hung(session, 1000, look).find((p) => p.items.length > 1)!
        expect(group.items).toEqual(near)
        const view = within(session, zoomTo(session, group.items, 1000, look)!)
        expect(view.media).toEqual(near)
        expect(hung(view, 1000, look).map((p) => p.items.length)).toEqual([1, 1, 1])
      }
    })

    it('leaves out a neighbour however close', () => {
      const all = [media(at('21:00:00')), media(at('21:00:01')), media(at('21:10:00')), media(at('21:10:01'))]
      const close = detail(at('21:00:00'), at('21:10:01'), all)
      expect(within(close, zoomTo(close, all.slice(1, 3), 1000, 'film')!).media).toEqual(all.slice(1, 3))
    })

    it('goes on until every media is alone', () => {
      const all = Array.from({ length: 60 }, (_, n) => media(at(`21:00:${String(n).padStart(2, '0')}`)))
      let view = detail(at('20:00:00'), at('23:00:00'), all)
      let steps = 0
      for (let group; (group = hung(view, 1000, 'film').find((p) => p.items.length > 1)); steps++) {
        const span = zoomTo(view, group.items, 1000, 'film')
        expect(span).not.toBeNull()
        view = within(view, span!)
        expect(steps).toBeLessThan(5)
      }
      expect(view.media.length).toBeGreaterThan(1)
    })

    it('does not go nearer to what stays one point', () => {
      const same = [media(at('21:00:00')), media(at('21:00:00'))]
      const burst = detail(at('20:00:00'), at('23:00:00'), same)
      expect(zoomTo(burst, same, 1000, 'film')).toBeNull()
      expect(zoomTo(session, [near[0]], 1000, 'film')).toBeNull()
    })

    it('keeps the bars it is on, in their colour', () => {
      const view = within(session, zoomTo(session, near, 1000, 'film')!)
      expect(bars(view)).toEqual([{ game: 'Hades', left: 0, width: 100, tone: 1, recorded: true }])
    })

    it('tells the seconds when asked', () => {
      speak('fr')
      expect(pointLabel({ left: 0, items: [media(at('21:40:07'))] }, true)).toBe('Clip, 21:40:07')
    })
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
