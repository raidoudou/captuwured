import { describe, expect, it } from 'vitest'

import { aspectCrop, clampCenter, cropOrNull, dragCrop, fitCrop, MIN_CROP, verticalFrame } from './frame'

describe('verticalFrame (as `vertical_frame` of the core)', () => {
  it('gives the same frames as the filters of the core', () => {
    // `crop=810:1440:1314:0`, `crop=606:1080:656:0`, `0:0`, `1314:0`.
    expect(verticalFrame(0.5, 3440, 1440)).toEqual({ x: 1314, y: 0, w: 810, h: 1440 })
    expect(verticalFrame(0.5, 1920, 1080)).toEqual({ x: 656, y: 0, w: 606, h: 1080 })
    expect(verticalFrame(0, 1920, 1080)).toEqual({ x: 0, y: 0, w: 606, h: 1080 })
    expect(verticalFrame(1, 1920, 1080)).toEqual({ x: 1314, y: 0, w: 606, h: 1080 })
  })

  it('takes the whole width of an image narrower than 9:16', () => {
    const frame = verticalFrame(0.5, 600, 1400)
    expect(frame.x).toBe(0)
    expect(frame.w).toBe(600)
    expect(frame.h).toBeLessThanOrEqual(1400)
  })

  it('stays inside the image whatever the centre', () => {
    for (const [w, h] of [[2560, 1080], [3440, 1440], [1280, 720], [1921, 1081]]) {
      for (const c of [-1, 0, 0.13, 0.5, 0.97, 1, 2, NaN]) {
        const f = verticalFrame(c, w, h)
        expect(f.x).toBeGreaterThanOrEqual(0)
        expect(f.x + f.w).toBeLessThanOrEqual(w)
        expect(f.w % 2).toBe(0)
        expect(f.x % 2).toBe(0)
      }
    }
  })
})

describe('clampCenter', () => {
  it('keeps the centre where the frame can still move', () => {
    // 3440 wide, frame of 810: from 405/3440 to 1 - 405/3440.
    expect(clampCenter(0, 3440, 1440)).toBeCloseTo(405 / 3440)
    expect(clampCenter(1, 3440, 1440)).toBeCloseTo(1 - 405 / 3440)
    expect(clampCenter(0.5, 3440, 1440)).toBe(0.5)
    expect(clampCenter(NaN, 3440, 1440)).toBe(0.5)
  })
})

describe('fitCrop (as `fit_crop` of the core)', () => {
  it('brings odd coordinates down to even ones', () => {
    expect(fitCrop({ x: 101, y: 51, w: 1001, h: 701 }, 1920, 1080)).toEqual({ x: 100, y: 50, w: 1000, h: 700 })
  })
})

describe('cropOrNull', () => {
  it('stores the whole image as no crop', () => {
    expect(cropOrNull({ x: 0, y: 0, w: 1920, h: 1080 }, 1920, 1080)).toBeNull()
    // Rounded and evened, it is still the whole image.
    expect(cropOrNull({ x: 0.4, y: 0, w: 1919.7, h: 1081 }, 1920, 1080)).toBeNull()
    expect(cropOrNull({ x: 1, y: 0, w: 1920, h: 1080 }, 1921, 1080)).toBeNull()
  })

  it('stores a smaller frame as the core will write it', () => {
    expect(cropOrNull({ x: 101.2, y: 51, w: 1001, h: 700.6 }, 1920, 1080)).toEqual({ x: 100, y: 50, w: 1000, h: 700 })
  })
})

describe('dragCrop', () => {
  const start = { x: 100, y: 100, w: 800, h: 450 }

  it('moves the frame inside the image', () => {
    expect(dragCrop(start, 'move', 50, -20, 1920, 1080, null)).toEqual({ x: 150, y: 80, w: 800, h: 450 })
    expect(dragCrop(start, 'move', -500, -500, 1920, 1080, null)).toEqual({ x: 0, y: 0, w: 800, h: 450 })
    expect(dragCrop(start, 'move', 5000, 5000, 1920, 1080, null)).toEqual({ x: 1120, y: 630, w: 800, h: 450 })
  })

  it('pulls one side, the other stays', () => {
    expect(dragCrop(start, 'e', 100, 0, 1920, 1080, null)).toEqual({ x: 100, y: 100, w: 900, h: 450 })
    expect(dragCrop(start, 'nw', -50, -40, 1920, 1080, null)).toEqual({ x: 50, y: 60, w: 850, h: 490 })
    expect(dragCrop(start, 's', 0, 5000, 1920, 1080, null)).toEqual({ x: 100, y: 100, w: 800, h: 980 })
  })

  it('never makes a frame smaller than the minimum', () => {
    const r = dragCrop(start, 'w', 5000, 0, 1920, 1080, null)
    expect(r.w).toBe(MIN_CROP)
    expect(r.x + r.w).toBe(900)
  })

  it('keeps the proportions asked, inside the image', () => {
    const ratio = 16 / 9
    const r = dragCrop(start, 'se', 400, 0, 1920, 1080, ratio)
    expect(r.x).toBe(100)
    expect(r.y).toBe(100)
    expect(r.w / r.h).toBeCloseTo(ratio, 1)
    expect(r.w).toBe(1200)
    // Pulled far: as big as the image lets it from the corner held.
    const big = dragCrop(start, 'se', 5000, 5000, 1920, 1080, ratio)
    expect(big.x + big.w).toBeLessThanOrEqual(1920)
    expect(big.y + big.h).toBeLessThanOrEqual(1080)
    expect(big.w / big.h).toBeCloseTo(ratio, 1)
    // A side: the other dimension follows, centred.
    const side = dragCrop({ x: 600, y: 300, w: 400, h: 400 }, 'e', 200, 0, 1920, 1080, 1)
    expect(side).toEqual({ x: 600, y: 200, w: 600, h: 600 })
  })
})

describe('aspectCrop', () => {
  it('gives the biggest frame of those proportions, centred in the frame', () => {
    expect(aspectCrop({ x: 0, y: 0, w: 3440, h: 1440 }, 16 / 9)).toEqual({ x: 440, y: 0, w: 2560, h: 1440 })
    expect(aspectCrop({ x: 0, y: 0, w: 1920, h: 1080 }, 1)).toEqual({ x: 420, y: 0, w: 1080, h: 1080 })
    expect(aspectCrop({ x: 100, y: 100, w: 400, h: 800 }, 4 / 3)).toEqual({ x: 100, y: 350, w: 400, h: 300 })
  })
})
