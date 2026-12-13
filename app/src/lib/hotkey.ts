// The hotkey picker reads a key press as the text of a `Hotkey`
// (`clipper_core::hotkey`): `Ctrl+Alt+Shift+Win+<key>`, in that order, the key
// among F1–F24, A–Z and 0–9. The key is read on `code`, the physical key,
// so the top-row digits of an AZERTY keyboard are `1`…`0` as on a QWERTY one.

/// What the picker needs of a `KeyboardEvent`.
export type KeyInput = { code: string; altKey: boolean; ctrlKey: boolean; shiftKey: boolean; metaKey: boolean }

const MODIFIERS = new Set([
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

const UNSUPPORTED = 'Touche non prise en charge : F1–F24, A–Z, 0–9'
const NEEDS_MODIFIER = 'Ajoutez Ctrl, Alt ou Win : cette touche sert à écrire'
const ALT_F4 = 'Alt+F4 ferme les fenêtres'

/// `KeyA` → `A`, `Digit1` → `1`, `F1`…`F24`; `null` for any other key.
/// `typing`: a letter or a digit, which needs Ctrl, Alt or Win.
function keyOf(code: string): { name: string; typing: boolean } | null {
  let m = /^Key([A-Z])$/.exec(code) ?? /^Digit([0-9])$/.exec(code)
  if (m) return { name: m[1], typing: true }
  m = /^F([1-9]|1[0-9]|2[0-4])$/.exec(code)
  return m ? { name: code, typing: false } : null
}

/// The combination of a key press: `null` while only modifiers are down,
/// the reason in French when it cannot be a hotkey.
export function comboFromKey(e: KeyInput): { combo: string } | { error: string } | null {
  if (MODIFIERS.has(e.code)) return null
  const key = keyOf(e.code)
  if (!key) return { error: UNSUPPORTED }
  if (key.typing && !e.ctrlKey && !e.altKey && !e.metaKey) return { error: NEEDS_MODIFIER }
  if (key.name === 'F4' && e.altKey && !e.ctrlKey && !e.shiftKey && !e.metaKey) return { error: ALT_F4 }
  const parts = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win', key.name]
  return { combo: parts.filter(Boolean).join('+') }
}

/// A combination as `Hotkey::parse` reads it (`alt+ctrl+1`, `Control+Z`…),
/// written as `comboFromKey` writes it (`Ctrl+Alt+1`); `null` when it is
/// not one. Two texts of the same hotkey give the same result.
export function normalizeCombo(text: string): string | null {
  const parts = text.split('+').map((p) => p.trim().toLowerCase())
  const key = parts.pop()
  const mods = { ctrlKey: false, altKey: false, shiftKey: false, metaKey: false }
  for (const part of parts) {
    if (part === 'ctrl' || part === 'control') mods.ctrlKey = true
    else if (part === 'alt') mods.altKey = true
    else if (part === 'shift') mods.shiftKey = true
    else if (part === 'win') mods.metaKey = true
    else return null
  }
  if (!key) return null
  const upper = key.toUpperCase()
  const code = /^[A-Z]$/.test(upper) ? `Key${upper}` : /^[0-9]$/.test(upper) ? `Digit${upper}` : upper
  const read = keyOf(code)
  if (!read) return null
  const order = [mods.ctrlKey && 'Ctrl', mods.altKey && 'Alt', mods.shiftKey && 'Shift', mods.metaKey && 'Win', read.name]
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
