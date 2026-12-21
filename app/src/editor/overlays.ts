// The overlays of a copy: texts, logos and the game and date, placed on the
// output frame (`x`, `y`: their centre, `width`: a share of the frame's,
// from 0 to 1). The page draws them itself, with the canvas: on the preview
// (`OverlayLayer`) and, for the export, once in a transparent PNG of the
// exact size of the copy (`drawLayer`), which the app lays over every
// picture (`overlay` of FFmpeg). Both use `drawOverlay`: what is seen is
// what is exported. No font is shipped: the six are those of Windows.

import { errorCode, errorText, OVERLAY_SIZE } from '../lib/api'
import { intl, t } from '../lib/i18n.svelte'
import type { EditFormat, Overlay, OverlayContent } from '../lib/types'
import { fitCrop, verticalFrame } from './frame'

/// At most this many overlays (`MAX_OVERLAYS` of the core).
export const MAX_OVERLAYS = 8
/// The most characters of a text (`MAX_OVERLAY_TEXT`).
export const MAX_TEXT = 200
/// The narrowest overlay, as a share of the width of the frame.
export const MIN_WIDTH = 0.02
/// The fonts of a text (`OVERLAY_FONTS`), all shipped with Windows.
export const FONTS = ['Segoe UI', 'Segoe UI Black', 'Bahnschrift', 'Consolas', 'Georgia', 'Impact'] as const

/// The colours of a text besides the accent of the theme: data of the
/// overlay, drawn on the picture, not colours of the interface.
const COLOURS = {
  white: '#FFFFFF',
  black: '#000000',
  yellow: '#FFD400',
  red: '#E81123',
  green: '#16C60C',
  cyan: '#00B7C3',
  magenta: '#E3008C',
} as const

export type Swatch = 'white' | 'black' | 'accent' | 'yellow' | 'red' | 'green' | 'cyan' | 'magenta'

/// Arrow keys: 1 % of the frame (10 % with Shift).
const STEP = 0.01
/// The height of a line of text, for a font size of 1.
const LINE = 1.25
/// The size the texts are measured at.
const REF_PX = 100

/// What an overlay is drawn with besides its place.
export interface OverlayEnv {
  /// The game of the clip, and the local date of its capture.
  game: string
  date: Date
  /// The overlay images, by file name, loaded.
  images: Map<string, HTMLImageElement>
}

/// A box in pixels of the frame, from its top-left corner.
export interface Box {
  x: number
  y: number
  w: number
  h: number
}

/// What `drawOverlay` needs of a 2D context (the canvas of the window or
/// an `OffscreenCanvas`).
export type Painter = Pick<
  CanvasRenderingContext2D,
  | 'font'
  | 'fillStyle'
  | 'globalAlpha'
  | 'shadowColor'
  | 'shadowBlur'
  | 'shadowOffsetX'
  | 'shadowOffsetY'
  | 'textAlign'
  | 'textBaseline'
  | 'measureText'
  | 'fillText'
  | 'drawImage'
  | 'save'
  | 'restore'
>

const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, Number.isFinite(n) ? n : lo))
/// On whole ten-thousandths: steps of 1 % add up without float dust.
const tidy = (n: number) => Math.round(n * 10_000) / 10_000

/// The local time `taken_at` of a media (`"YYYY-MM-DD HH:MM:SS"`).
export function captureDate(takenAt: string): Date {
  const m = /^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2}):(\d{2})/.exec(takenAt)
  if (!m) return new Date(Number.NaN)
  const [y, mo, d, h, mi, s] = m.slice(1).map(Number)
  return new Date(y, mo - 1, d, h, mi, s)
}

/// « Valorant · 16 décembre 2026 »: the game and the day, as the language
/// in use writes a date.
export function gameDateText(game: string, date: Date): string {
  const day = Number.isNaN(date.getTime())
    ? ''
    : intl((code) => new Intl.DateTimeFormat(code, { dateStyle: 'long' })).format(date)
  if (!game.trim()) return day
  if (!day) return game
  return t('editor.overlay.game_date_text', { game, date: day })
}

/// A text, as it is drawn: its words, font and colour.
interface Lettering {
  text: string
  family: string
  weight: string
  color: string
  shadow: boolean
}

