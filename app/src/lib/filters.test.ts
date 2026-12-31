import { describe, expect, it } from 'vitest'

import {
  NO_FILTERS,
  applyChange,
  groupByGame,
  isFiltered,
  matchesQuery,
  rootMissingAfter,
  sortItems,
  toQuery,
  type FilterState,
} from './filters'
import type { LibraryChange, MediaItem } from './types'

const TODAY = '2026-12-12'

function media(id: number, fields: Partial<MediaItem> = {}): MediaItem {
  const name = fields.name ?? `Star Citizen ${id}.mp4`
  return {
    id,
    path: `C:\\Clips\\Star Citizen\\${name}`,
    name,
    game: 'Star Citizen',
    kind: 'clip',
    taken_at: '2026-12-12 21:04:33',
    duration_ms: 30_000,
    bytes: 1000,
    width: 3440,
    height: 1440,
    hdr: false,
    upload_status: 'none',
    share_url: null,
    mtime_ms: 0,
    favourite: false,
    ...fields,
  }
}

const change = (fields: Partial<LibraryChange>): LibraryChange => ({
  added: [],
  updated: [],
  removed: [],
  reset: false,
  root_missing: null,
  ...fields,
})

const filters = (fields: Partial<FilterState>): FilterState => ({ ...NO_FILTERS, ...fields })

describe('toQuery', () => {
  it('leaves everything out without filters', () => {
    expect(toQuery(NO_FILTERS, TODAY)).toEqual({})
  })

  it('keeps the game and the kind', () => {
    expect(toQuery(filters({ game: 'Elden Ring', kind: 'screenshot' }), TODAY)).toEqual({
      game: 'Elden Ring',
      kind: 'screenshot',
    })
  })

  it('turns each date preset into a range of days', () => {
    expect(toQuery(filters({ date: 'all' }), TODAY)).toEqual({})
    expect(toQuery(filters({ date: 'today' }), TODAY)).toEqual({ from: TODAY, to: TODAY })
    expect(toQuery(filters({ date: '7d' }), TODAY)).toEqual({ from: '2026-12-06', to: TODAY })
    expect(toQuery(filters({ date: '30d' }), TODAY)).toEqual({ from: '2026-11-13', to: TODAY })
  })

  it('crosses months and years', () => {
    expect(toQuery(filters({ date: '7d' }), '2026-03-02')).toEqual({ from: '2026-02-24', to: '2026-03-02' })
    expect(toQuery(filters({ date: '30d' }), '2027-01-10')).toEqual({ from: '2026-12-12', to: '2027-01-10' })
  })

  it('takes a custom range as given, an empty bound being left out', () => {
    expect(toQuery(filters({ date: 'custom', from: '2026-11-01', to: '2026-11-30' }), TODAY)).toEqual({
      from: '2026-11-01',
      to: '2026-11-30',
    })
    expect(toQuery(filters({ date: 'custom', from: '2026-11-01', to: '' }), TODAY)).toEqual({ from: '2026-11-01' })
    expect(toQuery(filters({ date: 'custom' }), TODAY)).toEqual({})
  })

  it('ignores the custom bounds of another preset', () => {
    expect(toQuery(filters({ date: 'all', from: '2026-11-01', to: '2026-11-30' }), TODAY)).toEqual({})
  })

  it('asks for the favourites alone', () => {
    expect(toQuery(filters({ favourites: true }), TODAY)).toEqual({ favourites: true })
  })

  it('trims the search, and leaves out a blank one', () => {
    expect(toQuery(filters({ search: '  citizen ' }), TODAY)).toEqual({ search: 'citizen' })
    expect(toQuery(filters({ search: '  ' }), TODAY)).toEqual({})
  })
})

describe('isFiltered', () => {
  it('is false without filters, the sort aside', () => {
    expect(isFiltered(NO_FILTERS)).toBe(false)
    expect(isFiltered(filters({ search: '   ' }))).toBe(false)
  })

  it('is true with any filter', () => {
    expect(isFiltered(filters({ game: 'Bureau' }))).toBe(true)
    expect(isFiltered(filters({ kind: 'clip' }))).toBe(true)
    expect(isFiltered(filters({ date: '7d' }))).toBe(true)
    expect(isFiltered(filters({ favourites: true }))).toBe(true)
    expect(isFiltered(filters({ search: 'x' }))).toBe(true)
  })
})

