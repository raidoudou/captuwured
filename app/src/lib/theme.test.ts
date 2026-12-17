/// <reference types="node" />
import { readFileSync } from 'node:fs'

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import {
  isDark,
  rememberedTheme,
  rememberedTokens,
  resolveTheme,
  startTheme,
  THEME_STORAGE_KEY,
  THEME_TOKENS_KEY,
  withAddonTokens,
} from './theme'
import type { ThemeTokensView } from './types'

// Read from the disk: Vitest empties the CSS it imports, `?raw` included.
const themeCss = readFileSync(new URL('./theme.css', import.meta.url), 'utf8')

describe('resolveTheme', () => {
  it('shows auto as the Captuwured theme of Windows', () => {
    expect(resolveTheme('auto', true)).toBe('captuwured-dark')
    expect(resolveTheme('auto', false)).toBe('captuwured-light')
  })

  it('keeps a chosen theme whatever Windows says', () => {
    expect(resolveTheme('system-light', true)).toBe('system-light')
    expect(resolveTheme('system-dark', false)).toBe('system-dark')
    expect(resolveTheme('captuwured-light', true)).toBe('captuwured-light')
    expect(resolveTheme('captuwured-dark', false)).toBe('captuwured-dark')
  })

  it('tells the dark themes', () => {
    expect(isDark('system-dark')).toBe(true)
    expect(isDark('captuwured-dark')).toBe(true)
    expect(isDark('system-light')).toBe(false)
    expect(isDark('captuwured-light')).toBe(false)
    expect(isDark('addon:theme-sauge:dark')).toBe(true)
    expect(isDark('addon:theme-sauge:light')).toBe(false)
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
    // `set` keeps the setting: a storage of the test, not Node's.
    vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {} })
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('follows Windows live while no theme is chosen', () => {
    startTheme('auto')
    expect(theme()).toBe('captuwured-light')
    system.switchTo(true)
    expect(theme()).toBe('captuwured-dark')
    system.switchTo(false)
    expect(theme()).toBe('captuwured-light')
  })

  it('keeps a chosen theme when Windows changes', () => {
    const control = startTheme('auto')
    system.switchTo(true)
    control.set('system-light')
    expect(theme()).toBe('system-light')
    system.switchTo(false)
    system.switchTo(true)
    expect(theme()).toBe('system-light')
    control.set('captuwured-dark')
    system.switchTo(false)
    expect(theme()).toBe('captuwured-dark')
  })

  it('keeps the last setting for the next start', () => {
    const kept = new Map<string, string>()
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => kept.get(key) ?? null,
      setItem: (key: string, value: string) => kept.set(key, value),
    })
    expect(rememberedTheme()).toBe('auto')
    const control = startTheme(rememberedTheme())
    expect(kept.size).toBe(0)
    // A theme tried in Settings, not saved: shown, not kept.
    control.set('captuwured-light')
    expect(theme()).toBe('captuwured-light')
    expect(kept.size).toBe(0)
    // The saved one: kept.
    control.set('system-dark', { remember: true })
    expect(kept.get(THEME_STORAGE_KEY)).toBe('system-dark')
    control.set('system-light')
    expect(kept.get(THEME_STORAGE_KEY)).toBe('system-dark')
    expect(rememberedTheme()).toBe('system-dark')
    startTheme(rememberedTheme())
    expect(theme()).toBe('system-dark')
  })

  it('reads an unknown or unreadable kept setting as auto', () => {
    expect(rememberedTheme({ getItem: () => 'pink' })).toBe('auto')
    expect(
      rememberedTheme({
        getItem: () => {
          throw new Error('refused')
        },
      }),
    ).toBe('auto')
    expect(rememberedTheme(undefined)).toBe('auto')
  })

  it('stops listening to Windows when stopped', () => {
    const control = startTheme('auto')
    expect(system.listening()).toBe(1)
    control.stop()
    expect(system.listening()).toBe(0)
    system.switchTo(true)
    expect(theme()).toBe('captuwured-light')
  })
})

