// The recap of a week, a month or a year, told as an evening is: the looks
// and the share dialog take either (`Told`).

import { formatDateShort, formatDays, formatMonth, formatMonthShort, formatTime, formatWeekday } from '../lib/format'
import { t, tn } from '../lib/i18n.svelte'
import type { MediaItem, PeriodBucket, PeriodKind, PeriodRecap, SessionDetail, SessionStretch } from '../lib/types'
import { dayText, timesText } from './sessions'

/// What is told: an evening, or a `period` in the shape of one.
export type Told = SessionDetail & { period?: PeriodRecap }

/// `December 2026`, `2026`, `December 14 – 20, 2026`.
export function periodTitle({ kind, from, to }: PeriodRecap): string {
  if (kind === 'year') return from.slice(0, 4)
  return kind === 'month' ? formatMonth(from.slice(0, 7)) : formatDays(from, to)
}

/// The recap in the shape of an evening: its days for hours, a stretch per
/// run of days whose game most played is the same.
export function told(recap: PeriodRecap): Told {
  const stretches: SessionStretch[] = []
  let joins = false
  for (const { start, end, seconds, game } of recap.chart) {
    if (!game) {
      joins = false
      continue
    }
    const last = stretches[stretches.length - 1]
    const recorded = seconds > 0
    if (joins && last.game === game && last.recorded === recorded) last.end = `${end} 23:59:59`
    else stretches.push({ game, start: `${start} 00:00:00`, end: `${end} 23:59:59`, recorded })
    joins = true
  }
  return {
    id: `${recap.kind} ${recap.from}`,
    start: `${recap.from} 00:00:00`,
    end: `${recap.to} 23:59:59`,
    seconds: recap.seconds,
    games: recap.games.map(({ game, icon }) => ({ game, icon })),
    clips: recap.clips,
    screenshots: recap.screenshots,
    covers: [],
    stretches,
    media: recap.media,
    copies: [],
    period: recap,
  }
}

export const titleOf = (session: Told): string => (session.period ? periodTitle(session.period) : dayText(session))

/// `9:00 PM`: an hour of the day.
export const hourText = (hour: number): string => formatTime(`2026-01-01 ${String(hour).padStart(2, '0')}:00:00`)

/// Under the title: the times of an evening; the days of a period, and its
/// hour.
export function underOf(session: Told): string {
  const { period } = session
  if (!period) return timesText(session)
  return [
    tn('sessions.period.days', period.days),
    period.hour !== null && t('sessions.period.mostly', { time: hourText(period.hour) }),
  ]
    .filter(Boolean)
    .join(' · ')
}

/// When `item` was taken: its time in an evening, its day in a period.
export const momentOf = (session: Told, item: MediaItem): string =>
  session.period ? formatDateShort(item.taken_at) : formatTime(item.taken_at)

/// Both ends of what is told, as `momentOf`.
export const endsOf = ({ period, start, end }: Told): [string, string] =>
  period ? [formatDateShort(start), formatDateShort(end)] : [formatTime(start), formatTime(end)]

/// What the file is named after (`picture_name` of the app).
export function fileOf({ period, start }: Told): string {
  if (!period) return start.slice(0, 10)
  if (period.kind === 'week') return `${period.from}_${period.to}`
  return period.from.slice(0, period.kind === 'year' ? 4 : 7)
}

/// How high a bar is: its time played; a capture counts for ten minutes, so
/// that the days before the time was recorded show too.
export const weight = ({ seconds, captures }: PeriodBucket): number => seconds + captures * 600

/// What is written under a bar of the chart; of a month, a day in seven.
export function tick(kind: PeriodKind, start: string): string {
  if (kind === 'week') return formatWeekday(start)
  if (kind === 'year') return formatMonthShort(start)
  const day = Number(start.slice(8))
  return day % 7 === 1 ? String(day) : ''
}