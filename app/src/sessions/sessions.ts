// What the pages of the sessions compute: the list by month, and the
// timeline of a session (its bars and its points, in % of its length).

import { formatDay, formatTime } from '../lib/format'
import { formatNumber, t, tn } from '../lib/i18n.svelte'
import type { MediaItem, SessionDetail, SessionSummary } from '../lib/types'

/// Points of the timeline closer than this are one, in pixels.
export const MERGE_PX = 14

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

/// The points of the timeline drawn `widthPx` wide.
export function points(session: SessionDetail, widthPx: number): Point[] {
  const out: Point[] = []
  for (const item of session.media) {
    const left = place(session, item.taken_at)
    const last = out[out.length - 1]
    if (last && ((left - last.left) / 100) * widthPx < MERGE_PX) last.items.push(item)
    else out.push({ left, items: [item] })
  }
  return out
}

/// `Clip, 21:40`, `3 items, 21:40`.
export function pointLabel(point: Point): string {
  const time = formatTime(point.items[0].taken_at)
  if (point.items.length > 1) return t('sessions.point.many', { count: formatNumber(point.items.length), time })
  return point.items[0].kind === 'clip' ? t('sessions.point.clip', { time }) : t('sessions.point.screenshot', { time })
}

/// A bar of the timeline: a stretch of one game, `left` and `width` in %.
export type Bar = { game: string; left: number; width: number; tone: number; recorded: boolean }

export function bars(session: SessionDetail): Bar[] {
  const games = [...new Set(session.stretches.map((s) => s.game))]
  const span = localMs(session.end) > localMs(session.start)
  return session.stretches.map(({ game, start, end, recorded }) => {
    const left = span ? place(session, start) : 0
    const right = span ? place(session, end) : 100
    return { game, left, width: right - left, tone: games.indexOf(game) % TONES, recorded }
  })
}
