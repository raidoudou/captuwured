// How the pages write numbers, sizes and dates: in French.

const pad = (n: number) => String(n).padStart(2, '0')

/// `0:07`, `2:00`, `1:02:03`.
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const seconds = total % 60
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${minutes}:${pad(seconds)}`
}

const UNITS = ['o', 'ko', 'Mo', 'Go', 'To']

/// `850 ko`, `12,3 Mo`, `1,2 Go`: powers of 1 000 (as the memory of the
/// buffer is counted), one decimal under 100, none when it is zero.
export function formatBytes(n: number): string {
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
  return `${String(rounded).replace('.', ',')} ${UNITS[unit]}`
}

const MONTHS = ['janv.', 'févr.', 'mars', 'avr.', 'mai', 'juin', 'juil.', 'août', 'sept.', 'oct.', 'nov.', 'déc.']

/// `"2026-12-12 21:04:33"` → `12 déc. 2026 · 21:04`; what it cannot read is
/// given back as is. The year is left out when it is `currentYear` (the
/// cards are narrow).
export function formatTakenAt(s: string, currentYear?: number): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})/.exec(s)
  if (!m) return s
  const [, year, month, day, hours, minutes] = m
  const name = MONTHS[Number(month) - 1]
  if (!name) return s
  const date = Number(year) === currentYear ? `${Number(day)} ${name}` : `${Number(day)} ${name} ${year}`
  return `${date} · ${hours}:${minutes}`
}

/// `3440×1440`.
export function formatResolution(width: number, height: number): string {
  return `${width}×${height}`
}

const NUMBER = new Intl.NumberFormat('fr-FR')

/// `1 élément`, `5 000 éléments` (French rule: 0 and 1 are singular).
export function formatCount(n: number, singular: string, plural: string): string {
  return `${NUMBER.format(n)} ${n > 1 ? plural : singular}`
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
