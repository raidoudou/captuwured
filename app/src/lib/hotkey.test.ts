import { describe, expect, it } from 'vitest'

import { comboFromKey, normalizeCombo, pickerKey, sameCombo, type KeyInput } from './hotkey'
import { speak } from './testLanguage'

/// `code` → the virtual-key code Windows gives that key (QWERTY/AZERTY alike
/// for the keys used here).
const VK: Record<string, number> = {
  F4: 0x73,
  F9: 0x78,
  F10: 0x79,
  F24: 0x87,
  KeyA: 0x41,
  KeyS: 0x53,
  KeyZ: 0x5a,
  Digit1: 0x31,
  Digit5: 0x35,
  Tab: 0x09,
  Escape: 0x1b,
  Space: 0x20,
  PageUp: 0x21,
  Numpad1: 0x61,
  NumpadDecimal: 0x6e,
  AltLeft: 0x12,
  ControlRight: 0x11,
  ShiftLeft: 0x10,
  MetaLeft: 0x5b,
  Period: 0xbe,
  Unidentified: 0,
}

const key = (code: string, mods: Partial<Omit<KeyInput, 'code'>> = {}): KeyInput => ({
  code,
  keyCode: VK[code],
  altKey: false,
  ctrlKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
})

const UNSUPPORTED = 'Key not supported (Tab, Esc or unknown key)'
const NEEDS_MODIFIER = "Add Ctrl, Alt or Win: only F1 to F24 work alone (Shift isn't enough)"

describe('comboFromKey', () => {
  it('reads a function key with Alt', () => {
    expect(comboFromKey(key('F10', { altKey: true }))).toEqual({ combo: 'Alt+F10' })
  })

  it('reads the top-row digits whatever the layout (AZERTY)', () => {
    expect(comboFromKey(key('Digit1', { ctrlKey: true, altKey: true }))).toEqual({ combo: 'Ctrl+Alt+1' })
  })

  it('writes the modifiers in the order of `Hotkey`', () => {
    expect(comboFromKey(key('KeyS', { ctrlKey: true, shiftKey: true }))).toEqual({ combo: 'Ctrl+Shift+S' })
    expect(comboFromKey(key('KeyZ', { metaKey: true, shiftKey: true, altKey: true, ctrlKey: true }))).toEqual({
      combo: 'Ctrl+Alt+Shift+Win+Z',
    })
  })

  it('refuses every key but F1–F24 without Ctrl, Alt or Win', () => {
    expect(comboFromKey(key('KeyA'))).toEqual({ error: NEEDS_MODIFIER })
    expect(comboFromKey(key('KeyA', { shiftKey: true }))).toEqual({ error: NEEDS_MODIFIER })
    expect(comboFromKey(key('Digit5'))).toEqual({ error: NEEDS_MODIFIER })
    expect(comboFromKey(key('Space'))).toEqual({ error: NEEDS_MODIFIER })
    expect(comboFromKey(key('NumpadDecimal'))).toEqual({ error: NEEDS_MODIFIER })
    expect(comboFromKey(key('PageUp'))).toEqual({ error: NEEDS_MODIFIER })
    expect(comboFromKey(key('PageUp', { shiftKey: true }))).toEqual({ error: NEEDS_MODIFIER })
  })

  it('takes F1–F24 alone, any other key with Ctrl, Alt or Win', () => {
    expect(comboFromKey(key('F9'))).toEqual({ combo: 'F9' })
    expect(comboFromKey(key('F24', { metaKey: true }))).toEqual({ combo: 'Win+F24' })
    expect(comboFromKey(key('F10', { shiftKey: true }))).toEqual({ combo: 'Shift+F10' })
    expect(comboFromKey(key('PageUp', { ctrlKey: true }))).toEqual({ combo: 'Ctrl+PageUp' })
  })

  it('takes any other key: keypad, space, punctuation', () => {
    expect(comboFromKey(key('NumpadDecimal', { altKey: true }))).toEqual({ combo: 'Alt+Num.' })
    expect(comboFromKey(key('Numpad1', { ctrlKey: true }))).toEqual({ combo: 'Ctrl+Num1' })
    expect(comboFromKey(key('Space', { ctrlKey: true }))).toEqual({ combo: 'Ctrl+Space' })
    expect(comboFromKey(key('Period', { altKey: true }))).toEqual({ combo: 'Alt+OemPeriod' })
    expect(comboFromKey({ ...key('Unidentified', { ctrlKey: true }), keyCode: 0xe9 })).toEqual({
      combo: 'Ctrl+VK0xE9',
    })
  })

  it('refuses Alt+F4', () => {
    expect(comboFromKey(key('F4', { altKey: true }))).toEqual({ error: 'Alt+F4 closes windows' })
  })

  it('says why in the language in use', () => {
    speak('fr')
    try {
      expect(comboFromKey(key('F4', { altKey: true }))).toEqual({ error: 'Alt+F4 ferme les fenêtres' })
      expect(comboFromKey(key('KeyA'))).toEqual({
        error: 'Ajoutez Ctrl, Alt ou Win : seules F1 à F24 marchent seules (Maj ne suffit pas)',
      })
    } finally {
      speak('en')
    }
  })

  it('refuses Tab, Escape and unknown keys', () => {
    expect(comboFromKey(key('Tab', { altKey: true }))).toEqual({ error: UNSUPPORTED })
    expect(comboFromKey(key('Escape', { ctrlKey: true }))).toEqual({ error: UNSUPPORTED })
    expect(comboFromKey(key('Unidentified', { altKey: true }))).toEqual({ error: UNSUPPORTED })
    // An IME's keyCode 229, VK_PACKET, reserved codes.
    for (const keyCode of [229, 0xe7, 0x0a, 0x3a, 0x88, 0xc3, 0xda, 0xe0, 0xfc]) {
      expect(comboFromKey({ ...key('Unidentified', { ctrlKey: true }), keyCode })).toEqual({ error: UNSUPPORTED })
    }
    // ABNT_C1 and ABNT_C2 of Brazilian keyboards are keys.
    expect(comboFromKey({ ...key('Unidentified', { ctrlKey: true }), keyCode: 0xc1 })).toEqual({ combo: 'Ctrl+VK0xC1' })
    expect(comboFromKey({ ...key('Unidentified', { ctrlKey: true }), keyCode: 0xc2 })).toEqual({ combo: 'Ctrl+VK0xC2' })
  })

  it('waits while only modifiers are down', () => {
    expect(comboFromKey(key('AltLeft', { altKey: true }))).toBeNull()
    expect(comboFromKey(key('ControlRight', { ctrlKey: true }))).toBeNull()
    expect(comboFromKey(key('ShiftLeft', { shiftKey: true }))).toBeNull()
    expect(comboFromKey(key('MetaLeft', { metaKey: true }))).toBeNull()
  })
})

