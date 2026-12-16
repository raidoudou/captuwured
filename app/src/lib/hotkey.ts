// The hotkey picker reads a key press as the text of a `Hotkey`
// (`clipper_core::hotkey`): `Ctrl+Alt+Shift+Win+<key>`, in that order. The
// key is read on `keyCode`, the Windows virtual-key code that the global
// hotkey sees too: the top-row digits of an AZERTY keyboard are `1`…`0` as on
// a QWERTY one, and `Num.` is the keypad's decimal key (NumLock on).

import { t } from './i18n.svelte'

/// What the picker needs of a `KeyboardEvent`.
export type KeyInput = {
  code: string
  keyCode: number
  altKey: boolean
  ctrlKey: boolean
  shiftKey: boolean
  metaKey: boolean
}

/// Shift, Ctrl, Alt (generic, left, right) and the Windows keys.
const MODIFIER_VKS = new Set([0x10, 0x11, 0x12, 0x5b, 0x5c, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5])

/// The keys other than letters, digits and F1–F24: `KEY_NAMES` of
/// `clipper_core::hotkey`, kept in step with it.
const KEY_NAMES: [number, string][] = [
  [0x08, 'Backspace'],
  [0x0d, 'Enter'],
  [0x13, 'Pause'],
  [0x14, 'CapsLock'],
  [0x20, 'Space'],
  [0x21, 'PageUp'],
  [0x22, 'PageDown'],
  [0x23, 'End'],
  [0x24, 'Home'],
  [0x25, 'Left'],
  [0x26, 'Up'],
  [0x27, 'Right'],
  [0x28, 'Down'],
  [0x2c, 'PrintScreen'],
  [0x2d, 'Insert'],
  [0x2e, 'Delete'],
  [0x5d, 'Menu'],
  [0x60, 'Num0'],
  [0x61, 'Num1'],
  [0x62, 'Num2'],
  [0x63, 'Num3'],
  [0x64, 'Num4'],
  [0x65, 'Num5'],
  [0x66, 'Num6'],
  [0x67, 'Num7'],
  [0x68, 'Num8'],
  [0x69, 'Num9'],
  [0x6a, 'Num*'],
  [0x6b, 'NumPlus'],
  [0x6d, 'Num-'],
  [0x6e, 'Num.'],
  [0x6f, 'Num/'],
  [0x90, 'NumLock'],
  [0x91, 'ScrollLock'],
  [0xad, 'VolumeMute'],
  [0xae, 'VolumeDown'],
  [0xaf, 'VolumeUp'],
  [0xb0, 'MediaNext'],
  [0xb1, 'MediaPrevious'],
  [0xb2, 'MediaStop'],
  [0xb3, 'MediaPlayPause'],
  [0xba, 'Oem1'],
  [0xbb, 'OemPlus'],
  [0xbc, 'OemComma'],
  [0xbd, 'OemMinus'],
  [0xbe, 'OemPeriod'],
  [0xbf, 'Oem2'],
  [0xc0, 'Oem3'],
  [0xdb, 'Oem4'],
  [0xdc, 'Oem5'],
  [0xdd, 'Oem6'],
  [0xde, 'Oem7'],
  [0xdf, 'Oem8'],
  [0xe2, 'Oem102'],
]

const VK_TAB = 0x09
const VK_ESCAPE = 0x1b
const VK_F1 = 0x70
const VK_F4 = 0x73

/// Why a key cannot be a hotkey, in the language in use.
const UNSUPPORTED = () => t('settings.hotkeys.error.unsupported')
const NEEDS_MODIFIER = () => t('settings.hotkeys.error.needs_modifier')
const ALT_F4 = () => t('settings.hotkeys.error.alt_f4')

/// Reserved and unassigned codes, the IME's `VK_PROCESSKEY` (0xE5, the
/// keyCode 229 of a key typed into an IME) and `VK_PACKET` (0xE7): never a
/// key of their own. `usable_code` of `clipper_core::hotkey`, kept in step.
const RESERVED_VKS: [number, number][] = [
  [0x0a, 0x0b],
  [0x0e, 0x0f],
  [0x3a, 0x40],
  [0x5e, 0x5e],
  [0x88, 0x8f],
  [0x97, 0x9f],
  [0xb8, 0xb9],
  // 0xC1 and 0xC2 are keys of Brazilian keyboards (ABNT_C1, ABNT_C2).
  [0xc3, 0xda],
  [0xe0, 0xe0],
  [0xe5, 0xe5],
  [0xe7, 0xe8],
  // VK_NONAME.
  [0xfc, 0xfc],
]

