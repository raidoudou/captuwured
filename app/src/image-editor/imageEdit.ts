// The edit of a screenshot, without the page: the crop, the blur zones, the
// look, the size and the file of the copy, each change a new state (the
// history keeps them), and the exact preview asked once the changes stop.
// The rules are those of `clipper-edit/src/image_edit.rs`.

import { errorText } from '../lib/api'
import { t } from '../lib/i18n.svelte'
import type { ImageEditState, ImageOutput, ImageScale, LookValues, Rect } from '../lib/types'
import type { LeaveQueue } from '../editor/leaving'
import { sameValues } from '../editor/look'

/// At most this many blur zones (`MAX_BLUR_ZONES`).
export const MAX_BLUR_ZONES = 16
/// A zone smaller than this (pixels of the screenshot) is a click, not a zone.
export const MIN_BLUR_SIDE = 8
/// The preview is asked this long after the last change.
export const PREVIEW_DELAY_MS = 200

const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n))

/// A choice whose label is read in the language in use (a getter).
const choice = <T>(value: T, label: () => string): { readonly value: T; readonly label: string } => ({
  value,
  get label() {
    return label()
  },
})

/// The « Size » choices of the export bar.
export const IMAGE_SCALES = [
  choice<ImageScale>('original', () => t('image_editor.size.original')),
  choice<ImageScale>('half', () => t('image_editor.size.half')),
  choice<ImageScale>('third', () => t('image_editor.size.third')),
  choice<ImageScale>('quarter', () => t('image_editor.size.quarter')),
  choice<ImageScale>('double', () => t('image_editor.size.double')),
] as const

/// The « Format » choices of the export bar.
export const IMAGE_OUTPUTS: readonly { value: ImageOutput; label: string }[] = [
  { value: 'png', label: 'PNG' },
  { value: 'jpeg', label: 'JPEG' },
  { value: 'webp', label: 'WebP' },
]

/// The largest side of a copy in `output` (`MAX_IMAGE_SIDE`, WebP's own).
export function maxSide(output: ImageOutput): number {
  return output === 'webp' ? 16383 : 16384
}

/// The part of the screenshot kept: the crop brought inside it, or all of it.
function area(s: ImageEditState): Rect {
  const width = Math.max(1, s.source.width)
  const height = Math.max(1, s.source.height)
  if (!s.crop) return { x: 0, y: 0, w: width, h: height }
  const x = Math.min(s.crop.x, width - 1)
  const y = Math.min(s.crop.y, height - 1)
  return { x, y, w: clamp(s.crop.w, 1, width - x), h: clamp(s.crop.h, 1, height - y) }
}

/// `image_output_size`: the size of the copy (the crop, sized; rounded, one
/// pixel at least), whatever the largest allowed.
export function outputSize(s: ImageEditState): { width: number; height: number } {
  const { w, h } = area(s)
  const divided = (side: number, by: number) => Math.max(1, Math.floor((side + Math.floor(by / 2)) / by))
  switch (s.scale) {
    case 'original':
      return { width: w, height: h }
    case 'half':
      return { width: divided(w, 2), height: divided(h, 2) }
    case 'third':
      return { width: divided(w, 3), height: divided(h, 3) }
    case 'quarter':
      return { width: divided(w, 4), height: divided(h, 4) }
    case 'double':
      return { width: w * 2, height: h * 2 }
  }
}

/// Whether the copy would be larger than its format allows (refused by the
/// export with `IMAGE_TOO_LARGE`).
export function tooLarge(s: ImageEditState): boolean {
  const { width, height } = outputSize(s)
  return Math.max(width, height) > maxSide(s.output)
}

const sameRect = (a: Rect | null, b: Rect | null) =>
  a === b || (!!a && !!b && a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h)

/// A rectangle rounded and brought inside the `width` × `height` image.
function inside(rect: Rect, width: number, height: number): Rect {
  const x = clamp(Math.round(rect.x), 0, width)
  const y = clamp(Math.round(rect.y), 0, height)
  return { x, y, w: clamp(Math.round(rect.w), 0, width - x), h: clamp(Math.round(rect.h), 0, height - y) }
}

/// The crop to store: rounded, inside the screenshot; the whole of it, or an
/// empty one, is no crop (`null`). A screenshot needs no even sizes.
export function imageCrop(crop: Rect, width: number, height: number): Rect | null {
  const r = inside(crop, width, height)
  if (r.w === 0 || r.h === 0) return null
  return r.x === 0 && r.y === 0 && r.w === width && r.h === height ? null : r
}

/// `s` cropped to `crop` (`null`: the whole screenshot); `s` itself when
/// nothing changes.
export function setCrop(s: ImageEditState, crop: Rect | null): ImageEditState {
  const next = crop ? imageCrop(crop, s.source.width, s.source.height) : null
  return sameRect(next, s.crop) ? s : { ...s, crop: next }
}

/// The zone drawn from `from` to `to` (pixels of the screenshot, any
/// direction), inside it.
export function dragZone(from: { x: number; y: number }, to: { x: number; y: number }, width: number, height: number): Rect {
  const left = clamp(Math.min(from.x, to.x), 0, width)
  const top = clamp(Math.min(from.y, to.y), 0, height)
  const right = clamp(Math.max(from.x, to.x), 0, width)
  const bottom = clamp(Math.max(from.y, to.y), 0, height)
  return inside({ x: left, y: top, w: right - left, h: bottom - top }, width, height)
}

