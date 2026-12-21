// The picture of a session, to share: its day, its games, the time played,
// the counts, its timeline and up to four of its media, in the colours of
// the theme. Drawn by the canvas of the window: shown in the dialog, then
// made a PNG. It never says a file name nor a folder.

import { gameLabel } from '../games/tiles'
import { formatTime } from '../lib/format'
import { tn, t } from '../lib/i18n.svelte'
import type { MediaItem, Rect, SessionDetail } from '../lib/types'
import { bars, dayText, playedText, points, timesText } from './sessions'

export const PICTURE = { width: 1600, height: 900 } as const

/// Media shown, at most.
export const MAX_PICTURES = 4

const MARGIN = 64
/// The column of the texts, left of the pictures.
const COLUMN = 440
const GAP = 16
/// Where the pictures are: 16:9, like most of them.
const AREA: Rect = { x: PICTURE.width - MARGIN - 984, y: MARGIN, w: 984, h: 554 }
/// Games written in full; the others are counted.
const GAMES_SHOWN = 3

/// The colours and fonts of the theme, resolved (`readTheme`).
export type PictureTheme = {
  /// Painted one over the other.
  back: string[]
  surface: string
  text: string
  muted: string
  /// Of the games, as in the timeline of the page.
  tones: string[]
  font: string
  display: string
}

/// An image a canvas can draw, with its size.
export type Loaded = { source: CanvasImageSource; width: number; height: number }

type Context = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D

/// The frames of `count` pictures.
export function frames(count: 0 | 1 | 2 | 3 | 4): Rect[] {
  const { x, y, w, h } = AREA
  const halfW = (w - GAP) / 2
  const halfH = (h - GAP) / 2
  const right = x + halfW + GAP
  const under = y + halfH + GAP
  const tall = { x, y, w: halfW, h }
  const topRight = { x: right, y, w: halfW, h: halfH }
  const bottomRight = { x: right, y: under, w: halfW, h: halfH }
  switch (count) {
    case 0:
      return []
    case 1:
      return [{ x, y, w, h }]
    case 2:
      return [tall, { ...tall, x: right }]
    case 3:
      return [tall, topRight, bottomRight]
    case 4:
      return [{ ...tall, h: halfH }, topRight, { x, y: under, w: halfW, h: halfH }, bottomRight]
  }
}

/// The media proposed: up to four, spread over the evening.
export function proposed(media: MediaItem[]): number[] {
  const count = Math.min(MAX_PICTURES, media.length)
  return Array.from({ length: count }, (_, i) => media[Math.floor((i * (media.length - 1)) / Math.max(1, count - 1))].id)
}

/// `ids` with `id` put in or taken out; `null`: there are four already.
export function toggled(ids: number[], id: number): number[] | null {
  if (ids.includes(id)) return ids.filter((other) => other !== id)
  return ids.length < MAX_PICTURES ? [...ids, id] : null
}

/// The theme in use, read from the page.
export function readTheme(): PictureTheme {
  const style = getComputedStyle(document.documentElement)
  const token = (name: string) => style.getPropertyValue(name).trim()
  const [accent, text, main, dim] = [token('--acc'), token('--tx'), token('--main'), token('--dim')]
  const display = document.querySelector('.display')
  return {
    back: [token('--mica'), main],
    surface: token('--sub'),
    text,
    muted: token('--mut'),
    // Those of SessionTimeline.
    tones: [
      accent,
      `color-mix(in srgb, ${accent} 45%, ${text})`,
      `color-mix(in srgb, ${accent} 50%, ${main})`,
      `color-mix(in srgb, ${accent} 25%, ${dim})`,
    ],
    font: getComputedStyle(document.body).fontFamily,
    display: getComputedStyle(display ?? document.body).fontFamily,
  }
}

/// `text` cut to `width` with an ellipsis.
function cut(g: Context, text: string, width: number): string {
  if (g.measureText(text).width <= width) return text
  let end = text.length
  while (end > 0 && g.measureText(`${text.slice(0, end).trimEnd()}…`).width > width) end--
  return `${text.slice(0, end).trimEnd()}…`
}

/// `text` on lines of `width`, cut between words.
function lines(g: Context, text: string, width: number): string[] {
  const out: string[] = []
  for (const word of text.split(' ')) {
    const last = out[out.length - 1]
    if (last !== undefined && g.measureText(`${last} ${word}`).width <= width) out[out.length - 1] = `${last} ${word}`
    else out.push(word)
  }
  return out.map((line) => cut(g, line, width))
}

function rounded(g: Context, { x, y, w, h }: Rect, radius: number): void {
  g.beginPath()
  g.roundRect(x, y, w, h, radius)
}

