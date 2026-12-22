// How the pages write numbers, sizes and dates: in the language in use.

import { formatNumber, intl, language, t } from './i18n.svelte'

const pad = (n: number) => String(n).padStart(2, '0')

/// `0:07`, `2:00`, `1:02:03`.
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = total % 60
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${minutes}:${pad(seconds)}`
}

/// The units of `formatBytes`, in the language in use.
const units = () => [t('common.size.b'), t('common.size.kb'), t('common.size.mb'), t('common.size.gb'), t('common.size.tb')]

/// `850 kB`, `12.3 MB`, `1.2 GB` (`12,3 Mo` in French): powers of 1 000 (as
/// the memory of the buffer is counted), one decimal under 100, none when
/// it is zero.
export function formatBytes(n: number): string {
  const UNITS = units()
  let unit = 0
  let value = Math.max(0, n)
  while (value >= 1000 && unit < UNITS.length - 1) {
    value /= 1000
    unit++
  }
  let rounded = value < 100 ? Math.round(value * 10) / 10 : Math.round(value)
  if (rounded >= 1000 && unit < UNITS.length - 1) {
    rounded = Math.round(rounded / 100) / 10
    unit++
  }
  if (unit === 0) rounded = Math.round(value)
  return `${formatNumber(rounded)} ${UNITS[unit]}`
}

/// The date and time formats by language and shape (`Intl` objects are
/// costly to build, and a grid has thousands of cards).
const dateTimeFormats = new Map<string, Intl.DateTimeFormat>()

type Shape = 'day' | 'dayYear' | 'time' | 'seconds' | 'weekday' | 'weekdayShort' | 'weekdayYear' | 'month' | 'monthShort' | 'days'

const SHAPES: Record<Shape, Intl.DateTimeFormatOptions> = {
  day: { day: 'numeric', month: 'short' },
  dayYear: { day: 'numeric', month: 'short', year: 'numeric' },
  time: { timeStyle: 'short' },
  seconds: { timeStyle: 'medium' },
  weekday: { weekday: 'long', day: 'numeric', month: 'long' },
  weekdayYear: { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' },
  weekdayShort: { weekday: 'short' },
  month: { month: 'long', year: 'numeric' },
  monthShort: { month: 'short' },
  days: { day: 'numeric', month: 'long', year: 'numeric' },
}

function dateTimeFormat(shape: Shape): Intl.DateTimeFormat {
  const key = `${language().code}|${shape}`
  let format = dateTimeFormats.get(key)
  if (!format) {
    format = intl((code) => new Intl.DateTimeFormat(code, SHAPES[shape]))
    dateTimeFormats.set(key, format)
  }
  return format
}

/// `"2026-12-12 21:04:33"` as a local time; `null` when it is not one.
function localDate(s: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})(?::(\d{2}))?/.exec(s)
  if (!m) return null
  const [year, month, day, hours, minutes, seconds] = m.slice(1).map((part) => Number(part ?? 0))
  if (month < 1 || month > 12 || day < 1 || day > 31 || hours > 23 || minutes > 59) return null
  return new Date(year, month - 1, day, hours, minutes, seconds)
}

const capitalized = (s: string) => s.charAt(0).toLocaleUpperCase() + s.slice(1)

/// `Saturday, December 12` (`Samedi 12 décembre` in French), with its year
/// when it is not `currentYear`.
export function formatDay(s: string, currentYear?: number): string {
  const when = localDate(s)
  if (!when) return s
  return capitalized(dateTimeFormat(when.getFullYear() === currentYear ? 'weekday' : 'weekdayYear').format(when))
}

/// `9:04 PM`, `21:04` in French; `exact`: with its seconds.
export function formatTime(s: string, exact = false): string {
  const when = localDate(s)
  return when ? dateTimeFormat(exact ? 'seconds' : 'time').format(when) : s
}

/// `2026-12` → `December 2026`, `Décembre 2026`.
export function formatMonth(month: string): string {
  const when = localDate(`${month}-01 00:00`)
  return when ? capitalized(dateTimeFormat('month').format(when)) : month
}

/// `Dec 12`, `Mon` and `Dec` of a day or a time.
const written = (shape: Shape) => (s: string) => {
  const when = localDate(`${s.slice(0, 10)} 00:00`)
  return when ? dateTimeFormat(shape).format(when) : s
}
export const formatDateShort = written('day')
export const formatWeekday = written('weekdayShort')
export const formatMonthShort = written('monthShort')

/// `December 14 – 20, 2026`; a single day when they are the same.
export function formatDays(from: string, to: string): string {
  const [first, last] = [localDate(`${from} 00:00`), localDate(`${to} 00:00`)]
  return first && last ? dateTimeFormat('days').formatRange(first, last) : from
}

/// `"2026-12-12 21:04:33"` → `Dec 12, 2026 · 9:04 PM` (`12 déc. 2026 ·
/// 21:04` in French); what it cannot read is given back as is. The year is
/// left out when it is `currentYear` (the cards are narrow).
export function formatTakenAt(s: string, currentYear?: number): string {
  const when = localDate(s)
  if (!when) return s
  const date = dateTimeFormat(when.getFullYear() === currentYear ? 'day' : 'dayYear').format(when)
  return `${date} · ${dateTimeFormat('time').format(when)}`
}

/// `3440×1440`.
export function formatResolution(width: number, height: number): string {
  return `${width}×${height}`
}

/// Length of the buffer: `2 min`, `45 s`, `1 min 30 s`.
export function formatBufferLength(seconds: number): string {
  const minutes = Math.floor(seconds / 60)
  const rest = Math.round(seconds % 60)
  if (minutes === 0) return `${rest} s`
  return rest === 0 ? `${minutes} min` : `${minutes} min ${rest} s`
}

/// The keys of a combination: `Alt+F10` → `['Alt', 'F10']`.
export function hotkeyKeys(combination: string): string[] {
  return combination
    .split('+')
    .map((key) => key.trim())
    .filter(Boolean)
}

/// A new name typed with the extension the file already has (`x.mp4` for
/// a `.mp4`): the core adds it, so it is taken off (no `x.mp4.mp4`).
export function stripExtension(name: string, extension: string): string {
  const trimmed = name.trim()
  if (!extension) return trimmed
  const cut = trimmed.length - extension.length
  return cut > 0 && trimmed.slice(cut).toLowerCase() === extension.toLowerCase() ? trimmed.slice(0, cut) : trimmed
}

/// Whether `name` has a character Windows refuses in a file name (the core
/// takes them out; the page only warns).
export function hasForbiddenCharacter(name: string): boolean {
  return /[<>:"/\\|?*]/.test(name)
}

/// A file name without its extension.
export function stem(name: string): string {
  const dot = name.lastIndexOf('.')
  return dot > 0 ? name.slice(0, dot) : name
}
