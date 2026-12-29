// The story of an evening, told by a look: an intro (the day), a turn per
// media, an outro (the numbers). A look is a pure function of the time: the
// preview, the image, the video and the GIF are the same drawing.

import { gameLabel } from '../../games/tiles'
import { appName, tn, t } from '../../lib/i18n.svelte'
import type { MediaItem, Rect } from '../../lib/types'
import { weight, type Told } from '../period'
import type { Context, Loaded, PictureTheme } from '../picture'
import { bars, place, playedText, toneIndex } from '../sessions'

/// A GIF tells the same faster: it is heavy.
export type Pace = 'video' | 'gif'

/// Media shown, at most.
export const MAX_MEDIA = 6

/// Games named; the others are counted.
const GAMES_NAMED = 3

/// How wide the drawings think they are; the height follows (16:9).
export const WIDE = 1000
export const HIGH = 562.5

/// A media of the story; `image`: what it shows `at` seconds of its turn
/// (its last picture once the turn is over); `ready`: waits until `image`
/// has it (an extract is decoded as it goes).
export type Shown = { item: MediaItem; image: (at: number) => Loaded | null; ready?: (at: number) => Promise<void> }

export type Scene = {
  session: Told
  /// In the order of the evening.
  shown: Shown[]
  theme: PictureTheme
  pace: Pace
  width: number
  height: number
}

/// Lengths, in seconds.
export type Timing = { intro: number; turn: number; outro: number; length: number }

export function timing(count: number, pace: Pace): Timing {
  const [intro, turn, outro] = pace === 'gif' ? [0.6, 0.8, Math.max(1.4, 3.4 - 0.8 * count)] : [1.2, 1.5, 3]
  return { intro, turn, outro, length: intro + count * turn + outro }
}

/// The media whose turn it is at `t`, and since when; `null` in the intro
/// and the outro.
export function turnAt(scene: Scene, t: number): { index: number; at: number } | null {
  const { intro, turn } = timing(scene.shown.length, scene.pace)
  // A hair of tolerance: the frame of a turn that starts belongs to it.
  const index = Math.floor((t - intro) / turn + 1e-6)
  if (t < intro - 1e-6 || index >= scene.shown.length) return null
  return { index, at: Math.max(0, t - intro - index * turn) }
}

/// Seconds since the turn of the media `index` started; negative before.
export function since(scene: Scene, index: number, t: number): number {
  const { intro, turn } = timing(scene.shown.length, scene.pace)
  return t - intro - index * turn
}

/// The second of its turn the media `index` shows at `t`: the first one
/// before its turn, the last one after.
export function atOf(scene: Scene, index: number, t: number): number {
  return clamp(since(scene, index, t), 0, timing(scene.shown.length, scene.pace).turn)
}

export const clamp = (x: number, low = 0, high = 1): number => Math.max(low, Math.min(high, x))
export const mix = (a: number, b: number, k: number): number => a + (b - a) * k
/// From 0 to 1, slower and slower.
export const ease = (x: number): number => 1 - Math.pow(1 - clamp(x), 3)
/// From 0 to 1, a little too far on the way.
export function pop(x: number): number {
  const u = clamp(x) - 1
  return 1 + 2.6 * u * u * u + 1.6 * u * u
}

/// How far the outro is, from 0 to 1.
export function ending(scene: Scene, t: number): number {
  const { outro, length } = timing(scene.shown.length, scene.pace)
  return ease((t - (length - outro)) / Math.min(0.9, outro / 2))
}

/// Where each of `centres` (rising) goes for things `size` wide not to
/// overlap between `from` and `to`, as near as they can of their place.
export function spread(centres: number[], size: number, from: number, to: number): number[] {
  const out: number[] = []
  for (const centre of centres) out.push(Math.max(centre, from + size / 2, (out[out.length - 1] ?? -Infinity) + size))
  for (let i = out.length - 1, limit = to - size / 2; i >= 0; i--, limit = out[i + 1] - size) out[i] = Math.min(out[i], limit)
  return out
}

/// How much was captured along the evening, or played along the period:
/// `steps` values from 0 to 1, 0 where nothing was played.
export function density(session: Told, steps: number): number[] {
  const at = Array.from({ length: steps }, (_, i) => (i / Math.max(1, steps - 1)) * 100)
  const chart = session.period?.chart
  // Where each hump is, how high, how wide.
  const humps = chart
    ? chart.map((bucket, i) => ({ p: ((i + 0.5) / chart.length) * 100, high: weight(bucket), wide: 60 / chart.length }))
    : session.media.map((item) => ({ p: place(session, item.taken_at), high: 1, wide: 3.5 }))
  const least = chart ? 0.04 * Math.max(...humps.map((hump) => hump.high)) : 0.15
  const stretches = bars(session)
  const half = 100 / steps
  const raw = at.map((x) => {
    if (!stretches.some((bar) => x >= bar.left - half && x <= bar.left + bar.width + half)) return 0
    return humps.reduce((sum, { p, high, wide }) => sum + high * Math.exp(-Math.pow((x - p) / wide, 2)), least)
  })
  const top = Math.max(...raw)
  return top > 0 ? raw.map((v) => v / top) : raw
}

/// The colour of a game, that of its bars.
export function toneOf(scene: Scene, game: string): string {
  return scene.theme.tones[toneIndex(scene.session, game)]
}

