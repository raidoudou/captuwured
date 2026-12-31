// How the library is shown: a grid of cards of a chosen width, a list, or
// details in columns. One scale goes from the largest cards to the details
// (the slider of the « Affichage » menu, Ctrl + wheel, Ctrl + / Ctrl −).

import { SORT_KEYS, type SortKey } from '../lib/filters'
import { t } from '../lib/i18n.svelte'

export type ViewMode = 'grid' | 'list' | 'details'

export type View = {
  mode: ViewMode
  /// Width of a card of the grid, in CSS pixels (kept in the other modes).
  size: number
}

export const MIN_SIZE = 120
export const MAX_SIZE = 320
/// What Ctrl + wheel, Ctrl + and Ctrl − add or take from a card.
export const SIZE_STEP = 20

export const DEFAULT_VIEW: View = { mode: 'grid', size: 160 }

export type Preset = 'large' | 'medium' | 'small'

/// The sizes named in the menu, largest first.
export const PRESETS: readonly { size: number; preset: Preset }[] = [
  { size: 320, preset: 'large' },
  { size: 220, preset: 'medium' },
  { size: 140, preset: 'small' },
]

/// The name of a preset, in the language in use.
export function presetLabel(preset: Preset): string {
  if (preset === 'large') return t('library.view.large')
  if (preset === 'medium') return t('library.view.medium')
  return t('library.view.small')
}

// The slider, top to bottom: the cards from the largest to the smallest,
// then the list, then the details (fixed points past a gap).
const GRID_END = MAX_SIZE - MIN_SIZE
const LIST_AT = GRID_END + 30
const DETAILS_AT = LIST_AT + 30
export const SLIDER_MAX = DETAILS_AT

const clampSize = (size: number) => Math.min(MAX_SIZE, Math.max(MIN_SIZE, Math.round(size)))

/// Where `view` is on the slider (0 at the top).
export function toSlider(view: View): number {
  if (view.mode === 'list') return LIST_AT
  if (view.mode === 'details') return DETAILS_AT
  return MAX_SIZE - clampSize(view.size)
}

/// The view at `position` on the slider: a list or details snap to their
/// point; the size of the cards is kept when it does not apply.
export function fromSlider(position: number, current: View): View {
  if (position >= (LIST_AT + DETAILS_AT) / 2) return { mode: 'details', size: current.size }
  if (position >= (GRID_END + LIST_AT) / 2) return { mode: 'list', size: current.size }
  return { mode: 'grid', size: clampSize(MAX_SIZE - position) }
}

/// One step along the scale: `1` larger, `-1` smaller (the smallest cards,
/// then the list, then the details).
export function step(view: View, direction: 1 | -1): View {
  if (view.mode === 'details') return direction > 0 ? { ...view, mode: 'list' } : view
  if (view.mode === 'list') return direction > 0 ? { mode: 'grid', size: MIN_SIZE } : { ...view, mode: 'details' }
  if (direction < 0 && view.size <= MIN_SIZE) return { ...view, mode: 'list' }
  return { mode: 'grid', size: clampSize(view.size + direction * SIZE_STEP) }
}

/// The name of `view` in the menu: the nearest preset for the cards.
export function viewLabel(view: View): string {
  if (view.mode === 'list') return t('library.view.list')
  if (view.mode === 'details') return t('library.view.details')
  return presetLabel(
    PRESETS.reduce((best, p) => (Math.abs(p.size - view.size) < Math.abs(best.size - view.size) ? p : best)).preset,
  )
}

const STORAGE_KEY = 'clipper.library.view'

/// The view kept by the last session; the default when none or unreadable.
export function loadView(storage: Pick<Storage, 'getItem'> | undefined = globalThis.localStorage): View {
  try {
    const raw = JSON.parse(storage?.getItem(STORAGE_KEY) ?? 'null')
    if (raw && ['grid', 'list', 'details'].includes(raw.mode) && Number.isFinite(raw.size)) {
      return { mode: raw.mode, size: clampSize(raw.size) }
    }
  } catch {
    // A value written by hand: the default.
  }
  return { ...DEFAULT_VIEW }
}

export function saveView(view: View, storage: Pick<Storage, 'setItem'> | undefined = globalThis.localStorage) {
  try {
    storage?.setItem(STORAGE_KEY, JSON.stringify(view))
  } catch {
    // Storage full or refused: the view is only lost at the next start.
  }
}

/// The order of the list, and whether it is cut by game.
export type Arrangement = { sort: SortKey; grouped: boolean }

const ARRANGEMENT_KEY = 'clipper.library.arrangement'

/// The arrangement kept by the last session, else the newest first, by game.
export function loadArrangement(storage: Pick<Storage, 'getItem'> | undefined = globalThis.localStorage): Arrangement {
  const kept: Arrangement = { sort: 'newest', grouped: true }
  try {
    const raw = JSON.parse(storage?.getItem(ARRANGEMENT_KEY) ?? 'null')
    if (SORT_KEYS.includes(raw?.sort)) kept.sort = raw.sort
    if (typeof raw?.grouped === 'boolean') kept.grouped = raw.grouped
  } catch {
    // A value written by hand: the default.
  }
  return kept
}

export function saveArrangement(
  arrangement: Arrangement,
  storage: Pick<Storage, 'setItem'> | undefined = globalThis.localStorage,
) {
  try {
    storage?.setItem(ARRANGEMENT_KEY, JSON.stringify(arrangement))
  } catch {
    // Storage full or refused: only lost at the next start.
  }
}

/// The columns of the details that sort, with their two orders (the first
/// is the one a first click gives).
export const SORT_COLUMNS = {
  name: ['name', 'name-desc'],
  date: ['newest', 'oldest'],
  duration: ['longest', 'shortest'],
  size: ['largest', 'smallest'],
} as const satisfies Record<string, readonly [SortKey, SortKey]>

export type SortColumn = keyof typeof SORT_COLUMNS

/// A click on the header of `column`: its first order, or the other one
/// when it is already sorted by it.
export function sortByColumn(current: SortKey, column: SortColumn): SortKey {
  const [first, second] = SORT_COLUMNS[column]
  return current === first ? second : first
}

/// How the details are sorted by `column` (for `aria-sort`).
export function columnSort(current: SortKey, column: SortColumn): 'ascending' | 'descending' | 'none' {
  const [first, second] = SORT_COLUMNS[column]
  const ascendingFirst = column === 'name'
  if (current === first) return ascendingFirst ? 'ascending' : 'descending'
  if (current === second) return ascendingFirst ? 'descending' : 'ascending'
  return 'none'
}
