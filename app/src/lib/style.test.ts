import { describe, expect, it, vi } from 'vitest'

import { STYLE_CSS_KEY, STYLE_STORAGE_KEY, addonStyle, rememberedStyle, startStyle } from './style'
import type { StyleCssView } from './types'

/// A storage in memory.
function fakeStorage(items: Record<string, string> = {}) {
  const map = new Map(Object.entries(items))
  return {
    map,
    getItem: (key: string) => map.get(key) ?? null,
    setItem: (key: string, value: string) => void map.set(key, value),
    removeItem: (key: string) => void map.delete(key),
  }
}

/// The little of `document` the style needs: one `<style>` in `<head>`.
function fakeDocument() {
  const elements: { id: string; textContent: string; disabled: boolean }[] = []
  return {
    elements,
    getElementById: (id: string) => elements.find((e) => e.id === id) ?? null,
    // As in a browser: new text makes a new sheet, which is enabled.
    createElement: () => {
      let text = ''
      return {
        id: '',
        disabled: false,
        get textContent() {
          return text
        },
        set textContent(value: string) {
          text = value
          this.disabled = false
        },
      }
    },
    head: { appendChild: (e: { id: string; textContent: string; disabled: boolean }) => void elements.push(e) },
  }
}

const css = (id: string, version: string, text = `@layer style { .${id} {} }`): StyleCssView => ({ id, version, css: text })