/// `2 h 43 min played`, `8 clips`, `2 screenshots`; `k` under 1: still
/// counting up.
export function numbers(session: Told, k = 1): string[] {
  const played = session.seconds === null ? null : playedText(session.seconds * k)
  return [
    played && t('sessions.time_played', { time: played }),
    session.clips > 0 && tn('common.clip_count', Math.round(session.clips * k)),
    session.screenshots > 0 && tn('sessions.screenshot_count', Math.round(session.screenshots * k)),
  ].filter((text) => !!text) as string[]
}

/// The games to name, and `+2` for the others; `timed`: with their time in a
/// period.
export function gameNames(scene: Scene, timed = false): { name: string; tone: string | null }[] {
  const { games, period } = scene.session
  const named = games.slice(0, GAMES_NAMED).map(({ game }, i) => {
    const time = timed && period ? playedText(period.games[i].seconds) : null
    return { name: [gameLabel(game), time].filter(Boolean).join(' · '), tone: toneOf(scene, game) as string | null }
  })
  if (games.length > GAMES_NAMED) named.push({ name: `+${games.length - GAMES_NAMED}`, tone: null })
  return named
}

// ── Drawing ──────────────────────────────────────────────────────────────

/// `draw` in units of the story (`WIDE` × `HIGH`), over the back of the
/// theme.
export function stage(g: Context, scene: Scene, draw: () => void): void {
  g.save()
  g.setTransform(scene.width / WIDE, 0, 0, scene.width / WIDE, 0, 0)
  g.globalAlpha = 1
  g.textBaseline = 'alphabetic'
  for (const colour of scene.theme.back) {
    g.fillStyle = colour
    g.fillRect(0, 0, WIDE, HIGH + 1)
  }
  draw()
  g.restore()
}

export function box(g: Context, { x, y, w, h }: Rect, radius: number, colour?: string): void {
  g.beginPath()
  g.roundRect(x, y, Math.max(0, w), Math.max(0, h), radius)
  if (colour) {
    g.fillStyle = colour
    g.fill()
  }
}

type Words = { size: number; colour: string; weight?: number; align?: CanvasTextAlign; width?: number; font?: string }

/// `text` cut to `width` with an ellipsis.
export function cut(g: Context, text: string, width: number): string {
  if (g.measureText(text).width <= width) return text
  let end = text.length
  while (end > 0 && g.measureText(`${text.slice(0, end).trimEnd()}…`).width > width) end--
  return `${text.slice(0, end).trimEnd()}…`
}

/// Writes `text`, cut to `width`; answers how wide it is.
export function write(g: Context, scene: Scene, text: string, x: number, y: number, o: Words): number {
  g.font = `${o.weight ?? 400} ${o.size}px ${o.font ?? scene.theme.font}`
  g.fillStyle = o.colour
  g.textAlign = o.align ?? 'left'
  const shown = o.width === undefined ? text : cut(g, text, o.width)
  g.fillText(shown, x, y)
  return g.measureText(shown).width
}

/// `text` on lines of `width` in the font set, cut between words.
export function lines(g: Context, text: string, width: number): string[] {
  const out: string[] = []
  for (const word of text.split(' ')) {
    const last = out[out.length - 1]
    if (last !== undefined && g.measureText(`${last} ${word}`).width <= width) out[out.length - 1] = `${last} ${word}`
    else out.push(word)
  }
  return out.map((line) => cut(g, line, width))
}

/// The media `index` as it is at `t`, filling `frame`, what is too much cut
/// on both sides; a screenshot comes slowly nearer. Its frame alone when it
/// did not load.
export function picture(g: Context, scene: Scene, index: number, t: number, frame: Rect, radius: number): void {
  box(g, frame, radius, scene.theme.surface)
  const { item, image } = scene.shown[index]
  const { turn } = timing(scene.shown.length, scene.pace)
  const at = atOf(scene, index, t)
  const loaded = image(at)
  if (!loaded || !loaded.width || !loaded.height || frame.w <= 0 || frame.h <= 0) return
  const zoom = item.kind === 'screenshot' ? 1 + 0.08 * (at / turn) : 1
  const scale = Math.max(frame.w / loaded.width, frame.h / loaded.height) * zoom
  const [w, h] = [frame.w / scale, frame.h / scale]
  g.save()
  box(g, frame, radius)
  g.clip()
  g.drawImage(loaded.source, (loaded.width - w) / 2, (loaded.height - h) / 2, w, h, frame.x, frame.y, frame.w, frame.h)
  g.restore()
}

/// The games one after the other on a line, each with its colour.
export function legend(g: Context, scene: Scene, x: number, y: number, size: number, width: number): void {
  const names = gameNames(scene)
  const each = width / names.length - size * 2.2
  for (const { name, tone } of names) {
    if (tone) {
      box(g, { x, y: y - size * 0.72, w: size * 0.75, h: size * 0.75 }, 3, tone)
      x += size * 1.1
    }
    x += write(g, scene, name, x, y, { size, colour: scene.theme.text, weight: 600, width: each }) + size * 1.1
  }
}

export function signature(g: Context, scene: Scene, y: number): void {
  g.globalAlpha = 0.85
  write(g, scene, appName().join(''), 952, y, { size: 14, colour: scene.theme.muted, weight: 600, align: 'right' })
  g.globalAlpha = 1
}