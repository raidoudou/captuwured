import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { History } from '../editor/edit'
import { LeaveQueue } from '../editor/leaving'
import imageEditorView from '../lib/fixtures/image_editor_view.json'
import type { ImageEditorView, ImageEditState } from '../lib/types'
import {
  addBlur,
  canBlur,
  dragZone,
  imageCrop,
  MAX_BLUR_ZONES,
  outputSize,
  PREVIEW_DELAY_MS,
  PreviewQueue,
  removeBlur,
  saveBeforeLeave,
  SaveQueue,
  setCrop,
  setImageLook,
  setOutput,
  setScale,
  tooLarge,
} from './imageEdit'

const view = imageEditorView as unknown as ImageEditorView

/// The raw screenshot of the fixture (2560 × 1440).
function raw(): ImageEditState {
  return { ...structuredClone(view.state), crop: null, blurs: [], scale: 'original', output: 'png', overlays: [] }
}

describe('the crop', () => {
  it('is rounded and kept inside the screenshot', () => {
    expect(imageCrop({ x: -10.4, y: 20.6, w: 800.2, h: 3000 }, 2560, 1440)).toEqual({ x: 0, y: 21, w: 800, h: 1419 })
    // Odd sizes are fine: a screenshot is not a video.
    expect(imageCrop({ x: 1, y: 1, w: 333, h: 111 }, 2560, 1440)).toEqual({ x: 1, y: 1, w: 333, h: 111 })
  })

  it('of the whole screenshot, or empty, is no crop', () => {
    expect(imageCrop({ x: 0, y: 0, w: 2560, h: 1440 }, 2560, 1440)).toBeNull()
    expect(imageCrop({ x: 0, y: 0, w: 9000, h: 9000 }, 2560, 1440)).toBeNull()
    expect(imageCrop({ x: 100, y: 100, w: 0, h: 50 }, 2560, 1440)).toBeNull()
  })

  it('makes a new state, or the same one when nothing changes', () => {
    const s = raw()
    const cropped = setCrop(s, { x: 320, y: 0, w: 1920, h: 1080 })
    expect(cropped).not.toBe(s)
    expect(cropped.crop).toEqual({ x: 320, y: 0, w: 1920, h: 1080 })
    expect(setCrop(cropped, { x: 320, y: 0, w: 1920, h: 1080 })).toBe(cropped)
    expect(setCrop(cropped, null).crop).toBeNull()
    expect(setCrop(s, { x: 0, y: 0, w: 2560, h: 1440 })).toBe(s)
  })

  it('gives the size of the copy with the scale, rounded as the core does', () => {
    const s = setCrop(raw(), { x: 0, y: 0, w: 1921, h: 1081 })
    expect(outputSize(s)).toEqual({ width: 1921, height: 1081 })
    expect(outputSize(setScale(s, 'half'))).toEqual({ width: 961, height: 541 })
    expect(outputSize(setScale(s, 'third'))).toEqual({ width: 640, height: 360 })
    expect(outputSize(setScale(s, 'quarter'))).toEqual({ width: 480, height: 270 })
    expect(outputSize(setScale(s, 'double'))).toEqual({ width: 3842, height: 2162 })
    // A ×4 enlarged capture, doubled: too large; quartered: its own size.
    const huge = { ...raw(), source: { ...raw().source, width: 13760, height: 5760 } }
    expect(tooLarge(setScale(huge, 'double'))).toBe(true)
    expect(outputSize(setScale(huge, 'quarter'))).toEqual({ width: 3440, height: 1440 })
    expect(tooLarge(setScale(huge, 'quarter'))).toBe(false)
    expect(tooLarge(setOutput({ ...huge, crop: { x: 0, y: 0, w: 16384, h: 100 } }, 'webp'))).toBe(false)
  })
})