function lettering(content: OverlayContent, env: OverlayEnv): Lettering | null {
  switch (content.kind) {
    case 'text':
      return {
        text: content.text,
        family: content.font,
        weight: content.bold ? 'bold' : 'normal',
        color: content.color,
        shadow: content.shadow,
      }
    case 'game_date':
      return { text: gameDateText(env.game, env.date), family: 'Segoe UI', weight: '600', color: COLOURS.white, shadow: true }
    case 'image':
      return null
  }
}

const fontOf = (l: Lettering, px: number) => `${l.weight} ${px}px "${l.family}"`

/// The image of an overlay, when it is loaded.
function imageOf(content: OverlayContent, env: OverlayEnv): HTMLImageElement | null {
  if (content.kind !== 'image') return null
  const image = env.images.get(content.file)
  return image && image.naturalWidth > 0 && image.naturalHeight > 0 ? image : null
}

/// Whether `overlay` is an image that is not loaded (its file gone or not
/// readable): the preview marks its place, the export refuses it.
export function imageMissing(overlay: Overlay, env: OverlayEnv): boolean {
  return overlay.content.kind === 'image' && imageOf(overlay.content, env) === null
}

/// The box of `overlay` on a `width` × `height` frame: its width as set,
/// its height that of its content (a line of text filling the width, the
/// image in its proportions; a square while the image is not loaded).
export function overlayBox(g: { font: string; measureText(text: string): { width: number } }, overlay: Overlay, width: number, height: number, env: OverlayEnv): Box {
  const w = clamp(overlay.width, MIN_WIDTH, 1) * width
  let h = w
  const l = lettering(overlay.content, env)
  if (l) {
    if (l.text.trim()) {
      g.font = fontOf(l, REF_PX)
      const measured = Math.max(g.measureText(l.text).width, 1)
      h = ((REF_PX * w) / measured) * LINE
    } else {
      h = w / 4
    }
  } else {
    const image = imageOf(overlay.content, env)
    if (image) h = (w * image.naturalHeight) / image.naturalWidth
  }
  return { x: overlay.x * width - w / 2, y: overlay.y * height - h / 2, w, h }
}

/// Draws `overlay` on a `width` × `height` frame, with its opacity (the
/// alpha of what is drawn). A text with a shadow gets a soft dark one, for
/// reading over any picture.
export function drawOverlay(g: Painter, overlay: Overlay, width: number, height: number, env: OverlayEnv): void {
  const box = overlayBox(g, overlay, width, height, env)
  g.save()
  g.globalAlpha = clamp(overlay.opacity, 0, 1)
  const l = lettering(overlay.content, env)
  if (l && l.text.trim()) {
    const px = box.h / LINE
    g.font = fontOf(l, px)
    g.textAlign = 'center'
    g.textBaseline = 'middle'
    g.fillStyle = l.color
    if (l.shadow) {
      g.shadowColor = 'rgba(0, 0, 0, 0.6)'
      g.shadowBlur = px * 0.15
      g.shadowOffsetX = 0
      g.shadowOffsetY = px * 0.04
    }
    g.fillText(l.text, overlay.x * width, overlay.y * height)
  } else {
    const image = imageOf(overlay.content, env)
    if (image) g.drawImage(image, box.x, box.y, box.w, box.h)
  }
  g.restore()
}

/// The layer of the export: `overlays` drawn on a transparent `width` ×
/// `height` picture, as a PNG; `null` when there is no overlay.
export async function drawLayer(
  overlays: Overlay[],
  width: number,
  height: number,
  ctx: { game: string; date: Date; images: Map<string, HTMLImageElement> },
): Promise<Uint8Array | null> {
  if (overlays.length === 0) return null
  const canvas = new OffscreenCanvas(width, height)
  const g = canvas.getContext('2d')
  if (!g) throw new Error('no 2D context for the overlay layer')
  for (const overlay of overlays) drawOverlay(g, overlay, width, height, ctx)
  const blob = await canvas.convertToBlob({ type: 'image/png' })
  return new Uint8Array(await blob.arrayBuffer())
}

/// Code of a layer not drawn because an overlay image could not be read
/// (a refusal of the page, as the `CommandError` of a command).
export const OVERLAY_IMAGE = 'overlay_image'

