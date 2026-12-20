import { describe, expect, it } from 'vitest'

import config from '../lib/fixtures/config.json'
import type { Config } from '../lib/types'
import { isExcluded, withExclusion } from './exclusion'

const base = config as Config
const excluding = (exclude: string[]): Config => ({ ...base, detection: { ...base.detection, exclude } })

describe('the exclusion of a game', () => {
  it('knows an executable whatever its case or folder', () => {
    expect(isExcluded(['StarCitizen.exe'], 'starcitizen.EXE')).toBe(true)
    expect(isExcluded(['StarCitizen.exe'], 'C:\\Games\\StarCitizen.exe')).toBe(true)
    expect(isExcluded(['other.exe'], 'StarCitizen.exe')).toBe(false)
  })

  it('adds the file name once', () => {
    const once = withExclusion(excluding(['a.exe']), 'C:\\Games\\StarCitizen.exe', true)
    expect(once.detection.exclude).toEqual(['a.exe', 'StarCitizen.exe'])
    expect(withExclusion(once, 'starcitizen.exe', true).detection.exclude).toEqual(['a.exe', 'starcitizen.exe'])
  })

  it('takes every spelling back out, and keeps the rest of the settings', () => {
    const back = withExclusion(excluding(['a.exe', 'STARCITIZEN.EXE']), 'StarCitizen.exe', false)
    expect(back.detection.exclude).toEqual(['a.exe'])
    expect({ ...back, detection: base.detection }).toEqual(base)
  })
})
