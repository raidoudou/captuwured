import { afterEach, describe, expect, it } from 'vitest'

import editorView from '../lib/fixtures/editor_view.json'
import exportPlan from '../lib/fixtures/export_plan.json'
import shareEvent from '../lib/fixtures/share_event.json'
import { spaces, speak } from '../lib/testLanguage'
import type { EditorView, EditState, ExportEvent, ExportPlan, Preset, ShareItem, ShareStartResult } from '../lib/types'
import {
  CONTAINERS,
  describeCopy,
  describeTracks,
  ExportEvents,
  fastGap,
  fastRefusal,
  followShare,
  refusal,
  sameCuts,
  seconds,
  shareAnswer,
  shareLine,
  shareOffer,
} from './exporting'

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

afterEach(() => speak('en'))

describe('seconds', () => {
  it('writes tenths', () => {
    expect(seconds(400)).toBe('0.4 s')
    expect(seconds(1250)).toBe('1.3 s')
    expect(seconds(12_000)).toBe('12 s')
  })

  it('writes French tenths with a comma', () => {
    speak('fr')
    expect(seconds(400)).toBe('0,4 s')
    expect(seconds(12_000)).toBe('12 s')
  })
})

describe('fastGap', () => {
  it('says how much more the fast copy keeps, at the start and in all', () => {
    // Kept as asked: 36 s + 35 s = 71 s; the plan of the fixture says 71 s too.
    expect(fastGap({ ...plan, start_extra_ms: 500, duration_ms: 71_500 }, base)).toEqual(['+0.5 s at the start'])
    expect(fastGap({ ...plan, start_extra_ms: 400, duration_ms: 72_600 }, base)).toEqual([
      '+0.4 s at the start',
      '+1.6 s in all (each restart begins at the keyframe before it)',
    ])
    expect(fastGap({ ...plan, start_extra_ms: 0, duration_ms: 72_000 }, base)).toEqual([
      '+1 s in all (each restart begins at the keyframe before it)',
    ])
    expect(fastGap({ ...plan, start_extra_ms: 0, duration_ms: 71_000 }, base)).toEqual([])
  })

  it('says nothing of a precise export', () => {
    expect(fastGap({ ...plan, quality: 'precise', start_extra_ms: 0, duration_ms: 71_000 }, base)).toEqual([])
  })
})

describe('fastRefusal', () => {
  it('gives why Fast is greyed', () => {
    expect(fastRefusal({ ...base, format: { kind: 'vertical_crop', center_x: 0.5 } }, original, 'hevc')).toBe(
      'Vertical formats are always re-encoded.',
    )
    expect(fastRefusal({ ...base, format: { kind: 'vertical_blur' } }, original, 'hevc')).toBe(
      'Vertical formats are always re-encoded.',
    )
    expect(
      fastRefusal({ ...base, format: { kind: 'original', crop: { x: 0, y: 0, w: 100, h: 100 } } }, original, 'hevc'),
    ).toBe('Cropping needs a re-encode.')
    expect(fastRefusal(base, { ...original, codec: 'h264' }, 'hevc')).toBe('This preset needs a re-encode.')
    expect(fastRefusal(base, { ...original, max_size_mb: 10 }, 'hevc')).toBe('This preset needs a re-encode.')
    expect(fastRefusal(base, original, null)).toBe("This clip's codec doesn't allow a fast export.")
    expect(fastRefusal(base, original, 'hevc')).toBe(
      "This clip doesn't allow a fast export (B-frames, or no readable keyframes).",
    )
  })
})

describe('fastRefusal of a container', () => {
  it('says why a WebM, a GIF or the sound alone is never fast', () => {
    expect(fastRefusal({ ...base, container: 'webm' }, original, 'hevc')).toBe('WebM is always re-encoded to AV1.')
    expect(fastRefusal({ ...base, container: 'gif' }, original, 'hevc')).toBe('A GIF is always re-rendered.')
    expect(fastRefusal({ ...base, container: 'm4a' }, original, 'hevc')).toBe('Audio only is always re-encoded.')
    // The container comes first: a vertical GIF is refused as a GIF.
    expect(fastRefusal({ ...base, container: 'gif', format: { kind: 'vertical_blur' } }, original, 'hevc')).toBe(
      'A GIF is always re-rendered.',
    )
    // An MKV is refused as an MP4.
    expect(fastRefusal({ ...base, container: 'mkv' }, original, null)).toBe("This clip's codec doesn't allow a fast export.")
  })
})

