// The theme of a page: `data-theme` on `<html>` picks the tokens of
// `theme.css`, and the native title bar of the window follows. A theme
// add-on (`addon:<id>:light|dark`) is a built-in block (its `base`) with
// its own colours set on `<html>` over it.

import { getCurrentWindow } from '@tauri-apps/api/window'

import { isTauri } from './api'
import type { Theme, ThemeTokensView } from './types'

/// The setting `[ui] theme` of `config.toml`.
export type ThemeSetting = Theme

/// A theme shown: a block of `theme.css`, or a theme add-on.
export type ShownTheme = Exclude<Theme, 'auto'>

/// The theme a first launch chooses (the Rust side writes it to
/// `config.toml`): Captuwured, light or dark as the Windows apps.
export function firstLaunchTheme(systemDark: boolean): ShownTheme {
  return systemDark ? 'captuwured-dark' : 'captuwured-light'
}

/// The theme shown: the chosen one; for `auto` (not chosen yet, its
/// writing failed) the one of a first launch.
export function resolveTheme(setting: ThemeSetting, systemDark: boolean): ShownTheme {
  return setting === 'auto' ? firstLaunchTheme(systemDark) : setting
}

/// Whether a theme shown is dark: the title bar of Windows follows it.
export function isDark(theme: ShownTheme): boolean {
  return theme.endsWith('-dark') || theme.endsWith(':dark')
}

/// `addon:<id>:light|dark` read: its id and mode; `null` for any other.
/// The id as the core allows it (`clipper_addons::id_ok`).
export function addonTheme(setting: string): { id: string; dark: boolean } | null {
  const found = /^addon:([a-z0-9][a-z0-9-]{1,46}[a-z0-9]):(light|dark)$/.exec(setting)
  return found ? { id: found[1], dark: found[2] === 'dark' } : null
}

/// The title bar: `null` lets it follow Windows (`auto` does).
function setTitleBar(setting: ThemeSetting): void {
  if (!isTauri()) return
  getCurrentWindow()
    .setTheme(setting === 'auto' ? null : isDark(setting) ? 'dark' : 'light')
    .catch((e) => console.warn('title bar theme not set:', e))
}

/// Where the last theme setting is kept for the next start: `theme-boot.js`
/// reads it before the first paint (the `config.toml` answer comes later).
/// Kept in step with `theme-boot.js`.
export const THEME_STORAGE_KEY = 'captuwured.theme'
/// The colours of the theme add-on kept (JSON `ThemeTokensView`): the next
/// start shows it before the core is asked.
export const THEME_TOKENS_KEY = 'captuwured.theme.tokens'

const SETTINGS: readonly ThemeSetting[] = ['auto', 'system-light', 'system-dark', 'captuwured-light', 'captuwured-dark']
const BASES: readonly string[] = ['system-light', 'system-dark']

/// The colours kept for the next start; `null` when none or unreadable.
export function rememberedTokens(
  storage: Pick<Storage, 'getItem'> | undefined = globalThis.localStorage,
): ThemeTokensView | null {
  try {
    const value = JSON.parse(storage?.getItem(THEME_TOKENS_KEY) ?? 'null') as ThemeTokensView | null
    const ok =
      !!value &&
      BASES.includes(value.base) &&
      typeof value.tokens === 'object' &&
      value.tokens !== null &&
      Object.entries(value.tokens).every(([k, v]) => k.startsWith('--') && typeof v === 'string')
    return ok ? value : null
  } catch {
    return null
  }
}

/// The setting kept by the last start; `auto` when none or unreadable (an
/// add-on theme without its colours too).
export function rememberedTheme(storage: Pick<Storage, 'getItem'> | undefined = globalThis.localStorage): ThemeSetting {
  try {
    const value = storage?.getItem(THEME_STORAGE_KEY) ?? null
    if (value && addonTheme(value)) return rememberedTokens(storage) ? (value as ThemeSetting) : 'auto'
    return SETTINGS.find((s) => s === value) ?? 'auto'
  } catch {
    return 'auto'
  }
}