describe('add-on themes', () => {
  let attributes: Map<string, string>
  let properties: Map<string, string>
  let kept: Map<string, string>
  const SAUGE: ThemeTokensView = { base: 'system-dark', tokens: { '--acc': '#7FC8A0', '--main': '#1E2620' } }

  beforeEach(() => {
    attributes = new Map()
    properties = new Map()
    kept = new Map()
    vi.stubGlobal('document', {
      documentElement: {
        setAttribute: (name: string, value: string) => attributes.set(name, value),
        style: {
          setProperty: (name: string, value: string) => properties.set(name, value),
          removeProperty: (name: string) => properties.delete(name),
        },
      },
    })
    vi.stubGlobal('matchMedia', fakeSystem(false).matchMedia)
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => kept.get(key) ?? null,
      setItem: (key: string, value: string) => kept.set(key, value),
      removeItem: (key: string) => kept.delete(key),
    })
  })

  afterEach(() => {
    vi.unstubAllGlobals()
  })

  it('addon theme sets base and tokens', () => {
    startTheme('addon:theme-sauge:dark', SAUGE)
    expect(attributes.get('data-theme')).toBe('system-dark')
    expect(Object.fromEntries(properties)).toEqual(SAUGE.tokens)
  })

  it('an add-on theme without its tokens shows the Système theme of its mode', () => {
    const control = startTheme('addon:theme-sauge:light')
    expect(attributes.get('data-theme')).toBe('system-light')
    expect(properties.size).toBe(0)
    control.set('addon:theme-sauge:dark')
    expect(attributes.get('data-theme')).toBe('system-dark')
  })

  it('built-in clears addon tokens', () => {
    const control = startTheme('addon:theme-sauge:dark', SAUGE)
    control.set('captuwured-light')
    expect(attributes.get('data-theme')).toBe('captuwured-light')
    expect(properties.size).toBe(0)
    // Another add-on: only its own tokens.
    control.set('addon:theme-nuit:dark', { tokens: { base: 'system-dark', tokens: { '--tx': '#FFFFFF' } } })
    control.set('addon:theme-sauge:dark', { tokens: SAUGE })
    expect(Object.fromEntries(properties)).toEqual(SAUGE.tokens)
  })

  it('remembered addon theme restores tokens', () => {
    const control = startTheme('auto')
    control.set('addon:theme-sauge:dark', { remember: true, tokens: SAUGE })
    expect(kept.get(THEME_STORAGE_KEY)).toBe('addon:theme-sauge:dark')
    expect(rememberedTheme()).toBe('addon:theme-sauge:dark')
    expect(rememberedTokens()).toEqual(SAUGE)
    startTheme(rememberedTheme(), rememberedTokens() ?? undefined)
    expect(attributes.get('data-theme')).toBe('system-dark')
    expect(properties.get('--acc')).toBe('#7FC8A0')
    // A built-in theme saved: the tokens are dropped.
    control.set('system-dark', { remember: true })
    expect(kept.has(THEME_TOKENS_KEY)).toBe(false)
    expect(rememberedTokens()).toBeNull()
  })

  it('an add-on theme kept without readable tokens is read as auto', () => {
    kept.set(THEME_STORAGE_KEY, 'addon:theme-sauge:dark')
    expect(rememberedTheme()).toBe('auto')
    kept.set(THEME_TOKENS_KEY, '{not json')
    expect(rememberedTheme()).toBe('auto')
    kept.set(THEME_TOKENS_KEY, JSON.stringify({ base: 'pink', tokens: {} }))
    expect(rememberedTheme()).toBe('auto')
    kept.set(THEME_STORAGE_KEY, 'addon:../x:dark')
    kept.set(THEME_TOKENS_KEY, JSON.stringify(SAUGE))
    expect(rememberedTheme()).toBe('auto')
  })

  it('reads the colours of an add-on theme before showing it', async () => {
    const shown: [string, ThemeTokensView | undefined][] = []
    const control = {
      set: (setting: string, options?: { tokens?: ThemeTokensView }) => shown.push([setting, options?.tokens]),
    }
    let answer: (tokens: ThemeTokensView) => void = () => {}
    const asked: [string, boolean][] = []
    const theme = withAddonTokens(control, (id, dark) => {
      asked.push([id, dark])
      return new Promise((resolve) => (answer = resolve))
    })
    theme.set('captuwured-dark')
    expect(shown).toEqual([['captuwured-dark', undefined]])
    theme.set('addon:theme-sauge:dark')
    expect(asked).toEqual([['theme-sauge', true]])
    const late = answer
    // Changed again before the answer: the late answer is dropped.
    theme.set('system-light')
    late(SAUGE)
    await Promise.resolve()
    expect(shown.at(-1)).toEqual(['system-light', undefined])
    theme.set('addon:theme-sauge:dark')
    answer(SAUGE)
    await new Promise((resolve) => setTimeout(resolve))
    expect(shown.at(-1)).toEqual(['addon:theme-sauge:dark', SAUGE])
  })

  it('reads the colours again when the add-ons change (a theme in use updated)', async () => {
    const shown: [string, ThemeTokensView | undefined, boolean | undefined][] = []
    const control = {
      set: (setting: string, options?: { remember?: boolean; tokens?: ThemeTokensView }) =>
        shown.push([setting, options?.tokens, options?.remember]),
    }
    const NEW = { ...SAUGE, tokens: { ...SAUGE.tokens, '--acc': '#55AA77' } }
    let tokens = SAUGE
    const theme = withAddonTokens(control, async () => tokens)
    // Nothing set yet: nothing to read again.
    theme.refresh()
    expect(shown).toEqual([])
    theme.set('addon:theme-sauge:dark', { remember: true })
    await new Promise((resolve) => setTimeout(resolve))
    tokens = NEW
    theme.refresh()
    await new Promise((resolve) => setTimeout(resolve))
    expect(shown.at(-1)).toEqual(['addon:theme-sauge:dark', NEW, true])
  })

  it('an add-on theme whose colours cannot be read shows without them', async () => {
    const shown: [string, ThemeTokensView | undefined][] = []
    const theme = withAddonTokens(
      { set: (setting: string, options?: { tokens?: ThemeTokensView }) => shown.push([setting, options?.tokens]) },
      () => Promise.reject(new Error('gone')),
    )
    theme.set('addon:theme-sauge:light')
    await new Promise((resolve) => setTimeout(resolve))
    expect(shown).toEqual([['addon:theme-sauge:light', undefined]])
  })
})
describe('theme-boot.js', () => {
  const boot = readFileSync(new URL('../../public/theme-boot.js', import.meta.url), 'utf8')

  /// The theme the boot script shows before the first paint.
  function bootTheme(kept: string | null, dark: boolean, storageFails = false): string | undefined {
    let shown: string | undefined
    const storage = {
      getItem: () => {
        if (storageFails) throw new Error('refused')
        return kept
      },
    }
    const html = { setAttribute: (_: string, value: string) => (shown = value) }
    new Function('localStorage', 'matchMedia', 'document', boot)(storage, () => ({ matches: dark }), {
      documentElement: html,
    })
    return shown
  }

  it('shows the kept setting as theme.ts reads it', () => {
    for (const kept of THEMES) {
      for (const dark of [false, true]) expect(bootTheme(kept, dark)).toBe(resolveTheme(kept as never, dark))
    }
  })

  it('shows the theme of a first launch with nothing kept, auto, or an unknown value', () => {
    for (const kept of [null, 'auto', 'pink']) {
      expect(bootTheme(kept, true)).toBe('captuwured-dark')
      expect(bootTheme(kept, false)).toBe('captuwured-light')
    }
    expect(bootTheme('system-dark', true, true)).toBe('captuwured-dark')
  })

  it('shows a kept add-on theme with its colours', () => {
    const properties = new Map<string, string>()
    let shown: string | undefined
    const values: Record<string, string> = {
      [THEME_STORAGE_KEY]: 'addon:theme-sauge:dark',
      [THEME_TOKENS_KEY]: JSON.stringify({ base: 'system-dark', tokens: { '--acc': '#7FC8A0' } }),
    }
    const html = {
      setAttribute: (_: string, value: string) => (shown = value),
      style: { setProperty: (name: string, value: string) => properties.set(name, value) },
    }
    new Function('localStorage', 'matchMedia', 'document', boot)(
      { getItem: (key: string) => values[key] ?? null },
      () => ({ matches: false }),
      { documentElement: html },
    )
    expect(shown).toBe('system-dark')
    expect(properties.get('--acc')).toBe('#7FC8A0')
    // Without readable colours: the theme of a first launch.
    expect(bootTheme('addon:theme-sauge:dark', true)).toBe('captuwured-dark')
  })

  it('reads the key theme.ts writes', () => {
    expect(boot).toContain(`'${THEME_STORAGE_KEY}'`)
    expect(boot).toContain(`'${THEME_TOKENS_KEY}'`)
  })
})

