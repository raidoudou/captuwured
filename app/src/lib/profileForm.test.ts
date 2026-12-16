import { afterEach, describe, expect, it } from 'vitest'

import profilesViewFixture from './fixtures/profiles_view.json'
import settingsViewFixture from './fixtures/settings_view.json'
import {
  BUILTIN,
  FIELDS,
  SHARE_FIELDS,
  SHARE_ROWS,
  autoPublicWarning,
  customizeAll,
  displayName,
  effective,
  findProfile,
  formatValue,
  sameOverrides,
  setInherited,
  setValue,
  splitWarning,
  withShareDefault,
} from './profileForm'
import { speak } from './testLanguage'
import type { GameProfile, ProfileOverrides, ProfilesView, SettingsView } from './types'

afterEach(() => speak('en'))

/// `Config::default().profile`, as `settings_get` sends it (contract fixture).
const defaults = () => structuredClone((settingsViewFixture as SettingsView).config!.profile)

describe('effective', () => {
  it('takes `[profile]` when the game leaves the key out', () => {
    expect(effective('fps', { fps: 120 }, {})).toEqual({ value: 120, from: 'default' })
  })

  it('takes the value of the game first', () => {
    expect(effective('fps', { fps: 120 }, { fps: 30 })).toEqual({ value: 30, from: 'game' })
  })

  it('falls back to the built-in value, shown as the default', () => {
    expect(effective('fps', {}, {})).toEqual({ value: 60, from: 'default' })
  })

  it('keeps a value the game sets to false or auto', () => {
    expect(effective('mic', { mic: true }, { mic: false })).toEqual({ value: false, from: 'game' })
    expect(effective('bitrate_mbps', { bitrate_mbps: 80 }, { bitrate_mbps: 'auto' })).toEqual({
      value: 'auto',
      from: 'game',
    })
  })
})

describe('the six share keys', () => {
  const values: ProfileOverrides = {
    upload_auto: true,
    upload_screenshots: true,
    share_destination: 'discord',
    upload_when: 'after_game',
    fireshare_public: true,
    share_strip_voice: true,
  }

  it('are shown in the « Partage » group, in the order of the mockup', () => {
    expect(SHARE_ROWS.map((r) => r.field)).toEqual([
      'upload_auto',
      'upload_screenshots',
      'share_destination',
      'upload_when',
      'fireshare_public',
      'share_strip_voice',
    ])
    expect([...SHARE_ROWS.map((r) => r.field)].sort()).toEqual([...SHARE_FIELDS].sort())
  })

  it('are inherited from `[profile]`, else from the built-in values', () => {
    for (const field of SHARE_FIELDS) {
      expect(effective(field, values, {})).toEqual({ value: values[field], from: 'default' })
      if (field !== 'share_destination') {
        expect(effective(field, {}, {})).toEqual({ value: BUILTIN[field], from: 'default' })
      }
    }
  })

  it('are set for the game first, false included', () => {
    const game: ProfileOverrides = {
      upload_auto: false,
      upload_screenshots: false,
      share_destination: 'sxcu:catbox.moe',
      upload_when: 'now',
      fireshare_public: false,
      share_strip_voice: false,
    }
    for (const field of SHARE_FIELDS) expect(effective(field, values, game)).toEqual({ value: game[field], from: 'game' })
  })

  it('inherit the destination of `[share]` when `[profile]` sets none', () => {
    const base = withShareDefault({}, 'sxcu:catbox.moe')
    expect(effective('share_destination', base, {})).toEqual({ value: 'sxcu:catbox.moe', from: 'default' })
    expect(effective('share_destination', withShareDefault({ share_destination: 'discord' }, 'fireshare'), {}).value).toBe(
      'discord',
    )
  })

  it('are written in English', () => {
    expect(formatValue('upload_auto', true)).toBe('Yes')
    expect(formatValue('share_destination', 'fireshare')).toBe('Fireshare')
    expect(formatValue('share_destination', 'discord')).toBe('Copy for Discord')
    expect(formatValue('share_destination', 'sxcu:Zipline')).toBe('Zipline')
    expect(formatValue('upload_when', 'limited')).toBe('Limited speed')
    expect(formatValue('upload_when', 'after_game')).toBe('After the game')
    expect(formatValue('upload_when', 'now')).toBe('Right away')
    expect(formatValue('fireshare_public', true)).toBe('Public')
    expect(formatValue('fireshare_public', false)).toBe('Private')
    expect(formatValue('share_strip_voice', false)).toBe('No')
  })

  it('are written in French when the app is', () => {
    speak('fr')
    expect(formatValue('upload_auto', true)).toBe('Oui')
    expect(formatValue('upload_when', 'limited')).toBe('Débit limité')
    expect(formatValue('upload_when', 'after_game')).toBe('Après la partie')
    expect(formatValue('upload_when', 'now')).toBe('Tout de suite')
    expect(formatValue('fireshare_public', true)).toBe('Publique')
    expect(formatValue('fireshare_public', false)).toBe('Privée')
    expect(formatValue('share_strip_voice', false)).toBe('Non')
  })
})

