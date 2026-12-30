import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import * as api from './api'
import { deviceOptions, followOutput, isMissing, sinkOf } from './audioDevices'
import settingsViewFixture from './fixtures/settings_view.json'
import { speak } from './testLanguage'
import type { AudioDevice, Config, SettingsView } from './types'

const YETI = { id: '{yeti}', name: 'Yeti' }
const A50 = { id: '{a50}', name: 'A50' }

afterEach(() => speak('en'))

describe('deviceOptions', () => {
  it('starts with the default device of Windows', () => {
    expect(deviceOptions([YETI, A50], [null, null])).toEqual([
      { value: '', label: 'Windows default' },
      { value: '{yeti}', label: 'Yeti' },
      { value: '{a50}', label: 'A50' },
    ])
    speak('fr')
    expect(deviceOptions([], [null])).toEqual([{ value: '', label: 'Par défaut de Windows' }])
  })

  it('keeps a chosen device that is not plugged in, once', () => {
    expect(deviceOptions([YETI], [A50, A50]).map((o) => o.label)).toEqual(['Windows default', 'Yeti', 'A50 (not connected)'])
    expect(deviceOptions([YETI], [YETI, null])).toHaveLength(2)
  })

  it('does not call a device missing before the list is read', () => {
    expect(isMissing(null, A50)).toBe(false)
    expect(isMissing([YETI], A50)).toBe(true)
    expect(isMissing([YETI], YETI)).toBe(false)
    expect(isMissing([YETI], null)).toBe(false)
    expect(deviceOptions(null, [A50]).map((o) => o.label)).toEqual(['Windows default', 'A50'])
  })
})

const output = (deviceId: string, label: string) => ({ kind: 'audiooutput' as const, deviceId, label })

describe('sinkOf', () => {
  it('finds an output by its name, USB IDs or not', () => {
    const sinks = [
      output('default', 'Speakers (Yeti)'),
      output('communications', 'Speakers (Yeti)'),
      { kind: 'audioinput' as const, deviceId: 'mic', label: 'Speakers (Yeti)' },
      output('a', 'Speakers (Yeti) (2)'),
      output('b', 'Speakers (Yeti) (046d:0AB7)'),
      output('c', 'A50'),
    ]
    expect(sinkOf(sinks, 'Speakers (Yeti)')).toBe('b')
    expect(sinkOf(sinks, 'A50')).toBe('c')
    expect(sinkOf(sinks, 'A5')).toBeNull()
  })
})

describe('followOutput', () => {
  let config: Config
  let outputs: AudioDevice[]
  let allowed: boolean
  let changed: (config: Config) => void
  let sinks: string[]
  let told: (string | null)[]
  const unlisten = vi.fn()

  const context = () => ({
    state: 'running' as const,
    setSinkId: (id: string) => {
      sinks.push(id)
      return Promise.resolve()
    },
  })
  const choose = (device: AudioDevice | null) => {
    config = { ...config, audio: { ...config.audio, output: device?.id ?? null, output_name: device?.name ?? null } }
  }

  beforeEach(() => {
    vi.useFakeTimers()
    config = structuredClone((settingsViewFixture as SettingsView).config!)
    outputs = [YETI, A50]
    allowed = false
    sinks = []
    told = []
    unlisten.mockClear()
    vi.spyOn(api, 'settingsGet').mockImplementation(async () => ({ ...(settingsViewFixture as SettingsView), config }))
    vi.spyOn(api, 'onConfigChanged').mockImplementation(async (callback) => {
      changed = callback
      return unlisten
    })
    vi.spyOn(api, 'audioDevices').mockImplementation(async () => ({ inputs: [], outputs }))
    vi.spyOn(api, 'audioOutputAllow').mockImplementation(async () => {
      allowed = true
    })
    vi.stubGlobal('navigator', {
      mediaDevices: {
        enumerateDevices: async () =>
          allowed ? outputs.map((d) => output(`sink ${d.name}`, d.name)) : outputs.map(() => output('', '')),
      },
    })
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    vi.unstubAllGlobals()
  })

  it('asks for nothing while the output is the one of Windows', async () => {
    const following = followOutput(context(), (missing) => told.push(missing))
    await following.ready
    await vi.advanceTimersByTimeAsync(10_000)
    expect(sinks).toEqual([])
    expect(told).toEqual([])
    expect(api.audioDevices).not.toHaveBeenCalled()
    expect(api.audioOutputAllow).not.toHaveBeenCalled()
    following.stop()
    expect(unlisten).toHaveBeenCalledOnce()
  })

  it('plays on the output chosen, asked for once', async () => {
    choose(A50)
    const following = followOutput(context(), (missing) => told.push(missing))
    await following.ready
    await vi.advanceTimersByTimeAsync(10_000)
    expect(sinks).toEqual(['sink A50'])
    expect(api.audioOutputAllow).toHaveBeenCalledOnce()
    expect(told).toEqual([])
    following.stop()
  })

  it('plays on the default one while it is unplugged, then on it again', async () => {
    choose(A50)
    const following = followOutput(context(), (missing) => told.push(missing))
    await following.ready
    outputs = [YETI]
    await vi.advanceTimersByTimeAsync(4_000)
    expect(sinks).toEqual(['sink A50', ''])
    expect(told).toEqual(['A50'])
    outputs = [YETI, { ...A50, name: 'A50 renamed' }]
    await vi.advanceTimersByTimeAsync(4_000)
    expect(sinks).toEqual(['sink A50', '', 'sink A50 renamed'])
    expect(told).toEqual(['A50', null])
    following.stop()
  })

  it('follows the settings, and nothing once stopped', async () => {
    const following = followOutput(context(), (missing) => told.push(missing))
    await following.ready
    choose(YETI)
    changed(config)
    await vi.advanceTimersByTimeAsync(0)
    expect(sinks).toEqual(['sink Yeti'])
    choose(null)
    changed(config)
    await vi.advanceTimersByTimeAsync(0)
    expect(sinks).toEqual(['sink Yeti', ''])
    following.stop()
    choose(A50)
    changed(config)
    await vi.advanceTimersByTimeAsync(10_000)
    expect(sinks).toEqual(['sink Yeti', ''])
  })

  it('tells an output the web view refuses, and tries again', async () => {
    choose(A50)
    vi.spyOn(console, 'warn').mockImplementation(() => {})
    let refuse = true
    const following = followOutput(
      { state: 'running', setSinkId: async (id) => (refuse ? Promise.reject(new Error('no')) : void sinks.push(id)) },
      (missing) => told.push(missing),
    )
    await following.ready
    expect(told).toEqual(['A50'])
    refuse = false
    await vi.advanceTimersByTimeAsync(2_000)
    expect(sinks).toEqual(['sink A50'])
    expect(told).toEqual(['A50', null])
    following.stop()
  })
})
