// What the pages of the sessions compute: the list by month, and the
// timeline of a session (its bars and its points, in % of its length).

import { formatDay, formatTime } from '../lib/format'
import { formatNumber, t, tn } from '../lib/i18n.svelte'
import type { MediaItem, SessionDetail, SessionLook, SessionSummary } from '../lib/types'
import { spread } from './looks/story'
import type { Told } from './period'

/// Points of the timeline closer than this are one, in pixels.
export const MERGE_PX = 14

/// How far apart the points of a look are, at least, and how wide the room
/// of each one is (its picture and what is around it), in pixels.
export const SLOTS: Record<SessionLook, { merge: number; slot: number }> = {
  film: { merge: 96, slot: 86 },
  skyline: { merge: MERGE_PX, slot: 0 },
  polaroids: { merge: 84, slot: 76 },
}

/// Colours of the games of a timeline; the fifth takes the first again.
const TONES = 4

/// `YYYY-MM-DD HH:MM:SS` (local) in ms, to compare two of them only: the
/// clock is taken as if it never changed.
export function localMs(text: string): number {
  return Date.parse(`${text.replace(' ', 'T')}Z`)
}

/// `list` by month (`2026-12`), in its order.
export function byMonth(list: SessionSummary[]): { month: string; sessions: SessionSummary[] }[] {
  const months: { month: string; sessions: SessionSummary[] }[] = []
  for (const session of list) {
    const month = session.start.slice(0, 7)
    const last = months[months.length - 1]
    if (last?.month === month) last.sessions.push(session)
    else months.push({ month, sessions: [session] })
  }
  return months
}

/// `2 h 43 min`, `12 min`; `null` when not recorded, or under a minute.
/// The notification writes it the same way (`played` of `plays.rs`).
export function playedText(seconds: number | null): string | null {
  const total = Math.floor((seconds ?? 0) / 60)
  if (total < 1) return null
  const [hours, minutes] = [Math.floor(total / 60), total % 60]
  return hours > 0
    ? t('sessions.played.hours', { hours, minutes: String(minutes).padStart(2, '0') })
    : t('sessions.played.minutes', { minutes })
}

/// `9:04 PM → 11:47 PM`.
export function timesText(session: SessionSummary): string {
  return t('sessions.times', { start: formatTime(session.start), end: formatTime(session.end) })
}

/// `4 clips · 7 screenshots`, without what there is none of.
export function countsText(session: SessionSummary): string {
  return [
    session.clips > 0 ? tn('common.clip_count', session.clips) : null,
    session.screenshots > 0 ? tn('sessions.screenshot_count', session.screenshots) : null,
  ]
    .filter(Boolean)
    .join(' · ')
}

/// `Saturday, December 20`: the day a session started.
export const dayText = (session: SessionSummary): string => formatDay(session.start, new Date().getFullYear())

/// Where `text` is in the session, in %.
export function place(session: SessionSummary, text: string): number {
  const start = localMs(session.start)
  const span = localMs(session.end) - start
  if (!(span > 0)) return 50
  return Math.min(100, Math.max(0, ((localMs(text) - start) / span) * 100))
}

/// A point of the timeline: a media, or several too close to be told apart.
/// `left` in %, that of the first.
export type Point = { left: number; items: MediaItem[] }

/// The points of the timeline drawn `widthPx` wide, those closer than
/// `mergePx` made one.
export function points(session: SessionDetail, widthPx: number, mergePx = MERGE_PX): Point[] {
  const out: Point[] = []
  for (const item of session.media) {
    const left = place(session, item.taken_at)
    const last = out[out.length - 1]
    if (last && ((left - last.left) / 100) * widthPx < mergePx) last.items.push(item)
    else out.push({ left, items: [item] })
  }
  return out
}

/// A point of a look: `x`, where its middle is drawn, in pixels. Its
/// picture may be pushed aside by its neighbours, or by an end.
export type Hung = Point & { x: number }

