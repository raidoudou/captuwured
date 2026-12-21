import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import * as api from '../lib/api'
import { speak, spaces } from '../lib/testLanguage'
import type { EditState, Overlay } from '../lib/types'
import {
  addOverlay,
  captureDate,
  cssHex,
  drawLayer,
  gameDateText,
  hitTest,
  imagedLayer,
  imageMissing,
  keyed,
  MAX_OVERLAYS,
  newGameDate,
  newImage,
  newText,
  outputFrame,
  whileSliding,
  OVERLAY_IMAGE,
  overlayBox,
  overlayText,
  placed,
  removeOverlay,
  sized,
  swatches,
  updateOverlay,
  withLayer,
} from './overlays'

/// A 2D context that records what is drawn; a text is as wide as half its
/// font size a character.
class FakeContext {
  font = '10px sans-serif'
  fillStyle = '#000000'
  globalAlpha = 1
  shadowColor = 'transparent'
  shadowBlur = 0
  shadowOffsetX = 0
  shadowOffsetY = 0
  textAlign = 'start'
  textBaseline = 'alphabetic'
  drawn: { op: string; args: unknown[]; font: string; fill: string; alpha: number; shadow: string }[] = []
  private saved: Partial<FakeContext>[] = []

  measureText(text: string): { width: number } {
    const px = Number(/([\d.]+)px/.exec(this.font)![1])
    return { width: text.length * px * 0.5 }
  }
  private record(op: string, args: unknown[]): void {
    this.drawn.push({ op, args, font: this.font, fill: this.fillStyle, alpha: this.globalAlpha, shadow: this.shadowColor })
  }
  fillText(...args: unknown[]): void {
    this.record('fillText', args)
  }
  drawImage(...args: unknown[]): void {
    this.record('drawImage', args)
  }
  save(): void {
    const { font, fillStyle, globalAlpha, shadowColor, shadowBlur, shadowOffsetX, shadowOffsetY } = this
    this.saved.push({ font, fillStyle, globalAlpha, shadowColor, shadowBlur, shadowOffsetX, shadowOffsetY })
  }
  restore(): void {
    Object.assign(this, this.saved.pop())
  }
}

/// `OffscreenCanvas` as the window has it: its PNG says its size.
class FakeCanvas {
  static made: FakeCanvas[] = []
  context = new FakeContext()
  constructor(
    public width: number,
    public height: number,
  ) {
    FakeCanvas.made.push(this)
  }
  getContext(): FakeContext {
    return this.context
  }
  async convertToBlob(options?: { type?: string }): Promise<Blob> {
    expect(options?.type).toBe('image/png')
    const bytes = new Uint8Array(33)
    bytes.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52])
    new DataView(bytes.buffer).setUint32(16, this.width)
    new DataView(bytes.buffer).setUint32(20, this.height)
    return new Blob([bytes], { type: 'image/png' })
  }
}