/// Whether one more zone can be drawn.
export function canBlur(s: ImageEditState): boolean {
  return s.blurs.length < MAX_BLUR_ZONES
}

/// `s` with the zone `zone` blurred, inside the screenshot; `s` itself for
/// a zone too small (a click), or when it has `MAX_BLUR_ZONES` already.
export function addBlur(s: ImageEditState, zone: Rect): ImageEditState {
  if (!canBlur(s)) return s
  const r = inside(zone, s.source.width, s.source.height)
  if (r.w < MIN_BLUR_SIDE || r.h < MIN_BLUR_SIDE) return s
  return { ...s, blurs: [...s.blurs, r] }
}

/// `s` without its zone `index`.
export function removeBlur(s: ImageEditState, index: number): ImageEditState {
  if (!s.blurs[index]) return s
  return { ...s, blurs: s.blurs.filter((_, i) => i !== index) }
}

export function setImageLook(s: ImageEditState, look: LookValues, look_name: string | null): ImageEditState {
  if (sameValues(s.look, look) && s.look_name === look_name) return s
  return { ...s, look: { ...look }, look_name }
}

export function setScale(s: ImageEditState, scale: ImageScale): ImageEditState {
  return s.scale === scale ? s : { ...s, scale }
}

export function setOutput(s: ImageEditState, output: ImageOutput): ImageEditState {
  return s.output === output ? s : { ...s, output }
}

/// What the preview changes with: everything but the overlays (the page
/// draws them) and the file of the copy.
export function previewKey(s: ImageEditState): string {
  return JSON.stringify([s.source, s.crop, s.blurs, s.look, s.scale])
}

/// The exact preview, asked `PREVIEW_DELAY_MS` after the last change of a
/// burst (once for the whole burst). One question at a time: a burst that
/// ends while a preview is being made waits for it, and only its latest
/// state is asked then (not at all when the preview made shows it).
export class PreviewQueue {
  #timer: ReturnType<typeof setTimeout> | null = null
  /// The key of the preview asked last (made or being made).
  #key: string | null = null
  #running = false
  /// The latest state, held while a preview is being made.
  #waiting: ImageEditState | null = null
  #gone = false

  constructor(
    private readonly ask: (state: ImageEditState) => Promise<string>,
    private readonly onurl: (url: string) => void,
    private readonly onerror: (error: unknown) => void,
    private readonly delay = PREVIEW_DELAY_MS,
  ) {}

  /// The edit is now `state`: its preview is asked once the changes stop,
  /// unless it shows the same as the one asked last.
  change(state: ImageEditState): void {
    if (this.#gone) return
    if (this.#timer !== null) clearTimeout(this.#timer)
    this.#timer = setTimeout(() => {
      this.#timer = null
      if (this.#running) this.#waiting = state
      else this.#send(state)
    }, this.delay)
  }

  #send(state: ImageEditState): void {
    const key = previewKey(state)
    if (key === this.#key) return
    this.#key = key
    this.#running = true
    this.ask(state).then(
      (url) => {
        this.#running = false
        if (this.#gone) return
        this.onurl(url)
        this.#next()
      },
      (error) => {
        this.#running = false
        if (this.#gone) return
        // Asked again at the next change.
        this.#key = null
        this.onerror(error)
        this.#next()
      },
    )
  }

  /// The state held meanwhile, if any, asked now.
  #next(): void {
    const waiting = this.#waiting
    this.#waiting = null
    if (waiting) this.#send(waiting)
  }

  /// The file changed: the next preview is asked even of the same edit.
  forget(): void {
    this.#key = null
  }

  /// The page is gone: nothing more is asked nor given.
  dispose(): void {
    this.#gone = true
    this.#waiting = null
    if (this.#timer !== null) clearTimeout(this.#timer)
    this.#timer = null
  }
}

/// The saves of the edit, sent in order (`image_editor_save`): at once, or
/// `SAVE_SOON_MS` after the last step of a series (`soon`; a later state
/// replaces the one to come). Each answer is told (`onerror`): `null` when
/// saved, else the text of the refusal.
export const SAVE_SOON_MS = 400

export class SaveQueue {
  #saving: Promise<void> = Promise.resolve()
  #pending: { state: ImageEditState; timer: ReturnType<typeof setTimeout> } | null = null

  constructor(
    private readonly send: (state: ImageEditState) => Promise<void>,
    private readonly onerror: (error: string | null) => void,
  ) {}

  save(state: ImageEditState): void {
    this.#drop()
    this.#queue(state)
  }

  soon(state: ImageEditState): void {
    this.#drop()
    this.#pending = { state, timer: setTimeout(() => void this.flush(), SAVE_SOON_MS) }
  }

  /// The save to come sent now; resolves once every save is answered.
  flush(): Promise<void> {
    const pending = this.#pending
    this.#drop()
    if (pending) this.#queue(pending.state)
    return this.#saving
  }

  #drop(): void {
    if (this.#pending) clearTimeout(this.#pending.timer)
    this.#pending = null
  }

  #queue(state: ImageEditState): void {
    this.#saving = this.#saving.then(() =>
      this.send(state).then(
        () => this.onerror(null),
        (e) => this.onerror(errorText(e)),
      ),
    )
  }
}

/// The editor closes: the save to come is sent, and answered, before the
/// leaves asked after it (the page's `editor_leave` closes the session).
/// Asked from the editor's own teardown, which runs before the page's.
export function saveBeforeLeave(saves: SaveQueue, leaves: LeaveQueue): void {
  leaves.leave(() => saves.flush())
}
