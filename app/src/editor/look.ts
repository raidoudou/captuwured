// The look of a copy, on the page: the sliders (their bounds, as
// `LookValues` of the core), the choice of a look, and an approximate preview
// in CSS. The export is exact (FFmpeg filters); the preview only shows the
// direction of each change: sharpness and grain are not previewed.

import type { LookValues, LookView } from '../lib/types'

/// Every slider at the value that changes nothing.
export const NEUTRAL_LOOK: Readonly<LookValues> = Object.freeze({
  exposure: 0,
  contrast: 0,
  saturation: 0,
  vibrance: 0,
  temperature: 6500,
  sharpness: 0,
  vignette: 0,
  grain: 0,
})

/// One slider of the look panel: its bounds and step, its neutral value.
export interface SliderMeta {
  key: keyof LookValues
  min: number
  max: number
  step: number
  neutral: number
}

/// The eight sliders, in the order of the export.
export const SLIDERS: readonly SliderMeta[] = [
  { key: 'exposure', min: -2, max: 2, step: 0.05, neutral: 0 },
  { key: 'contrast', min: -1, max: 1, step: 0.01, neutral: 0 },
  { key: 'saturation', min: -1, max: 1, step: 0.01, neutral: 0 },
  { key: 'vibrance', min: -1, max: 1, step: 0.01, neutral: 0 },
  { key: 'temperature', min: 2000, max: 12000, step: 100, neutral: 6500 },
  { key: 'sharpness', min: 0, max: 1, step: 0.01, neutral: 0 },
  { key: 'vignette', min: 0, max: 1, step: 0.01, neutral: 0 },
  { key: 'grain', min: 0, max: 1, step: 0.01, neutral: 0 },
]

/// The strongest tint of the temperature preview (at 2000 or 12000 K).
const MAX_TINT = 0.45

/// A number for CSS, without the noise of floats (`1.25`, not `1.2500000001`).
const css = (n: number) => String(Math.round(n * 1000) / 1000)

/// The slope of the contrast `c` around mid grey, as the export's
/// `colorlevels` gives it: with k = |c| / 4, more contrast stretches the
/// inputs k..1−k to the whole range (1 / (1 − 2k)), less squeezes the
/// outputs into k..1−k (1 − 2k).
export function contrastSlope(c: number): number {
  const span = 1 - Math.abs(c) / 2
  return c > 0 ? 1 / span : span
}

/// How many steps the gradient of the vignette has.
const VIGNETTE_STEPS = 8

/// The vignette `v` (0 to 1) as a CSS background drawn over the image: black
/// whose opacity follows the export's `vignette` filter, which multiplies
/// each pixel by cos⁴(angle × d), `angle` = v × π/2 and d the distance to the
/// centre, 1 at the corners.
export function vignetteGradient(v: number): string {
  const angle = (Math.min(1, Math.max(0, v)) * Math.PI) / 2
  const stops: string[] = []
  for (let i = 0; i <= VIGNETTE_STEPS; i++) {
    const d = i / VIGNETTE_STEPS
    const alpha = 1 - Math.cos(angle * d) ** 4
    stops.push(`rgba(0, 0, 0, ${css(alpha)}) ${css(d * 100)}%`)
  }
  return `radial-gradient(circle farthest-corner at center, ${stops.join(', ')})`
}

/// The look as CSS: `filter` for the `<video>` (`none` when nothing shows)
/// and the strength of the vignette (0 to 1) drawn over it
/// ([`vignetteGradient`]). Exposure E is `brightness(2^E)`, contrast c
/// `contrast()` of its slope ([`contrastSlope`]), saturation s and vibrance
/// v `saturate(1+s+v/2)`; a warm temperature is a sepia tint, a cold one the
/// same tint turned to blue.
export function cssPreview(values: LookValues): { filter: string; vignette: number } {
  const parts: string[] = []
  if (values.exposure !== 0) parts.push(`brightness(${css(2 ** values.exposure)})`)
  if (values.contrast !== 0) parts.push(`contrast(${css(contrastSlope(values.contrast))})`)
  const saturate = 1 + values.saturation + values.vibrance / 2
  if (saturate !== 1) parts.push(`saturate(${css(Math.max(0, saturate))})`)
  const t = values.temperature
  if (t < 6500) {
    parts.push(`sepia(${css(((6500 - t) / 4500) * MAX_TINT)})`)
  } else if (t > 6500) {
    parts.push(`hue-rotate(180deg) sepia(${css(((t - 6500) / 5500) * MAX_TINT)}) hue-rotate(180deg)`)
  }
  return { filter: parts.length > 0 ? parts.join(' ') : 'none', vignette: values.vignette }
}

export function sameValues(a: LookValues, b: LookValues): boolean {
  return SLIDERS.every(({ key }) => a[key] === b[key])
}

export function isNeutral(values: LookValues): boolean {
  return sameValues(values, NEUTRAL_LOOK)
}

/// Whether the look `name` set on an edit is no longer in `looks` (a look
/// of the user deleted): the edit keeps its values, without the name.
export function lookGone(name: string | null, looks: readonly Pick<LookView, 'name'>[]): boolean {
  return name !== null && !looks.some((look) => look.name === name)
}

/// `state` without the look name `name` (a look deleted); the same object
/// when it has another name or none.
export function withoutLookName<S extends { look_name: string | null }>(state: S, name: string): S {
  return state.look_name === name ? { ...state, look_name: null } : state
}

/// The most characters of the `look_name` of an edit (`MAX_LOOK_NAME`).
export const MAX_LOOK_NAME = 64

/// `name` as the `look_name` of an edit: none for a longer one (a look file
/// written before the limit); the edit keeps the values.
function editName(name: string): string | null {
  return [...name].length > MAX_LOOK_NAME ? null : name
}

/// A chip clicked: the values of the look (a copy) and its name.
export function pickLook(look: LookView): { values: LookValues; name: string | null } {
  return { values: { ...look.values }, name: editName(look.name) }
}

/// The name the values go by: `name` while they still are its look's, else
/// the first look with exactly these values, else none.
function nameOf(values: LookValues, name: string | null, looks: readonly LookView[]): string | null {
  const kept = looks.find((l) => l.name === name)
  if (kept && sameValues(kept.values, values)) return name
  const found = looks.find((l) => sameValues(l.values, values))
  return found ? editName(found.name) : null
}

/// A slider moved to `value` (kept in its bounds; not a number changes
/// nothing). The look name stays only while the values are still the look's.
export function moveSlider(
  values: LookValues,
  name: string | null,
  key: keyof LookValues,
  value: number,
  looks: readonly LookView[],
): { values: LookValues; name: string | null } {
  const meta = SLIDERS.find((s) => s.key === key)
  if (!meta || !Number.isFinite(value)) return { values, name }
  const next = { ...values, [key]: Math.min(meta.max, Math.max(meta.min, value)) }
  return { values: next, name: nameOf(next, name, looks) }
}
