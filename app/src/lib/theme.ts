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

/// Applies `initial` now (call it before mounting the page). Only `auto`
/// follows the light / dark mode of Windows (WebView2 gives it as
/// `prefers-color-scheme`); a chosen theme stays. `set` on `config-changed`.
export function startTheme(initial: ThemeSetting): { set(setting: ThemeSetting): void; stop(): void } {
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
    set(next: ThemeSetting) {
      setting = next
      apply()
      setTitleBar(next)
    },
    stop() {
      system.removeEventListener('change', onSystemChange)
    },
  }
}
