import { describe, expect, it } from 'vitest'

import keptRangesCases from '../lib/fixtures/kept-ranges.json'
import { speak } from '../lib/testLanguage'
import { withoutLookName } from './look'
import type { EditState } from '../lib/types'
import {
  History,
  activeMode,
  aspectName,
  effectiveGains,
  formatTag,
  keptMs,
  keptRanges,
  pieceAt,
  pieces,
  outputLength,
  setAudioMode,
  setEnd,
  setFades,
  setFormat,
  setGain,
  setLook,
  setMuted,
  setNormalize,
  setPreset,
  setQuality,
  setSpeed,
  setStart,
  speedOf,
  speedPieceAt,
  speedSpans,
  splitAt,
  toggleRemoved,
} from './edit'

const cases = keptRangesCases as unknown as { state: EditState; kept: [number, number][] }[]

/// The raw clip of 2 min.
function raw(): EditState {
  return structuredClone(cases[1].state)
}

/// The state of the mockup: start at 12 s, 48 s to 65 s removed.
function mockup(): EditState {
  return structuredClone(cases[0].state)
}

describe('keptRanges', () => {
  it('gives the kept parts of the cases of the core', () => {
    expect(cases.length).toBeGreaterThan(5)
    for (const { state, kept } of cases) expect(keptRanges(state)).toEqual(kept)
  })

  it('totals the kept length', () => {
    expect(keptMs(mockup())).toBe(36_000 + 55_000)
    expect(keptMs(raw())).toBe(120_000)
  })
})

describe('cuts', () => {
  it('splitAt outside (start, end) changes nothing', () => {
    const s = mockup()
    for (const ms of [0, 5_000, 12_000, 120_000, 130_000, 48_000]) expect(splitAt(s, ms)).toBe(s)
  })

  it('splitAt adds a point, sorted', () => {
    const s = splitAt(mockup(), 30_000)
    expect(s.splits_ms).toEqual([30_000, 48_000, 65_000])
    expect(keptRanges(s)).toEqual(keptRanges(mockup()))
  })

  it('splitting a removed piece keeps both halves removed', () => {
    const s = splitAt(mockup(), 50_000)
    expect(s.removed_ms).toEqual([48_000, 50_000])
    expect(keptRanges(s)).toEqual(keptRanges(mockup()))
  })

  it('pieceAt finds the piece under a position', () => {
    const s = mockup()
    expect(pieces(s)).toEqual([
      { from: 12_000, to: 48_000, removed: false },
      { from: 48_000, to: 65_000, removed: true },
      { from: 65_000, to: 120_000, removed: false },
    ])
    expect(pieceAt(s, 12_000)).toBe(0)
    expect(pieceAt(s, 50_000)).toBe(1)
    expect(pieceAt(s, 65_000)).toBe(2)
    expect(pieceAt(s, 120_000)).toBe(2)
    expect(pieceAt(s, 5_000)).toBeNull()
    expect(pieceAt(s, 121_000)).toBeNull()
  })

  it('toggleRemoved twice comes back to the state', () => {
    const s = mockup()
    const once = toggleRemoved(s, 2)
    expect(once.removed_ms).toEqual([48_000, 65_000])
    expect(toggleRemoved(once, 2)).toEqual(s)
    expect(toggleRemoved(toggleRemoved(s, 1), 1)).toEqual(s)
  })

  it('removing everything is refused', () => {
    const s = toggleRemoved(mockup(), 0)
    expect(toggleRemoved(s, 2)).toBe(s)
    const whole = raw()
    expect(toggleRemoved(whole, 0)).toBe(whole)
  })

  it('a piece that does not exist changes nothing', () => {
    const s = mockup()
    expect(toggleRemoved(s, 7)).toBe(s)
    expect(toggleRemoved(s, -1)).toBe(s)
  })

  it('setStart moves the start and drops the points before it', () => {
    const s = setStart(mockup(), 50_000)
    expect(s.start_ms).toBe(50_000)
    expect(s.splits_ms).toEqual([65_000])
    // The piece the start lands in was removed: it stays removed.
    expect(s.removed_ms).toEqual([50_000])
    expect(keptRanges(s)).toEqual([[65_000, 120_000]])
  })

  it('setStart before a removed first piece keeps it removed', () => {
    const s = toggleRemoved(mockup(), 0)
    const earlier = setStart(s, 2_000)
    expect(earlier.removed_ms).toEqual([2_000, 48_000])
    expect(keptRanges(earlier)).toEqual([[65_000, 120_000]])
  })

  it('setStart and setEnd keep at least 100 ms and stay in the clip', () => {
    const s = raw()
    expect(setStart(s, -5).start_ms).toBe(0)
    expect(setStart(s, 200_000).start_ms).toBe(119_900)
    expect(setEnd(s, 200_000).end_ms).toBe(120_000)
    expect(setEnd(setStart(s, 10_000), 0).end_ms).toBe(10_100)
  })

  it('setEnd drops the points after it', () => {
    const s = setEnd(mockup(), 60_000)
    expect(s.end_ms).toBe(60_000)
    expect(s.splits_ms).toEqual([48_000])
    expect(keptRanges(s)).toEqual([[12_000, 48_000]])
  })

  it('a move that would keep less than 100 ms is refused', () => {
    // Only 59 900 → 60 000 kept: the start cannot cut into it.
    const s = structuredClone(cases[6].state)
    expect(setEnd(s, 59_950)).toBe(s)
  })
})

