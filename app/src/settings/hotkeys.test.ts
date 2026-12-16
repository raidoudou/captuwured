// The shortcuts: one row per enlarged screenshot factor, in the settings
// and in the state banner (rendered as the server would).

import { render } from 'svelte/server'
import { afterEach, describe, expect, it } from 'vitest'

import configFixture from '../lib/fixtures/config.json'
import StatusBanner from '../lib/StatusBanner.svelte'
import { speak } from '../lib/testLanguage'
import type { Config, EngineStatus, HotkeyConfig } from '../lib/types'
import Hotkeys from './Hotkeys.svelte'

afterEach(() => speak('en'))

const text = (html: string) =>
  html
    .replace(/<!--[^]*?-->/g, '')
    .replace(/<[^>]+>/g, ' ')
    .replace(/\s+/g, ' ')

const hotkeys = (): HotkeyConfig => ({ ...(configFixture as unknown as Config).hotkeys })

describe('Settings › Shortcuts', () => {
  it('shows a row per enlarged screenshot factor, under the screenshot', () => {
    const page = text(render(Hotkeys, { props: { hotkeys: hotkeys() } }).body)
    const titles = [
      'Save a clip',
      'Screenshot',
      'Enlarged screenshot ×2',
      'Enlarged screenshot ×3',
      'Enlarged screenshot ×4',
      'Turn the buffer on or off',
    ]
    const at = titles.map((title) => page.indexOf(title))
    expect(at.every((i) => i >= 0)).toBe(true)
    expect([...at].sort((a, b) => a - b)).toEqual(at)
    expect(page).not.toContain('hotsampling')
  })

  it('says « None » for one left empty, and speaks French', () => {
    const page = text(render(Hotkeys, { props: { hotkeys: { ...hotkeys(), hotsample_x4: '' } } }).body)
    expect(page).toMatch(/Enlarged screenshot ×4 None/)
    speak('fr')
    const french = text(render(Hotkeys, { props: { hotkeys: hotkeys() } }).body)
    for (const factor of [2, 3, 4]) expect(french).toContain(`Capture agrandie ×${factor}`)
  })
})

describe('the state banner', () => {
  const status: EngineStatus = {
    running: true,
    error: null,
    game: null,
    game_exe: null,
    buffer: null,
    pending_settings: false,
  }

  it('lists each enlarged screenshot hotkey set, labelled with its factor', () => {
    const banner = text(render(StatusBanner, { props: { status, hotkeys: { ...hotkeys(), hotsample_x3: '' } } }).body)
    expect(banner).toMatch(/F2 ×2/)
    expect(banner).toMatch(/F5 ×4/)
    expect(banner).not.toContain('×3')
  })
})
