import { afterEach, describe, expect, it } from 'vitest'

import {
  formatBufferLength,
  formatBytes,
  formatCount,
  formatDuration,
  formatResolution,
  formatTakenAt,
  hasForbiddenCharacter,
  hotkeyKeys,
  stem,
  stripExtension,
} from './format'
import { spaces, speak } from './testLanguage'

afterEach(() => speak('en'))

describe('formatDuration', () => {
  it('writes minutes and seconds', () => {
    expect(formatDuration(7_000)).toBe('0:07')
    expect(formatDuration(120_000)).toBe('2:00')
    expect(formatDuration(59_000)).toBe('0:59')
  })

  it('writes hours past one hour', () => {
    expect(formatDuration(3_723_000)).toBe('1:02:03')
  })

  it('rounds to the nearest second', () => {
    expect(formatDuration(119_600)).toBe('2:00')
    expect(formatDuration(0)).toBe('0:00')
  })
})

describe('formatBytes', () => {
  it('uses powers of 1 000 and one decimal', () => {
    expect(formatBytes(12_300_000)).toBe('12.3 MB')
    expect(formatBytes(1_200_000_000)).toBe('1.2 GB')
    expect(formatBytes(850_000)).toBe('850 kB')
    expect(formatBytes(750_000_000)).toBe('750 MB')
  })

  it('writes small sizes in bytes', () => {
    expect(formatBytes(0)).toBe('0 B')
    expect(formatBytes(999)).toBe('999 B')
  })

  it('drops a decimal that is zero', () => {
    expect(formatBytes(2_000_000)).toBe('2 MB')
  })

  it('goes to the next unit when rounding reaches 1 000', () => {
    expect(formatBytes(999_999)).toBe('1 MB')
    expect(formatBytes(999_960_000)).toBe('1 GB')
  })

  it('goes up to terabytes', () => {
    expect(formatBytes(1_500_000_000_000)).toBe('1.5 TB')
  })

  it('writes French units with a decimal comma', () => {
    speak('fr')
    expect(formatBytes(12_300_000)).toBe('12,3 Mo')
    expect(formatBytes(850_000)).toBe('850 ko')
    expect(formatBytes(999)).toBe('999 o')
    expect(formatBytes(1_500_000_000_000)).toBe('1,5 To')
  })
})

describe('formatTakenAt', () => {
  it('writes the day, the short month, the year and the time', () => {
    expect(spaces(formatTakenAt('2026-12-12 21:04:33'))).toBe('Dec 12, 2026 · 9:04 PM')
    expect(spaces(formatTakenAt('2026-03-07 09:04:05'))).toBe('Mar 7, 2026 · 9:04 AM')
    expect(spaces(formatTakenAt('2026-08-01 00:00:00'))).toBe('Aug 1, 2026 · 12:00 AM')
  })

  it('leaves out the current year when given it', () => {
    expect(spaces(formatTakenAt('2026-12-12 21:04:33', 2026))).toBe('Dec 12 · 9:04 PM')
    expect(spaces(formatTakenAt('2025-12-12 21:04:33', 2026))).toBe('Dec 12, 2025 · 9:04 PM')
  })

  it('writes French dates as before', () => {
    speak('fr')
    expect(formatTakenAt('2026-12-12 21:04:33')).toBe('12 déc. 2026 · 21:04')
    expect(formatTakenAt('2026-03-07 09:04:05')).toBe('7 mars 2026 · 09:04')
    expect(formatTakenAt('2026-08-01 00:00:00')).toBe('1 août 2026 · 00:00')
    expect(formatTakenAt('2026-12-12 21:04:33', 2026)).toBe('12 déc. · 21:04')
  })

  it('follows a change of language', () => {
    expect(spaces(formatTakenAt('2026-12-12 21:04:33', 2026))).toBe('Dec 12 · 9:04 PM')
    speak('fr')
    expect(formatTakenAt('2026-12-12 21:04:33', 2026)).toBe('12 déc. · 21:04')
  })

  it('gives back what it cannot read', () => {
    expect(formatTakenAt('yesterday')).toBe('yesterday')
    expect(formatTakenAt('2026-13-01 10:00:00')).toBe('2026-13-01 10:00:00')
  })
})

describe('formatResolution', () => {
  it('writes width × height', () => {
    expect(formatResolution(3440, 1440)).toBe('3440×1440')
  })
})

describe('formatCount', () => {
  it('agrees the word with the number', () => {
    expect(formatCount(0, 'élément', 'éléments')).toBe('0 élément')
    expect(formatCount(1, 'élément', 'éléments')).toBe('1 élément')
    expect(formatCount(2, 'élément', 'éléments')).toBe('2 éléments')
  })

  it('groups thousands with a narrow space', () => {
    expect(formatCount(5000, 'élément', 'éléments')).toBe('5 000 éléments')
  })
})

describe('formatBufferLength', () => {
  it('writes minutes, seconds, or both', () => {
    expect(formatBufferLength(120)).toBe('2 min')
    expect(formatBufferLength(45)).toBe('45 s')
    expect(formatBufferLength(90)).toBe('1 min 30 s')
  })
})

describe('hotkeyKeys', () => {
  it('splits a combination into its keys', () => {
    expect(hotkeyKeys('Alt+F10')).toEqual(['Alt', 'F10'])
    expect(hotkeyKeys('Ctrl + Shift+F10')).toEqual(['Ctrl', 'Shift', 'F10'])
  })
})

describe('stripExtension', () => {
  it('takes off the extension the file already has, case ignored', () => {
    expect(stripExtension('Atterrissage.mp4', '.mp4')).toBe('Atterrissage')
    expect(stripExtension('Atterrissage.MP4 ', '.mp4')).toBe('Atterrissage')
  })

  it('leaves any other name alone', () => {
    expect(stripExtension('Atterrissage.png', '.mp4')).toBe('Atterrissage.png')
    expect(stripExtension('mp4', '.mp4')).toBe('mp4')
    expect(stripExtension('Atterrissage', '')).toBe('Atterrissage')
  })
})

describe('hasForbiddenCharacter', () => {
  it('sees the characters Windows refuses in a file name', () => {
    for (const c of ['<', '>', ':', '"', '/', '\\', '|', '?', '*']) expect(hasForbiddenCharacter(`a${c}b`)).toBe(true)
    expect(hasForbiddenCharacter('Remise 50% — été')).toBe(false)
  })
})

describe('stem', () => {
  it('drops the extension of a file name', () => {
    expect(stem('Star Citizen 2026-12-12 21-04-33.mp4')).toBe('Star Citizen 2026-12-12 21-04-33')
    expect(stem('v1.2 final.png')).toBe('v1.2 final')
    expect(stem('sans extension')).toBe('sans extension')
  })
})
