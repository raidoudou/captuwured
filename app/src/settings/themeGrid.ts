// The grid of themes of Settings › Appearance: one tile per family (a
// built-in theme or a theme add-on) with its light and dark modes side by
// side, as the colours of `theme.css` or of the add-on draw them.

import { t } from '../lib/i18n.svelte'
import { addonTheme } from '../lib/theme'
import type { Theme, ThemeChoice } from '../lib/types'

export type Mode = 'light' | 'dark'

/// The colours of one mode (`--name` → value), as a tile draws them.
export type Tokens = Record<string, string>

/// A tile of the grid.
export type Family = {
  /// `system`, `captuwured`, or the id of the add-on.
  key: string
  name: string
  addon: boolean
  modes: { light: Tokens | null; dark: Tokens | null }
  /// The only mode it has, `null` when it has both.
  only: Mode | null
}

/// `--name` → value, for each `:root[data-theme="…"]` block of `css`.
export function tokenBlocks(css: string): Map<string, Tokens> {
  const blocks = new Map<string, Tokens>()
  for (const [, theme, body] of css.matchAll(/:root\[data-theme="([\w-]+)"\]\s*\{([^}]*)\}/g)) {
    const tokens: Tokens = {}
    for (const [, name, value] of body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) tokens[name] = value.trim()
    blocks.set(theme, tokens)
  }
  return blocks
}

/// The tiles: Système and Captuwured (from `css`, the text of `theme.css`),
/// then the theme add-ons installed, as `addons_themes` gives them. An
/// add-on's mode is its colours over its base.
export function families(css: string, addons: readonly ThemeChoice[]): Family[] {
  const blocks = tokenBlocks(css)
  const builtin = (key: string, name: string): Family => ({
    key,
    name,
    addon: false,
    modes: { light: blocks.get(`${key}-light`) ?? null, dark: blocks.get(`${key}-dark`) ?? null },
    only: null,
  })
  const mode = (view: ThemeChoice['modes']['light']): Tokens | null =>
    view ? { ...(blocks.get(view.base) ?? {}), ...view.tokens } : null
  return [
    builtin('system', t('settings.appearance.system')),
    builtin('captuwured', t('settings.appearance.captuwured')),
    ...addons.map((choice): Family => {
      const light = mode(choice.modes.light)
      const dark = mode(choice.modes.dark)
      return {
        key: choice.id,
        name: choice.name,
        addon: true,
        modes: { light, dark },
        only: light && !dark ? 'light' : dark && !light ? 'dark' : null,
      }
    }),
  ]
}

/// The setting of `family` in `mode`.
export function settingOf(family: Family, mode: Mode): Theme {
  return family.addon ? `addon:${family.key}:${mode}` : (`${family.key}-${mode}` as Theme)
}

/// « Dark only » / « Light only » for a family of one mode, else `null`.
export function modeLabel(family: Family): string | null {
  return family.only ? t(`settings.appearance.only_${family.only}`) : null
}

/// The tile of `setting` and its mode; `null` when no tile has it (`auto`,
/// an add-on removed).
export function selectedTile(list: readonly Family[], setting: Theme): { index: number; mode: Mode } | null {
  const addon = addonTheme(setting)
  const [key, mode] = addon
    ? [addon.id, addon.dark ? 'dark' : 'light']
    : [setting.replace(/-(light|dark)$/, ''), setting.endsWith('-dark') ? 'dark' : 'light']
  const index = list.findIndex((family) => family.key === key && family.addon === !!addon)
  return index < 0 ? null : { index, mode: mode as Mode }
}

/// The setting a click on `family` chooses: the mode shown now when it has
/// it (light or dark stays as it is), else its only one.
export function chooseTile(family: Family, current: Theme): Theme {
  const dark = current.endsWith('-dark') || current.endsWith(':dark')
  const wanted: Mode = dark ? 'dark' : 'light'
  return settingOf(family, family.only ?? wanted)
}

/// The tile the key moves to in a grid of `count` tiles, `columns` per
/// row: arrows (left and right go round), Home, End; `null` for another key.
export function moveTile(index: number, key: string, count: number, columns = 4): number | null {
  switch (key) {
    case 'ArrowRight':
      return (index + 1) % count
    case 'ArrowLeft':
      return (index + count - 1) % count
    case 'ArrowDown':
      return index + columns < count ? index + columns : index
    case 'ArrowUp':
      return index - columns >= 0 ? index - columns : index
    case 'Home':
      return 0
    case 'End':
      return count - 1
    default:
      return null
  }
}