describe('style', () => {
  it('addonStyle reads ids', () => {
    expect(addonStyle('addon:style-retro95')).toBe('style-retro95')
    expect(addonStyle('windows11')).toBeNull()
    expect(addonStyle('addon:Bad Id')).toBeNull()
    expect(addonStyle('addon:x')).toBeNull()
    expect(addonStyle('addon:style-x:dark')).toBeNull()
  })

  it('rememberedStyle drops css of another id', () => {
    const kept = fakeStorage({
      [STYLE_STORAGE_KEY]: 'addon:style-a',
      [STYLE_CSS_KEY]: JSON.stringify(css('style-a', '1.0.0')),
    })
    expect(rememberedStyle(kept)).toEqual({ setting: 'addon:style-a', css: css('style-a', '1.0.0') })
    const other = fakeStorage({
      [STYLE_STORAGE_KEY]: 'addon:style-a',
      [STYLE_CSS_KEY]: JSON.stringify(css('style-b', '1.0.0')),
    })
    expect(rememberedStyle(other)).toEqual({ setting: 'addon:style-a', css: null })
    const broken = fakeStorage({ [STYLE_STORAGE_KEY]: 'aero', [STYLE_CSS_KEY]: '{' })
    expect(rememberedStyle(broken)).toEqual({ setting: 'windows11', css: null })
    expect(rememberedStyle(fakeStorage())).toEqual({ setting: 'windows11', css: null })
  })

  it('set replaces kept css when the version changed', async () => {
    const storage = fakeStorage()
    const doc = fakeDocument()
    const read = vi.fn(async (id: string) => css(id, '1.1.0', '@layer style { .new {} }'))
    const style = startStyle('addon:style-x', css('style-x', '1.0.0', '@layer style { .old {} }'), read, doc, storage)
    expect(doc.elements[0].textContent).toContain('.old')
    await style.set('addon:style-x', { remember: true })
    expect(doc.elements).toHaveLength(1)
    expect(doc.elements[0].textContent).toContain('.new')
    expect(doc.elements[0].textContent).not.toContain('.old')
    expect(JSON.parse(storage.map.get(STYLE_CSS_KEY)!)).toEqual(css('style-x', '1.1.0', '@layer style { .new {} }'))
  })

  it('set writes the css and remembers', async () => {
    const storage = fakeStorage()
    const doc = fakeDocument()
    const style = startStyle('windows11', undefined, async (id) => css(id, '1.0.0'), doc, storage)
    await style.set('addon:style-y', { remember: true })
    const text = doc.elements[0].textContent
    // The order of the layers first, whatever was loaded before.
    expect(text.startsWith('@layer base, windows11, style;')).toBe(true)
    expect(text).toContain('.style-y')
    expect(storage.map.get(STYLE_STORAGE_KEY)).toBe('addon:style-y')
    expect(style.current()).toBe('addon:style-y')
    // Tried, not remembered.
    await style.set('addon:style-z')
    expect(doc.elements[0].textContent).toContain('.style-z')
    expect(storage.map.get(STYLE_STORAGE_KEY)).toBe('addon:style-y')
  })

  it('set windows11 empties the sheet', async () => {
    const storage = fakeStorage()
    const doc = fakeDocument()
    const style = startStyle('addon:style-x', css('style-x', '1.0.0'), async (id) => css(id, '1.0.0'), doc, storage)
    await style.set('windows11', { remember: true })
    expect(doc.elements[0].textContent).toBe('')
    expect(storage.map.get(STYLE_STORAGE_KEY)).toBe('windows11')
    expect(storage.map.has(STYLE_CSS_KEY)).toBe(false)
  })

  it('a read failure leaves windows11', async () => {
    const storage = fakeStorage()
    const doc = fakeDocument()
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const style = startStyle(
      'addon:style-x',
      css('style-x', '1.0.0'),
      async () => {
        throw 'The style style-x isn’t installed'
      },
      doc,
      storage,
    )
    await expect(style.set('addon:style-x', { remember: true })).resolves.toBeUndefined()
    expect(doc.elements[0].textContent).toBe('')
    expect(style.current()).toBe('windows11')
    expect(storage.map.get(STYLE_STORAGE_KEY)).toBe('windows11')
    warn.mockRestore()
  })

  it('an older answer is dropped', async () => {
    const doc = fakeDocument()
    let release: (v: StyleCssView) => void = () => {}
    const slow = new Promise<StyleCssView>((resolve) => (release = resolve))
    const read = vi.fn((id: string) => (id === 'style-slow' ? slow : Promise.resolve(css(id, '1.0.0'))))
    const style = startStyle('windows11', undefined, read, doc, fakeStorage())
    const first = style.set('addon:style-slow')
    await style.set('addon:style-fast')
    release(css('style-slow', '1.0.0'))
    await first
    expect(doc.elements[0].textContent).toContain('.style-fast')
    expect(style.current()).toBe('addon:style-fast')
  })

  it('a later set of the same style keeps the remember of an earlier one', async () => {
    const storage = fakeStorage()
    const style = startStyle('windows11', undefined, async (id) => css(id, '1.0.0'), fakeDocument(), storage)
    // `config-changed` (remember) then the settings page showing the same style.
    const saved = style.set('addon:style-x', { remember: true })
    const shown = style.set('addon:style-x')
    await Promise.all([saved, shown])
    expect(storage.getItem(STYLE_STORAGE_KEY)).toBe('addon:style-x')
  })

  it('a failing style is undone at start', async () => {
    const storage = fakeStorage()
    const doc = fakeDocument()
    const broken = vi.fn()
    const style = startStyle('addon:style-x', css('style-x', '1.0.0'), async (id) => css(id, '1.0.0'), doc, storage, {
      probe: () => ['nav'],
      afterFrames: () => Promise.resolve(),
      onBroken: broken,
    })
    await style.ready
    expect(doc.elements[0].textContent).toBe('')
    expect(style.current()).toBe('windows11')
    expect(broken).toHaveBeenCalledTimes(1)
    expect(broken).toHaveBeenCalledWith('style-x', ['nav'])
  })

  it('a sound style is kept, and set checks again', async () => {
    const doc = fakeDocument()
    const broken = vi.fn()
    let failures: string[] = []
    const style = startStyle('addon:style-x', css('style-x', '1.0.0'), async (id) => css(id, '1.0.0'), doc, fakeStorage(), {
      probe: () => failures,
      afterFrames: () => Promise.resolve(),
      onBroken: broken,
    })
    await style.ready
    expect(style.current()).toBe('addon:style-x')
    failures = ['window-controls']
    await style.set('addon:style-y', { remember: true })
    expect(style.current()).toBe('windows11')
    expect(broken).toHaveBeenCalledWith('style-y', ['window-controls'])
    // Windows 11 is never checked.
    broken.mockClear()
    await style.set('windows11')
    expect(broken).not.toHaveBeenCalled()
  })

  it('suspend and resume toggle the sheet', () => {
    const doc = fakeDocument()
    const style = startStyle('addon:style-x', css('style-x', '1.0.0'), async (id) => css(id, '1.0.0'), doc, fakeStorage())
    style.suspend()
    expect(doc.elements[0].disabled).toBe(true)
    style.resume()
    expect(doc.elements[0].disabled).toBe(false)
  })

  it('a set while suspended stays off until resume', async () => {
    const doc = fakeDocument()
    const style = startStyle('addon:style-x', css('style-x', '1.0.0'), async (id) => css(id, '1.1.0', '@layer style { .new {} }'), doc, fakeStorage())
    style.suspend()
    await style.set('addon:style-x')
    expect(doc.elements[0].textContent).toContain('.new')
    expect(doc.elements[0].disabled).toBe(true)
    style.resume()
    expect(doc.elements[0].disabled).toBe(false)
  })
})
