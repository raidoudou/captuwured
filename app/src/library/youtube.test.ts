import { describe, expect, it } from 'vitest'

import type { YoutubeDraft } from '../lib/types'
import { canSend, descriptionProblem, formOf, metaOf, titleProblem } from './youtube'

const draft = (change: Partial<YoutubeDraft> = {}): YoutubeDraft => ({
  title: 'Star Citizen · December 23, 2026',
  description: '',
  visibility: 'unlisted',
  sounds: ['voices', 'game'],
  sound: 'voices',
  sound_missing: false,
  long: false,
  ...change,
})

describe('the title', () => {
  it('has 1 to 100 characters, counted as YouTube does', () => {
    expect(titleProblem('a'.repeat(100))).toBeNull()
    expect(titleProblem('a'.repeat(101))).toBe('long')
    // An emoji counts for two.
    expect(titleProblem('🎮'.repeat(50))).toBeNull()
    expect(titleProblem('🎮'.repeat(51))).toBe('long')
    expect(titleProblem('')).toBe('empty')
    expect(titleProblem('   ')).toBe('empty')
    // The spaces around go away when it is sent.
    expect(titleProblem(` ${'a'.repeat(100)} `)).toBeNull()
  })

  it('holds no < nor >', () => {
    expect(titleProblem('a < b')).toBe('sign')
    expect(titleProblem('a > b')).toBe('sign')
  })
})

describe('the description', () => {
  it('has 5,000 bytes at most, and no < nor >', () => {
    expect(descriptionProblem('')).toBeNull()
    expect(descriptionProblem('a'.repeat(5000))).toBeNull()
    expect(descriptionProblem('a'.repeat(5001))).toBe('long')
    expect(descriptionProblem('é'.repeat(2500))).toBeNull()
    expect(descriptionProblem('é'.repeat(2501))).toBe('long')
    expect(descriptionProblem('<3')).toBe('sign')
  })
})

describe('Send', () => {
  it('waits for texts YouTube takes', () => {
    const form = formOf(draft())
    expect(canSend(form)).toBe(true)
    expect(canSend({ ...form, title: ' ' })).toBe(false)
    expect(canSend({ ...form, description: '<3' })).toBe(false)
  })

  it('waits for a sound when the one of the profile is missing', () => {
    const form = formOf(draft({ sounds: ['everything'], sound: null, sound_missing: true }))
    expect(canSend(form)).toBe(false)
    expect(canSend({ ...form, sound: 'everything' })).toBe(true)
  })

  it('asks for no sound for a copy that keeps its own', () => {
    expect(canSend(formOf(draft({ sounds: [], sound: null })))).toBe(true)
  })

  it('sends what was typed, never made for kids unless said', () => {
    const form = { ...formOf(draft()), title: ' A jump ', visibility: 'public' as const }
    expect(metaOf(form)).toEqual({ title: 'A jump', description: '', visibility: 'public', made_for_kids: false })
  })
})
