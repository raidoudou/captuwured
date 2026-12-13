import { describe, expect, it } from 'vitest'

import { ThumbRetry } from './thumbRetry'

describe('the retries of a thumbnail', () => {
  it('waits longer each time, then gives up', () => {
    const retry = new ThumbRetry([2000, 6000])
    expect(retry.failed(100)).toBe(2000)
    expect(retry.failed(100)).toBe(6000)
    expect(retry.failed(100)).toBeNull()
    expect(retry.failed(100)).toBeNull()
  })

  it('starts over for another version of the file', () => {
    const retry = new ThumbRetry([2000, 6000])
    expect(retry.failed(100)).toBe(2000)
    expect(retry.failed(100)).toBe(6000)
    expect(retry.failed(100)).toBeNull()
    // The file changed (`mtime_ms`): its new thumbnail gets its own tries.
    expect(retry.failed(200)).toBe(2000)
    expect(retry.failed(200)).toBe(6000)
    expect(retry.failed(200)).toBeNull()
  })

  it('starts over when asked to', () => {
    const retry = new ThumbRetry([2000, 6000])
    retry.failed(100)
    retry.failed(100)
    retry.failed(100)
    // The card came back near the screen.
    retry.reset()
    expect(retry.failed(100)).toBe(2000)
  })
})