describe('normalizeCombo / sameCombo', () => {
  it('writes any spelling of `Hotkey::parse` in the order of `comboFromKey`', () => {
    expect(normalizeCombo('alt+ctrl+1')).toBe('Ctrl+Alt+1')
    expect(normalizeCombo('Control+z')).toBe('Ctrl+Z')
    expect(normalizeCombo(' win + shift + f24 ')).toBe('Shift+Win+F24')
    expect(normalizeCombo('Alt+F10')).toBe('Alt+F10')
    expect(normalizeCombo('alt+num.')).toBe('Alt+Num.')
    expect(normalizeCombo('ctrl+vk0x6e')).toBe('Ctrl+Num.')
    expect(normalizeCombo('Ctrl+vk0xe9')).toBe('Ctrl+VK0xE9')
  })

  it('is null for what is not a hotkey', () => {
    expect(normalizeCombo('')).toBeNull()
    expect(normalizeCombo('Alt+')).toBeNull()
    expect(normalizeCombo('Hyper+A')).toBeNull()
    expect(normalizeCombo('Alt+Tab')).toBeNull()
    expect(normalizeCombo('Alt+Banana')).toBeNull()
    expect(normalizeCombo('Ctrl+VK0xA4')).toBeNull()
    expect(normalizeCombo('Ctrl+VK0xE5')).toBeNull()
  })

  it('sees the same hotkey under two spellings', () => {
    expect(sameCombo('alt+ctrl+1', 'Ctrl+Alt+1')).toBe(true)
    expect(sameCombo('alt+f10', 'Alt+F10')).toBe(true)
    expect(sameCombo('Alt+Num.', 'alt+VK0x6E')).toBe(true)
    expect(sameCombo('Alt+F10', 'Alt+F1')).toBe(false)
    expect(sameCombo('Alt+F10', 'Ctrl+Alt+F10')).toBe(false)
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
    expect(pickerKey(key('NumpadDecimal', { altKey: true }))).toEqual({ combo: 'Alt+Num.' })
    expect(pickerKey(key('Tab', { altKey: true }))).toEqual({ error: UNSUPPORTED })
    expect(pickerKey(key('AltLeft', { altKey: true }))).toBeNull()
  })
})
