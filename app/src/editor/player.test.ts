import { describe, expect, it } from 'vitest'

import { syncAction } from './player'

describe('syncAction', () => {
  it('leaves a gap of at most 15 ms alone', () => {
    expect(syncAction(10, 10, true)).toEqual({ kind: 'none' })
    expect(syncAction(10.015, 10, true)).toEqual({ kind: 'none' })
    expect(syncAction(10, 10.01, true)).toEqual({ kind: 'none' })
    expect(syncAction(10, 10.01, false)).toEqual({ kind: 'none' })
  })

  it('speeds up a sound that lags behind the image', () => {
    expect(syncAction(10.1, 10, true)).toEqual({ kind: 'rate', rate: 1.03 })
  })

  it('slows down a sound ahead of the image', () => {
    expect(syncAction(10, 10.1, true)).toEqual({ kind: 'rate', rate: 0.97 })
  })

  it('nudges around the speed of the piece played', () => {
    expect(syncAction(10.1, 10, true, 2)).toEqual({ kind: 'rate', rate: 2.06 })
    expect(syncAction(10, 10.1, true, 0.5)).toEqual({ kind: 'rate', rate: 0.485 })
  })

  it('jumps when the gap is too large', () => {
    expect(syncAction(10.3, 10, true)).toEqual({ kind: 'seek', to: 10.3 })
    expect(syncAction(10, 10.3, true)).toEqual({ kind: 'seek', to: 10 })
    // Beyond 0,12 s a change of speed would take too long.
    expect(syncAction(10.15, 10, true)).toEqual({ kind: 'seek', to: 10.15 })
  })

  it('jumps at once when stopped', () => {
    expect(syncAction(10.02, 10, false)).toEqual({ kind: 'seek', to: 10.02 })
    expect(syncAction(10, 10.1, false)).toEqual({ kind: 'seek', to: 10 })
  })
})