/// Virtual-key code → name, as `Hotkey` writes it; `null` for Tab, Escape,
/// the modifiers, mouse buttons, reserved codes and codes out of range.
function keyName(vk: number): string | null {
  if (!Number.isInteger(vk) || vk < 0x08 || vk > 0xfe) return null
  if (vk === VK_TAB || vk === VK_ESCAPE || MODIFIER_VKS.has(vk)) return null
  if (RESERVED_VKS.some(([lo, hi]) => vk >= lo && vk <= hi)) return null
  if ((vk >= 0x30 && vk <= 0x39) || (vk >= 0x41 && vk <= 0x5a)) return String.fromCharCode(vk)
  if (vk >= VK_F1 && vk < VK_F1 + 24) return `F${vk - VK_F1 + 1}`
  const named = KEY_NAMES.find(([v]) => v === vk)
  return named ? named[1] : `VK0x${vk.toString(16).toUpperCase().padStart(2, '0')}`
}

/// Name → virtual-key code, case ignored (`Hotkey::parse`); `null` if unknown.
function vkOf(name: string): number | null {
  const upper = name.toUpperCase()
  if (/^[A-Z0-9]$/.test(upper)) return upper.charCodeAt(0)
  const named = KEY_NAMES.find(([, n]) => n.toUpperCase() === upper)
  if (named) return named[0]
  let m = /^VK0X([0-9A-F]+)$/.exec(upper)
  if (m) {
    const vk = parseInt(m[1], 16)
    return keyName(vk) === null ? null : vk
  }
  m = /^F([0-9]+)$/.exec(upper)
  if (m) {
    const n = Number(m[1])
    return n >= 1 && n <= 24 ? VK_F1 + n - 1 : null
  }
  return null
}

/// Every key but F1–F24 needs Ctrl, Alt or Win (Shift alone still types):
/// pressed anywhere, it would trigger the hotkey and never reach the window.
/// `Hotkey::parse` refuses the same.
function needsModifier(vk: number): boolean {
  return !(vk >= VK_F1 && vk < VK_F1 + 24)
}

const MODIFIER_CODES = new Set([
  'AltLeft',
  'AltRight',
  'ControlLeft',
  'ControlRight',
  'ShiftLeft',
  'ShiftRight',
  'MetaLeft',
  'MetaRight',
  'OSLeft',
  'OSRight',
])

/// The combination of a key press: `null` while only modifiers are down,
/// the reason (in the language in use) when it cannot be a hotkey.
export function comboFromKey(e: KeyInput): { combo: string } | { error: string } | null {
  if (MODIFIER_CODES.has(e.code) || MODIFIER_VKS.has(e.keyCode)) return null
  const name = keyName(e.keyCode)
  if (!name) return { error: UNSUPPORTED() }
  if (needsModifier(e.keyCode) && !e.ctrlKey && !e.altKey && !e.metaKey) return { error: NEEDS_MODIFIER() }
  if (e.keyCode === VK_F4 && e.altKey && !e.ctrlKey && !e.shiftKey && !e.metaKey) return { error: ALT_F4() }
  const parts = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win', name]
  return { combo: parts.filter(Boolean).join('+') }
}

/// A combination as `Hotkey::parse` reads it (`alt+ctrl+1`, `Control+Z`,
/// `alt+num.`…), written as `comboFromKey` writes it (`Ctrl+Alt+1`); `null`
/// when it is not one. Two texts of the same hotkey give the same result.
export function normalizeCombo(text: string): string | null {
  const parts = text.split('+').map((p) => p.trim())
  const key = parts.pop()
  const mods = { ctrlKey: false, altKey: false, shiftKey: false, metaKey: false }
  for (const part of parts.map((p) => p.toLowerCase())) {
    if (part === 'ctrl' || part === 'control') mods.ctrlKey = true
    else if (part === 'alt') mods.altKey = true
    else if (part === 'shift') mods.shiftKey = true
    else if (part === 'win') mods.metaKey = true
    else return null
  }
  if (!key) return null
  const vk = vkOf(key)
  const name = vk === null ? null : keyName(vk)
  if (!name) return null
  const order = [mods.ctrlKey && 'Ctrl', mods.altKey && 'Alt', mods.shiftKey && 'Shift', mods.metaKey && 'Win', name]
  return order.filter(Boolean).join('+')
}

/// Whether two texts are the same hotkey (`alt+ctrl+1` and `Ctrl+Alt+1`);
/// texts that are not hotkeys are compared as written, case ignored.
export function sameCombo(a: string, b: string): boolean {
  return (normalizeCombo(a) ?? a.trim().toLowerCase()) === (normalizeCombo(b) ?? b.trim().toLowerCase())
}

/// A key press while the picker listens. Escape cancels and Tab (alone or
/// with Shift) leaves the field, which cancels too: neither is ever read as a
/// combination. Anything else goes to `comboFromKey`.
export function pickerKey(
  e: KeyInput,
): { cancel: true } | { leave: true } | { combo: string } | { error: string } | null {
  if (e.code === 'Escape') return { cancel: true }
  if (e.code === 'Tab' && !e.altKey && !e.ctrlKey && !e.metaKey) return { leave: true }
  return comboFromKey(e)
}