/// (width, height) of the PNG `png`, read in its header.
function pngSize(png: Uint8Array): [number, number] {
  expect([...png.slice(0, 8)]).toEqual([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
  const view = new DataView(png.buffer, png.byteOffset)
  return [view.getUint32(16), view.getUint32(20)]
}

const DATE = captureDate('2026-12-16 21:14:03')
const image = { naturalWidth: 200, naturalHeight: 100 } as HTMLImageElement
const env = { game: 'Valorant', date: DATE, images: new Map([['logo.png', image]]) }
const text = (change: Partial<Extract<Overlay['content'], { kind: 'text' }>> = {}, place: Partial<Overlay> = {}): Overlay => ({
  content: { kind: 'text', text: 'GG', font: 'Impact', bold: false, color: '#FFD400', shadow: false, ...change },
  x: 0.5,
  y: 0.5,
  width: 0.25,
  opacity: 1,
  ...place,
})

beforeEach(() => {
  FakeCanvas.made = []
  vi.stubGlobal('OffscreenCanvas', FakeCanvas)
})

afterEach(() => {
  vi.unstubAllGlobals()
  speak('en')
})

describe('drawLayer', () => {
  it('drawLayer gives a PNG of the asked size', async () => {
    const png = await drawLayer([text()], 1280, 720, env)
    expect(png).not.toBeNull()
    expect(pngSize(png!)).toEqual([1280, 720])
    expect(FakeCanvas.made.map((c) => [c.width, c.height])).toEqual([[1280, 720]])
    // The text fills its width (a quarter of 1280), centred where placed.
    const [drawn] = FakeCanvas.made[0].context.drawn
    expect(drawn.op).toBe('fillText')
    expect(drawn.args).toEqual(['GG', 640, 360])
    expect(drawn.font).toBe('normal 320px "Impact"')
    expect(drawn.fill).toBe('#FFD400')
  })

  it('drawLayer of no overlay is null', async () => {
    expect(await drawLayer([], 1280, 720, env)).toBeNull()
    expect(FakeCanvas.made).toEqual([])
  })

  it('draws each overlay with its opacity, bold, shadow and image', async () => {
    const overlays = [
      text({ bold: true, shadow: true }, { opacity: 0.5 }),
      { content: { kind: 'image', file: 'logo.png' }, x: 0.25, y: 0.25, width: 0.5, opacity: 0.8 } as Overlay,
      { content: { kind: 'image', file: 'gone.png' }, x: 0.5, y: 0.5, width: 0.5, opacity: 1 } as Overlay,
    ]
    const png = await drawLayer(overlays, 1000, 500, env)
    expect(pngSize(png!)).toEqual([1000, 500])
    const drawn = FakeCanvas.made[0].context.drawn
    expect(drawn).toHaveLength(2)
    expect(drawn[0]).toMatchObject({ op: 'fillText', alpha: 0.5, font: 'bold 250px "Impact"' })
    // A soft dark shadow, for reading over any picture.
    expect(drawn[0].shadow).toMatch(/^rgba\(0, 0, 0, 0\.\d+\)$/)
    // The image keeps its proportions: 500 × 250, centred on (250, 125).
    expect(drawn[1]).toMatchObject({ op: 'drawImage', alpha: 0.8, args: [image, 0, 0, 500, 250] })
  })

  it('game and date use the capture date in the app language', async () => {
    expect(DATE).toEqual(new Date(2026, 11, 16, 21, 14, 3))
    expect(spaces(gameDateText('Valorant', DATE))).toBe('Valorant · December 16, 2026')
    speak('fr')
    expect(spaces(gameDateText('Valorant', DATE))).toBe('Valorant · 16 décembre 2026')
    const png = await drawLayer([newGameDate()], 1920, 1080, env)
    expect(pngSize(png!)).toEqual([1920, 1080])
    const [drawn] = FakeCanvas.made[0].context.drawn
    expect(spaces(String(drawn.args[0]))).toBe('Valorant · 16 décembre 2026')
    // Without a game: the date alone.
    expect(spaces(gameDateText('', DATE))).toBe('16 décembre 2026')
  })
})

describe('placing', () => {
  it('gives the box of each overlay and finds the one under a point', () => {
    const g = new FakeContext()
    // 0.25 of 1280: 320 wide; "GG" at 320 px is 320 wide, 1.25 lines high.
    const box = overlayBox(g, text(), 1280, 720, env)
    expect(box).toEqual({ x: 480, y: 160, w: 320, h: 400 })
    const logo: Overlay = { content: { kind: 'image', file: 'logo.png' }, x: 0.5, y: 0.5, width: 0.1, opacity: 1 }
    expect(overlayBox(g, logo, 1280, 720, env)).toEqual({ x: 576, y: 328, w: 128, h: 64 })
    // The last drawn is the one on top.
    const boxes = [box, overlayBox(g, logo, 1280, 720, env)]
    expect(hitTest(boxes, 640, 360)).toBe(1)
    expect(hitTest(boxes, 500, 200)).toBe(0)
    expect(hitTest(boxes, 10, 10)).toBeNull()
  })

  it('tells an image overlay that cannot be shown (the preview marks it)', () => {
    expect(imageMissing(newImage('logo.png'), env)).toBe(false)
    expect(imageMissing(newImage('gone.png'), env)).toBe(true)
    const empty = { ...env, images: new Map([['logo.png', { naturalWidth: 0, naturalHeight: 0 } as HTMLImageElement]]) }
    expect(imageMissing(newImage('logo.png'), empty)).toBe(true)
    expect(imageMissing(text(), env)).toBe(false)
    expect(imageMissing(newGameDate(), env)).toBe(false)
  })

  it('places the layer on the output frame of the preview', () => {
    const box = { width: 640, height: 360 }
    expect(outputFrame({ kind: 'original', crop: null }, 1280, 720, box)).toEqual({ x: 0, y: 0, w: 640, h: 360 })
    expect(outputFrame({ kind: 'original', crop: { x: 100, y: 50, w: 640, h: 360 } }, 1280, 720, box)).toEqual({
      x: 50,
      y: 25,
      w: 320,
      h: 180,
    })
    // The 9:16 frame of 1280 × 720: 404 wide, at the left edge.
    expect(outputFrame({ kind: 'vertical_crop', center_x: 0 }, 1280, 720, box)).toEqual({ x: 0, y: 0, w: 202, h: 360 })
    expect(outputFrame({ kind: 'vertical_blur' }, 1280, 720, { width: 180, height: 320 })).toEqual({ x: 0, y: 0, w: 180, h: 320 })
    // While the vertical frame is dragged, what is drawn on it follows.
    const dragged = whileSliding({ kind: 'vertical_crop', center_x: 0 }, 1)
    expect(dragged).toEqual({ kind: 'vertical_crop', center_x: 1 })
    expect(outputFrame(dragged, 1280, 720, box).x).toBeGreaterThan(400)
    const still = { kind: 'vertical_crop', center_x: 0.3 } as const
    expect(whileSliding(still, null)).toBe(still)
    // Another format has no frame to drag.
    const whole = { kind: 'original', crop: null } as const
    expect(whileSliding(whole, 0.7)).toBe(whole)
  })

  it('moves and sizes inside the frame, by 1 % with the arrows (10 % with Shift)', () => {
    const o = text()
    expect(placed(o, 1.4, -0.2)).toMatchObject({ x: 1, y: 0 })
    expect(sized(o, 0)).toMatchObject({ width: 0.02 })
    expect(sized(o, 3)).toMatchObject({ width: 1 })
    expect(keyed(o, 'ArrowLeft', false, 'move')).toMatchObject({ x: 0.49, y: 0.5 })
    expect(keyed(o, 'ArrowDown', true, 'move')).toMatchObject({ x: 0.5, y: 0.6 })
    expect(keyed(o, 'ArrowRight', false, 'size')).toMatchObject({ width: 0.26 })
    expect(keyed(o, 'ArrowLeft', true, 'size')).toMatchObject({ width: 0.15 })
    expect(keyed(o, 'Enter', false, 'move')).toBeNull()
    // The steps land on whole hundredths (no 0.30000000000000004).
    expect(keyed({ ...o, x: 0.2 }, 'ArrowRight', true, 'move')!.x).toBe(0.3)
  })
})

describe('the edit', () => {
  const edit = { overlays: [] } as unknown as EditState

  it('adds at most eight overlays, changes and removes them', () => {
    let next = addOverlay(edit, newText())
    expect(next.overlays).toHaveLength(1)
    expect(next.overlays[0].content).toMatchObject({ kind: 'text', font: 'Segoe UI', color: '#FFFFFF' })
    next = addOverlay(next, newImage('logo.png'))
    expect(next.overlays[1].content).toEqual({ kind: 'image', file: 'logo.png' })
    const full = { ...edit, overlays: Array.from({ length: MAX_OVERLAYS }, () => newText()) }
    expect(addOverlay(full, newGameDate())).toBe(full)
    const changed = updateOverlay(next, 0, { opacity: 0.4 })
    expect(changed.overlays[0].opacity).toBe(0.4)
    expect(next.overlays[0].opacity).toBe(1)
    expect(removeOverlay(changed, 0).overlays.map((o) => o.content.kind)).toEqual(['image'])
    expect(removeOverlay(changed, 5)).toBe(changed)
  })

  it('takes a typed text as the core does: one line, never empty', () => {
    expect(overlayText('GG')).toBe('GG')
    expect(overlayText(' GG ')).toBe(' GG ')
    expect(overlayText('G\tG\u0007\u007f\u0085')).toBe('GG')
    expect(overlayText('')).toBeNull()
    expect(overlayText('\t\r\n')).toBeNull()
    // The default text is one the core takes.
    const content = newText().content
    expect(content.kind === 'text' && overlayText(content.text)).toBe(content.kind === 'text' && content.text)
  })

  it('offers the eight colours, the accent of the theme as its hex', () => {
    expect(cssHex('rgb(58, 123, 213)')).toBe('#3A7BD5')
    expect(cssHex(' #3a7bd5 ')).toBe('#3A7BD5')
    expect(cssHex('#abc')).toBe('#AABBCC')
    expect(cssHex('rgba(1, 2, 3, 0.5)')).toBe('#010203')
    expect(cssHex('teal')).toBeNull()
    expect(swatches('#3A7BD5').map((s) => s.color)).toEqual([
      '#FFFFFF',
      '#000000',
      '#3A7BD5',
      '#FFD400',
      '#E81123',
      '#16C60C',
      '#00B7C3',
      '#E3008C',
    ])
  })
})

describe('the export', () => {
  it('a stale layer is redrawn after overlay_size', async () => {
    const items = await api.libraryList()
    const clip = items.find((i) => i.kind === 'clip')!
    const view = await api.editorLoad(clip.id)
    const edit: EditState = { ...view.state, quality: 'precise', overlays: [newGameDate()] }
    const plan = await api.editorPlan(clip.id, edit, 'Original')
    // The first size asked is that of before a change of crop: the app
    // refuses the layer drawn at it, which is drawn again at the new one.
    // Refused twice: the second refusal is the answer.
    const always = withLayer({
      size: async () => ({ ...plan, width: 64, height: 36 }),
      draw: (width, height) => drawLayer(edit.overlays, width, height, env),
      put: api.editorOverlayPut,
      run: () => api.editorExport(clip.id, edit, 'Original', 'stamped again'),
    })
    await expect(always.catch((e: unknown) => api.errorCode(e))).resolves.toBe(api.OVERLAY_SIZE)

    const sizes = [{ ...plan, width: 640, height: 360 }, plan]
    const drawn: [number, number][] = []
    const name = await withLayer({
      size: async () => sizes.shift()!,
      draw: async (width, height) => {
        drawn.push([width, height])
        return drawLayer(edit.overlays, width, height, env)
      },
      put: api.editorOverlayPut,
      run: () => api.editorExport(clip.id, edit, 'Original', 'stamped'),
    })
    expect(name).toBe('stamped')
    expect(drawn).toEqual([
      [640, 360],
      [plan.width, plan.height],
    ])
    await api.editorExportCancel()
  })

  it('an unreadable image means no export', async () => {
    const overlays = [text(), newImage('logo.png'), newImage('gone.png'), newImage('logo.png')]
    const put = vi.fn(async (_png: Uint8Array | null) => {})
    const run = vi.fn(async () => 'stamped')
    const steps = (load: (file: string) => Promise<HTMLImageElement>) => ({
      size: async () => ({ width: 1280, height: 720, has_video: true }),
      draw: (width: number, height: number) => imagedLayer(overlays, width, height, load, () => env),
      put,
      run,
    })
    // The read of an image refused: no layer drawn, nothing sent, no export,
    // and the refusal names the image (the export panel shows `message`).
    const refused = withLayer(
      steps(async (file) => {
        if (file === 'gone.png') throw { code: null, message: "The image can't be read" }
        return image
      }),
    )
    await expect(refused).rejects.toEqual({
      code: OVERLAY_IMAGE,
      message: 'The image “gone.png” couldn\'t be read: The image can\'t be read',
    })
    expect(put).not.toHaveBeenCalled()
    expect(run).not.toHaveBeenCalled()
    expect(FakeCanvas.made).toEqual([])
    // An image read but not decoded: the same.
    const empty = { naturalWidth: 0, naturalHeight: 0 } as HTMLImageElement
    await expect(withLayer(steps(async (file) => (file === 'gone.png' ? empty : image)))).rejects.toMatchObject({
      code: OVERLAY_IMAGE,
    })
    expect(run).not.toHaveBeenCalled()

    // Every image read (each once): drawn, sent, exported.
    const load = vi.fn(async () => image)
    const readable = { ...env, images: new Map([['logo.png', image], ['gone.png', image]]) }
    const done = await withLayer({
      ...steps(load),
      draw: (width, height) => imagedLayer(overlays, width, height, load, () => readable),
    })
    expect(done).toBe('stamped')
    expect(load.mock.calls).toEqual([['logo.png'], ['gone.png']])
    expect(put).toHaveBeenCalledTimes(1)
    expect(FakeCanvas.made[0].context.drawn.map((d) => d.op)).toEqual(['fillText', 'drawImage', 'drawImage', 'drawImage'])
  })

  it('sends no layer for a copy without picture', async () => {
    const put = vi.fn(async (_png: Uint8Array | null) => {})
    const draw = vi.fn(async () => new Uint8Array(1))
    const done = await withLayer({
      size: async () => ({ width: 0, height: 0, has_video: false }),
      draw,
      put,
      run: async () => 'sound',
    })
    expect(done).toBe('sound')
    expect(draw).not.toHaveBeenCalled()
    expect(put).toHaveBeenCalledWith(null)
  })
})