describe('autoPublicWarning', () => {
  const base = withShareDefault({}, 'fireshare')

  it('names the ShareX host the game would send to on its own', () => {
    expect(autoPublicWarning(base, { upload_auto: true, share_destination: 'sxcu:catbox.moe' }, [])).toBe('catbox.moe')
    expect(autoPublicWarning(base, { upload_screenshots: true, share_destination: 'sxcu:catbox.moe' }, [])).toBe(
      'catbox.moe',
    )
    // Inherited: the destination of the default profile.
    expect(autoPublicWarning(withShareDefault({}, 'sxcu:Zipline'), { upload_auto: true }, [])).toBe('Zipline')
  })

  it('says nothing without an automatic upload, once accepted, or for Fireshare', () => {
    expect(autoPublicWarning(base, { share_destination: 'sxcu:catbox.moe' }, [])).toBeNull()
    expect(autoPublicWarning(base, { upload_auto: true, share_destination: 'sxcu:catbox.moe' }, ['catbox.moe'])).toBeNull()
    expect(autoPublicWarning(base, { upload_auto: true }, [])).toBeNull()
  })
})

describe('BUILTIN', () => {
  it('is `Profile::builtin()`: the `[profile]` of `Config::default()`, plus the share keys', () => {
    const {
      upload_auto,
      upload_screenshots,
      share_destination,
      upload_when,
      fireshare_public,
      share_strip_voice,
      ...rest
    } = BUILTIN
    expect(rest).toEqual(defaults())
    // Not in `Config::default()` (Plan 6): the values of `Profile::builtin()`.
    expect([upload_auto, upload_screenshots, fireshare_public, share_strip_voice]).toEqual([false, false, false, false])
    expect(share_destination).toBeUndefined()
    expect(upload_when).toBe('limited')
  })

  it('has every key of `ProfileOverrides`', () => {
    expect(Object.keys(BUILTIN).sort()).toEqual([...FIELDS.map((f) => f.field), ...SHARE_FIELDS].sort())
  })
})

describe('the hotsampling factor', () => {
  it('is a line of its own, without the old switch', () => {
    expect(FIELDS.map((f) => f.field)).not.toContain('hotsampling')
    expect(BUILTIN).not.toHaveProperty('hotsampling')
    const factor = FIELDS.find((f) => f.field === 'hotsampling_factor')
    expect(factor).toEqual({
      field: 'hotsampling_factor',
      label: 'Enlarged capture factor',
      description: 'Used by the enlarged capture key. ×3 and ×4 can crash some games.',
    })
    expect(effective('hotsampling_factor', defaults(), {})).toEqual({ value: 2, from: 'default' })
  })

  it('follows « Tout personnaliser » and « Tout rétablir »', () => {
    const base = defaults()
    const fields = [...FIELDS.map((f) => f.field), ...SHARE_FIELDS]
    const every = customizeAll(base, {}, fields)
    expect(every.hotsampling_factor).toBe(2)
    expect(every).not.toHaveProperty('hotsampling')
    const changed: ProfileOverrides = { ...every, hotsampling_factor: 4 }
    const reset = fields.reduce((o, field) => setInherited(o, field), changed)
    expect(reset).toEqual({})
  })
})

describe('setInherited / setValue', () => {
  it('setInherited takes the key out', () => {
    const game: ProfileOverrides = { fps: 120, codec: 'h264' }
    const next = setInherited(game, 'fps')
    expect(next).toEqual({ codec: 'h264' })
    expect('fps' in next).toBe(false)
    // The object given is left as it was.
    expect(game).toEqual({ fps: 120, codec: 'h264' })
  })

  it('setValue then setInherited give back the object of the start', () => {
    const start: ProfileOverrides = { codec: 'h264' }
    const set = setValue(start, 'fps', 30)
    expect(set).toEqual({ codec: 'h264', fps: 30 })
    expect(start).toEqual({ codec: 'h264' })
    expect(setInherited(set, 'fps')).toEqual(start)
  })

  it('setValue copies a list (the form may change it after)', () => {
    const tracks: ProfileOverrides['tracks'] = ['mix', 'game']
    const set = setValue({}, 'tracks', tracks)
    tracks.push('mic')
    expect(set.tracks).toEqual(['mix', 'game'])
  })
})