describe('sound', () => {
  it('touching a separate track goes to separate tracks', () => {
    const s = raw()
    expect(s.audio.mode).toBe('original')
    const voice = setGain(s, 'voice', 0.5)
    expect(voice.audio.mode).toBe('separate')
    expect(voice.audio.voice.gain).toBe(0.5)
    expect(setMuted(s, 'mic', true).audio.mode).toBe('separate')
  })

  it('touching the mix keeps the mode', () => {
    const s = raw()
    const mix = setGain(s, 'mix', 0.5)
    expect(mix.audio.mode).toBe('original')
    expect(mix.audio.mix.gain).toBe(0.5)
    expect(setMuted(setAudioMode(s, 'separate'), 'mix', true).audio.mode).toBe('separate')
  })

  it('bounds the gains to 0..2', () => {
    const s = raw()
    expect(setGain(s, 'mix', 3).audio.mix.gain).toBe(2)
    expect(setGain(s, 'mix', -1).audio.mix.gain).toBe(0)
    expect(setGain(s, 'mix', Number.NaN)).toBe(s)
  })

  it('the mode in use follows the tracks of the clip', () => {
    expect(activeMode('separate', ['mix'])).toBe('original')
    expect(activeMode('original', ['game', 'voice'])).toBe('separate')
    expect(activeMode('original', ['mix', 'game'])).toBe('original')
    expect(activeMode('separate', ['mix', 'game'])).toBe('separate')
  })

  it('the gains heard are those of the mode, muted at 0', () => {
    const s = setMuted(setGain(raw(), 'game', 1.5), 'voice', true)
    expect(effectiveGains(s.audio, ['mix', 'game', 'voice'])).toEqual({ mix: 0, game: 1.5, voice: 0 })
    const back = setGain(setAudioMode(s, 'original'), 'mix', 0.8)
    expect(effectiveGains(back.audio, ['mix', 'game', 'voice'])).toEqual({ mix: 0.8, game: 0, voice: 0 })
  })
})

