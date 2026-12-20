import { describe, expect, it } from 'vitest'

import config from '../lib/fixtures/config.json'
import { toForm } from '../lib/settingsForm'
import type { Config, SettingsView } from '../lib/types'
import { bufferChoices, finished, lengthShare, shouldShow, stepAfter, STEPS } from './onboarding'

const base = config as Config

describe('the welcome screens', () => {
  it('show for a new install only', () => {
    const view = { config: base, error: null, config_file: '', library_dir: '', autostart: false, stale: false } as SettingsView
    expect(shouldShow(view)).toBe(true)
    expect(shouldShow({ ...view, config: { ...base, ui: { ...base.ui, onboarded: true } } })).toBe(false)
    // A broken config.toml: the settings page tells what to fix first.
    expect(shouldShow({ ...view, config: null, error: 'line 3' })).toBe(false)
  })

  it('save the choices, marked as seen', () => {
    const form = { ...toForm(base), buffer_seconds: 60, language: 'fr', feedback_sound: false }
    const saved = finished(form, base)
    expect(saved.ui).toEqual({ ...base.ui, language: 'fr', onboarded: true })
    expect(saved.profile.buffer_seconds).toBe(60)
    expect(saved.feedback_sound).toBe(false)
  })

  it('save only that they were seen when skipped', () => {
    expect(finished(null, base)).toEqual({ ...base, ui: { ...base.ui, onboarded: true } })
  })

  it('offer the length saved among the others', () => {
    expect(bufferChoices(30)).toEqual([15, 30, 60, 120])
    expect(bufferChoices(45)).toEqual([15, 30, 45, 60, 120])
    expect(bufferChoices(300)).toEqual([15, 30, 60, 120, 300])
  })

  it('move within the steps', () => {
    expect(stepAfter(0, -1)).toBe(0)
    expect(stepAfter(0, 1)).toBe(1)
    expect(stepAfter(STEPS.length - 1, 1)).toBe(STEPS.length - 1)
  })

  it('draw the length as a share of the longest', () => {
    expect(lengthShare(120)).toBe(1)
    expect(lengthShare(30)).toBe(0.25)
    expect(lengthShare(300)).toBe(1)
    expect(lengthShare(1)).toBeCloseTo(0.04)
  })
})
