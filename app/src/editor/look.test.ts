import { describe, expect, it } from 'vitest'

import looksFixture from '../lib/fixtures/looks_view.json'
import type { LookValues, LookView } from '../lib/types'
import {
  MAX_LOOK_NAME,
  NEUTRAL_LOOK,
  SLIDERS,
  cssPreview,
  isNeutral,
  lookGone,
  moveSlider,
  pickLook,
  vignetteGradient,
} from './look'

const looks = looksFixture.looks as LookView[]
const look = (name: string) => looks.find((l) => l.name === name)!

describe('cssPreview', () => {
  it('cssPreview of neutral is the identity', () => {
    expect(cssPreview(NEUTRAL_LOOK)).toEqual({ filter: 'none', vignette: 0 })
    expect(isNeutral(NEUTRAL_LOOK)).toBe(true)
    expect(isNeutral({ ...NEUTRAL_LOOK, grain: 0.1 })).toBe(false)
  })

  it('each slider moves its CSS part', () => {
    const with_ = (change: Partial<LookValues>) => cssPreview({ ...NEUTRAL_LOOK, ...change })
    expect(with_({ exposure: 1 }).filter).toBe('brightness(2)')
    expect(with_({ exposure: -1 }).filter).toBe('brightness(0.5)')
    // The slope of the export's `colorlevels`: 1 / (1 − c/2) up, 1 + c/2 down.
    expect(with_({ contrast: 0.5 }).filter).toBe('contrast(1.333)')
    expect(with_({ contrast: 1 }).filter).toBe('contrast(2)')
    expect(with_({ contrast: -0.5 }).filter).toBe('contrast(0.75)')
    // The least contrast keeps half of it, as the export (never plain grey).
    expect(with_({ contrast: -1 }).filter).toBe('contrast(0.5)')
    expect(with_({ saturation: -0.5 }).filter).toBe('saturate(0.5)')
    expect(with_({ vibrance: 0.5 }).filter).toBe('saturate(1.25)')
    // Saturation −1 with vibrance cannot go below grey.
    expect(with_({ saturation: -1, vibrance: -1 }).filter).toBe('saturate(0)')
    // Warm: a sepia tint; cold: the same tint turned to blue.
    expect(with_({ temperature: 4800 }).filter).toMatch(/^sepia\(0\.\d+\)$/)
    expect(with_({ temperature: 8500 }).filter).toMatch(/^hue-rotate\(180deg\) sepia\(0\.\d+\) hue-rotate\(180deg\)$/)
    // The further from 6500 K, the stronger.
    const amount = (f: string) => Number(/sepia\(([\d.]+)\)/.exec(f)![1])
    expect(amount(with_({ temperature: 2000 }).filter)).toBeGreaterThan(amount(with_({ temperature: 4800 }).filter))
    expect(with_({ vignette: 0.35 })).toEqual({ filter: 'none', vignette: 0.35 })
    // Not previewed.
    expect(with_({ sharpness: 1, grain: 1 })).toEqual({ filter: 'none', vignette: 0 })
    // In the order of the export, together.
    expect(with_({ exposure: 1, contrast: 0.5, saturation: 0.5 }).filter).toBe(
      'brightness(2) contrast(1.333) saturate(1.5)',
    )
  })

  it('the vignette darkens as the export: cos⁴ of the distance, black', () => {
    const stops = (v: number) =>
      [...vignetteGradient(v).matchAll(/rgba\(0, 0, 0, ([\d.]+)\) ([\d.]+)%/g)].map((m) => [Number(m[1]), Number(m[2])])
    expect(vignetteGradient(0.5)).toMatch(/^radial-gradient\(circle farthest-corner at center, /)
    const half = stops(0.5)
    expect(half).toHaveLength(9)
    // Nothing at the centre; at the corners 1 − cos⁴(π/4) = 0.75.
    expect(half[0]).toEqual([0, 0])
    expect(half[8]).toEqual([0.75, 100])
    // Halfway: 1 − cos⁴(π/8).
    expect(half[4]).toEqual([0.271, 50])
    // Darker towards the corners, and with the slider.
    for (let i = 1; i < half.length; i++) expect(half[i][0]).toBeGreaterThan(half[i - 1][0])
    expect(stops(1)[8][0]).toBe(1)
    expect(stops(0.2)[8][0]).toBeLessThan(0.75)
    expect(stops(0).every(([alpha]) => alpha === 0)).toBe(true)
  })

  it('has the eight sliders with their bounds, neutral first', () => {
    expect(SLIDERS.map((s) => s.key)).toEqual([
      'exposure',
      'contrast',
      'saturation',
      'vibrance',
      'temperature',
      'sharpness',
      'vignette',
      'grain',
    ])
    for (const s of SLIDERS) {
      expect(s.neutral).toBe(NEUTRAL_LOOK[s.key])
      expect(s.min).toBeLessThanOrEqual(s.neutral)
      expect(s.max).toBeGreaterThan(s.neutral)
    }
    expect(SLIDERS.find((s) => s.key === 'temperature')).toMatchObject({ min: 2000, max: 12000 })
    expect(SLIDERS.find((s) => s.key === 'exposure')).toMatchObject({ min: -2, max: 2 })
  })
})

describe('choosing', () => {
  it('choosing a look copies its values and name', () => {
    const chosen = pickLook(look('Cinema'))
    expect(chosen).toEqual({ values: look('Cinema').values, name: 'Cinema' })
    // A copy: changing it leaves the look alone.
    chosen.values.contrast = 1
    expect(look('Cinema').values.contrast).toBe(0.2)
  })

  it('moving a slider keeps the look name only if values still equal the look', () => {
    const { values, name } = pickLook(look('Vivid'))
    const moved = moveSlider(values, name, 'contrast', 0.5, looks)
    expect(moved.values).toEqual({ ...values, contrast: 0.5 })
    expect(moved.name).toBeNull()
    // Back to the value of the look: its name again.
    const back = moveSlider(moved.values, moved.name, 'contrast', 0.15, looks)
    expect(back.name).toBe('Vivid')
    // A slider brought to Neutral's values names nothing but Neutral.
    const neutral = moveSlider({ ...NEUTRAL_LOOK, exposure: 1 }, null, 'exposure', 0, looks)
    expect(neutral.name).toBe('Neutral')
    // Out of bounds: kept inside; not a number: nothing changes.
    expect(moveSlider(values, name, 'exposure', 5, looks).values.exposure).toBe(2)
    expect(moveSlider(values, name, 'exposure', Number.NaN, looks)).toEqual({ values, name })
  })

  it('gives no name to an edit for a look named longer than an edit takes', () => {
    const long: LookView = { name: 'L'.repeat(MAX_LOOK_NAME + 1), label: 'L', builtin: false, values: { ...NEUTRAL_LOOK, exposure: 1.5 } }
    expect(pickLook(long)).toEqual({ values: long.values, name: null })
    const fits: LookView = { ...long, name: 'é'.repeat(MAX_LOOK_NAME) }
    expect(pickLook(fits).name).toBe(fits.name)
    // Sliders brought to its values: no name either.
    expect(moveSlider(NEUTRAL_LOOK, null, 'exposure', 1.5, [...looks, long]).name).toBeNull()
  })

  it('tells a look name no longer in the list', () => {
    expect(lookGone('Cinema', looks)).toBe(false)
    expect(lookGone('My deleted look', looks)).toBe(true)
    expect(lookGone(null, looks)).toBe(false)
    expect(lookGone('Cinema', [])).toBe(true)
  })
})
