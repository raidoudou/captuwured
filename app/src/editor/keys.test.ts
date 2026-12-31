import { describe, expect, it } from 'vitest'

import { editorKey, type KeyEventLike } from './keys'

const body = { tagName: 'BODY' }
const press = (key: string, mods: Partial<Omit<KeyEventLike, 'key'>> = {}): KeyEventLike => ({
  key,
  ctrlKey: false,
  target: body,
  ...mods,
})

describe('editorKey', () => {
  it('reads each shortcut', () => {
    expect(editorKey(press(' '))).toBe('play')
    expect(editorKey(press('i'))).toBe('start')
    expect(editorKey(press('I'))).toBe('start')
    expect(editorKey(press('o'))).toBe('end')
    expect(editorKey(press('O'))).toBe('end')
    expect(editorKey(press('s'))).toBe('split')
    expect(editorKey(press('S'))).toBe('split')
    expect(editorKey(press('Delete'))).toBe('toggle_piece')
    expect(editorKey(press('z', { ctrlKey: true }))).toBe('undo')
    expect(editorKey(press('y', { ctrlKey: true }))).toBe('redo')
    expect(editorKey(press('Y', { ctrlKey: true }))).toBe('redo')
    expect(editorKey(press('Z', { ctrlKey: true, shiftKey: true }))).toBe('redo')
    expect(editorKey(press('z', { ctrlKey: true, shiftKey: true }))).toBe('redo')
  })

  it('gives nothing for other keys and other combinations', () => {
    expect(editorKey(press('a'))).toBeNull()
    expect(editorKey(press('Enter'))).toBeNull()
    expect(editorKey(press('z'))).toBeNull()
    expect(editorKey(press('s', { ctrlKey: true }))).toBeNull()
    expect(editorKey(press('i', { altKey: true }))).toBeNull()
    expect(editorKey(press(' ', { ctrlKey: true }))).toBeNull()
    expect(editorKey(press('z', { ctrlKey: true, altKey: true }))).toBeNull()
  })

  it('gives nothing in a field where one types', () => {
    const fields = [
      { tagName: 'INPUT', type: 'text' },
      { tagName: 'INPUT' },
      { tagName: 'INPUT', type: 'search' },
      { tagName: 'INPUT', type: 'number' },
      { tagName: 'TEXTAREA' },
      { tagName: 'SELECT' },
      { tagName: 'DIV', isContentEditable: true },
    ]
    for (const target of fields) {
      for (const key of [' ', 'i', 'o', 's', 'Delete']) expect(editorKey(press(key, { target }))).toBeNull()
      expect(editorKey(press('z', { ctrlKey: true, target }))).toBeNull()
      expect(editorKey(press('y', { ctrlKey: true, target }))).toBeNull()
    }
  })

  it('plays with Space on a focused button (a click leaves the focus there)', () => {
    expect(editorKey(press(' ', { target: { tagName: 'BUTTON' } }))).toBe('play')
  })

  it('leaves Space to a checkbox reached with the keyboard, not to one clicked', () => {
    const checkbox = (visible: boolean) => ({
      tagName: 'INPUT',
      type: 'checkbox',
      matches: (selector: string) => visible && selector === ':focus-visible',
    })
    expect(editorKey(press(' ', { target: checkbox(true) }))).toBeNull()
    expect(editorKey(press(' ', { target: checkbox(false) }))).toBe('play')
    expect(editorKey(press('s', { target: checkbox(true) }))).toBe('split')
  })

  it('keeps every shortcut on controls that are not text fields', () => {
    const range = { tagName: 'INPUT', type: 'range' }
    const button = { tagName: 'BUTTON' }
    const slider = { tagName: 'DIV', getAttribute: (name: string) => (name === 'role' ? 'slider' : null) }
    const radio = { tagName: 'INPUT', type: 'radio' }
    for (const target of [range, button, slider, radio]) {
      expect(editorKey(press(' ', { target }))).toBe('play')
      expect(editorKey(press('s', { target }))).toBe('split')
      expect(editorKey(press('z', { ctrlKey: true, target }))).toBe('undo')
    }
  })

  it('works without a target', () => {
    expect(editorKey(press('o', { target: null }))).toBe('end')
  })
})
