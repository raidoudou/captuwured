import { describe, expect, it } from 'vitest'

import { downloadShare } from './appUpdate.svelte'

describe('the download of an update', () => {
  it('is a share of its size, when known', () => {
    expect(downloadShare({ downloaded: 5, total: 20 })).toBe(0.25)
    expect(downloadShare({ downloaded: 25, total: 20 })).toBe(1)
  })

  it('has no share before its size is known', () => {
    expect(downloadShare(null)).toBeNull()
    expect(downloadShare({ downloaded: 5, total: null })).toBeNull()
    expect(downloadShare({ downloaded: 5, total: 0 })).toBeNull()
  })
})