// The same cases as `queries_filter_by_game_kind_dates_and_name` of
// `clipper-library` (tests/index.rs): `matchesQuery` mirrors `Library::list`.
describe('matchesQuery', () => {
  const library = [
    media(1, { name: 'Star Citizen 2026-03-07 09-04-05.mp4', taken_at: '2026-03-07 09:04:05' }),
    media(2, { name: 'Star Citizen 2026-03-08 10-00-00.png', kind: 'screenshot', taken_at: '2026-03-08 10:00:00' }),
    media(3, { name: 'Elite 2026-03-09 11-00-00.png', game: 'Elite', kind: 'screenshot', taken_at: '2026-03-09 11:00:00' }),
    media(4, { name: 'Remise 50% 2026-03-10 12-00-00.png', game: 'Elite', kind: 'screenshot', taken_at: '2026-03-10 12:00:00' }),
  ]
  const ids = (query: Parameters<typeof matchesQuery>[1]) =>
    library.filter((item) => matchesQuery(item, query)).map((item) => item.id)

  it('filters by game, case ignored', () => {
    expect(ids({ game: 'Star Citizen' })).toEqual([1, 2])
    expect(ids({ game: 'elite' })).toEqual([3, 4])
  })

  it('folds the case of ASCII letters only in the game, as NOCASE of SQLite', () => {
    const accented = media(9, { game: 'Élite' })
    expect(matchesQuery(accented, { game: 'ÉLITE' })).toBe(true)
    expect(matchesQuery(accented, { game: 'élite' })).toBe(false)
  })

  it('filters by kind', () => {
    expect(ids({ kind: 'clip' })).toEqual([1])
  })

  it('includes both bounds of the dates', () => {
    expect(ids({ from: '2026-03-08', to: '2026-03-09' })).toEqual([2, 3])
  })

  it('searches the name, case ignored, without wildcards', () => {
    expect(ids({ search: 'citizen' })).toEqual([1, 2])
    expect(ids({ search: '50%' })).toEqual([4])
    expect(ids({ search: '_' })).toEqual([])
    expect(ids({ game: 'Star Citizen', kind: 'screenshot', search: 'CITIZEN' })).toEqual([2])
  })

  it('searches the name of the game too', () => {
    const renamed = media(9, { name: 'Atterrissage.mp4', game: 'Élite Dangerous' })
    expect(matchesQuery(renamed, { search: 'élite' })).toBe(true)
    expect(matchesQuery(renamed, { search: 'citizen' })).toBe(false)
  })

  it('keeps the favourites alone', () => {
    const [one, two] = [media(1, { favourite: true }), media(2)]
    expect([one, two].filter((item) => matchesQuery(item, { favourites: true }))).toEqual([one])
    expect([one, two].filter((item) => matchesQuery(item, { favourites: false }))).toEqual([one, two])
  })

  it('matches everything with null fields', () => {
    expect(ids({ game: null, kind: null, from: null, to: null, search: null })).toEqual([1, 2, 3, 4])
  })
})

describe('applyChange', () => {
  const older = media(1, { taken_at: '2026-12-10 10:00:00' })
  const newer = media(2, { taken_at: '2026-12-11 10:00:00' })
  const list = [newer, older]

  it('ignores a new clip that does not pass the filter', () => {
    const elden = media(3, { game: 'Elden Ring', taken_at: '2026-12-12 10:00:00' })
    expect(applyChange(list, change({ added: [elden] }), { game: 'Star Citizen' })).toEqual(list)
  })

  it('puts a new clip that passes the filter first', () => {
    const clip = media(3, { taken_at: '2026-12-12 10:00:00' })
    expect(applyChange(list, change({ added: [clip] }), { game: 'Star Citizen' }).map((i) => i.id)).toEqual([3, 2, 1])
  })

  it('a media that is no favourite any more leaves the favourites', () => {
    const starred = list.map((item) => ({ ...item, favourite: true }))
    expect(applyChange(starred, change({ updated: [older] }), { favourites: true }).map((i) => i.id)).toEqual([2])
  })

  it('puts an added media at its place in the order', () => {
    const between = media(3, { taken_at: '2026-12-10 18:00:00' })
    expect(applyChange(list, change({ added: [between] }), {}).map((i) => i.id)).toEqual([2, 3, 1])
  })

  it('breaks a tie on the date by id, highest first', () => {
    const same = media(3, { taken_at: newer.taken_at })
    expect(applyChange(list, change({ added: [same] }), {}).map((i) => i.id)).toEqual([3, 2, 1])
  })

  it('removes a removed media', () => {
    expect(applyChange(list, change({ removed: [2] }), {})).toEqual([older])
  })

  it('updates a media in place', () => {
    const renamed = { ...older, name: 'Atterrissage.mp4' }
    expect(applyChange(list, change({ updated: [renamed] }), {})).toEqual([newer, renamed])
  })

  it('drops an updated media that no longer passes the filter', () => {
    const renamed = { ...older, name: 'Atterrissage.mp4', game: 'Bureau' }
    expect(applyChange(list, change({ updated: [renamed] }), { search: 'citizen' })).toEqual([newer])
  })

  it('does not add a media twice', () => {
    expect(applyChange(list, change({ added: [newer] }), {})).toEqual(list)
  })

  it('leaves the list alone on a reset (the caller reads it again)', () => {
    expect(applyChange(list, change({ reset: true }), {})).toBe(list)
  })

  it('does not change the list it is given', () => {
    const copy = [...list]
    applyChange(list, change({ removed: [1], added: [media(3)] }), {})
    expect(list).toEqual(copy)
  })
})