describe('CONTAINERS', () => {
  it('lists the formats of a copy, MP4 first', () => {
    expect(CONTAINERS).toEqual([
      { value: 'mp4', label: 'MP4' },
      { value: 'mkv', label: 'MKV' },
      { value: 'webm', label: 'WebM (AV1)' },
      { value: 'gif', label: 'Animated GIF' },
      { value: 'm4a', label: 'Audio only (M4A)' },
    ])
  })

  it('follows a change of language', () => {
    speak('fr')
    expect(CONTAINERS.map((c) => c.label)).toEqual(['MP4', 'MKV', 'WebM (AV1)', 'GIF animé', 'Audio seul (M4A)'])
  })
})

describe('describeCopy', () => {
  it('says what an MP4, an MKV or a WebM copy will be', () => {
    expect(describeCopy(plan)).toBe('3440×1440 · HEVC · 1:11.0 · 3 tracks: Mix, Game, Mic')
    expect(describeCopy({ ...plan, container: 'webm', codec: 'av1', audio_codec: 'opus' })).toBe(
      '3440×1440 · AV1 · 1:11.0 · 3 tracks: Mix, Game, Mic',
    )
  })

  it('says the size, the rate and the silence of a GIF', () => {
    const gif: ExportPlan = { ...plan, container: 'gif', width: 1146, height: 480, audio: [], duration_ms: 12_000 }
    expect(describeCopy(gif)).toBe('1146×480 · GIF · 15 fps · no sound · 0:12.0')
    // A slower clip keeps its own rate.
    expect(describeCopy(gif, [10, 1])).toBe('1146×480 · GIF · 10 fps · no sound · 0:12.0')
    expect(describeCopy(gif, [60, 1])).toBe('1146×480 · GIF · 15 fps · no sound · 0:12.0')
    expect(describeCopy(gif, [25, 2])).toBe('1146×480 · GIF · 12.5 fps · no sound · 0:12.0')
  })

  it('says the tracks of the sound alone', () => {
    const m4a: ExportPlan = { ...plan, container: 'm4a', has_video: false, width: 0, height: 0, duration_ms: 42_000 }
    expect(describeCopy({ ...m4a, audio: plan.audio.slice(0, 1) })).toBe('Audio only · AAC · 0:42.0 · Mix')
    expect(describeCopy(m4a)).toBe('Audio only · AAC · 0:42.0 · Mix, Game, Mic')
  })
})