export function hung(session: SessionDetail, widthPx: number, look: SessionLook): Hung[] {
  const { merge, slot } = SLOTS[look]
  let shown = points(session, widthPx, merge)
  // In a narrow track they would not all fit side by side.
  for (let apart = merge; shown.length * slot > widthPx && apart < widthPx; apart += 8) shown = points(session, widthPx, apart)
  const places = shown.map((point) => (point.left / 100) * widthPx)
  const middles = slot ? spread(places, slot, 0, widthPx) : places
  return shown.map((point, i) => ({ ...point, x: middles[i] }))
}

/// A part of a session, both ends in it.
export type Span = { start: string; end: string }

/// The room around the media zoomed on, as a share of their own.
const AROUND = 0.08

/// The part of the session to show for the media of a point to be apart,
/// without its neighbours; `null` when they would still be one point.
export function zoomTo(session: SessionDetail, items: MediaItem[], widthPx: number, look: SessionLook): Span | null {
  const [first, last] = [localMs(items[0].taken_at), localMs(items[items.length - 1].taken_at)]
  const around = Math.max(1000, (last - first) * AROUND)
  const times = session.media.map((item) => localMs(item.taken_at))
  const before = Math.max(localMs(session.start), ...times.filter((ms) => ms < first).map((ms) => ms + 1000))
  const after = Math.min(localMs(session.end), ...times.filter((ms) => ms > last).map((ms) => ms - 1000))
  // To the second, as the times of the media.
  const text = (ms: number) => new Date(Math.round(ms / 1000) * 1000).toISOString().slice(0, 19).replace('T', ' ')
  const span = { start: text(Math.max(before, first - around)), end: text(Math.min(after, last + around)) }
  return hung(within(session, span), widthPx, look).length > 1 ? span : null
}

/// The session as if it were `span` alone. Its stretches stay whole: `bars`
/// cuts them, and a game keeps its colour.
export function within(session: SessionDetail, { start, end }: Span): SessionDetail {
  const [from, to] = [localMs(start), localMs(end)]
  const media = session.media.filter((item) => localMs(item.taken_at) >= from && localMs(item.taken_at) <= to)
  return { ...session, start, end, media }
}

/// Whether `b` is `a` read again: its id changes when its first media is
/// deleted, what is left of it does not.
export function sameEvening(a: SessionDetail, b: SessionDetail): boolean {
  const ids = new Set(a.media.map((item) => item.id))
  return b.media.some((item) => ids.has(item.id))
}

/// `Clip, 21:40`, `3 items, 21:40`; `exact`: with the seconds.
export function pointLabel(point: Point, exact = false): string {
  const time = formatTime(point.items[0].taken_at, exact)
  if (point.items.length > 1) return t('sessions.point.many', { count: formatNumber(point.items.length), time })
  return point.items[0].kind === 'clip' ? t('sessions.point.clip', { time }) : t('sessions.point.screenshot', { time })
}

/// A bar of the timeline: a stretch of one game, `left` and `width` in %.
export type Bar = { game: string; left: number; width: number; tone: number; recorded: boolean }

/// The colour of `game`. In a period, the games most played have theirs, and
/// the others share the last one.
export function toneIndex(session: Told, game: string): number {
  if (session.period) {
    const rank = session.games.findIndex((g) => g.game === game)
    return rank < 0 ? TONES - 1 : Math.min(rank, TONES - 1)
  }
  const games = [...new Set(session.stretches.map((s) => s.game))]
  return Math.max(0, games.indexOf(game)) % TONES
}

export function bars(session: Told): Bar[] {
  const [from, to] = [localMs(session.start), localMs(session.end)]
  const span = to > from
  // Those of a part of a session only (`within`).
  const shown = session.stretches.filter(({ start, end }) => localMs(end) >= from && localMs(start) <= to)
  return shown.map(({ game, start, end, recorded }) => {
    const left = span ? place(session, start) : 0
    const right = span ? place(session, end) : 100
    return { game, left, width: right - left, tone: toneIndex(session, game), recorded }
  })
}