/// `--name` → value, for each `:root[data-theme="…"]` block of `theme.css`.
function tokenBlocks(css: string): Map<string, Map<string, string>> {
  const blocks = new Map<string, Map<string, string>>()
  for (const [, theme, body] of css.matchAll(/:root\[data-theme="([\w-]+)"\]\s*\{([^}]*)\}/g)) {
    const tokens = new Map<string, string>()
    for (const [, name, value] of body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) tokens.set(name, value.trim())
    blocks.set(theme, tokens)
  }
  return blocks
}

/// The contrast ratio of WCAG between two `#RRGGBB` colours.
function contrast(a: string, b: string): number {
  const luminance = (hex: string) => {
    const [r, g, bl] = [1, 3, 5].map((i) => {
      const v = parseInt(hex.slice(i, i + 2), 16) / 255
      return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
    })
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl
  }
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

const THEMES = ['captuwured-dark', 'captuwured-light', 'system-dark', 'system-light']

describe('theme.css', () => {
  const blocks = tokenBlocks(themeCss)

  it('has a block for each of the four themes', () => {
    expect([...blocks.keys()].sort()).toEqual(THEMES)
  })

  it('defines the same tokens in every theme', () => {
    const reference = [...blocks.get('system-light')!.keys()].sort()
    expect(reference.length).toBeGreaterThan(0)
    for (const theme of THEMES) expect([theme, [...blocks.get(theme)!.keys()].sort()]).toEqual([theme, reference])
  })

  it('has the tokens of the Windows 11 style, with its values, in the Système themes', () => {
    const light = blocks.get('system-light')!
    const dark = blocks.get('system-dark')!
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
      ['--logo-arc', '#1B1B1B', '#FFFFFF'],
      ['--logo-acc', '#1B1B1B', '#FFFFFF'],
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

  it('draws the logo of the Captuwured themes in their palettes', () => {
    // Rose poudre and Rose poudre nuit: main, support, accent.
    const logo = (theme: string) => ['--logo', '--logo-arc', '--logo-acc'].map((t) => blocks.get(theme)!.get(t))
    expect(logo('captuwured-light')).toEqual(['#40262A', '#EBC9CB', '#D9667A'])
    expect(logo('captuwured-dark')).toEqual(['#FBF1F1', '#6B4A4F', '#E8818F'])
  })

  it('keeps the text and the accent readable in every theme', () => {
    for (const theme of THEMES) {
      const t = blocks.get(theme)!
      for (const surface of ['--mica', '--card']) {
        for (const ink of ['--tx', '--mut', '--acc']) {
          const ratio = contrast(t.get(ink)!, t.get(surface)!)
          expect([theme, ink, surface, ratio >= 4.5]).toEqual([theme, ink, surface, true])
        }
      }
      expect([theme, contrast(t.get('--on-acc')!, t.get('--acc')!) >= 4.5]).toEqual([theme, true])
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
