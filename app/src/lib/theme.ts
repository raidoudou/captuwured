// The theme of a page: `data-theme` on `<html>` picks the tokens of
// `theme.css`, and the native title bar of the window follows.

import { getCurrentWindow } from '@tauri-apps/api/window'

import { isTauri } from './api'
import type { Theme } from './types'

/// The setting `[ui] theme` of `config.toml`.
export type ThemeSetting = Theme

/// The theme shown: the chosen one, or the one of Windows for `system`.
export function resolveTheme(setting: ThemeSetting, systemDark: boolean): 'light' | 'dark' {
  return setting === 'system' ? (systemDark ? 'dark' : 'light') : setting
}

/// The title bar: `null` lets it follow Windows.
function setTitleBar(setting: ThemeSetting): void {
  if (!isTauri()) return
  getCurrentWindow()
    .setTheme(setting === 'system' ? null : setting)
    .catch((e) => console.warn('title bar theme not set:', e))
}

/// Applies `initial` now (call it before mounting the page) and, while it
/// is `system`, follows the light / dark mode of Windows live (WebView2
/// gives it as `prefers-color-scheme`). `set` on `config-changed`.
export function startTheme(initial: ThemeSetting): { set(setting: ThemeSetting): void; stop(): void } {
  const system = matchMedia('(prefers-color-scheme: dark)')
  let setting = initial
  const apply = () => document.documentElement.setAttribute('data-theme', resolveTheme(setting, system.matches))
  const onSystemChange = () => {
    if (setting === 'system') apply()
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
