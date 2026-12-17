/// <reference types="node" />
import { readFileSync } from 'node:fs'

import { afterEach, describe, expect, it } from 'vitest'

import themesFixture from '../lib/fixtures/addons_themes.json'
import { speak } from '../lib/testLanguage'
import type { ThemeChoice } from '../lib/types'
import { chooseTile, families, modeLabel, moveTile, selectedTile, settingOf } from './themeGrid'

// Read from the disk: Vitest empties the CSS it imports, `?raw` included.
const themeCss = readFileSync(new URL('../lib/theme.css', import.meta.url), 'utf8')
const addons = themesFixture as ThemeChoice[]
const all = () => families(themeCss, addons)

afterEach(() => speak('en'))

describe('the theme grid', () => {
  it('shows Système and Captuwured, then the theme add-ons', () => {
    const list = all()
    expect(list.map((f) => [f.key, f.name, f.addon])).toEqual([
      ['system', 'System', false],
      ['captuwured', 'Captuwured', false],
      ['theme-sauge', 'Sauge', true],
      ['theme-nuit', 'Nuit', true],
    ])
    // The colours of a built-in mode come from theme.css.
    expect(list[0].modes.light?.['--acc']).toBe('#005FB8')
    expect(list[1].modes.dark?.['--acc']).toBeDefined()
  })

  it('choosing dark of a family sets addon:<id>:dark', () => {
    const [system, captuwured, sauge] = all()
    expect(settingOf(sauge, 'dark')).toBe('addon:theme-sauge:dark')
    expect(settingOf(sauge, 'light')).toBe('addon:theme-sauge:light')
    expect(settingOf(system, 'dark')).toBe('system-dark')
    expect(settingOf(captuwured, 'light')).toBe('captuwured-light')
  })

  it('one-mode family has no switch', () => {
    const nuit = all()[3]
    expect(nuit.only).toBe('dark')
    expect(modeLabel(nuit)).toBe('Dark only')
    expect(all()[2].only).toBeNull()
    expect(modeLabel(all()[2])).toBeNull()
    speak('fr')
    expect(modeLabel(nuit)).toBe('Sombre seulement')
  })

  it('knows the tile and the mode of a setting', () => {
    const list = all()
    expect(selectedTile(list, 'captuwured-dark')).toEqual({ index: 1, mode: 'dark' })
    expect(selectedTile(list, 'addon:theme-sauge:light')).toEqual({ index: 2, mode: 'light' })
    // A theme not shown (auto, an add-on removed): none.
    expect(selectedTile(list, 'auto')).toBeNull()
    expect(selectedTile(list, 'addon:theme-gone:dark')).toBeNull()
  })

  it('a tile chosen keeps the mode shown when it has it', () => {
    const [system, , sauge, nuit] = all()
    expect(chooseTile(sauge, 'captuwured-dark')).toBe('addon:theme-sauge:dark')
    expect(chooseTile(system, 'addon:theme-sauge:light')).toBe('system-light')
    // Dark only: dark, whatever is shown.
    expect(chooseTile(nuit, 'system-light')).toBe('addon:theme-nuit:dark')
    // The tile already chosen: unchanged.
    expect(chooseTile(sauge, 'addon:theme-sauge:light')).toBe('addon:theme-sauge:light')
  })

  it('arrow keys move between tiles', () => {
    // Four per row, six tiles: 0 1 2 3 / 4 5.
    expect(moveTile(0, 'ArrowRight', 6)).toBe(1)
    expect(moveTile(5, 'ArrowRight', 6)).toBe(0)
    expect(moveTile(0, 'ArrowLeft', 6)).toBe(5)
    expect(moveTile(1, 'ArrowDown', 6)).toBe(5)
    expect(moveTile(3, 'ArrowDown', 6)).toBe(3)
    expect(moveTile(5, 'ArrowUp', 6)).toBe(1)
    expect(moveTile(2, 'ArrowUp', 6)).toBe(2)
    expect(moveTile(3, 'Home', 6)).toBe(0)
    expect(moveTile(1, 'End', 6)).toBe(5)
    expect(moveTile(2, 'a', 6)).toBeNull()
  })
})
