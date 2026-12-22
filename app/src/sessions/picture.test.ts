import { describe, expect, it } from 'vitest'

import type { MediaItem } from '../lib/types'
import { proposed, toggled } from './picture'

const media = (id: number): MediaItem => ({ id, kind: 'clip', taken_at: '2026-12-20 21:00:00' }) as MediaItem

describe('the media proposed', () => {
  it('are six at most, spread over the evening', () => {
    const eleven = Array.from({ length: 11 }, (_, n) => media(n))
    expect(proposed(eleven)).toEqual([0, 2, 4, 6, 8, 10])
    expect(proposed(eleven.slice(0, 2))).toEqual([0, 1])
    expect(proposed([])).toEqual([])
  })

  it('the favourites are among them, in the order of the evening', () => {
    const starred = (id: number, on: number[]) => ({ ...media(id), favourite: on.includes(id) })
    const eleven = (on: number[]) => Array.from({ length: 11 }, (_, n) => starred(n, on))
    expect(proposed(eleven([1, 2]))).toEqual([0, 1, 2, 4, 7, 10])
    expect(proposed(eleven([0, 1, 2, 3, 4, 5, 6]))).toEqual([0, 1, 2, 3, 4, 6])
  })

  it('a seventh is refused, one chosen can be taken out', () => {
    expect(toggled([1, 2, 3, 4, 5], 6)).toEqual([1, 2, 3, 4, 5, 6])
    expect(toggled([1, 2, 3, 4, 5, 6], 7)).toBeNull()
    expect(toggled([1, 2, 3, 4, 5, 6], 2)).toEqual([1, 3, 4, 5, 6])
  })
})