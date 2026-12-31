// The keyboard shortcuts of the editor: Espace lit ou met en pause, I et O
// posent le début et la fin, S coupe à la tête de lecture, Suppr retire ou
// rétablit le passage choisi, Ctrl+Z annule, Ctrl+Y et Ctrl+Maj+Z rétablissent.
// The left and right arrows move the playhead by one frame (Shift: one
// second), Home and End to the start and the end; Ctrl with +, - and 0 zooms
// the timeline.
// Nothing while typing in a field; anywhere else (a button included), Space
// plays, except on a checkbox reached with the keyboard: only Space ticks it.

export type EditorCommand =
  | 'play'
  | 'start'
  | 'end'
  | 'split'
  | 'toggle_piece'
  | 'undo'
  | 'redo'
  | 'frame_back'
  | 'frame_on'
  | 'second_back'
  | 'second_on'
  | 'go_start'
  | 'go_end'
  | 'zoom_in'
  | 'zoom_out'
  | 'zoom_all'

/// The commands a key held down repeats.
export const REPEATED: ReadonlySet<EditorCommand> = new Set<EditorCommand>([
  'undo',
  'redo',
  'frame_back',
  'frame_on',
  'second_back',
  'second_on',
  'zoom_in',
  'zoom_out',
])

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
  matches?: (selector: string) => boolean
}

/// Inputs that do not take text: the shortcuts stay on.
const NOT_TEXT = new Set(['range', 'checkbox', 'radio', 'button', 'submit', 'reset', 'color', 'file', 'image'])

function typing(t: TargetLike): boolean {
  const tag = t.tagName?.toUpperCase()
  if (t.isContentEditable) return true
  if (tag === 'TEXTAREA' || tag === 'SELECT') return true
  return tag === 'INPUT' && !NOT_TEXT.has((t.type ?? 'text').toLowerCase())
}

/// A checkbox reached with the keyboard. One that was clicked has the focus
/// too, but not `:focus-visible`: Space plays there, like on a button.
function ticking(t: TargetLike): boolean {
  return (
    t.tagName?.toUpperCase() === 'INPUT' &&
    t.type?.toLowerCase() === 'checkbox' &&
    t.matches?.(':focus-visible') === true
  )
}

/// What the arrows, Home and End already move: a slider, a choice among
/// several, a list.
const ARROWS_ROLES = new Set(['slider', 'radio', 'listbox', 'option', 'combobox', 'menu', 'menuitem', 'tab'])

function takesArrows(t: TargetLike): boolean {
  const type = t.type?.toLowerCase()
  if (t.tagName?.toUpperCase() === 'INPUT' && (type === 'range' || type === 'radio')) return true
  return ARROWS_ROLES.has(t.getAttribute?.('role') ?? '')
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
    if (key === '+' || key === '=') return 'zoom_in'
    if (key === '-') return 'zoom_out'
    if (key === '0') return 'zoom_all'
    return null
  }
  if (key === 'ArrowLeft' || key === 'ArrowRight' || key === 'Home' || key === 'End') {
    if (takesArrows(target)) return null
    if (key === 'Home') return 'go_start'
    if (key === 'End') return 'go_end'
    if (key === 'ArrowLeft') return event.shiftKey ? 'second_back' : 'frame_back'
    return event.shiftKey ? 'second_on' : 'frame_on'
  }
  switch (key) {
    // Everywhere but a text field, even on a button: a click leaves the
    // focus on the button it pressed, and Space must not press it again (the
    // page cancels the key, so the button is not activated).
    case ' ':
      return ticking(target) ? null : 'play'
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
