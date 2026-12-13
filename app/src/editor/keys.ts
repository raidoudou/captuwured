// The keyboard shortcuts of the editor: Espace lit ou met en pause, I et O
// posent le début et la fin, S coupe à la tête de lecture, Suppr retire ou
// rétablit le passage choisi, Ctrl+Z annule, Ctrl+Y et Ctrl+Maj+Z rétablissent.
// Nothing while typing in a field; Space is left to the button, box or list
// that has the focus (it presses it).

export type EditorCommand = 'play' | 'start' | 'end' | 'split' | 'toggle_piece' | 'undo' | 'redo'

/// What `editorKey` reads of a `KeyboardEvent`.
export interface KeyEventLike {
  key: string
  ctrlKey: boolean
  shiftKey?: boolean
  altKey?: boolean
  metaKey?: boolean
  target: EventTarget | null | object
}

/// What is read of the target (an element, or a plain object in the tests).
interface TargetLike {
  tagName?: string
  type?: string
  isContentEditable?: boolean
  getAttribute?: (name: string) => string | null
}

/// Inputs that do not take text: the shortcuts stay on.
const NOT_TEXT = new Set(['range', 'checkbox', 'radio', 'button', 'submit', 'reset', 'color', 'file', 'image'])

/// Roles that Space presses.
const PRESSED_BY_SPACE = new Set(['button', 'checkbox', 'radio', 'switch', 'menuitem', 'tab', 'option', 'link'])

function typing(t: TargetLike): boolean {
  const tag = t.tagName?.toUpperCase()
  if (t.isContentEditable) return true
  if (tag === 'TEXTAREA' || tag === 'SELECT') return true
  return tag === 'INPUT' && !NOT_TEXT.has((t.type ?? 'text').toLowerCase())
}

function pressedBySpace(t: TargetLike): boolean {
  const tag = t.tagName?.toUpperCase()
  if (tag === 'BUTTON' || tag === 'INPUT' || tag === 'A' || tag === 'SUMMARY') return true
  const role = t.getAttribute?.('role')
  return !!role && PRESSED_BY_SPACE.has(role)
}

export function editorKey(event: KeyEventLike): EditorCommand | null {
  const target = (event.target ?? {}) as TargetLike
  if (typing(target)) return null
  if (event.altKey || event.metaKey) return null
  const key = event.key
  if (event.ctrlKey) {
    const lower = key.toLowerCase()
    if (lower === 'z') return event.shiftKey ? 'redo' : 'undo'
    if (lower === 'y') return 'redo'
    return null
  }
  switch (key) {
    case ' ':
      return pressedBySpace(target) ? null : 'play'
    case 'i':
    case 'I':
      return 'start'
    case 'o':
    case 'O':
      return 'end'
    case 's':
    case 'S':
      return 'split'
    case 'Delete':
      return 'toggle_piece'
    default:
      return null
  }
}
