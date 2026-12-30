import { afterEach, describe, expect, it } from 'vitest'

import configFixture from './fixtures/config.json'
import settingsViewFixture from './fixtures/settings_view.json'
import {
  DEFAULT_PROFILE,
  FPS_CHOICES,
  HOTSAMPLE_KEYS,
  RESOLUTIONS,
  TRACKS,
  addExclusion,
  estimateWarning,
  fromForm,
  hotkeyText,
  isDirty,
  isHotsampleKey,
  rebase,
  toForm,
  validate,
  validateOverrides,
  trackTitle,
  withLibraryDir,
  type SettingsForm,
} from './settingsForm'
import { speak } from './testLanguage'
import type { Config, SettingsView } from './types'

afterEach(() => speak('en'))

/// `Config::default()`, as `settings_get` sends it (contract fixture).
const defaults = () => structuredClone((settingsViewFixture as SettingsView).config!)

describe('toForm / fromForm', () => {
  it('give back the default config untouched', () => {
    const config = defaults()
    expect(fromForm(toForm(config), config)).toEqual(config)
  })

  it('keep an AV1 codec and a dark theme', () => {
    const config = defaults()
    config.profile.codec = 'av1'
    config.ui.theme = 'system-dark'
    const form = toForm(config)
    expect(form.codec).toBe('av1')
    expect(form.theme).toBe('system-dark')
    expect(fromForm(form, config)).toEqual(config)
  })

  it('carry the language, System by default', () => {
    const config = defaults()
    expect(toForm(config).language).toBe('system')
    config.ui.language = 'fr'
    const form = toForm(config)
    expect(form.language).toBe('fr')
    expect(fromForm(form, config)).toEqual(config)
    form.language = 'en'
    expect(fromForm(form, config).ui).toEqual({ theme: 'auto', style: 'windows11', language: 'en', anti_uwu: false, onboarded: false })
  })

  it('carry the update check of the add-ons and an add-on theme', () => {
    const config = defaults()
    config.addons = { check_updates: true, last_check: '2026-12-17' }
    config.ui.theme = 'addon:theme-sauge:dark'
    const form = toForm(config)
    expect(form.checkUpdates).toBe(true)
    expect(form.theme).toBe('addon:theme-sauge:dark')
    expect(fromForm(form, config)).toEqual(config)
    expect(form.remote).toBe(true)
    form.remote = false
    expect(fromForm(form, config).remote).toEqual({ enabled: false })
    form.checkUpdates = false
    // The day of the last check is the core's: kept.
    expect(fromForm(form, config).addons).toEqual({ check_updates: false, last_check: '2026-12-17' })
  })

  it('carry the audio devices, those of Windows by default', () => {
    const config = defaults()
    const form = toForm(config)
    expect(form.audioInput).toBeNull()
    expect(form.audioOutput).toBeNull()
    form.audioInput = { id: '{yeti}', name: 'Yeti' }
    form.audioOutput = { id: '{a50}', name: 'A50' }
    const chosen = fromForm(form, config)
    expect(chosen.audio).toEqual({ input: '{yeti}', input_name: 'Yeti', output: '{a50}', output_name: 'A50' })
    expect(toForm(chosen)).toEqual(form)
    // Back to the one of Windows: the name goes too.
    form.audioInput = null
    expect(fromForm(form, chosen).audio).toEqual({ input: null, input_name: null, output: '{a50}', output_name: 'A50' })
  })

  it('leave alone a device written by hand without its name', () => {
    const config = defaults()
    config.audio.input = '{yeti}'
    const form = toForm(config)
    expect(form.audioInput).toEqual({ id: '{yeti}', name: '{yeti}' })
    expect(fromForm(form, config)).toEqual(config)
  })

  it('carry the style, Windows 11 by default', () => {
    const config = defaults()
    expect(toForm(config).style).toBe('windows11')
    config.ui.style = 'addon:style-retro95'
    const form = toForm(config)
    expect(form.style).toBe('addon:style-retro95')
    expect(fromForm(form, config)).toEqual(config)
    form.style = 'windows11'
    expect(fromForm(form, config).ui.style).toBe('windows11')
  })
  it('give back a config with other values untouched', () => {
    const config = structuredClone(configFixture as Config)
    config.profile.bitrate_mbps = 70
    config.profile.fps = 75
    config.profile.tracks = ['gvm', 'mix']
    expect(fromForm(toForm(config), config)).toEqual(config)
  })

  it('leave out of the file the keys the form did not change', () => {
    const config = defaults()
    config.profile = { fps: 120 }
    const form = toForm(config)
    // Shown with the built-in values…
    expect(form.buffer_seconds).toBe(30)
    expect(form.bitrateAuto).toBe(true)
    // …and not written for that.
    form.feedback_sound = false
    expect(fromForm(form, config).profile).toEqual({ fps: 120 })
    form.buffer_seconds = 60
    expect(fromForm(form, config).profile).toEqual({ fps: 120, buffer_seconds: 60 })
  })

  it('expose the five tracks in the order of `Track::ALL`, with their titles', () => {
    const form = toForm(defaults())
    expect(form.tracks.map((t) => trackTitle(t.track))).toEqual(['Mix', 'Game', 'Voice', 'Mic', 'Game + Voice + Mic'])
    expect(form.tracks.map((t) => t.track)).toEqual(['mix', 'game', 'voice', 'mic', 'gvm'])
    expect(form.tracks.every((t) => t.on)).toBe(true)
  })

  it('write the tracks ticked, in the order of `Track::ALL`', () => {
    const config = defaults()
    const form = toForm(config)
    form.tracks[0].on = false
    form.tracks[2].on = false
    expect(fromForm(form, config).profile.tracks).toEqual(['game', 'mic', 'gvm'])
  })

  it('write a bitrate in Mbit/s, or auto', () => {
    const config = defaults()
    const form = toForm(config)
    form.bitrateAuto = false
    form.bitrateMbps = 80
    expect(fromForm(form, config).profile.bitrate_mbps).toBe(80)
    const back = toForm(fromForm(form, config))
    back.bitrateAuto = true
    expect(fromForm(back, config).profile.bitrate_mbps).toBe('auto')
  })

  it('carry the six hotkeys, the enlarged screenshots on Alt+F2, Alt+F3, Alt+F5 by default', () => {
    const config = defaults()
    const form = toForm(config)
    expect(form.hotkeys).toEqual({
      clip: 'Alt+F10',
      screenshot: 'Alt+F1',
      toggle_buffer: 'Alt+F9',
      hotsample_x2: 'Alt+F2',
      hotsample_x3: 'Alt+F3',
      hotsample_x4: 'Alt+F5',
    })
    form.hotkeys.hotsample_x3 = 'Ctrl+F3'
    expect(fromForm(form, config).hotkeys.hotsample_x3).toBe('Ctrl+F3')
    expect(isDirty(form, toForm(config))).toBe(true)
  })

  it('know the factor of each enlarged screenshot hotkey', () => {
    expect(HOTSAMPLE_KEYS).toEqual([
      { key: 'hotsample_x2', factor: 2 },
      { key: 'hotsample_x3', factor: 3 },
      { key: 'hotsample_x4', factor: 4 },
    ])
    expect(isHotsampleKey('hotsample_x4')).toBe(true)
    expect(isHotsampleKey('screenshot')).toBe(false)
  })

  it('keep an enlarged screenshot without hotkey (empty)', () => {
    const config = defaults()
    config.hotkeys.hotsample_x4 = ''
    const form = toForm(config)
    expect(form.hotkeys.hotsample_x4).toBe('')
    expect(fromForm(form, config)).toEqual(config)
    expect(isDirty(form, toForm(config))).toBe(false)
    form.hotkeys.hotsample_x4 = 'Ctrl+F5'
    expect(isDirty(form, toForm(config))).toBe(true)
    expect(hotkeyText(form.hotkeys, 'hotsample_x4')).toBe('Ctrl+F5')
    expect(hotkeyText(config.hotkeys, 'hotsample_x4')).toBe('None')
  })

  it('no longer carry a hotsampling switch or factor', () => {
    const config = defaults()
    const form = toForm(config)
    expect(form).not.toHaveProperty('hotsampling')
    expect(form).not.toHaveProperty('hotsampling_factor')
    const written = fromForm(form, config)
    expect(written.profile).not.toHaveProperty('hotsampling')
    expect(written.profile).not.toHaveProperty('hotsampling_factor')
    expect(DEFAULT_PROFILE).not.toHaveProperty('hotsampling')
    expect(DEFAULT_PROFILE).not.toHaveProperty('hotsampling_factor')
  })

  it('carry the settings out of `Config` aside', () => {
    const form = toForm(defaults(), true)
    expect(form.autostart).toBe(true)
    expect(form.moveFiles).toBe(false)
  })
})