describe('speed', () => {
  /// The raw clip split at 60 s.
  const halves = () => splitAt(raw(), 60_000)

  it('speedPieceAt offers the speed of a kept piece only', () => {
    // 12 s to 48 s kept, 48 s to 65 s removed, 65 s to 120 s kept.
    const s = mockup()
    expect(speedPieceAt(s, 20_000)).toBe(12_000)
    expect(speedPieceAt(s, 50_000)).toBeNull()
    expect(speedPieceAt(s, 70_000)).toBe(65_000)
    expect(speedPieceAt(s, s.end_ms)).toBe(65_000)
    expect(speedPieceAt(s, 5_000)).toBeNull()
  })

  it('setSpeed stores a piece start and drops speed 1', () => {
    const s = setSpeed(halves(), 60_000, 2)
    expect(s.speeds).toEqual([{ start_ms: 60_000, speed: 2 }])
    expect(speedOf(s, 60_000)).toBe(2)
    expect(speedOf(s, 0)).toBe(1)
    const both = setSpeed(s, 0, 0.5)
    expect(both.speeds).toEqual([
      { start_ms: 0, speed: 0.5 },
      { start_ms: 60_000, speed: 2 },
    ])
    expect(setSpeed(both, 60_000, 1).speeds).toEqual([{ start_ms: 0, speed: 0.5 }])
    // The same speed, a speed not offered, a start that is no piece's: nothing.
    expect(setSpeed(s, 60_000, 2)).toBe(s)
    expect(setSpeed(s, 60_000, 5)).toBe(s)
    expect(setSpeed(s, 30_000, 2)).toBe(s)
  })

  it('the timeline length follows speeds', () => {
    const s = setSpeed(halves(), 60_000, 2)
    expect(speedSpans(s)).toEqual([{ from: 60_000, to: 120_000, speed: 2 }])
    expect(outputLength(s)).toBe(60_000 + 30_000)
    expect(outputLength(setSpeed(s, 0, 0.25))).toBe(240_000 + 30_000)
    // A removed piece counts for nothing, whatever its speed.
    expect(outputLength(toggleRemoved(s, 1))).toBe(60_000)
  })

  it('a split inside a piece gives both halves its speed', () => {
    const s = splitAt(setSpeed(halves(), 60_000, 2), 90_000)
    expect(s.speeds).toEqual([
      { start_ms: 60_000, speed: 2 },
      { start_ms: 90_000, speed: 2 },
    ])
  })

  it('moving the start keeps the speed of the first piece on the new start', () => {
    const s = setSpeed(halves(), 0, 0.5)
    expect(setStart(s, 10_000).speeds).toEqual([{ start_ms: 10_000, speed: 0.5 }])
    // Into the second piece: its speed is the first piece's now.
    const second = setSpeed(s, 60_000, 3)
    expect(setStart(second, 70_000).speeds).toEqual([{ start_ms: 70_000, speed: 3 }])
    // Earlier than the start: the first piece grows, its speed with it.
    const later = setStart(s, 10_000)
    expect(setStart(later, 2_000).speeds).toEqual([{ start_ms: 2_000, speed: 0.5 }])
  })

  it('the speed of a piece gone with the end goes too', () => {
    const s = setSpeed(halves(), 60_000, 2)
    expect(setEnd(s, 50_000).speeds).toEqual([])
    // Every speed left starts a piece of the clip.
    for (const next of [setEnd(s, 50_000), setStart(s, 65_000), splitAt(s, 30_000), toggleRemoved(s, 0)]) {
      const starts = pieces(next).map((p) => p.from)
      for (const { start_ms } of next.speeds) expect(starts).toContain(start_ms)
    }
  })
})

describe('look and sound settings', () => {
  it('setLook keeps the values and the name, the same state when nothing changes', () => {
    const s = raw()
    const values = { ...s.look, contrast: 0.2 }
    const next = setLook(s, values, 'Mine')
    expect(next.look).toEqual(values)
    expect(next.look_name).toBe('Mine')
    expect(setLook(next, { ...values }, 'Mine')).toBe(next)
  })

  it('setFades sets both fades to one of the five values', () => {
    const s = setFades(raw(), 500)
    expect([s.fade_in_ms, s.fade_out_ms]).toEqual([500, 500])
    expect(setFades(s, 500)).toBe(s)
    expect(setFades(s, 300)).toBe(s)
    expect(setFades(s, 0).fade_out_ms).toBe(0)
  })

  it('setNormalize turns the normalisation on and off', () => {
    const s = setNormalize(raw(), true)
    expect(s.normalize).toBe(true)
    expect(setNormalize(s, true)).toBe(s)
    expect(setNormalize(s, false).normalize).toBe(false)
  })
})

describe('format and quality', () => {
  it('sets them', () => {
    const s = setFormat(raw(), { kind: 'vertical_crop', center_x: 0.5 })
    expect(s.format).toEqual({ kind: 'vertical_crop', center_x: 0.5 })
    expect(setQuality(s, 'precise').quality).toBe('precise')
  })

  it('forgets the preset of another format, keeps it for a new frame', () => {
    const chosen = { ...raw(), preset: 'Original' }
    expect(setFormat(chosen, { kind: 'vertical_blur' }).preset).toBeNull()
    const crop = { x: 0, y: 0, w: 100, h: 100 }
    expect(setFormat(chosen, { kind: 'original', crop }).preset).toBe('Original')
    expect(setPreset(chosen, null).preset).toBeNull()
    expect(setPreset(chosen, 'Original')).toBe(chosen)
  })

  it('gives the same state for the same format', () => {
    const s = setFormat(raw(), { kind: 'vertical_crop', center_x: 0.5 })
    expect(setFormat(s, { kind: 'vertical_crop', center_x: 0.5 })).toBe(s)
    expect(setFormat(raw(), { kind: 'original', crop: null }).format).toEqual({ kind: 'original', crop: null })
  })
})

