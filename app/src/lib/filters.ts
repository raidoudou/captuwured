// The filters of the library page and what the page does with the list it
// has loaded: apply a change pushed by the core, sort, group by game.

import { intl, language } from './i18n.svelte'
import type { LibraryChange, LibraryQuery, MediaItem, MediaKind } from './types'

/// The date filter: a preset, or a range picked by hand.
export type DatePreset = 'all' | 'today' | '7d' | '30d' | 'custom'

/// What the filters of the page say. `from` / `to` (`"YYYY-MM-DD"`) only
/// count with `custom`.
export type FilterState = {
  game: string | null
  kind: MediaKind | null
  date: DatePreset
  from?: string
  to?: string
  search: string
  /// The favourites alone.
  favourites: boolean
}

/// The order of the grid, done on the loaded list.
export type SortKey = 'newest' | 'oldest' | 'largest' | 'smallest' | 'name' | 'name-desc' | 'longest' | 'shortest'

export const SORT_KEYS: readonly SortKey[] = [
  'newest',
  'oldest',
  'largest',
  'smallest',
  'name',
  'name-desc',
  'longest',
  'shortest',
]

export const NO_FILTERS: FilterState = { game: null, kind: null, date: 'all', search: '', favourites: false }

/// Whether any filter narrows the list (an empty list is then "no result",
/// not "empty library").
export function isFiltered(state: FilterState): boolean {
  return state.game !== null || state.kind !== null || state.date !== 'all' || state.search.trim() !== '' || state.favourites
}

/// Days back from today (included) of each rolling preset.
const ROLLING: Partial<Record<DatePreset, number>> = { today: 0, '7d': 6, '30d': 29 }

/// `day` (`"YYYY-MM-DD"`) moved by `delta` days, in calendar days (no time
/// zone involved).
function shiftDay(day: string, delta: number): string {
  const [year, month, date] = day.split('-').map(Number)
  return new Date(Date.UTC(year, month - 1, date + delta)).toISOString().slice(0, 10)
}

/// Today in local time, `"YYYY-MM-DD"` (the `taken_at` of the index are local).
export function localDay(now: Date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
}

/// The query of `library_list` for `state`; `today` is `"YYYY-MM-DD"`.
/// What does not filter is left out.
export function toQuery(state: FilterState, today: string): LibraryQuery {
  const query: LibraryQuery = {}
  if (state.game) query.game = state.game
  if (state.kind) query.kind = state.kind
  const back = ROLLING[state.date]
  if (back !== undefined) {
    query.from = shiftDay(today, -back)
    query.to = today
  } else if (state.date === 'custom') {
    if (state.from) query.from = state.from
    if (state.to) query.to = state.to
  }
  const search = state.search.trim()
  if (search) query.search = search
  if (state.favourites) query.favourites = true
  return query
}

/// Lower case of the ASCII letters only, as `COLLATE NOCASE` of SQLite.
const asciiLower = (s: string) => s.replace(/[A-Z]/g, (c) => c.toLowerCase())

/// Whether `item` is in the answer of `library_list(query)`. Mirror of
/// `Library::list` (crate `clipper-library`), kept to the same cases by
/// `filters.test.ts`: game equal with the case of ASCII ignored (NOCASE),
/// same kind, `from` / `to`
/// included on the day of `taken_at` (its first 10 characters), search
/// contained in the name or in the game with case ignored (no wildcard),
/// favourites alone when asked.
export function matchesQuery(item: MediaItem, query: LibraryQuery): boolean {
  const day = item.taken_at.slice(0, 10)
  const search = query.search?.toLowerCase()
  return (
    (!query.game || asciiLower(item.game) === asciiLower(query.game)) &&
    (!query.kind || item.kind === query.kind) &&
    (!query.from || day >= query.from) &&
    (!query.to || day <= query.to) &&
    (!search || item.name.toLowerCase().includes(search) || item.game.toLowerCase().includes(search)) &&
    (!query.favourites || item.favourite)
  )
}