describe('DEFAULT_PROFILE', () => {
  it('is the `[profile]` of `Config::default()` (the built-in values)', () => {
    expect(DEFAULT_PROFILE).toEqual(defaults().profile)
  })
})

describe('withLibraryDir', () => {
  it('leaves « Move existing files » unticked when only the folder changes', () => {
    const config = defaults()
    const saved = toForm(config)
    const form = withLibraryDir(saved, 'D:\\Clips')
    expect(form.moveFiles).toBe(false)
    expect(form.library_dir).toBe('D:\\Clips')
    expect(isDirty(form, saved)).toBe(true)
    expect(fromForm(form, config)).toEqual({ ...config, library_dir: 'D:\\Clips' })
  })

  it('unticks the box again for another folder', () => {
    const form = { ...withLibraryDir(toForm(defaults()), 'D:\\Clips'), moveFiles: true }
    expect(withLibraryDir(form, 'E:\\Clips').moveFiles).toBe(false)
  })
})

describe('rebase', () => {
  it('keeps the edits and takes the rest from the settings saved meanwhile', () => {
    const before = toForm(defaults())
    const form = structuredClone(before)
    form.fps = 30
    form.hotkeys.clip = 'Ctrl+K'
    form.tracks[1].on = false
    form.exclude.push('obs64.exe')
    const changed = defaults()
    changed.sessions = { play_time: false, notify: true, look: 'polaroids', recap_sound: false }
    changed.feedback_sound = false
    changed.hotkeys.screenshot = 'Alt+F3'
    changed.hotkeys.hotsample_x3 = 'Alt+F7'
    changed.profile.buffer_seconds = 300
    changed.ui.theme = 'system-dark'
    const after = toForm(changed)

    const next = rebase(form, before, after)
    expect(next.fps).toBe(30)
    expect(next.hotkeys).toEqual({
      clip: 'Ctrl+K',
      screenshot: 'Alt+F3',
      toggle_buffer: 'Alt+F9',
      hotsample_x2: 'Alt+F2',
      hotsample_x3: 'Alt+F7',
      hotsample_x4: 'Alt+F5',
    })
    expect(next.tracks.map((t) => t.on)).toEqual([true, false, true, true, true])
    expect(next.exclude).toEqual(['obs64.exe'])
    expect(next.feedback_sound).toBe(false)
    expect([next.playTime, next.sessionNotify]).toEqual([false, true])
    next.sessionNotify = false
    expect(fromForm(next, changed).sessions).toEqual({
      play_time: false,
      notify: false,
      look: 'polaroids',
      recap_sound: false,
    })
    next.cleaning.old_months = 6
    expect(fromForm(next, changed).cleaning).toEqual({ ...changed.cleaning, old_months: 6 })
    expect(next.buffer_seconds).toBe(300)
    expect(next.theme).toBe('system-dark')
    expect(isDirty(next, after)).toBe(true)
  })

  it('gives the new settings when nothing was edited', () => {
    const before = toForm(defaults())
    const changed = defaults()
    changed.profile.fps = 120
    const after = toForm(changed)
    expect(rebase(structuredClone(before), before, after)).toEqual(after)
  })

  it('keeps a new folder and its box', () => {
    const before = toForm(defaults())
    const form = { ...withLibraryDir(before, 'D:\\Clips'), moveFiles: true }
    const next = rebase(form, before, toForm(defaults()))
    expect(next.library_dir).toBe('D:\\Clips')
    expect(next.moveFiles).toBe(true)
  })
})