describe('sameOverrides', () => {
  it('ignores the order of the keys', () => {
    expect(sameOverrides({ fps: 30, codec: 'h264' }, { codec: 'h264', fps: 30 })).toBe(true)
  })

  it('sees a value, a key or a track changed', () => {
    expect(sameOverrides({ fps: 30 }, { fps: 60 })).toBe(false)
    expect(sameOverrides({ fps: 30 }, {})).toBe(false)
    expect(sameOverrides({ tracks: ['mix'] }, { tracks: ['mix', 'game'] })).toBe(false)
  })
})

describe('formatValue', () => {
  it('writes each value in English', () => {
    expect(formatValue('auto_buffer', true)).toBe('Yes')
    expect(formatValue('buffer_seconds', 180)).toBe('3 min')
    expect(formatValue('resolution', 'native')).toBe('Native')
    expect(formatValue('resolution', '1440p')).toBe('1440p')
    expect(formatValue('fps', 60)).toBe('60 fps')
    expect(formatValue('bitrate_mbps', 'auto')).toBe('Auto')
    expect(formatValue('bitrate_mbps', 70)).toBe('70 Mbit/s')
    expect(formatValue('codec', 'hevc')).toBe('HEVC')
    expect(formatValue('codec', 'av1')).toBe('AV1')
    expect(formatValue('tracks', ['mix', 'game', 'voice', 'mic', 'gvm'])).toBe('5 tracks')
    expect(formatValue('tracks', ['mic'])).toBe('Mic')
    expect(formatValue('tracks', [])).toBe('No tracks')
    expect(formatValue('mic', false)).toBe('No')
    expect(formatValue('hotsampling_factor', 3)).toBe('×3')
  })

  it('writes each value in French when the app is', () => {
    speak('fr')
    expect(formatValue('auto_buffer', true)).toBe('Oui')
    expect(formatValue('fps', 60)).toBe('60 i/s')
    expect(formatValue('bitrate_mbps', 70)).toBe('70 Mbit/s')
    expect(formatValue('tracks', ['mix', 'game', 'voice', 'mic', 'gvm'])).toBe('5 pistes')
    expect(formatValue('tracks', ['mic'])).toBe('Micro')
    expect(formatValue('tracks', [])).toBe('Aucune piste')
    expect(formatValue('mic', false)).toBe('Non')
  })

  it('labels the lines of the editor in the language in use', () => {
    const fps = FIELDS.find((f) => f.field === 'fps')!
    expect(fps.label).toBe('Frames per second')
    speak('fr')
    expect(fps.label).toBe('Images par seconde')
    expect(SHARE_ROWS[0].description).toBe('Le lien arrive dans le presse-papier sans autre geste.')
  })
})

describe('customizeAll', () => {
  it('sets every field inherited to the value it had, keeps those already set', () => {
    const base = defaults()
    const game = customizeAll(base, { fps: 120 }, ['fps', 'codec', 'buffer_seconds'])
    expect(game).toEqual({ fps: 120, codec: base.codec, buffer_seconds: base.buffer_seconds })
    for (const field of ['fps', 'codec', 'buffer_seconds'] as const) {
      expect(effective(field, base, game).value).toEqual(effective(field, base, { fps: 120 }).value)
    }
  })

  it('copies a list, never shares it with the default', () => {
    const base = defaults()
    const game = customizeAll(base, {}, ['tracks'])
    expect(game.tracks).toEqual(effective('tracks', base, {}).value)
    expect(game.tracks).not.toBe(base.tracks)
  })
})
describe('splitWarning', () => {
  it('finds the file and the reason of a profile ignored', () => {
    const [warning] = (profilesViewFixture as ProfilesView).warnings
    expect(splitWarning(warning)).toEqual({
      file: 'C:\\Users\\Exemple\\AppData\\Roaming\\Captuwured\\profiles\\broken.toml',
      name: 'broken.toml',
      reason: 'line 2, column 1: unknown field `fsp`; this profile is ignored',
    })
  })

  it('gives the whole text when it names no profile file', () => {
    const text = 'C:\\Users\\Exemple\\AppData\\Roaming\\Captuwured\\profiles: Access is denied. (os error 5)'
    expect(splitWarning(text)).toEqual({ file: null, name: null, reason: text })
  })
})

describe('names', () => {
  const profile = (exe: string, name: string | null): GameProfile => ({ exe, name, overrides: {}, file: '' })

  it('show the name, else the executable without `.exe`', () => {
    expect(displayName(profile('StarCitizen.exe', 'Star Citizen'))).toBe('Star Citizen')
    expect(displayName(profile('helldivers2.exe', null))).toBe('helldivers2')
  })

  it('find a profile whatever the case of its executable', () => {
    const list = [profile('StarCitizen.exe', null)]
    expect(findProfile(list, 'starcitizen.EXE')).toBe(list[0])
    expect(findProfile(list, 'Other.exe')).toBeUndefined()
    expect(findProfile(list, null)).toBeUndefined()
  })
})
