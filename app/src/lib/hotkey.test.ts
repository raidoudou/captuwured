import { describe, expect, it } from 'vitest'

import { comboFromKey, pickerKey, type KeyInput } from './hotkey'

const key = (code: string, mods: Partial<Omit<KeyInput, 'code'>> = {}): KeyInput => ({
  code,
  altKey: false,
  ctrlKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
})

const UNSUPPORTED = 'Touche non prise en charge : F1–F24, A–Z, 0–9'
const NEEDS_MODIFIER = 'Ajoutez Ctrl, Alt ou Win : cette touche sert à écrire'

describe('comboFromKey', () => {
  it('reads a function key with Alt', () => {
    expect(comboFromKey(key('F10', { altKey: true }))).toEqual({ combo: 'Alt+F10' })
  })

  it('reads the top-row digits from `code`, whatever the layout (AZERTY)', () => {
    expect(comboFromKey(key('Digit1', { ctrlKey: true, altKey: true }))).toEqual({ combo: 'Ctrl+Alt+1' })
  })

  it('writes the modifiers in the order of `Hotkey`', () => {
    expect(comboFromKey(key('KeyS', { ctrlKey: true, shiftKey: true }))).toEqual({ combo: 'Ctrl+Shift+S' })
    expect(comboFromKey(key('KeyZ', { metaKey: true, shiftKey: true, altKey: true, ctrlKey: true }))).toEqual({
      combo: 'Ctrl+Alt+Shift+Win+Z',
    })
  })

  it('refuses a letter or a digit without Ctrl, Alt or Win', () => {
    expect(comboFromKey(key('KeyA'))).toEqual({ error: NEEDS_MODIFIER })
    expect(comboFromKey(key('KeyA', { shiftKey: true }))).toEqual({ error: NEEDS_MODIFIER })
    expect(comboFromKey(key('Digit5'))).toEqual({ error: NEEDS_MODIFIER })
  })

  it('takes a function key alone', () => {
    expect(comboFromKey(key('F9'))).toEqual({ combo: 'F9' })
    expect(comboFromKey(key('F24', { metaKey: true }))).toEqual({ combo: 'Win+F24' })
  })

  it('refuses Alt+F4', () => {
    expect(comboFromKey(key('F4', { altKey: true }))).toEqual({ error: 'Alt+F4 ferme les fenêtres' })
  })

  it('refuses the other keys', () => {
    expect(comboFromKey(key('Tab', { altKey: true }))).toEqual({ error: UNSUPPORTED })
    expect(comboFromKey(key('Numpad1', { ctrlKey: true }))).toEqual({ error: UNSUPPORTED })
    expect(comboFromKey(key('F25', { altKey: true }))).toEqual({ error: UNSUPPORTED })
    expect(comboFromKey(key('Space', { ctrlKey: true }))).toEqual({ error: UNSUPPORTED })
  })

  it('waits while only modifiers are down', () => {
    expect(comboFromKey(key('AltLeft', { altKey: true }))).toBeNull()
    expect(comboFromKey(key('ControlRight', { ctrlKey: true }))).toBeNull()
    expect(comboFromKey(key('ShiftLeft', { shiftKey: true }))).toBeNull()
    expect(comboFromKey(key('MetaLeft', { metaKey: true }))).toBeNull()
  })
})

describe('pickerKey', () => {
  it('cancels on Escape, before any combination is read', () => {
    expect(pickerKey(key('Escape'))).toEqual({ cancel: true })
  })

  it('lets Tab and Shift+Tab leave the field (which cancels)', () => {
    expect(pickerKey(key('Tab'))).toEqual({ leave: true })
    expect(pickerKey(key('Tab', { shiftKey: true }))).toEqual({ leave: true })
  })

  it('reads every other key as a combination', () => {
    expect(pickerKey(key('F10', { altKey: true }))).toEqual({ combo: 'Alt+F10' })
    expect(pickerKey(key('Tab', { altKey: true }))).toEqual({ error: UNSUPPORTED })
    expect(pickerKey(key('AltLeft', { altKey: true }))).toBeNull()
  })
})
