import { describe, expect, it } from 'vitest'

import type { CleaningReason, CleaningSuggestion, MediaItem } from '../lib/types'
import { under, weightOf, without, withValue } from './cleaning'

const suggestion = (id: number, bytes: number, ...reasons: CleaningReason[]): CleaningSuggestion => ({
  item: { id, bytes } as MediaItem,
  reasons,
  same_as: null,
})

describe('the cleaning assistant', () => {
  const list = [suggestion(1, 500, 'alike', 'large'), suggestion(2, 30, 'old'), suggestion(3, 7, 'blank'), suggestion(4, 1, 'short', 'old')]
  const ids = (found: CleaningSuggestion[]) => found.map((s) => s.item.id)

  it('puts a media under each of its reasons, and once under all', () => {
    expect(ids(under(list, 'all'))).toEqual([1, 2, 3, 4])
    expect(ids(under(list, 'duplicates'))).toEqual([1])
    expect(ids(under(list, 'large'))).toEqual([1])
    expect(ids(under(list, 'old'))).toEqual([2, 4])
    expect(ids(under(list, 'poor'))).toEqual([3, 4])
  })

  it('weighs what is checked', () => {
    expect(weightOf(list, new Set([1, 3, 99]))).toBe(507)
  })

  it('forgets what is gone, and that a media was its twin', () => {
    const twin = (id: number, of: number, ...reasons: CleaningReason[]) => ({ ...suggestion(id, 1, ...reasons), same_as: { id: of } as MediaItem })
    const left = without([suggestion(1, 1, 'old'), twin(2, 1, 'alike'), twin(3, 1, 'same_file', 'large'), twin(4, 9, 'alike')], new Set([1]))
    expect(left.map((s) => [s.item.id, s.reasons, s.same_as?.id])).toEqual([
      [3, ['large'], undefined],
      [4, ['alike'], 9],
    ])
  })

  it('offers a value written by hand', () => {
    expect(withValue([0, 3, 6], 3)).toEqual([0, 3, 6])
    expect(withValue([0, 3, 6], 5)).toEqual([0, 3, 5, 6])
  })
})