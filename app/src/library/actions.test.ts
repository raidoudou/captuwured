import { describe, expect, it } from 'vitest'

import { actionsFor, copyShortcut, editShortcut, editTarget, favouriteAsk, favouriteShortcut, undoShortcut } from './actions'

const clip = (id: number) => ({ id, kind: 'clip' as const })
const shot = (id: number) => ({ id, kind: 'screenshot' as const })

describe('actions of the selection', () => {
  it('a clip alone can be opened, edited, shared, renamed, revealed and deleted', () => {
    expect(actionsFor([clip(1)])).toEqual(['open', 'edit', 'favourite', 'share', 'copy', 'rename', 'assign', 'reveal', 'delete'])
  })

  it('a screenshot is edited too, shared, and exported in another format after « Ouvrir le dossier »', () => {
    expect(actionsFor([shot(2)])).toEqual(['open', 'edit', 'favourite', 'share', 'copy', 'rename', 'assign', 'reveal', 'export', 'delete'])
  })

  it('« Exporter en… » is for a screenshot alone', () => {
    expect(actionsFor([clip(1)])).not.toContain('export')
    expect(actionsFor([shot(1), shot(2)])).not.toContain('export')
  })

  it('two media, clips or not, are shared together, given to a game, revealed or deleted', () => {
    expect(actionsFor([clip(1), clip(3)])).toEqual(['favourite', 'share', 'copy', 'assign', 'reveal', 'delete'])
    expect(actionsFor([clip(1), shot(2)])).toEqual(['favourite', 'share', 'copy', 'assign', 'reveal', 'delete'])
  })

  it('nothing selected: nothing to do', () => {
    expect(actionsFor([])).toEqual([])
  })

  it('the media to edit is the clip or the screenshot selected alone', () => {
    expect(editTarget([clip(7)])).toBe(7)
    expect(editTarget([shot(7)])).toBe(7)
    expect(editTarget([clip(7), clip(8)])).toBeNull()
    expect(editTarget([])).toBeNull()
  })
})

describe('Ctrl+C and Ctrl+Z', () => {
  const ctrl = (key: string, mods = {}) => ({
    key,
    ctrlKey: true,
    shiftKey: false,
    altKey: false,
    metaKey: false,
    repeat: false,
    ...mods,
  })

  it('copies the files selected, but not in place of a selected text', () => {
    expect(copyShortcut(ctrl('c'), [clip(1), shot(2)])).toEqual([1, 2])
    expect(copyShortcut(ctrl('c'), [])).toBeNull()
    expect(copyShortcut(ctrl('c'), [clip(1)], 'a name')).toBeNull()
    expect(copyShortcut(ctrl('c', { ctrlKey: false }), [clip(1)])).toBeNull()
    expect(copyShortcut(ctrl('c', { repeat: true }), [clip(1)])).toBeNull()
  })

  it('takes the last deletion back', () => {
    expect(undoShortcut(ctrl('z'))).toBe(true)
    expect(undoShortcut(ctrl('Z', { shiftKey: true }))).toBe(false)
    expect(undoShortcut(ctrl('z', { ctrlKey: false }))).toBe(false)
  })
})

describe('E', () => {
  const key = (k: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'metaKey' | 'shiftKey' | 'repeat', boolean>> = {}) => ({
    key: k,
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    shiftKey: false,
    repeat: false,
    ...mods,
  })

  it('held down, opens the editor once: its repeats do nothing', () => {
    expect(editShortcut(key('e'), [clip(4)])).toBe(4)
    expect(editShortcut(key('e', { repeat: true }), [clip(4)])).toBeNull()
    expect(editShortcut(key('E', { shiftKey: true, repeat: true }), [clip(4)])).toBeNull()
  })

  it('on a focused clip, edits it (editor_open with its id)', () => {
    expect(editShortcut(key('e'), [clip(4)])).toBe(4)
    expect(editShortcut(key('E', { shiftKey: true }), [clip(4)])).toBe(4)
  })

  it('edits a screenshot too; does nothing on two media or with nothing selected', () => {
    expect(editShortcut(key('e'), [shot(4)])).toBe(4)
    expect(editShortcut(key('e'), [clip(4), shot(5)])).toBeNull()
    expect(editShortcut(key('e'), [clip(4), clip(5)])).toBeNull()
    expect(editShortcut(key('e'), [])).toBeNull()
  })

  it('leaves Ctrl+E, Alt+E and the other keys alone', () => {
    expect(editShortcut(key('e', { ctrlKey: true }), [clip(4)])).toBeNull()
    expect(editShortcut(key('e', { altKey: true }), [clip(4)])).toBeNull()
    expect(editShortcut(key('e', { metaKey: true }), [clip(4)])).toBeNull()
    expect(editShortcut(key('r'), [clip(4)])).toBeNull()
  })
})

describe('favourites', () => {
  const starred = (id: number, favourite: boolean) => ({ ...clip(id), favourite })
  const key = (k: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'metaKey' | 'repeat', boolean>> = {}) => ({
    key: k,
    ctrlKey: false,
    altKey: false,
    metaKey: false,
    repeat: false,
    ...mods,
  })

  it('one is put in, or taken out when it is one', () => {
    expect(favouriteAsk([starred(1, false)])).toEqual({ ids: [1], on: true })
    expect(favouriteAsk([starred(1, true)])).toEqual({ ids: [1], on: false })
  })

  it('several are all put in, unless they all are already', () => {
    expect(favouriteAsk([starred(1, true), starred(2, false)])).toEqual({ ids: [2], on: true })
    expect(favouriteAsk([starred(1, true), starred(2, true)])).toEqual({ ids: [1, 2], on: false })
  })

  it('F does it for the selection, once, and leaves Ctrl+F alone', () => {
    const media = [starred(4, false)]
    expect(favouriteShortcut(key('f'), media)).toEqual({ ids: [4], on: true })
    expect(favouriteShortcut(key('F'), media)).toEqual({ ids: [4], on: true })
    expect(favouriteShortcut(key('f', { repeat: true }), media)).toBeNull()
    expect(favouriteShortcut(key('f', { ctrlKey: true }), media)).toBeNull()
    expect(favouriteShortcut(key('g'), media)).toBeNull()
    expect(favouriteShortcut(key('f'), [])).toBeNull()
  })
})