describe('rootMissingAfter', () => {
  it('follows the rescan the core ran before a reset', () => {
    // The disk was plugged back in, then « Redémarrer le moteur ».
    expect(rootMissingAfter(true, change({ reset: true, root_missing: false }))).toBe(false)
    expect(rootMissingAfter(false, change({ reset: true, root_missing: true }))).toBe(true)
  })

  it('follows any change that comes from a rescan', () => {
    expect(rootMissingAfter(true, change({ added: [media(1)], root_missing: false }))).toBe(false)
  })

  it('keeps what was known when the change says nothing of the folder', () => {
    expect(rootMissingAfter(true, change({ added: [media(1)] }))).toBe(true)
    expect(rootMissingAfter(false, change({ reset: true }))).toBe(false)
  })
})

describe('sortItems', () => {
  const a = media(1, { taken_at: '2026-12-10 10:00:00', bytes: 500 })
  const b = media(2, { taken_at: '2026-12-11 10:00:00', bytes: 900 })
  const c = media(3, { taken_at: '2026-12-11 10:00:00', bytes: 900 })
  const items = [a, b, c]
  const ids = (key: Parameters<typeof sortItems>[1]) => sortItems(items, key).map((i) => i.id)

  it('puts the most recent first, then the highest id', () => {
    expect(ids('newest')).toEqual([3, 2, 1])
  })

  it('puts the oldest first, then the lowest id', () => {
    expect(ids('oldest')).toEqual([1, 2, 3])
  })

  it('puts the largest first, then the highest id', () => {
    expect(ids('largest')).toEqual([3, 2, 1])
  })

  it('puts the smallest first, then the lowest id', () => {
    expect(ids('smallest')).toEqual([1, 2, 3])
  })

  it('sorts names as read, case and numbers aside', () => {
    const named = [media(1, { name: 'clip 10.mp4' }), media(2, { name: 'Clip 2.mp4' }), media(3, { name: 'Écran.png' })]
    expect(sortItems(named, 'name').map((i) => i.id)).toEqual([2, 1, 3])
    expect(sortItems(named, 'name-desc').map((i) => i.id)).toEqual([3, 1, 2])
  })

  it('sorts by duration, the screenshots last either way', () => {
    const timed = [
      media(1, { duration_ms: 30_000 }),
      media(2, { duration_ms: null, kind: 'screenshot' }),
      media(3, { duration_ms: 90_000 }),
    ]
    expect(sortItems(timed, 'longest').map((i) => i.id)).toEqual([3, 1, 2])
    expect(sortItems(timed, 'shortest').map((i) => i.id)).toEqual([1, 3, 2])
  })

  it('does not change the list it is given', () => {
    sortItems(items, 'newest')
    expect(items.map((i) => i.id)).toEqual([1, 2, 3])
  })
})

describe('groupByGame', () => {
  it('makes one group per game, in the order of their first media', () => {
    const items = [
      media(1, { game: 'Elden Ring', bytes: 100 }),
      media(2, { game: 'Star Citizen', bytes: 250 }),
      media(3, { game: 'Elden Ring', bytes: 50 }),
    ]
    expect(groupByGame(items)).toEqual([
      { game: 'Elden Ring', items: [items[0], items[2]], count: 2, bytes: 150 },
      { game: 'Star Citizen', items: [items[1]], count: 1, bytes: 250 },
    ])
  })

  it('makes no group of nothing', () => {
    expect(groupByGame([])).toEqual([])
  })
})
