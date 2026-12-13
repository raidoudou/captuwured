import { describe, expect, it } from 'vitest'

import profilesViewFixture from './fixtures/profiles_view.json'
import settingsViewFixture from './fixtures/settings_view.json'
import {
  BUILTIN,
  FIELDS,
  SHARE_FIELDS,
  chips,
  displayName,
  effective,
  findProfile,
  formatValue,
  initials,
  sameOverrides,
  setInherited,
  setValue,
  splitWarning,
} from './profileForm'
import type { GameProfile, ProfileOverrides, ProfilesView, SettingsView } from './types'

/// `Config::default().profile`, as `settings_get` sends it (contract fixture).
const defaults = () => structuredClone((settingsViewFixture as SettingsView).config!.profile)

describe('effective', () => {
  it('takes `[profile]` when the game leaves the key out', () => {
    expect(effective('fps', { fps: 120 }, {})).toEqual({ value: 120, from: 'défaut' })
  })

  it('takes the value of the game first', () => {
    expect(effective('fps', { fps: 120 }, { fps: 30 })).toEqual({ value: 30, from: 'jeu' })
  })

  it('falls back to the built-in value, shown as the default', () => {
    expect(effective('fps', {}, {})).toEqual({ value: 60, from: 'défaut' })
  })

  it('keeps a value the game sets to false or auto', () => {
    expect(effective('mic', { mic: true }, { mic: false })).toEqual({ value: false, from: 'jeu' })
    expect(effective('bitrate_mbps', { bitrate_mbps: 80 }, { bitrate_mbps: 'auto' })).toEqual({
      value: 'auto',
      from: 'jeu',
    })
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
  it('writes each value in French', () => {
    expect(formatValue('auto_buffer', true)).toBe('Oui')
    expect(formatValue('buffer_seconds', 180)).toBe('3 min')
    expect(formatValue('resolution', 'native')).toBe('Native')
    expect(formatValue('resolution', '1440p')).toBe('1440p')
    expect(formatValue('fps', 60)).toBe('60 i/s')
    expect(formatValue('bitrate_mbps', 'auto')).toBe('Auto')
    expect(formatValue('bitrate_mbps', 70)).toBe('70 Mbit/s')
    expect(formatValue('codec', 'hevc')).toBe('HEVC')
    expect(formatValue('codec', 'av1')).toBe('AV1')
    expect(formatValue('tracks', ['mix', 'game', 'voice', 'mic', 'gvm'])).toBe('5 pistes')
    expect(formatValue('tracks', ['mic'])).toBe('Micro')
    expect(formatValue('tracks', [])).toBe('Aucune piste')
    expect(formatValue('mic', false)).toBe('Non')
    expect(formatValue('hotsampling_factor', 3)).toBe('×3')
  })
})

describe('chips', () => {
  it('sum up what the game changes, in the order of the editor', () => {
    expect(chips({ hotsampling: true, fps: 120, buffer_seconds: 180, bitrate_mbps: 70, mic: false })).toEqual([
      'Durée 3 min',
      '120 i/s',
      'Débit 70 Mbit/s',
      'Sans micro',
      'Hotsampling',
    ])
  })

  it('say nothing for an empty profile, nor for the upload of Plan 6', () => {
    expect(chips({})).toEqual([])
    expect(chips({ upload_auto: true })).toEqual([])
    expect(
      chips({ upload_screenshots: true, share_destination: 'discord', upload_when: 'now', share_strip_voice: true }),
    ).toEqual([])
  })

  it('name the buffer turned off and the codec', () => {
    expect(chips({ auto_buffer: false, codec: 'h264', resolution: '1440p' })).toEqual([
      'Buffer manuel',
      '1440p',
      'H.264',
    ])
  })
})

describe('splitWarning', () => {
  it('finds the file and the reason of a profile ignored', () => {
    const [warning] = (profilesViewFixture as ProfilesView).warnings
    expect(splitWarning(warning)).toEqual({
      file: 'C:\\Users\\Exemple\\AppData\\Roaming\\Raidtech Clipper\\profiles\\broken.toml',
      name: 'broken.toml',
      reason: 'line 2, column 1: unknown field `fsp`; this profile is ignored',
    })
  })

  it('gives the whole text when it names no profile file', () => {
    const text = 'C:\\Users\\Exemple\\AppData\\Roaming\\Raidtech Clipper\\profiles: Access is denied. (os error 5)'
    expect(splitWarning(text)).toEqual({ file: null, name: null, reason: text })
  })
})

describe('names', () => {
  const profile = (exe: string, name: string | null): GameProfile => ({ exe, name, overrides: {}, file: '' })

  it('show the name, else the executable without `.exe`', () => {
    expect(displayName(profile('StarCitizen.exe', 'Star Citizen'))).toBe('Star Citizen')
    expect(displayName(profile('helldivers2.exe', null))).toBe('helldivers2')
  })

  it('have initials of one or two letters', () => {
    expect(initials(profile('StarCitizen.exe', 'Star Citizen'))).toBe('SC')
    expect(initials(profile('helldivers2.exe', null))).toBe('HE')
    expect(initials(profile('x.exe', 'Elden Ring Nightreign'))).toBe('ER')
  })

  it('find a profile whatever the case of its executable', () => {
    const list = [profile('StarCitizen.exe', null)]
    expect(findProfile(list, 'starcitizen.EXE')).toBe(list[0])
    expect(findProfile(list, 'Other.exe')).toBeUndefined()
    expect(findProfile(list, null)).toBeUndefined()
  })
})
