// The welcome screens: shown when the window opens with `ui.onboarded`
// false (a new install), again from Settings › General. What they change
// is saved at the end, with `onboarded` set; « Skip » saves only that.

import { fromForm, type SettingsForm } from '../lib/settingsForm'
import type { Config, SettingsView } from '../lib/types'

/// The context of the window that opens them (`Shell` sets it).
export const ONBOARDING_CONTEXT = Symbol('onboarding')
export interface OnboardingControl {
  open(): void
}

/// The steps, in order.
export const STEPS = ['welcome', 'keys', 'clips', 'comfort', 'ready'] as const
export type Step = (typeof STEPS)[number]

/// The lengths offered for a clip, in seconds.
export const BUFFER_CHOICES = [15, 30, 60, 120] as const

/// The lengths to choose from: those offered, plus the one saved when it is
/// another (set by hand or in Settings), in order.
export function bufferChoices(current: number): number[] {
  const all: number[] = [...BUFFER_CHOICES]
  if (!all.includes(current)) all.push(current)
  return all.sort((a, b) => a - b)
}

/// Whether the window opens on them: settings read, and not seen yet.
export function shouldShow(view: SettingsView): boolean {
  return !!view.config && !view.config.ui.onboarded
}

/// The settings to save at the end: `base` with the choices of `form`
/// (null: skipped, none of them), marked as seen.
export function finished(form: SettingsForm | null, base: Config): Config {
  const config = form ? fromForm(form, base) : base
  return { ...config, ui: { ...config.ui, onboarded: true } }
}

/// The step after `step` (`1`) or before it (`-1`), kept within the steps.
export function stepAfter(step: number, by: 1 | -1): number {
  return Math.min(STEPS.length - 1, Math.max(0, step + by))
}

/// The share of the longest length offered that `seconds` fills (0 to 1),
/// for the bar of the clip length.
export function lengthShare(seconds: number): number {
  const longest = Math.max(...BUFFER_CHOICES, seconds)
  return Math.max(0.04, seconds / longest)
}