/// The layer of the export (`drawLayer`), each image of `overlays` loaded
/// first by `load` (once per file); then drawn with `env()`, which has them.
/// An image that cannot be loaded refuses the layer with `OVERLAY_IMAGE`
/// and a message naming it: never a copy without its logo.
export async function imagedLayer(
  overlays: Overlay[],
  width: number,
  height: number,
  load: (file: string) => Promise<HTMLImageElement>,
  env: () => OverlayEnv,
): Promise<Uint8Array | null> {
  const files = [...new Set(overlays.flatMap((o) => (o.content.kind === 'image' ? [o.content.file] : [])))]
  const loaded = await Promise.allSettled(files.map((file) => load(file)))
  const failed = loaded.findIndex((r) => r.status === 'rejected' || !(r.value.naturalWidth > 0 && r.value.naturalHeight > 0))
  if (failed >= 0) {
    const sentence = t('editor.overlay.error.read', { file: files[failed] })
    const result = loaded[failed]
    // A read refused says why; an image read but not decoded has no reason.
    const message =
      result.status === 'rejected' ? t('editor.refusal', { sentence, detail: errorText(result.reason) }) : sentence
    throw { code: OVERLAY_IMAGE, message }
  }
  return drawLayer(overlays, width, height, env())
}

/// Where the output frame is in the box of the preview (`box`, CSS pixels)
/// of a `width` × `height` clip: the crop, the vertical frame, the whole
/// 9:16 composition of the blurred layout, or the whole image.
export function outputFrame(format: EditFormat, width: number, height: number, box: { width: number; height: number }): Box {
  const whole = { x: 0, y: 0, w: box.width, h: box.height }
  if (format.kind === 'vertical_blur' || width <= 0 || height <= 0) return whole
  const area =
    format.kind === 'vertical_crop'
      ? verticalFrame(format.center_x, width, height)
      : format.crop
        ? fitCrop(format.crop, width, height)
        : null
  if (!area) return whole
  const sx = box.width / width
  const sy = box.height / height
  return { x: area.x * sx, y: area.y * sy, w: area.w * sx, h: area.h * sy }
}

/// `format` while its vertical frame is dragged to the centre `center`, not
/// given yet (`null`: not dragged): what is drawn on the frame follows it.
export function whileSliding(format: EditFormat, center: number | null): EditFormat {
  return format.kind === 'vertical_crop' && center !== null ? { ...format, center_x: center } : format
}

/// The overlay under the point (`x`, `y`) of the frame: the one drawn last
/// (on top) first; `null` when none.
export function hitTest(boxes: Box[], x: number, y: number): number | null {
  for (let i = boxes.length - 1; i >= 0; i--) {
    const b = boxes[i]
    if (x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h) return i
  }
  return null
}

/// `overlay` with its centre at (`x`, `y`), kept on the frame.
export function placed(overlay: Overlay, x: number, y: number): Overlay {
  return { ...overlay, x: tidy(clamp(x, 0, 1)), y: tidy(clamp(y, 0, 1)) }
}

/// `overlay` `width` wide, from `MIN_WIDTH` to the whole frame.
export function sized(overlay: Overlay, width: number): Overlay {
  return { ...overlay, width: tidy(clamp(width, MIN_WIDTH, 1)) }
}

/// An arrow key on an overlay (`move`) or on its corner (`size`): 1 % of
/// the frame, 10 % with Shift; `null` for another key.
export function keyed(overlay: Overlay, key: string, shift: boolean, what: 'move' | 'size'): Overlay | null {
  const step = shift ? STEP * 10 : STEP
  const moves: Record<string, [number, number]> = {
    ArrowLeft: [-step, 0],
    ArrowRight: [step, 0],
    ArrowUp: [0, -step],
    ArrowDown: [0, step],
  }
  const move = moves[key]
  if (!move) return null
  if (what === 'size') return sized(overlay, overlay.width + move[0] - move[1])
  return placed(overlay, overlay.x + move[0], overlay.y + move[1])
}

// New overlays: a text in the middle, a logo at the top right, the game and
// date at the bottom left.

/// The text typed in the field of a text overlay as the core takes it: one
/// line, its control characters (a pasted tab) removed; `null` when nothing
/// is left (the core refuses an empty text: the overlay keeps its last one).
export function overlayText(typed: string): string | null {
  const text = typed.replace(/\p{Cc}/gu, '')
  return text === '' ? null : text
}

export function newText(): Overlay {
  return {
    content: { kind: 'text', text: t('editor.overlay.text_default'), font: 'Segoe UI', bold: true, color: COLOURS.white, shadow: true },
    x: 0.5,
    y: 0.5,
    width: 0.4,
    opacity: 1,
  }
}