describe('isDirty', () => {
  it('is false for the form as read', () => {
    const config = defaults()
    expect(isDirty(toForm(config), toForm(config))).toBe(false)
  })

  it('sees a change anywhere in the form', () => {
    const saved = toForm(defaults())
    const changes: ((f: SettingsForm) => void)[] = [
      (f) => (f.theme = 'system-dark'),
      (f) => (f.autostart = true),
      (f) => (f.hotkeys.clip = 'Ctrl+K'),
      (f) => (f.fps = 30),
      (f) => (f.tracks[4].on = false),
      (f) => f.exclude.push('obs64.exe'),
    ]
    for (const change of changes) {
      const form = structuredClone(saved)
      change(form)
      expect(isDirty(form, saved)).toBe(true)
    }
  })

  it('ignores the box alone (it only goes with a new folder)', () => {
    const saved = toForm(defaults())
    expect(isDirty({ ...saved, moveFiles: true }, saved)).toBe(false)
  })
})

describe('validate', () => {
  it('finds nothing wrong with the defaults', () => {
    expect(validate(toForm(defaults()))).toEqual({})
  })

  it('names the fields out of range', () => {
    const form = toForm(defaults())
    form.fps = 0
    form.buffer_seconds = 3601
    const errors = validate(form)
    expect(Object.keys(errors).sort()).toEqual(['buffer_seconds', 'fps'])
    expect(errors.buffer_seconds).toBe('Between 1 and 3600 seconds.')
    expect(errors.fps).toBe('Between 1 and 240 frames per second.')
  })

  it('checks the bitrate only when it is not auto', () => {
    const form = toForm(defaults())
    form.bitrateMbps = 0
    expect(validate(form)).toEqual({})
    form.bitrateAuto = false
    expect(validate(form)).toEqual({ bitrate_mbps: 'Between 1 and 1000 Mbit/s.' })
  })

  it('refuses an empty or decimal number', () => {
    const form = toForm(defaults())
    form.buffer_seconds = null as unknown as number
    form.bitrateAuto = false
    form.bitrateMbps = 12.5
    expect(Object.keys(validate(form)).sort()).toEqual(['bitrate_mbps', 'buffer_seconds'])
  })
})

