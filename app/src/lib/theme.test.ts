/// <reference types="node" />
import { readFileSync } from 'node:fs'

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { resolveTheme, startTheme } from './theme'

// Read from the disk: Vitest empties the CSS it imports, `?raw` included.
const themeCss = readFileSync(new URL('./theme.css', import.meta.url), 'utf8')

describe('resolveTheme', () => {
  it('follows Windows for system', () => {
    expect(resolveTheme('system', true)).toBe('dark')
    expect(resolveTheme('system', false)).toBe('light')
  })

  it('keeps a chosen theme whatever Windows says', () => {
    expect(resolveTheme('light', true)).toBe('light')
    expect(resolveTheme('dark', false)).toBe('dark')
  })
})

/// A `matchMedia('(prefers-color-scheme: dark)')` whose answer the test
/// changes, as Windows would.
function fakeSystem(dark: boolean) {
  const listeners = new Set<() => void>()
  const query = {
    matches: dark,
    addEventListener: (_: string, listener: () => void) => listeners.add(listener),
    removeEventListener: (_: string, listener: () => void) => listeners.delete(listener),
  }
  return {
    matchMedia: () => query,
    switchTo(next: boolean) {
      query.matches = next
      listeners.forEach((listener) => listener())
    },
    listening: () => listeners.size,
  }
}

describe('startTheme', () => {
  let attributes: Map<string, string>
  let system: ReturnType<typeof fakeSystem>
  const theme = () => attributes.get('data-theme')

  beforeEach(() => {
    attributes = new Map()
    system = fakeSystem(false)
    vi.stubGlobal('document', {
      documentElement: { setAttribute: (name: string, value: string) => attributes.set(name, value) },
    })
    vi.stubGlobal('matchMedia', system.matchMedia)
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('follows Windows live with system', () => {
    startTheme('system')
    expect(theme()).toBe('light')
    system.switchTo(true)
    expect(theme()).toBe('dark')
    system.switchTo(false)
    expect(theme()).toBe('light')
  })

  it('stops following Windows once a theme is chosen', () => {
    const control = startTheme('system')
    system.switchTo(true)
    control.set('light')
    expect(theme()).toBe('light')
    system.switchTo(false)
    system.switchTo(true)
    expect(theme()).toBe('light')
  })

  it('follows Windows again when set back to system', () => {
    const control = startTheme('dark')
    expect(theme()).toBe('dark')
    control.set('system')
    expect(theme()).toBe('light')
    system.switchTo(true)
    expect(theme()).toBe('dark')
  })

  it('stops listening to Windows when stopped', () => {
    const control = startTheme('system')
    expect(system.listening()).toBe(1)
    control.stop()
    expect(system.listening()).toBe(0)
    system.switchTo(true)
    expect(theme()).toBe('light')
  })
})

/// `--name` → value, for each `:root[data-theme="…"]` block of `theme.css`.
function tokenBlocks(css: string): Map<string, Map<string, string>> {
  const blocks = new Map<string, Map<string, string>>()
  for (const [, theme, body] of css.matchAll(/:root\[data-theme="(\w+)"\]\s*\{([^}]*)\}/g)) {
    const tokens = new Map<string, string>()
    for (const [, name, value] of body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) tokens.set(name, value.trim())
    blocks.set(theme, tokens)
  }
  return blocks
}

describe('theme.css', () => {
  const blocks = tokenBlocks(themeCss)

  it('has a light and a dark block', () => {
    expect([...blocks.keys()].sort()).toEqual(['dark', 'light'])
  })

  it('defines the same tokens in both themes', () => {
    const light = [...blocks.get('light')!.keys()].sort()
    const dark = [...blocks.get('dark')!.keys()].sort()
    expect(light.length).toBeGreaterThan(0)
    expect(dark).toEqual(light)
  })

  it('has the tokens of the Windows 11 style, with its values', () => {
    const light = blocks.get('light')!
    const dark = blocks.get('dark')!
    const expected: [string, string, string][] = [
      ['--mica', '#F3F3F3', '#202020'],
      ['--main', '#F3F3F3', '#202020'],
      ['--card', '#FBFBFB', '#2B2B2B'],
      ['--sub', '#F6F6F6', '#323232'],
      ['--tx', '#1B1B1B', '#FFFFFF'],
      ['--mut', '#606060', '#C5C5C5'],
      ['--dim', '#878787', '#9D9D9D'],
      ['--acc', '#005FB8', '#60CDFF'],
      ['--on-acc', '#FFFFFF', '#000000'],
      ['--logo', '#1B1B1B', '#FFFFFF'],
      ['--line', 'rgba(0,0,0,.0578)', 'rgba(255,255,255,.0698)'],
      ['--ok', '#0F7B0F', '#6CCB5F'],
      ['--ok-bg', '#DFF6DD', '#393D1B'],
      ['--danger', '#C42B1C', '#FF99A4'],
      ['--danger-bg', '#FDF3F2', '#442726'],
      ['--shadow', '0 1px 2px rgba(0,0,0,.05)', '0 1px 2px rgba(0,0,0,.4)'],
    ]
    for (const [name, lightValue, darkValue] of expected) {
      expect([name, light.get(name)]).toEqual([name, lightValue])
      expect([name, dark.get(name)]).toEqual([name, darkValue])
    }
  })
})

// `theme.css` is the only file of the front with colors. `mock.ts` is left
// out on purpose: the colors of its fake thumbnails are development data,
// not style, and it never reaches the app.
describe('the components', () => {
  const components = import.meta.glob('../**/*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<
    string,
    string
  >
  const HEX = /#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})\b/
  const FUNCTION = /\b(?:rgba?|hsla?)\(/

  /// What may carry a color: the `<style>` blocks and the `style=` / `fill=`
  /// / `stroke=` attributes (`{#each}` and the like are not colors).
  function styled(source: string): string[] {
    const parts = [...source.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1])
    for (const m of source.matchAll(/\b(?:style|fill|stroke)=("[^"]*"|'[^']*'|\{[^}]*\})/g)) parts.push(m[1])
    for (const m of source.matchAll(/\bstyle:[\w-]+=("[^"]*"|\{[^}]*\})/g)) parts.push(m[1])
    return parts
  }

  it('are found', () => {
    expect(Object.keys(components).length).toBeGreaterThan(0)
  })

  it('use no hard-coded color, only the tokens', () => {
    const offenders: string[] = []
    for (const [file, source] of Object.entries(components)) {
      for (const part of styled(source)) {
        const found = part.match(HEX) ?? part.match(FUNCTION)
        if (found) offenders.push(`${file}: ${found[0]}`)
      }
    }
    expect(offenders).toEqual([])
  })

  it('the check sees a hard-coded color', () => {
    const sample = '<div style="color: #fff"></div>{#each items as item}{/each}<style>a { color: rgb(0 0 0) }</style>'
    expect(styled(sample).filter((part) => HEX.test(part) || FUNCTION.test(part))).toHaveLength(2)
    expect(styled('{#each list as x}{/each}<style>.a { color: var(--tx) }</style>').some((p) => HEX.test(p))).toBe(false)
  })
})
