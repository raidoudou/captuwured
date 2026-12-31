import { describe, expect, it } from 'vitest'

import {
  DEFAULT_VIEW,
  MAX_SIZE,
  MIN_SIZE,
  SLIDER_MAX,
  columnSort,
  fromSlider,
  loadArrangement,
  loadView,
  saveArrangement,
  saveView,
  sortByColumn,
  step,
  toSlider,
  viewLabel,
  type View,
} from './view'

const grid = (size: number): View => ({ mode: 'grid', size })

describe('the slider of the view', () => {
  it('goes from the largest cards at the top to the details at the bottom', () => {
    expect(toSlider(grid(MAX_SIZE))).toBe(0)
    expect(toSlider(grid(MIN_SIZE))).toBeLessThan(toSlider({ mode: 'list', size: 200 }))
    expect(toSlider({ mode: 'details', size: 200 })).toBe(SLIDER_MAX)
  })

  it('reads back what it shows', () => {
    for (const view of [grid(MAX_SIZE), grid(200), grid(MIN_SIZE)]) {
      expect(fromSlider(toSlider(view), view)).toEqual(view)
    }
    const list: View = { mode: 'list', size: 200 }
    expect(fromSlider(toSlider(list), list)).toEqual(list)
  })

  it('snaps to the list or the details past the cards, keeping their size', () => {
    const current = grid(240)
    expect(fromSlider(MAX_SIZE - MIN_SIZE + 5, current)).toEqual(grid(MIN_SIZE))
    expect(fromSlider(toSlider({ mode: 'list', size: 0 }) - 5, current)).toEqual({ mode: 'list', size: 240 })
    expect(fromSlider(SLIDER_MAX - 5, current)).toEqual({ mode: 'details', size: 240 })
  })
})

describe('a step of Ctrl + wheel', () => {
  it('grows and shrinks the cards within their bounds', () => {
    expect(step(grid(200), 1)).toEqual(grid(220))
    expect(step(grid(MAX_SIZE - 5), 1)).toEqual(grid(MAX_SIZE))
    expect(step(grid(MIN_SIZE + 5), -1)).toEqual(grid(MIN_SIZE))
  })

  it('goes past the smallest cards to the list, then the details, and back', () => {
    const list = step(grid(MIN_SIZE), -1)
    expect(list.mode).toBe('list')
    const details = step(list, -1)
    expect(details.mode).toBe('details')
    expect(step(details, -1)).toEqual(details)
    expect(step(details, 1).mode).toBe('list')
    expect(step(list, 1)).toEqual(grid(MIN_SIZE))
  })
})

describe('the name of the view', () => {
  it('is the nearest preset for the cards', () => {
    expect(viewLabel(grid(300))).toBe('Large icons')
    expect(viewLabel(grid(200))).toBe('Medium icons')
    expect(viewLabel(grid(MIN_SIZE))).toBe('Small icons')
    expect(viewLabel({ mode: 'list', size: 200 })).toBe('List')
    expect(viewLabel({ mode: 'details', size: 200 })).toBe('Details')
  })
})

describe('the view kept between sessions', () => {
  it('comes back as it was saved', () => {
    const store = new Map<string, string>()
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) }
    saveView({ mode: 'list', size: 260 }, storage)
    expect(loadView(storage)).toEqual({ mode: 'list', size: 260 })
  })

  it('is the default when missing or damaged', () => {
    expect(loadView({ getItem: () => null })).toEqual(DEFAULT_VIEW)
    expect(loadView({ getItem: () => '{oops' })).toEqual(DEFAULT_VIEW)
    expect(loadView({ getItem: () => '{"mode":"huge","size":200}' })).toEqual(DEFAULT_VIEW)
    expect(loadView({ getItem: () => '{"mode":"grid","size":9000}' })).toEqual(grid(MAX_SIZE))
  })
})

describe('the order kept between sessions', () => {
  it('comes back as it was saved', () => {
    const store = new Map<string, string>()
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) }
    saveArrangement({ sort: 'largest', grouped: false }, storage)
    expect(loadArrangement(storage)).toEqual({ sort: 'largest', grouped: false })
  })

  it('is the newest first, by game, when missing or damaged', () => {
    const start = { sort: 'newest', grouped: true }
    for (const raw of [null, '{oops', '"x"', '{"sort":"random","grouped":3}']) {
      expect(loadArrangement({ getItem: () => raw })).toEqual(start)
    }
  })
})

describe('the headers of the details', () => {
  it('sort by their column, then the other way', () => {
    expect(sortByColumn('newest', 'name')).toBe('name')
    expect(sortByColumn('name', 'name')).toBe('name-desc')
    expect(sortByColumn('name-desc', 'name')).toBe('name')
    expect(sortByColumn('newest', 'date')).toBe('oldest')
    expect(sortByColumn('oldest', 'size')).toBe('largest')
  })

  it('say which way they sort', () => {
    expect(columnSort('name', 'name')).toBe('ascending')
    expect(columnSort('newest', 'date')).toBe('descending')
    expect(columnSort('oldest', 'date')).toBe('ascending')
    expect(columnSort('largest', 'name')).toBe('none')
  })
})