describe('the blur zones', () => {
  it('are drawn in any direction, inside the screenshot', () => {
    expect(dragZone({ x: 300, y: 200 }, { x: 100, y: 50 }, 2560, 1440)).toEqual({ x: 100, y: 50, w: 200, h: 150 })
    expect(dragZone({ x: 2500, y: 1400 }, { x: 2700, y: 1600 }, 2560, 1440)).toEqual({ x: 2500, y: 1400, w: 60, h: 40 })
  })

  it('are added and removed; a click is no zone', () => {
    const s = raw()
    const one = addBlur(s, { x: 10, y: 10, w: 100, h: 40 })
    expect(one.blurs).toEqual([{ x: 10, y: 10, w: 100, h: 40 }])
    expect(addBlur(one, { x: 50, y: 50, w: 3, h: 40 })).toBe(one)
    const two = addBlur(one, { x: 2500, y: 0, w: 200, h: 30.4 })
    expect(two.blurs[1]).toEqual({ x: 2500, y: 0, w: 60, h: 30 })
    expect(removeBlur(two, 0).blurs).toEqual([{ x: 2500, y: 0, w: 60, h: 30 }])
    expect(removeBlur(two, 5)).toBe(two)
  })

  it('are at most sixteen', () => {
    let s = raw()
    for (let i = 0; i < MAX_BLUR_ZONES; i++) s = addBlur(s, { x: i * 20, y: 0, w: 10, h: 10 })
    expect(s.blurs).toHaveLength(MAX_BLUR_ZONES)
    expect(canBlur(s)).toBe(false)
    expect(addBlur(s, { x: 0, y: 100, w: 50, h: 50 })).toBe(s)
  })
})

describe('the look, the size and the file', () => {
  it('make a new state only when they change', () => {
    const s = raw()
    const cinema = view.looks.find((l) => l.name === 'Cinema')!
    const looked = setImageLook(s, cinema.values, 'Cinema')
    expect(looked.look_name).toBe('Cinema')
    expect(setImageLook(looked, cinema.values, 'Cinema')).toBe(looked)
    expect(setScale(s, 'original')).toBe(s)
    expect(setScale(s, 'half').scale).toBe('half')
    expect(setOutput(s, 'png')).toBe(s)
    expect(setOutput(s, 'jpeg').output).toBe('jpeg')
  })
})

describe('undo and redo', () => {
  it('go through the states of the screenshot', () => {
    const s = raw()
    const history = new History<ImageEditState>(s)
    const cropped = setCrop(s, { x: 0, y: 0, w: 1280, h: 720 })
    history.push(cropped)
    const blurred = addBlur(cropped, { x: 10, y: 10, w: 50, h: 50 })
    history.push(blurred)
    expect(history.undo()).toBe(cropped)
    expect(history.undo()).toBe(s)
    expect(history.canUndo).toBe(false)
    expect(history.redo()).toBe(cropped)
    // A new change forgets what could be redone.
    history.push(setScale(cropped, 'half'))
    expect(history.canRedo).toBe(false)
    expect(history.undo()).toBe(cropped)
  })
})

describe('the saves', () => {
  it('are sent in order, and a refused save shows its message', async () => {
    const sent: ImageEditState[] = []
    const errors: (string | null)[] = []
    const saves = new SaveQueue(
      async (state) => {
        sent.push(state)
        // As the app refuses it: a `CommandError`.
        if (state.blurs.length > 0) throw { code: null, message: 'invalid edit: 17 blur zones, at most 16' }
      },
      (error) => errors.push(error),
    )
    const s = raw()
    saves.save(s)
    saves.save(addBlur(s, { x: 0, y: 0, w: 20, h: 20 }))
    await saves.flush()
    expect(sent).toHaveLength(2)
    expect(errors).toEqual([null, 'invalid edit: 17 blur zones, at most 16'])
  })

  it('soon: once the steps stop, or at once when flushed', async () => {
    vi.useFakeTimers()
    try {
      const sent: string[] = []
      const saves = new SaveQueue(
        async (state) => void sent.push(state.scale),
        () => {},
      )
      saves.soon(setScale(raw(), 'half'))
      saves.soon(setScale(raw(), 'third'))
      await vi.advanceTimersByTimeAsync(100)
      expect(sent).toEqual([])
      await saves.flush()
      expect(sent).toEqual(['third'])
      saves.soon(setScale(raw(), 'quarter'))
      await vi.advanceTimersByTimeAsync(1000)
      expect(sent).toEqual(['third', 'quarter'])
    } finally {
      vi.useRealTimers()
    }
  })

  it('a change then the page closes at once: the save is sent before the leave', async () => {
    vi.useFakeTimers()
    try {
      const log: string[] = []
      const saves = new SaveQueue(
        async (state) => void log.push(`save ${state.scale}`),
        () => {},
      )
      const leaves = new LeaveQueue()
      // A slider step: its save waits for the steps to stop.
      saves.soon(setScale(raw(), 'half'))
      // The editor's own teardown, then the page's (`editor_leave`).
      saveBeforeLeave(saves, leaves)
      leaves.leave(async () => void log.push('leave'))
      await leaves.settled()
      expect(log).toEqual(['save half', 'leave'])
      // Nothing left to send once the session is closed.
      await vi.advanceTimersByTimeAsync(1000)
      expect(log).toEqual(['save half', 'leave'])
    } finally {
      vi.useRealTimers()
    }
  })
})

