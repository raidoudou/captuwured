// What « New preset… » saves (`PresetForm.svelte`).

import type { Preset, PresetCodec, PresetFile } from '../lib/types'

export type PresetLimit = 'none' | 'size' | 'bitrate'

export interface PresetFields {
  name: string
  codec: PresetCodec
  limit: PresetLimit
  size: number | null
  bitrate: number | null
  audio: 'mix' | 'all'
}

const isCount = (n: number | null): n is number => n !== null && Number.isInteger(n) && n >= 1

/// The preset file of the form, made from the preset `base`; `null` while
/// something is missing (no name, a limit that is no whole number).
export function presetFile(base: Preset, fields: PresetFields): PresetFile | null {
  const name = fields.name.trim()
  if (!name) return null
  if (fields.limit === 'size' && !isCount(fields.size)) return null
  if (fields.limit === 'bitrate' && !isCount(fields.bitrate)) return null
  return {
    name,
    format: base.format,
    width: base.width,
    height: base.height,
    codec: fields.codec,
    video_bitrate_mbps: fields.limit === 'bitrate' ? fields.bitrate : null,
    max_duration_s: base.max_duration_s,
    max_size_mb: fields.limit === 'size' ? fields.size : null,
    // A vertical copy has the mix alone.
    audio: base.format === 'original' ? fields.audio : 'mix',
  }
}
