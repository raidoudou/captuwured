import { describe, expect, it } from 'vitest'

import editorView from '../lib/fixtures/editor_view.json'
import exportPlan from '../lib/fixtures/export_plan.json'
import type { EditorView, EditState, ExportPlan, Preset } from '../lib/types'
import { describeTracks, ExportEvents, fastGap, fastRefusal, refusal, sameCuts, seconds } from './exporting'

const view = editorView as unknown as EditorView
const plan = exportPlan as unknown as ExportPlan
const base: EditState = {
  ...view.state,
  source: { ...view.state.source, duration_ms: 120_000 },
  start_ms: 12_000,
  end_ms: 100_000,
  splits_ms: [48_000, 65_000],
  removed_ms: [48_000],
  format: { kind: 'original', crop: null },
}
const original = view.presets.find((p) => p.format === 'original') as Preset

describe('seconds', () => {
  it('writes French tenths', () => {
    expect(seconds(400)).toBe('0,4 s')
    expect(seconds(1250)).toBe('1,3 s')
    expect(seconds(12_000)).toBe('12 s')
  })
})

describe('fastGap', () => {
  it('says how much more the fast copy keeps, at the start and in all', () => {
    // Kept as asked: 36 s + 35 s = 71 s; the plan of the fixture says 71 s too.
    expect(fastGap({ ...plan, start_extra_ms: 500, duration_ms: 71_500 }, base)).toEqual(['+0,5 s au début'])
    expect(fastGap({ ...plan, start_extra_ms: 400, duration_ms: 72_600 }, base)).toEqual([
      '+0,4 s au début',
      '+1,6 s en tout (chaque reprise part de l’image clé d’avant)',
    ])
    expect(fastGap({ ...plan, start_extra_ms: 0, duration_ms: 72_000 }, base)).toEqual([
      '+1 s en tout (chaque reprise part de l’image clé d’avant)',
    ])
    expect(fastGap({ ...plan, start_extra_ms: 0, duration_ms: 71_000 }, base)).toEqual([])
  })

  it('says nothing of a precise export', () => {
    expect(fastGap({ ...plan, quality: 'precise', start_extra_ms: 0, duration_ms: 71_000 }, base)).toEqual([])
  })
})

describe('fastRefusal', () => {
  it('gives why Rapide is greyed', () => {
    expect(fastRefusal({ ...base, format: { kind: 'vertical_crop', center_x: 0.5 } }, original, 'hevc')).toBe(
      'Les formats verticaux sont toujours réencodés.',
    )
    expect(fastRefusal({ ...base, format: { kind: 'vertical_blur' } }, original, 'hevc')).toBe(
      'Les formats verticaux sont toujours réencodés.',
    )
    expect(
      fastRefusal({ ...base, format: { kind: 'original', crop: { x: 0, y: 0, w: 100, h: 100 } } }, original, 'hevc'),
    ).toBe('Un rognage demande un réencodage.')
    expect(fastRefusal(base, { ...original, codec: 'h264' }, 'hevc')).toBe('Ce préréglage demande un réencodage.')
    expect(fastRefusal(base, original, null)).toBe('Le codec de ce clip ne permet pas l’export rapide.')
    expect(fastRefusal(base, original, 'hevc')).toBe(
      'Ce clip ne permet pas l’export rapide (images B, ou pas d’images clés lisibles).',
    )
  })
})

describe('describeTracks', () => {
  it('names the tracks of the copy', () => {
    expect(describeTracks(plan)).toBe('3 pistes : Mix, Jeu, Micro')
    expect(describeTracks({ ...plan, audio: plan.audio.slice(0, 1) })).toBe('1 piste : Mix')
    expect(describeTracks({ ...plan, audio: [] })).toBe('sans son')
  })
})

describe('sameCuts', () => {
  it('ignores the sound, not the cuts nor the format', () => {
    expect(sameCuts(base, base)).toBe(true)
    expect(sameCuts(base, { ...base, audio: { ...base.audio, mode: 'separate' } })).toBe(true)
    expect(sameCuts(base, { ...base, start_ms: 13_000 })).toBe(false)
    expect(sameCuts(base, { ...base, quality: 'precise' })).toBe(false)
    expect(sameCuts(base, { ...base, format: { kind: 'vertical_blur' } })).toBe(false)
    expect(sameCuts(base, { ...base, removed_ms: [] })).toBe(false)
    expect(sameCuts(null, base)).toBe(false)
  })
})

describe('ExportEvents', () => {
  it('shows the provisional status when no event came during the start', () => {
    const events = new ExportEvents()
    const mark = events.mark()
    expect(events.quietSince(mark)).toBe(true)
  })

  it('keeps a final event that arrived before `editor_export` answered', () => {
    const events = new ExportEvents()
    const mark = events.mark()
    // The worker of the app failed (or finished) at once: its event comes
    // before the answer of the command.
    events.seen()
    expect(events.quietSince(mark)).toBe(false)
  })

  it('counts from the start asked, not from the first event ever', () => {
    const events = new ExportEvents()
    events.seen()
    events.seen()
    const mark = events.mark()
    expect(events.quietSince(mark)).toBe(true)
  })
})

describe('refusal', () => {
  it('puts a French sentence before an English detail', () => {
    expect(refusal('Réglage refusé', 'invalid edit: start_ms 5 >= end_ms 4')).toBe(
      'Réglage refusé : invalid edit: start_ms 5 >= end_ms 4',
    )
  })
})