describe('describeTracks', () => {
  it('names the tracks of the copy', () => {
    expect(describeTracks(plan)).toBe('3 tracks: Mix, Game, Mic')
    expect(describeTracks({ ...plan, audio: plan.audio.slice(0, 1) })).toBe('1 track: Mix')
    expect(describeTracks({ ...plan, audio: [] })).toBe('no sound')
  })

  it('names them in French', () => {
    speak('fr')
    expect(describeTracks(plan)).toBe('3 pistes : Mix, Jeu, Micro')
    expect(describeTracks({ ...plan, audio: plan.audio.slice(0, 1) })).toBe('1 piste : Mix')
    expect(describeCopy({ ...plan, container: 'gif', audio: [] }, [25, 2])).toBe('3440×1440 · GIF · 12,5 i/s · sans son · 1:11.0')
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

describe('sharing the copy', () => {
  const done: ExportEvent = { media_id: 7, phase: 'done', progress: 1, path: 'C:\\clips\\a.mp4', copy_id: 42, error: null, replaced: false }
  const share: ShareItem = {
    ...(shareEvent as unknown as ShareItem),
    id: 5,
    media_id: 42,
    destination: 'fireshare',
    destination_label: 'Fireshare',
    stage: 'uploading',
    progress: 0.63,
    error: null,
    next_try_ms: null,
    updated_ms: 1000,
  }

  it('share_is_offered_only_after_a_done_export_with_a_copy', () => {
    expect(shareOffer(done)).toBe(42)
    // Done, but the copy is not in the library yet: nothing to share.
    expect(shareOffer({ ...done, copy_id: null })).toBeNull()
    for (const phase of ['waiting', 'running', 'failed', 'cancelled'] as const) {
      expect(shareOffer({ ...done, phase })).toBeNull()
    }
  })

  it('follows the shares of the copy, the last one changed', () => {
    expect(followShare(null, share, 42)).toBe(share)
    // Another media, or no copy shown: ignored.
    expect(followShare(null, { ...share, media_id: 41 }, 42)).toBeNull()
    expect(followShare(share, share, null)).toBeNull()
    // An older event of the same share does not go back.
    const later = { ...share, progress: 0.8, updated_ms: 2000 }
    expect(followShare(later, share, 42)).toBe(later)
    expect(followShare(share, later, 42)).toBe(later)
    // Another share of the copy, more recent, takes its place.
    const other = { ...share, id: 6, destination: 'discord', destination_label: 'Discord', updated_ms: 3000 }
    expect(followShare(later, other, 42)).toBe(other)
    // A share followed of an older copy is dropped for the new one.
    expect(followShare({ ...share, media_id: 41 }, share, 42)).toBe(share)
  })

  it('says where the share is', () => {
    const line = shareLine(share)
    expect(line).toEqual({ tone: null, text: 'Sharing to Fireshare: uploading 63%', progress: 0.63, open: true })
    expect(shareLine({ ...share, stage: 'pending', progress: 0 })).toEqual({
      tone: null,
      text: 'Sharing to Fireshare: waiting',
      progress: null,
      open: true,
    })
    const retry = shareLine({
      ...share,
      error: 'Server unreachable',
      next_try_ms: new Date(2026, 11, 13, 21, 5).getTime(),
      attempts: 2,
    })
    expect({ ...retry, text: spaces(retry.text) }).toEqual({
      tone: null,
      text: 'Sharing to Fireshare: Server unreachable · retrying at 9:05 PM (2/8)',
      progress: null,
      open: true,
    })
    expect(shareLine({ ...share, stage: 'done', progress: 1, url: 'https://f.example/w/1' })).toEqual({
      tone: 'ok',
      text: 'Link copied: https://f.example/w/1',
      progress: null,
      open: false,
    })
    expect(
      shareLine({ ...share, stage: 'done', url: 'https://f.example/w/1', note: 'the video stayed private (403)' }).text,
    ).toBe('Link copied: https://f.example/w/1 · the video stayed private (403)')
    expect(shareLine({ ...share, stage: 'done', destination: 'discord', destination_label: 'Discord', url: null }).text).toBe(
      'Copy for Discord ready to paste',
    )
    expect(shareLine({ ...share, stage: 'failed', error: 'Token refused' })).toEqual({
      tone: 'ko',
      text: "Couldn't share to Fireshare: Token refused",
      progress: null,
      open: false,
    })
    expect(shareLine({ ...share, stage: 'failed', error: null }).text).toBe("Couldn't share to Fireshare")
    expect(shareLine({ ...share, stage: 'cancelled' }).text).toBe('Sharing to Fireshare canceled')
    // Held until the game ends: said, no bar.
    expect(shareLine({ ...share, progress: 0, waits_for_game: true })).toEqual({
      tone: null,
      text: 'Sharing to Fireshare: waiting for the game to end',
      progress: null,
      open: true,
    })
    expect(shareLine({ ...share, stage: 'done', url: 'https://f.example/w/1', public: true }).text).toBe(
      'Link copied: https://f.example/w/1 · public',
    )
  })

  it('says where the share is in French', () => {
    speak('fr')
    const line = shareLine(share)
    expect({ ...line, text: spaces(line.text) }).toEqual({
      tone: null,
      text: 'Partage vers Fireshare : envoi 63 %',
      progress: 0.63,
      open: true,
    })
    expect(shareLine({ ...share, stage: 'failed', error: 'Jeton refusé' }).text).toBe(
      'Échec du partage vers Fireshare : Jeton refusé',
    )
    expect(shareLine({ ...share, stage: 'done', url: 'https://f.example/w/1', public: true }).text).toBe(
      'Lien copié : https://f.example/w/1 · publique',
    )
  })

  it('says what an answer without a share did', () => {
    const result = (change: Partial<ShareStartResult>): ShareStartResult => ({
      kind: 'already_done',
      share_id: null,
      url: null,
      name: null,
      ...change,
    })
    expect(shareAnswer(result({ url: 'https://f.example/w/1' }))).toBe('Link copied: https://f.example/w/1')
    expect(shareAnswer(result({}))).toBe('Copied to the clipboard again')
    expect(shareAnswer(result({ kind: 'queued', share_id: 3 }))).toBeNull()
    expect(shareAnswer(result({ kind: 'in_progress', share_id: 3 }))).toBeNull()
    expect(shareAnswer(result({ kind: 'needs_setup', name: 'Fireshare' }))).toBe(
      "The destination “Fireshare” isn't set up: add it in the share settings",
    )
    expect(shareAnswer(null)).toBeNull()
    speak('fr')
    expect(shareAnswer(result({}))).toBe('Copie remise dans le presse-papier')
  })
})

describe('refusal', () => {
  it('puts a sentence before the detail of the core', () => {
    expect(refusal('Setting refused', 'invalid edit: start_ms 5 >= end_ms 4')).toBe(
      'Setting refused: invalid edit: start_ms 5 >= end_ms 4',
    )
    speak('fr')
    expect(refusal('Réglage refusé', 'invalid edit')).toBe('Réglage refusé : invalid edit')
  })

  it('reads the text of a command error', () => {
    expect(refusal('Export refused', { code: null, message: 'An export is already running' })).toBe(
      'Export refused: An export is already running',
    )
  })
})
