import { describe, expect, it } from 'vitest'

import { framesOf, packed } from './frames'

const jpeg = (byte: number, length: number) => new Uint8Array(length).fill(byte)

describe('framesOf', () => {
  it('reads each frame of an extract', async () => {
    for (const count of [0, 1, 45]) {
      const frames = Array.from({ length: count }, (_, i) => jpeg(i, 10 + i))
      const read = framesOf(packed(frames))
      expect(read).toHaveLength(count)
      for (const [i, blob] of read.entries()) {
        expect(blob.type).toBe('image/jpeg')
        expect(new Uint8Array(await blob.arrayBuffer())).toEqual(frames[i])
      }
    }
  })

  it('refuses a body cut short or with something left', () => {
    const whole = packed([jpeg(1, 10), jpeg(2, 20)])
    for (const length of [0, 3, 4, 7, 12, 18, whole.byteLength - 1]) {
      expect(() => framesOf(whole.slice(0, length)), `${length}`).toThrow()
    }
    const longer = new Uint8Array(whole.byteLength + 1)
    longer.set(new Uint8Array(whole))
    expect(() => framesOf(longer.buffer)).toThrow()
  })
})