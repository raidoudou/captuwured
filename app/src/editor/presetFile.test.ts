import { describe, expect, it } from 'vitest'

import type { Preset } from '../lib/types'
import { presetFile, type PresetFields } from './presetFile'

const vertical: Preset = {
  name: 'Vertical · crop',
  format: 'vertical_crop',
  width: 1080,
  height: 1920,
  codec: 'h264',
  video_bitrate_bps: null,
  max_duration_s: 60,
  max_size_mb: null,
  audio: 'mix_only',
  own: false,
}
const fields = (over: Partial<PresetFields> = {}): PresetFields => ({
  name: ' TikTok ',
  codec: 'hevc',
  limit: 'none',
  size: 50,
  bitrate: 12,
  audio: 'all',
  ...over,
})

describe('presetFile', () => {
  it('keeps the size and the duration of the preset it starts from', () => {
    expect(presetFile(vertical, fields())).toEqual({
      name: 'TikTok',
      format: 'vertical_crop',
      width: 1080,
      height: 1920,
      codec: 'hevc',
      video_bitrate_mbps: null,
      max_duration_s: 60,
      max_size_mb: null,
      audio: 'mix',
    })
  })

  it('gives one limit, the one chosen', () => {
    expect(presetFile(vertical, fields({ limit: 'size' }))).toMatchObject({ max_size_mb: 50, video_bitrate_mbps: null })
    expect(presetFile(vertical, fields({ limit: 'bitrate' }))).toMatchObject({ max_size_mb: null, video_bitrate_mbps: 12 })
    expect(presetFile({ ...vertical, format: 'original' }, fields())?.audio).toBe('all')
  })

  it('is nothing while a value is missing', () => {
    expect(presetFile(vertical, fields({ name: '  ' }))).toBeNull()
    for (const size of [null, 0, 1.5, -2]) expect(presetFile(vertical, fields({ limit: 'size', size }))).toBeNull()
    expect(presetFile(vertical, fields({ limit: 'bitrate', bitrate: null }))).toBeNull()
  })
})