describe('format names', () => {
  it('names the usual proportions', () => {
    expect(aspectName(3440, 1440)).toBe('21:9')
    expect(aspectName(2560, 1080)).toBe('21:9')
    expect(aspectName(1920, 1080)).toBe('16:9')
    expect(aspectName(1280, 720)).toBe('16:9')
    expect(aspectName(1920, 1200)).toBe('16:10')
    expect(aspectName(1024, 768)).toBe('4:3')
    expect(aspectName(5120, 1440)).toBe('32:9')
    expect(aspectName(1080, 1080)).toBe('1:1')
    expect(aspectName(1000, 700)).toBe('1000×700')
    expect(aspectName(0, 0)).toBe('')
  })

  it('labels the format of the preview', () => {
    expect(formatTag({ kind: 'original', crop: null }, 3440, 1440)).toBe('Original 21:9')
    expect(formatTag({ kind: 'original', crop: { x: 0, y: 0, w: 1920, h: 1080 } }, 3440, 1440)).toBe(
      'Original · cropped 16:9',
    )
    expect(formatTag({ kind: 'vertical_crop', center_x: 0.5 }, 3440, 1440)).toBe('Vertical 9:16 · crop')
    expect(formatTag({ kind: 'vertical_blur' }, 3440, 1440)).toBe('Vertical 9:16 · blurred background')
  })

  it('labels the format of the preview in French', () => {
    speak('fr')
    try {
      expect(formatTag({ kind: 'original', crop: { x: 0, y: 0, w: 1920, h: 1080 } }, 3440, 1440)).toBe(
        'Original · rogné 16:9',
      )
      expect(formatTag({ kind: 'vertical_blur' }, 3440, 1440)).toBe('Vertical 9:16 · fond flou')
    } finally {
      speak('en')
    }
  })
})

describe('History', () => {
  it('rewrites every state without a step: a deleted look name is gone from the past too', () => {
    type S = { look_name: string | null; n: number } | null
    const h = new History<S>(null)
    h.push({ look_name: 'Mine', n: 1 })
    h.push({ look_name: 'Mine', n: 2 })
    h.push({ look_name: 'Vivid', n: 3 })
    h.undo()
    h.rewrite((s) => (s ? withoutLookName(s, 'Mine') : s))
    expect(h.present).toEqual({ look_name: null, n: 2 })
    expect([h.canUndo, h.canRedo]).toEqual([true, true])
    expect(h.undo()).toEqual({ look_name: null, n: 1 })
    expect(h.undo()).toBeNull()
    h.redo()
    h.redo()
    expect(h.redo()).toEqual({ look_name: 'Vivid', n: 3 })
    // A state that keeps its name is the same object.
    const kept = { look_name: 'Vivid', n: 4 }
    expect(withoutLookName(kept, 'Mine')).toBe(kept)
  })

  it('undoes and redoes', () => {
    const h = new History(0)
    h.push(1)
    h.push(2)
    h.push(3)
    expect(h.undo()).toBe(2)
    expect(h.undo()).toBe(1)
    expect(h.redo()).toBe(2)
    expect(h.present).toBe(2)
  })

  it('a new change empties the redo', () => {
    const h = new History('a')
    h.push('b')
    h.push('c')
    h.undo()
    expect(h.canRedo).toBe(true)
    h.push('d')
    expect(h.canRedo).toBe(false)
    expect(h.redo()).toBe('d')
    expect(h.undo()).toBe('b')
  })

  it('stops at both ends', () => {
    const h = new History('a')
    expect(h.canUndo).toBe(false)
    expect(h.undo()).toBe('a')
    expect(h.redo()).toBe('a')
  })

  it('keeps 100 states', () => {
    const h = new History(0)
    for (let i = 1; i <= 150; i++) h.push(i)
    let undone = 0
    while (h.canUndo) {
      h.undo()
      undone++
    }
    expect(undone).toBe(99)
    expect(h.present).toBe(51)
  })

  it('reset forgets everything', () => {
    const h = new History(0)
    h.push(1)
    h.reset(9)
    expect(h.present).toBe(9)
    expect(h.canUndo).toBe(false)
  })

  it('replace puts a state in place of the present one (steps merged)', () => {
    const h = new History(0)
    h.push(1)
    h.replace(2)
    h.replace(3)
    expect(h.present).toBe(3)
    expect(h.undo()).toBe(0)
    expect(h.redo()).toBe(3)
    expect(h.canRedo).toBe(false)
  })

  it('replace forgets what could be redone', () => {
    const h = new History(0)
    h.push(1)
    h.push(2)
    h.undo()
    h.replace(5)
    expect(h.canRedo).toBe(false)
    expect(h.undo()).toBe(0)
  })
})