/// Draws the picture of `session`; `images`: what was loaded of the media
/// chosen, in their order (`null`: its frame stays empty).
export function paint(g: Context, session: SessionDetail, images: (Loaded | null)[], theme: PictureTheme): void {
  for (const colour of theme.back) {
    g.fillStyle = colour
    g.fillRect(0, 0, PICTURE.width, PICTURE.height)
  }
  g.textAlign = 'left'
  g.textBaseline = 'alphabetic'
  let y = MARGIN
  /// The next line of the column, its text `size` px high.
  const write = (text: string, size: number, height: number, colour: string, font = `${size}px ${theme.font}`, indent = 0) => {
    g.font = font
    g.fillStyle = colour
    g.fillText(cut(g, text, COLUMN - indent), MARGIN + indent, y + size)
    y += height
  }

  const heading = `600 50px ${theme.display}`
  g.font = heading
  for (const line of lines(g, dayText(session), COLUMN)) write(line, 50, 60, theme.text, heading)
  y += 4
  write(timesText(session), 26, 58, theme.muted)

  // The games, with the colour of their bars.
  const tones = new Map(bars(session).map((bar) => [bar.game, bar.tone]))
  for (const { game } of session.games.slice(0, GAMES_SHOWN)) {
    g.fillStyle = theme.tones[tones.get(game) ?? 0]
    rounded(g, { x: MARGIN, y: y + 7, w: 18, h: 18 }, 5)
    g.fill()
    write(gameLabel(game), 28, 40, theme.text, `600 28px ${theme.font}`, 32)
  }
  if (session.games.length > GAMES_SHOWN) write(`+${session.games.length - GAMES_SHOWN}`, 24, 38, theme.muted, undefined, 32)

  // The numbers, from the bottom of the pictures up.
  const played = playedText(session.seconds)
  const numbers = [
    played && t('sessions.time_played', { time: played }),
    session.clips > 0 && tn('common.clip_count', session.clips),
    session.screenshots > 0 && tn('sessions.screenshot_count', session.screenshots),
  ].filter((text) => !!text) as string[]
  y = Math.max(y + 12, AREA.y + AREA.h - numbers.length * 44)
  for (const text of numbers) write(text, 32, 44, theme.text, `600 32px ${theme.font}`)

  frames(Math.min(MAX_PICTURES, images.length) as 0 | 1 | 2 | 3 | 4).forEach((frame, i) => {
    g.fillStyle = theme.surface
    rounded(g, frame, 12)
    g.fill()
    const image = images[i]
    if (!image || !image.width || !image.height) return
    // Fills its frame, what is too much cut on both sides.
    const scale = Math.max(frame.w / image.width, frame.h / image.height)
    const [w, h] = [frame.w / scale, frame.h / scale]
    g.save()
    rounded(g, frame, 12)
    g.clip()
    g.drawImage(image.source, (image.width - w) / 2, (image.height - h) / 2, w, h, frame.x, frame.y, frame.w, frame.h)
    g.restore()
  })

  drawTimeline(g, session, theme)

  g.font = `600 22px ${theme.font}`
  g.fillStyle = theme.muted
  g.textAlign = 'right'
  g.fillText('CaptUwUred', PICTURE.width - MARGIN, PICTURE.height - 44)
}

/// The timeline, under the pictures over the whole width.
function drawTimeline(g: Context, session: SessionDetail, theme: PictureTheme): void {
  const x = MARGIN + 12
  const width = PICTURE.width - 2 * x
  const middle = 704
  for (const bar of bars(session)) {
    g.globalAlpha = bar.recorded ? 1 : 0.45
    g.fillStyle = theme.tones[bar.tone]
    const w = Math.max(12, (bar.width / 100) * width)
    rounded(g, { x: x + (bar.left / 100) * width, y: middle - 6, w, h: 12 }, 6)
    g.fill()
  }
  g.globalAlpha = 1
  // Half of its width: the points of the page are twice as small.
  for (const point of points(session, width / 2)) {
    const at = x + (point.left / 100) * width
    const square = point.items.length === 1 && point.items[0].kind === 'screenshot'
    const dot = (radius: number, colour: string) => {
      g.fillStyle = colour
      if (square) rounded(g, { x: at - radius, y: middle - radius, w: 2 * radius, h: 2 * radius }, radius / 2)
      else {
        g.beginPath()
        g.arc(at, middle, radius, 0, 2 * Math.PI)
      }
      g.fill()
    }
    const radius = point.items.length > 1 ? 15 : 11
    dot(radius + 4, theme.back[theme.back.length - 1])
    dot(radius, theme.text)
    if (point.items.length > 1) {
      g.font = `600 18px ${theme.font}`
      g.fillStyle = theme.back[theme.back.length - 1]
      g.textAlign = 'center'
      g.fillText(String(point.items.length), at, middle + 6.5)
    }
  }
  g.font = `22px ${theme.font}`
  g.fillStyle = theme.muted
  g.textAlign = 'left'
  g.fillText(formatTime(session.start), MARGIN, middle + 52)
  g.textAlign = 'right'
  g.fillText(formatTime(session.end), PICTURE.width - MARGIN, middle + 52)
}

/// What `load` gives of the media `ids` of `session`, in the order of the
/// evening; `null` for one that does not load.
export function loadPictures(
  session: SessionDetail,
  ids: number[],
  load: (item: MediaItem) => Promise<Loaded | null>,
): Promise<(Loaded | null)[]> {
  const chosen = session.media.filter((item) => ids.includes(item.id)).slice(0, MAX_PICTURES)
  return Promise.all(chosen.map((item) => load(item).catch(() => null)))
}

/// The picture of `session` with the media `ids`, as a PNG.
export async function drawPicture(
  session: SessionDetail,
  ids: number[],
  theme: PictureTheme,
  load: (item: MediaItem) => Promise<Loaded | null>,
): Promise<Uint8Array> {
  const images = await loadPictures(session, ids, load)
  const canvas = new OffscreenCanvas(PICTURE.width, PICTURE.height)
  const g = canvas.getContext('2d')
  if (!g) throw new Error('no 2D canvas')
  paint(g, session, images, theme)
  const blob = await canvas.convertToBlob({ type: 'image/png' })
  return new Uint8Array(await blob.arrayBuffer())
}
