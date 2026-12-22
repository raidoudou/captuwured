import { afterEach, describe, expect, it } from 'vitest'

import periodFixture from '../lib/fixtures/period_recap.json'
import { speak } from '../lib/testLanguage'
import type { MediaItem, PeriodBucket, PeriodGame, PeriodRecap } from '../lib/types'
import { density, gameNames, type Scene } from './looks/story'
import { endsOf, fileOf, momentOf, periodTitle, tick, titleOf, told, underOf, weight } from './period'
import { bars, dayText } from './sessions'

const day = (n: number, seconds = 0, captures = 0, game: string | null = null): PeriodBucket => {
  const text = `2026-12-${String(n).padStart(2, '0')}`
  return { start: text, end: text, seconds, captures, game }
}
const game = (name: string, seconds: number | null): PeriodGame => ({ game: name, seconds, clips: 0, screenshots: 0, new: false, icon: null })

function month(over: Partial<PeriodRecap> = {}): PeriodRecap {
  return {
    ...(periodFixture as PeriodRecap),
    kind: 'month',
    from: '2026-12-01',
    to: '2026-12-31',
    days: 3,
    hour: 21,
    games: [game('Hades', 9000), game('Celeste', 3600), game('A', 60), game('B', 50), game('C', 40)],
    chart: Array.from({ length: 31 }, (_, i) => day(i + 1)).map((b, i) =>
      i === 1 ? day(2, 3600, 0, 'Celeste') : i === 2 ? day(3, 5000, 1, 'Hades') : i === 3 ? day(4, 4000, 0, 'Hades') : i === 9 ? day(10, 0, 2, 'C') : b,
    ),
    ...over,
  }
}

afterEach(() => speak('en'))

describe('the recap of a period', () => {
  it('has its name, and that of its file', () => {
    const week = month({ kind: 'week', from: '2026-12-14', to: '2026-12-20' })
    const year = month({ kind: 'year', from: '2026-01-01' })
    expect(periodTitle(month())).toBe('December 2026')
    expect(periodTitle(year)).toBe('2026')
    expect(periodTitle(week)).toMatch(/^December 14\s*–\s*20, 2026$/)
    speak('fr')
    expect(periodTitle(week)).toMatch(/^14\s*–\s*20 décembre 2026$/)
    expect([month(), year, week].map((r) => fileOf(told(r)))).toEqual(['2026-12', '2026', '2026-12-14_2026-12-20'])
  })

  it('is told as an evening is, with days for hours', () => {
    const story = told(month())
    expect(titleOf(story)).toBe('December 2026')
    expect(underOf(story)).toMatch(/^3 days of play · mostly around 9:00\sPM$/)
    expect(momentOf(story, { taken_at: '2026-12-03 21:40:00' } as MediaItem)).toBe('Dec 3')
    expect(endsOf(story)).toEqual(['Dec 1', 'Dec 31'])
    // An evening is as before.
    const evening = { ...story, period: undefined }
    expect(titleOf(evening)).toBe(dayText(evening))
    expect(momentOf(evening, { taken_at: '2026-12-03 21:40:00' } as MediaItem)).toMatch(/^9:40\sPM$/)
    expect(fileOf(evening)).toBe('2026-12-01')
  })

  it('has a bar per run of days of a game, the most played first in colour', () => {
    const shown = bars(told(month()))
    expect(shown.map((b) => [b.game, b.tone, b.recorded])).toEqual([
      ['Celeste', 1, true],
      ['Hades', 0, true],
      ['C', 3, false],
    ])
    expect(shown[1].width).toBeCloseTo((2 / 31) * 100, 1)
  })

  it('is as high as each day was played, and flat without play', () => {
    const curve = density(told(month()), 311)
    const at = (n: number) => curve[Math.round(((n - 0.5) / 31) * 310)]
    expect(Math.max(...curve)).toBe(1)
    expect(at(3)).toBeGreaterThan(at(10))
    expect(at(10)).toBeGreaterThan(0)
    expect(at(20)).toBe(0)
    expect(weight(day(1, 0, 1))).toBeGreaterThan(0)
  })

  it('names its games with their time when asked', () => {
    const scene = { session: told(month()), theme: { tones: ['a', 'b', 'c', 'd'] } } as unknown as Scene
    expect(gameNames(scene, true).map((n) => n.name)).toEqual(['Hades · 2 h 30 min', 'Celeste · 1 h 00 min', 'A · 1 min', '+2'])
    expect(gameNames(scene)[0]).toEqual({ name: 'Hades', tone: 'a' })
  })

  it('marks its chart by day, date or month', () => {
    expect(tick('week', '2026-12-14')).toBe('Mon')
    expect(tick('month', '2026-12-15')).toBe('15')
    expect(tick('month', '2026-12-16')).toBe('')
    expect(tick('year', '2026-03-01')).toBe('Mar')
  })
})