describe('the exact preview', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('the preview is asked once per burst of changes', async () => {
    const asked: ImageEditState[] = []
    const shown: string[] = []
    const queue = new PreviewQueue(
      async (state) => {
        asked.push(state)
        return `preview-${asked.length}.jpg`
      },
      (url) => shown.push(url),
      () => {},
    )
    let s = raw()
    for (let i = 0; i < 6; i++) {
      s = addBlur(s, { x: i * 20, y: 0, w: 10, h: 10 })
      queue.change(s)
      await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS / 2)
    }
    expect(asked).toHaveLength(0)
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS)
    expect(asked).toEqual([s])
    expect(shown).toEqual(['preview-1.jpg'])

    // An overlay or the file changes nothing of the preview: not asked again.
    queue.change(setOutput({ ...s, overlays: [{ content: { kind: 'game_date' }, x: 0.5, y: 0.5, width: 0.3, opacity: 1 }] }, 'webp'))
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS * 2)
    expect(asked).toHaveLength(1)

    // Another burst: asked again, once.
    queue.change(setScale(s, 'half'))
    queue.change(setScale(s, 'quarter'))
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS)
    expect(asked.map((a) => a.scale)).toEqual(['original', 'quarter'])
    queue.dispose()
  })

  it('never has two questions in flight, and asks the latest state after the one running', async () => {
    const answers: ((url: string) => void)[] = []
    const asked: ImageEditState[] = []
    const shown: string[] = []
    let running = 0
    let most = 0
    const queue = new PreviewQueue(
      (state) => {
        asked.push(state)
        most = Math.max(most, ++running)
        return new Promise<string>((resolve) =>
          answers.push((url) => {
            running--
            resolve(url)
          }),
        )
      },
      (url) => shown.push(url),
      () => {},
    )
    queue.change(setScale(raw(), 'half'))
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS)
    expect(asked).toHaveLength(1)
    // Two more bursts while the first preview is being made: held.
    queue.change(setScale(raw(), 'third'))
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS)
    queue.change(setScale(raw(), 'quarter'))
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS * 3)
    expect(asked).toHaveLength(1)
    answers[0]('half.jpg')
    await vi.advanceTimersByTimeAsync(0)
    // Then only the latest is asked.
    expect(asked.map((a) => a.scale)).toEqual(['half', 'quarter'])
    answers[1]('quarter.jpg')
    await vi.advanceTimersByTimeAsync(0)
    expect(most).toBe(1)
    expect(shown.at(-1)).toBe('quarter.jpg')
    // Back to the state shown (quarter) while another (half) runs: asked
    // again once that one ends, the preview shown being half's by then.
    queue.change(setScale(raw(), 'half'))
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS)
    queue.change(setScale(raw(), 'quarter'))
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS)
    answers[2]('half-again.jpg')
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS)
    expect(asked.map((a) => a.scale)).toEqual(['half', 'quarter', 'half', 'quarter'])
    expect(most).toBe(1)
  })

  it('tells a failure, and asks again at the next change', async () => {
    const errors: unknown[] = []
    const shown: string[] = []
    let fail = true
    const queue = new PreviewQueue(
      async () => {
        if (fail) throw 'no preview'
        return 'ok.jpg'
      },
      (url) => shown.push(url),
      (e) => errors.push(e),
    )
    const s = setScale(raw(), 'half')
    queue.change(s)
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS)
    expect(errors).toEqual(['no preview'])
    fail = false
    // The same state again (« Undo » back to it): asked again.
    queue.change(s)
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS)
    expect(shown).toEqual(['ok.jpg'])
  })

  it('asks nothing once the page is gone', async () => {
    const ask = vi.fn(async () => 'x.jpg')
    const queue = new PreviewQueue(ask, () => {}, () => {})
    queue.change(setScale(raw(), 'half'))
    queue.dispose()
    await vi.advanceTimersByTimeAsync(PREVIEW_DELAY_MS * 2)
    expect(ask).not.toHaveBeenCalled()
  })
})
