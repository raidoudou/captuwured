// The theme of a page: `data-theme` on `<html>` picks the tokens of
// `theme.css`, and the native title bar of the window follows.

import { getCurrentWindow } from '@tauri-apps/api/window'

import { isTauri } from './api'
import type { Theme } from './types'

/// The setting `[ui] theme` of `config.toml`.
export type ThemeSetting = Theme

/// A theme shown: a block of `theme.css`.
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
  return theme.endsWith('-dark')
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

const SETTINGS: readonly ThemeSetting[] = ['auto', 'system-light', 'system-dark', 'captuwured-light', 'captuwured-dark']

/// The setting kept by the last start; `auto` when none or unreadable.
export function rememberedTheme(storage: Pick<Storage, 'getItem'> | undefined = globalThis.localStorage): ThemeSetting {
  try {
    const value = storage?.getItem(THEME_STORAGE_KEY)
    return SETTINGS.find((s) => s === value) ?? 'auto'
  } catch {
    return 'auto'
  }
}

function rememberTheme(setting: ThemeSetting, storage: Pick<Storage, 'setItem'> | undefined = globalThis.localStorage) {
  try {
    storage?.setItem(THEME_STORAGE_KEY, setting)
  } catch {
    // Storage refused: the next start may show one frame of another theme.
  }
}

/// Applies `initial` now (call it before mounting the page). Only `auto`
/// follows the light / dark mode of Windows (WebView2 gives it as
/// `prefers-color-scheme`); a chosen theme stays. `set` on `config-changed`
/// with `remember` (the saved setting, kept for the next start:
/// `rememberedTheme`); without it (a theme tried in Settings), only shown.
export function startTheme(initial: ThemeSetting): {
  set(setting: ThemeSetting, options?: { remember?: boolean }): void
  stop(): void
} {
  const system = matchMedia('(prefers-color-scheme: dark)')
  let setting = initial
  const apply = () => document.documentElement.setAttribute('data-theme', resolveTheme(setting, system.matches))
  const onSystemChange = () => {
    if (setting === 'auto') apply()
  }
  system.addEventListener('change', onSystemChange)
  apply()
  setTitleBar(setting)
  return {
    set(next: ThemeSetting, options?: { remember?: boolean }) {
      setting = next
      apply()
      setTitleBar(next)
      if (options?.remember) rememberTheme(next)
    },
    stop() {
      system.removeEventListener('change', onSystemChange)
    },
  }
}
