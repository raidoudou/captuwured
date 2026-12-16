// The geometry of the frames drawn over the preview, in pixels of the clip:
// the fixed 9:16 frame of « Vertical · rognage » and the crop of « Rogner… ».
// `verticalFrame` and `fitCrop` are those of `clipper-edit/src/filters.rs`
// (even sizes, inside the image), so what is drawn is what is exported.

import { t } from '../lib/i18n.svelte'
import type { Rect } from '../lib/types'

/// The smallest crop, in pixels of the clip.
export const MIN_CROP = 64

/// The proportions offered by « Crop… » (`null`: free). « Free » is a
/// getter: in the language in use.
export const ASPECTS: readonly { readonly label: string; readonly ratio: number | null }[] = [
  {
    get label() {
      return t('editor.crop.free')
    },
    ratio: null,
  },
  { label: '16:9', ratio: 16 / 9 },
  { label: '4:3', ratio: 4 / 3 },
  { label: '1:1', ratio: 1 },
]

/// Where a crop is pulled from: the frame itself, a side or a corner.
export type Grip = 'move' | 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw'

const even = (n: number) => Math.max(0, Math.floor(n / 2) * 2)
const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n))

/// `fit_crop`: the crop brought inside the image, on even coordinates.
export function fitCrop(crop: Rect, width: number, height: number): Rect {
  const axis = (pos: number, size: number, image: number): [number, number] => {
    const img = Math.max(2, even(image))
    const p = even(Math.min(pos, img - 2))
    const s = Math.max(2, even(Math.min(size, img - p)))
    return [p, s]
  }
  const [x, w] = axis(crop.x, crop.w, width)
  const [y, h] = axis(crop.y, crop.h, height)
  return { x, y, w, h }
}

/// `vertical_frame`: the 9:16 frame on the whole height, centred on
/// `centerX` (0 to 1) and kept inside the image; on an image narrower than
/// 9:16, the whole width, centred vertically.
export function verticalFrame(centerX: number, width: number, height: number): Rect {
  const W = Math.max(2, even(width))
  const H = Math.max(2, even(height))
  const w = Math.max(2, even(Math.floor((H * 9) / 16)))
  if (w > W) {
    const h = Math.min(H, even(Math.floor((W * 16) / 9)))
    return { x: 0, y: even((H - h) / 2), w: W, h }
  }
  const c = Number.isFinite(centerX) ? clamp(centerX, 0, 1) : 0.5
  const left = Math.floor(c * W - w / 2)
  return { x: even(clamp(left, 0, W - w)), y: 0, w, h: H }
}

/// The centre kept where the frame can still move (dragging back from an
/// edge moves the frame at once).
export function clampCenter(centerX: number, width: number, height: number): number {
  if (!Number.isFinite(centerX)) return 0.5
  const W = Math.max(2, even(width))
  const half = verticalFrame(0.5, width, height).w / 2 / W
  if (half >= 0.5) return 0.5
  return clamp(centerX, half, 1 - half)
}

/// The crop to store: rounded, inside the image, evened as the core will;
/// the whole image is no crop (`null`: the fast export stays possible).
export function cropOrNull(crop: Rect, width: number, height: number): Rect | null {
  const x = clamp(Math.round(crop.x), 0, width)
  const y = clamp(Math.round(crop.y), 0, height)
  const rounded = {
    x,
    y,
    w: clamp(Math.round(crop.w), 0, width - x),
    h: clamp(Math.round(crop.h), 0, height - y),
  }
  const fitted = fitCrop(rounded, width, height)
  const whole = fitCrop({ x: 0, y: 0, w: width, h: height }, width, height)
  return JSON.stringify(fitted) === JSON.stringify(whole) ? null : fitted
}

function rounded(x: number, y: number, w: number, h: number): Rect {
  return { x: Math.round(x), y: Math.round(y), w: Math.round(w), h: Math.round(h) }
}

/// The crop `start` pulled by `grip` of `dx`, `dy` pixels of the clip,
/// inside the `width` × `height` image, never smaller than `MIN_CROP`. With
/// `ratio`, the proportions are kept: a corner holds the opposite corner, a
/// side holds the opposite side and stays centred the other way.
export function dragCrop(
  start: Rect,
  grip: Grip,
  dx: number,
  dy: number,
  width: number,
  height: number,
  ratio: number | null,
): Rect {
  if (grip === 'move') {
    return rounded(clamp(start.x + dx, 0, width - start.w), clamp(start.y + dy, 0, height - start.h), start.w, start.h)
  }
  const west = grip.includes('w')
  const east = grip.includes('e')
  const north = grip.includes('n')
  const south = grip.includes('s')
  let left = start.x
  let top = start.y
  let right = start.x + start.w
  let bottom = start.y + start.h
  if (west) left = clamp(left + dx, 0, right - MIN_CROP)
  if (east) right = clamp(right + dx, left + MIN_CROP, width)
  if (north) top = clamp(top + dy, 0, bottom - MIN_CROP)
  if (south) bottom = clamp(bottom + dy, top + MIN_CROP, height)
  if (!ratio) return rounded(left, top, right - left, bottom - top)

  // The point held, and the room from it.
  const ax = west ? start.x + start.w : east ? start.x : start.x + start.w / 2
  const ay = north ? start.y + start.h : south ? start.y : start.y + start.h / 2
  const roomW = west ? ax : east ? width - ax : 2 * Math.min(ax, width - ax)
  const roomH = north ? ay : south ? height - ay : 2 * Math.min(ay, height - ay)
  const horizontal = west || east
  const vertical = north || south
  let w =
    horizontal && vertical
      ? Math.max(right - left, (bottom - top) * ratio)
      : horizontal
        ? right - left
        : (bottom - top) * ratio
  w = Math.max(w, MIN_CROP, MIN_CROP * ratio)
  w = Math.min(w, roomW, roomH * ratio)
  const h = w / ratio
  const x = west ? ax - w : east ? ax : ax - w / 2
  const y = north ? ay - h : south ? ay : ay - h / 2
  return rounded(x, y, w, h)
}

/// The biggest frame of `ratio` centred in `rect` (a proportion chosen).
export function aspectCrop(rect: Rect, ratio: number): Rect {
  const w = Math.min(rect.w, rect.h * ratio)
  const h = w / ratio
  return rounded(rect.x + (rect.w - w) / 2, rect.y + (rect.h - h) / 2, w, h)
}