export function newImage(file: string): Overlay {
  return { content: { kind: 'image', file }, x: 0.88, y: 0.14, width: 0.16, opacity: 1 }
}

export function newGameDate(): Overlay {
  return { content: { kind: 'game_date' }, x: 0.22, y: 0.9, width: 0.36, opacity: 1 }
}

// The edit.

/// An edit with overlays: a clip's or a screenshot's.
export type Overlaid = { overlays: Overlay[] }

/// `edit` with `overlay` added on top; the same edit when it has eight.
export function addOverlay<S extends Overlaid>(edit: S, overlay: Overlay): S {
  if (edit.overlays.length >= MAX_OVERLAYS) return edit
  return { ...edit, overlays: [...edit.overlays, overlay] }
}

/// `edit` with the overlay `index` changed by `change`.
export function updateOverlay<S extends Overlaid>(edit: S, index: number, change: Partial<Overlay>): S {
  if (!edit.overlays[index]) return edit
  return { ...edit, overlays: edit.overlays.map((o, i) => (i === index ? { ...o, ...change } : o)) }
}

/// `edit` with the overlay `index` replaced by `overlay`.
export function replaceOverlay<S extends Overlaid>(edit: S, index: number, overlay: Overlay): S {
  if (!edit.overlays[index]) return edit
  return { ...edit, overlays: edit.overlays.map((o, i) => (i === index ? overlay : o)) }
}

export function removeOverlay<S extends Overlaid>(edit: S, index: number): S {
  if (!edit.overlays[index]) return edit
  return { ...edit, overlays: edit.overlays.filter((_, i) => i !== index) }
}

// Colours.

/// `#RRGGBB` of a CSS colour as `getComputedStyle` gives it (`rgb(…)`,
/// `rgba(…)`) or written (`#rgb`, `#rrggbb`); `null` for another form.
export function cssHex(css: string): string | null {
  const s = css.trim()
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(s)
  if (hex) {
    const h = hex[1].length === 3 ? [...hex[1]].map((c) => c + c).join('') : hex[1]
    return `#${h.toUpperCase()}`
  }
  const rgb = /^rgba?\(\s*(\d{1,3})[\s,]+(\d{1,3})[\s,]+(\d{1,3})/i.exec(s)
  if (!rgb) return null
  const part = (n: string) => clamp(Number(n), 0, 255).toString(16).padStart(2, '0').toUpperCase()
  return `#${part(rgb[1])}${part(rgb[2])}${part(rgb[3])}`
}

/// The eight colours of a text, in order: white, black, the accent of the
/// theme (`accent`, its hex), yellow, red, green, cyan, magenta.
export function swatches(accent: string): { key: Swatch; color: string }[] {
  return [
    { key: 'white', color: COLOURS.white },
    { key: 'black', color: COLOURS.black },
    { key: 'accent', color: accent },
    { key: 'yellow', color: COLOURS.yellow },
    { key: 'red', color: COLOURS.red },
    { key: 'green', color: COLOURS.green },
    { key: 'cyan', color: COLOURS.cyan },
    { key: 'magenta', color: COLOURS.magenta },
  ]
}

// The export.

/// The steps of an export with overlays, given by the page.
export interface LayerSteps<T> {
  /// The size of the copy as the app plans it now.
  size: () => Promise<{ width: number; height: number; has_video: boolean }>
  draw: (width: number, height: number) => Promise<Uint8Array | null>
  put: (png: Uint8Array | null) => Promise<void>
  run: () => Promise<T>
}

/// The layer drawn at the size of the copy and sent, then the export. A
/// layer of another size is refused (`overlay_size`: the crop, the format
/// or the preset changed meanwhile): drawn again at the new size, and the
/// export asked once more. A copy without picture gets no layer.
export async function withLayer<T>(steps: LayerSteps<T>): Promise<T> {
  for (let attempt = 0; ; attempt++) {
    const { width, height, has_video } = await steps.size()
    await steps.put(has_video ? await steps.draw(width, height) : null)
    try {
      return await steps.run()
    } catch (e) {
      if (attempt > 0 || errorCode(e) !== OVERLAY_SIZE) throw e
    }
  }
}

/// The image at `url`, loaded.
export async function loadImage(url: string): Promise<HTMLImageElement> {
  const image = new Image()
  image.src = url
  await image.decode()
  return image
}