function rememberTheme(
  setting: ThemeSetting,
  tokens: ThemeTokensView | null,
  storage: Pick<Storage, 'setItem' | 'removeItem'> | undefined = globalThis.localStorage,
) {
  try {
    storage?.setItem(THEME_STORAGE_KEY, setting)
    if (addonTheme(setting) && tokens) storage?.setItem(THEME_TOKENS_KEY, JSON.stringify(tokens))
    else storage?.removeItem(THEME_TOKENS_KEY)
  } catch {
    // Storage refused: the next start may show one frame of another theme.
  }
}

/// Applies `initial` now (call it before mounting the page), with the
/// colours `tokens` when it is an add-on theme. Only `auto` follows the
/// light / dark mode of Windows (WebView2 gives it as
/// `prefers-color-scheme`); a chosen theme stays. `set` on `config-changed`
/// with `remember` (the saved setting, kept for the next start:
/// `rememberedTheme`); without it (a theme tried in Settings), only shown.
/// An add-on theme without its colours shows the Système theme of its mode.
export function startTheme(
  initial: ThemeSetting,
  initialTokens?: ThemeTokensView,
): {
  set(setting: ThemeSetting, options?: { remember?: boolean; tokens?: ThemeTokensView }): void
  stop(): void
} {
  const system = matchMedia('(prefers-color-scheme: dark)')
  const root = document.documentElement
  let setting = initial
  let tokens: ThemeTokensView | null = initialTokens ?? null
  /// The colours set on `<html>` now, removed before others are.
  let applied: string[] = []
  const apply = () => {
    for (const name of applied) root.style.removeProperty(name)
    applied = []
    const addon = addonTheme(setting)
    if (!addon) {
      root.setAttribute('data-theme', resolveTheme(setting, system.matches))
      return
    }
    root.setAttribute('data-theme', tokens?.base ?? (addon.dark ? 'system-dark' : 'system-light'))
    for (const [name, value] of Object.entries(tokens?.tokens ?? {})) {
      root.style.setProperty(name, value)
      applied.push(name)
    }
  }
  const onSystemChange = () => {
    if (setting === 'auto') apply()
  }
  system.addEventListener('change', onSystemChange)
  apply()
  setTitleBar(setting)
  return {
    set(next, options) {
      setting = next
      tokens = addonTheme(next) ? (options?.tokens ?? null) : null
      apply()
      setTitleBar(next)
      if (options?.remember) rememberTheme(next, tokens)
    },
    stop() {
      system.removeEventListener('change', onSystemChange)
    },
  }
}

/// A theme that reads the colours of an add-on theme (`read`: the core's
/// `addon_theme_tokens`) before showing it; the answer for a setting
/// replaced meanwhile is dropped. Colours that cannot be read: the theme
/// shows without them.
export function withAddonTokens(
  control: { set(setting: ThemeSetting, options?: { remember?: boolean; tokens?: ThemeTokensView }): void },
  read: (id: string, dark: boolean) => Promise<ThemeTokensView>,
): { set(setting: ThemeSetting, options?: { remember?: boolean }): void; refresh(): void } {
  let asked = 0
  /// The last setting asked, to read again on `refresh`.
  let last: { setting: ThemeSetting; options?: { remember?: boolean } } | null = null
  return {
    /// The add-ons changed (a theme in use updated): its colours read again.
    refresh() {
      if (last && addonTheme(last.setting)) this.set(last.setting, last.options)
    },
    set(setting, options) {
      last = { setting, options }
      const call = ++asked
      const addon = addonTheme(setting)
      if (!addon) {
        control.set(setting, options)
        return
      }
      read(addon.id, addon.dark)
        .then((tokens) => call === asked && control.set(setting, { ...options, tokens }))
        .catch((e: unknown) => {
          console.warn('theme colours not read:', e)
          if (call === asked) control.set(setting, options)
        })
    },
  }
}