/// The order of `library_list`: most recent first, then highest id.
function newestFirst(a: MediaItem, b: MediaItem): number {
  if (a.taken_at !== b.taken_at) return a.taken_at < b.taken_at ? 1 : -1
  return b.id - a.id
}

/// `items` (in the order of `library_list`) after `change`, without reading
/// the index again: removed media leave, added and updated ones that match
/// `query` take their place in the order, the others leave. A `reset`
/// gives `items` back as is: the caller reads the list again.
export function applyChange(items: MediaItem[], change: LibraryChange, query: LibraryQuery): MediaItem[] {
  if (change.reset) return items
  const removed = new Set(change.removed)
  const incoming = new Map<number, MediaItem>()
  for (const item of [...change.added, ...change.updated]) incoming.set(item.id, item)
  const next = items.filter((item) => !removed.has(item.id) && !incoming.has(item.id))
  for (const item of incoming.values()) {
    if (removed.has(item.id) || !matchesQuery(item, query)) continue
    let low = 0
    let high = next.length
    while (low < high) {
      const middle = (low + high) >> 1
      if (newestFirst(next[middle], item) < 0) low = middle + 1
      else high = middle
    }
    next.splice(low, 0, item)
  }
  return next
}

/// Whether the library folder is missing, after `change`: what the rescan
/// behind the change found, or `known` when the change comes from no
/// rescan.
export function rootMissingAfter(known: boolean, change: LibraryChange): boolean {
  return change.root_missing ?? known
}

const ORDERS: Record<SortKey, (a: MediaItem, b: MediaItem) => number> = {
  newest: newestFirst,
  oldest: (a, b) => -newestFirst(a, b),
  largest: (a, b) => b.bytes - a.bytes || b.id - a.id,
  smallest: (a, b) => a.bytes - b.bytes || a.id - b.id,
  name: (a, b) => byName().compare(a.name, b.name) || a.id - b.id,
  'name-desc': (a, b) => byName().compare(b.name, a.name) || b.id - a.id,
  longest: (a, b) => byDuration(a, b, -1) || newestFirst(a, b),
  shortest: (a, b) => byDuration(a, b, 1) || newestFirst(a, b),
}

const collators = new Map<string, Intl.Collator>()

/// Names as a person reads them, in the language in use: case and accents
/// aside, "clip 2" before "clip 10".
function byName(): Intl.Collator {
  const code = language().code
  let collator = collators.get(code)
  if (!collator) {
    collator = intl((c) => new Intl.Collator(c, { numeric: true, sensitivity: 'base' }))
    collators.set(code, collator)
  }
  return collator
}

/// By duration, `direction` 1 for the shortest first; what has none (the
/// screenshots) last either way.
function byDuration(a: MediaItem, b: MediaItem, direction: 1 | -1): number {
  if (a.duration_ms === null || b.duration_ms === null) {
    return (a.duration_ms === null ? 1 : 0) - (b.duration_ms === null ? 1 : 0)
  }
  return direction * (a.duration_ms - b.duration_ms)
}

/// A sorted copy of `items`; a tie goes by id.
export function sortItems(items: MediaItem[], key: SortKey): MediaItem[] {
  return [...items].sort(ORDERS[key])
}

export type GameGroup = { game: string; items: MediaItem[]; count: number; bytes: number }

/// `items` in one group without a name, in their order (every game mixed).
export function inOneGroup(items: MediaItem[]): GameGroup[] {
  if (!items.length) return []
  return [{ game: '', items, count: items.length, bytes: items.reduce((sum, item) => sum + item.bytes, 0) }]
}

/// `items` by game, the groups in the order of the first media of each.
export function groupByGame(items: MediaItem[]): GameGroup[] {
  const groups = new Map<string, GameGroup>()
  for (const item of items) {
    let group = groups.get(item.game)
    if (!group) {
      group = { game: item.game, items: [], count: 0, bytes: 0 }
      groups.set(item.game, group)
    }
    group.items.push(item)
    group.count++
    group.bytes += item.bytes
  }
  return [...groups.values()]
}