describe('validateOverrides', () => {
  it('has the bounds of `ProfileOverrides::validate`', () => {
    expect(validateOverrides({ buffer_seconds: 1, fps: 240, bitrate_mbps: 1000 })).toEqual({})
    expect(validateOverrides({ buffer_seconds: 3600, fps: 1, bitrate_mbps: 1 })).toEqual({})
    expect(validateOverrides({ buffer_seconds: 0, fps: 241, bitrate_mbps: 1001 })).toEqual({
      buffer_seconds: 'Between 1 and 3600 seconds.',
      fps: 'Between 1 and 240 frames per second.',
      bitrate_mbps: 'Between 1 and 1000 Mbit/s.',
    })
  })

  it('checks only the keys a profile sets', () => {
    expect(validateOverrides({})).toEqual({})
    expect(validateOverrides({ bitrate_mbps: 'auto' })).toEqual({})
  })
})

describe('estimateWarning', () => {
  it('warns above 2 Go', () => {
    expect(estimateWarning(3e9)).toBe('The buffer will use about 3 GB of memory')
    expect(estimateWarning(2.46e9)).toBe('The buffer will use about 2.5 GB of memory')
  })

  it('says nothing up to 2 Go', () => {
    expect(estimateWarning(1e9)).toBeNull()
    expect(estimateWarning(2e9)).toBeNull()
  })
})

