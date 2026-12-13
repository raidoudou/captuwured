import { describe, expect, it } from 'vitest'

import {
  NONE,
  extendTo,
  keepPresent,
  move,
  nextAfterRemoval,
  pick,
  selectAll,
  selectedIn,
  toggle,
  type Selection,
} from './selection'

const sel = (ids: number[], anchor: number | null = null): Selection => ({ ids: new Set(ids), anchor })
const ids = (s: Selection) => [...s.ids].sort((a, b) => a - b)

// Two groups shown as a grid of 3 columns:
//   1 2 3      group A
//   4 5
//   6 7 8      group B
//   9
const LAYOUT = [
  [1, 2, 3, 4, 5],
  [6, 7, 8, 9],
]
const ORDER = LAYOUT.flat()

describe('pick', () => {
  it('selects only the clicked media', () => {
    const s = pick(sel([1, 2], 1), ORDER, 5, {})
    expect(ids(s)).toEqual([5])
    expect(s.anchor).toBe(5)
  })

  it('toggles with Ctrl', () => {
    expect(ids(pick(sel([1, 2], 1), ORDER, 5, { ctrl: true }))).toEqual([1, 2, 5])
    const off = pick(sel([1, 2], 1), ORDER, 2, { ctrl: true })
    expect(ids(off)).toEqual([1])
    expect(off.anchor).toBe(2)
  })

  it('selects a range from the anchor with Shift, across groups', () => {
    const s = pick(sel([4], 4), ORDER, 7, { shift: true })
    expect(ids(s)).toEqual([4, 5, 6, 7])
    expect(s.anchor).toBe(4)
  })

  it('selects a range backwards', () => {
    expect(ids(pick(sel([7], 7), ORDER, 3, { shift: true }))).toEqual([3, 4, 5, 6, 7])
  })

  it('adds the range to the selection with Ctrl+Shift', () => {
    expect(ids(pick(sel([1, 8], 8), ORDER, 9, { shift: true, ctrl: true }))).toEqual([1, 8, 9])
  })

  it('selects the media alone with Shift and no anchor shown', () => {
    const s = pick(sel([], 42), ORDER, 3, { shift: true })
    expect(ids(s)).toEqual([3])
    expect(s.anchor).toBe(3)
  })

  it('leaves out of a range what is not shown (folded group)', () => {
    expect(ids(pick(sel([4], 4), [1, 2, 3, 4, 5], 2, { shift: true }))).toEqual([2, 3, 4])
  })
})

describe('toggle', () => {
  it('adds or takes out one media and moves the anchor', () => {
    expect(ids(toggle(sel([1]), 2))).toEqual([1, 2])
    const s = toggle(sel([1, 2]), 2)
    expect(ids(s)).toEqual([1])
    expect(s.anchor).toBe(2)
  })
})

describe('extendTo', () => {
  it('selects from the anchor to the target', () => {
    const s = extendTo(sel([2], 2), ORDER, 2, 7)
    expect(ids(s)).toEqual([2, 3, 4, 5, 6, 7])
    expect(s.anchor).toBe(2)
  })

  it('starts from the focused media without anchor', () => {
    expect(ids(extendTo(NONE, ORDER, 5, 6))).toEqual([5, 6])
  })

  it('shrinks back toward the anchor', () => {
    expect(ids(extendTo(sel([2, 3, 4], 2), ORDER, 4, 3))).toEqual([2, 3])
  })
})

describe('selectAll / selectedIn / keepPresent', () => {
  it('selects all that is shown', () => {
    expect(ids(selectAll(ORDER))).toEqual(ORDER)
  })

  it('gives the selected media that are shown, in their order', () => {
    expect(selectedIn(sel([9, 2, 42]), ORDER)).toEqual([2, 9])
  })

  it('drops what is gone, and the anchor with it', () => {
    const s = keepPresent(sel([1, 2, 3], 3), new Set([1, 2]))
    expect(ids(s)).toEqual([1, 2])
    expect(s.anchor).toBeNull()
  })

  it('gives the same selection back when nothing is gone', () => {
    const s = sel([1, 2], 1)
    expect(keepPresent(s, new Set(ORDER))).toBe(s)
  })
})

describe('move', () => {
  const at = (from: number | null, key: Parameters<typeof move>[2], columns = 3) => move(LAYOUT, from, key, columns)

  it('goes left and right through the order, across groups', () => {
    expect(at(2, 'ArrowRight')).toBe(3)
    expect(at(5, 'ArrowRight')).toBe(6)
    expect(at(6, 'ArrowLeft')).toBe(5)
    expect(at(1, 'ArrowLeft')).toBe(1)
    expect(at(9, 'ArrowRight')).toBe(9)
  })

  it('goes up and down a column inside a group', () => {
    expect(at(2, 'ArrowDown')).toBe(5)
    expect(at(5, 'ArrowUp')).toBe(2)
    expect(at(7, 'ArrowDown')).toBe(9)
  })

  it('goes down to the last row when the column is short', () => {
    expect(at(3, 'ArrowDown')).toBe(5)
  })

  it('goes down into the first row of the next group, same column', () => {
    expect(at(5, 'ArrowDown')).toBe(7)
    expect(at(4, 'ArrowDown')).toBe(6)
  })

  it('goes up into the last row of the previous group, same column', () => {
    expect(at(8, 'ArrowUp')).toBe(5)
    expect(at(6, 'ArrowUp')).toBe(4)
  })

  it('clamps the column in a short last row above', () => {
    // Group A's last row has 2 media; column 3 lands on its last one.
    expect(move([[1, 2, 3, 4, 5], [6, 7, 8]], 8, 'ArrowUp', 3)).toBe(5)
  })

  it('stays at the edges', () => {
    expect(at(2, 'ArrowUp')).toBe(2)
    expect(at(9, 'ArrowDown')).toBe(9)
  })

  it('goes to the first and last media', () => {
    expect(at(7, 'Home')).toBe(1)
    expect(at(2, 'End')).toBe(9)
  })

  it('starts on the first media without focus, or focus no longer shown', () => {
    expect(at(null, 'ArrowDown')).toBe(1)
    expect(at(42, 'ArrowRight')).toBe(1)
  })

  it('gives nothing when nothing is shown', () => {
    expect(move([], 1, 'ArrowDown', 3)).toBeNull()
  })

  it('works with one column', () => {
    expect(at(5, 'ArrowDown', 1)).toBe(6)
    expect(at(6, 'ArrowUp', 1)).toBe(5)
  })
})

describe('nextAfterRemoval', () => {
  it('gives the next media still there', () => {
    expect(nextAfterRemoval(ORDER, new Set([3, 4]), 3)).toBe(5)
  })

  it('gives the previous one at the end', () => {
    expect(nextAfterRemoval(ORDER, new Set([8, 9]), 9)).toBe(7)
  })

  it('keeps the focus when it was not removed', () => {
    expect(nextAfterRemoval(ORDER, new Set([3]), 7)).toBe(7)
  })

  it('gives nothing when all is removed', () => {
    expect(nextAfterRemoval([1, 2], new Set([1, 2]), 1)).toBeNull()
  })
})