describe('the share settings in the form', () => {
  it('go with the rest: read, written, checked, dirty', () => {
    const config = defaults()
    const saved = toForm(config)
    expect(saved.share.discord_limit_mib).toBe(20)
    const form = structuredClone(saved)
    form.share.discord_limit_mib = 100
    form.share.fireshare_public = true
    expect(isDirty(form, saved)).toBe(true)
    const written = fromForm(form, config)
    expect(written.share).toEqual({ ...config.share, discord_limit_mib: 100 })
    expect(written.profile).toEqual({ ...config.profile, fireshare_public: true })
    form.share.fireshare_url = 'clips.example.com'
    expect(validate(form)).toEqual({ fireshare_url: 'An address starting with https:// (or http://).' })
  })

  it('are rebased field by field', () => {
    const before = toForm(defaults())
    const form = structuredClone(before)
    form.share.upload_limit_mbps = 2
    const changed = defaults()
    changed.share.public_ok = ['catbox.moe']
    changed.share.fireshare_url = 'https://clips.example.com'
    const after = toForm(changed)
    const next = rebase(form, before, after)
    expect(next.share.upload_limit_mbps).toBe(2)
    expect(next.share.fireshare_url).toBe('https://clips.example.com')
    // The warnings accepted meanwhile stay: they are not in the form.
    expect(fromForm(next, changed).share.public_ok).toEqual(['catbox.moe'])
  })
})

describe('addExclusion', () => {
  it('keeps the file name of a path', () => {
    expect(addExclusion([], 'C:\\Games\\Launcher\\EpicGamesLauncher.exe')).toEqual({ list: ['EpicGamesLauncher.exe'] })
    expect(addExclusion(['a.exe'], '  obs64.exe ')).toEqual({ list: ['a.exe', 'obs64.exe'] })
  })

  it('refuses a duplicate whatever the case', () => {
    expect(addExclusion(['OBS64.exe'], 'D:/obs/obs64.EXE')).toEqual({ error: 'obs64.EXE is already in the list.' })
  })

  it('refuses an empty name', () => {
    expect(addExclusion([], '  ')).toHaveProperty('error')
    expect(addExclusion([], 'C:\\Games\\')).toHaveProperty('error')
  })
})

describe('FPS_CHOICES', () => {
  it('offers 90 between 60 and 120', () => {
    expect(FPS_CHOICES).toEqual([30, 60, 90, 120, 144, 180])
  })
})

describe('the texts of the settings in French', () => {
  it('say the checks and the warnings as before', () => {
    speak('fr')
    expect(validateOverrides({ buffer_seconds: 0 })).toEqual({
      buffer_seconds: 'Entre 1 et 3600 secondes.',
    })
    expect(estimateWarning(2.46e9)).toBe('Le buffer occupera environ 2,5 Go de mémoire')
    const hotkeys = { ...defaults().hotkeys, hotsample_x2: '' }
    expect(hotkeyText(hotkeys, 'hotsample_x2')).toBe('Aucun')
    expect(addExclusion(['a.exe'], 'A.EXE')).toEqual({ error: 'A.EXE est déjà dans la liste.' })
  })

  it('follow a change of language in the constant tables', () => {
    expect(RESOLUTIONS[0].label).toBe("Native (the screen's)")
    expect(TRACKS.map((x) => x.title)).toEqual(['Mix', 'Game', 'Voice', 'Mic', 'Game + Voice + Mic'])
    speak('fr')
    expect(RESOLUTIONS[0].label).toBe("Native (celle de l'écran)")
    expect(TRACKS.map((x) => x.title)).toEqual(['Mix', 'Jeu', 'Voix', 'Micro', 'Jeu + Voix + Micro'])
  })
})
