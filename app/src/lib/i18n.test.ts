import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'

import { afterEach, describe, expect, it } from 'vitest'

import en from '../../locales/en.json'
import fr from '../../locales/fr.json'
import { appName, formatNumber, language, languageOptions, setLanguage, t, tn } from './i18n.svelte'
import type { LanguageView } from './types'

const strip = (catalog: Record<string, string>) =>
  Object.fromEntries(Object.entries(catalog).filter(([key]) => !key.startsWith('_')))

const LANGUAGES = [
  { code: 'en', name: 'English' },
  { code: 'fr', name: 'Français' },
]

function view(code: string, catalog: Record<string, string>, system = 'en'): LanguageView {
  return { code, system, languages: LANGUAGES, catalog: strip(catalog), fallback: strip(en), anti_uwu: false }
}

afterEach(() => setLanguage(view('en', en)))

describe('i18n', () => {
  it('speaks English before the app answers', () => {
    expect(language().code).toBe('en')
    expect(t('settings.general.theme.title')).toBe('Theme')
  })

  it('takes the catalog the app sends', () => {
    setLanguage(view('fr', fr))
    expect(language().code).toBe('fr')
    expect(t('settings.general.theme.title')).toBe('Thème')
    expect(t('tray.save_clip', { hotkey: 'Alt+F10' })).toBe('Enregistrer un clip (Alt+F10)')
  })

  it('writes the name of the app as « Anti-UwU » asks', () => {
    expect(appName().join('')).toBe('CaptUwUred')
    setLanguage({ ...view('en', en), anti_uwu: true })
    expect(appName().join('')).toBe('CaptuuuRed')
  })

  it('fills the parameters, once', () => {
    expect(t('tray.save_clip', { hotkey: 'Alt+F10' })).toBe('Save clip (Alt+F10)')
    expect(t('tray.save_clip')).toBe('Save clip ({hotkey})')
    expect(t('tray.save_clip', { hotkey: '{hotkey}', other: 1 })).toBe('Save clip ({hotkey})')
    expect(t('settings.general.language.system', { language: 'Français' })).toBe('System (Français)')
  })

  it('falls back to English, then to the key', () => {
    const partial = { ...strip(fr) }
    delete partial['tray.quit']
    setLanguage(view('fr', partial))
    expect(t('tray.quit')).toBe('Quit')
    expect(t('tray.settings')).toBe('Réglages…')
    expect(t('no.such.key')).toBe('no.such.key')
  })

  it('reads plurals as each language does', () => {
    expect(tn('common.clip_count', 0)).toBe('0 clips')
    expect(tn('common.clip_count', 1)).toBe('1 clip')
    expect(tn('common.clip_count', 2)).toBe('2 clips')
    expect(tn('common.clip_count', 1234)).toBe('1,234 clips')
    setLanguage(view('fr', fr))
    expect(tn('common.clip_count', 0)).toBe('0 clip')
    expect(tn('common.clip_count', 1)).toBe('1 clip')
    expect(tn('common.clip_count', 2)).toBe('2 clips')
    expect(tn('common.clip_count', 1234)).toBe('1 234 clips')
    // A category the catalog lacks (French `many` for a million): `.other`.
    expect(tn('common.clip_count', 1_000_000)).toBe('1 000 000 clips')
  })

  it('writes numbers as each language does', () => {
    expect(formatNumber(1.5)).toBe('1.5')
    expect(formatNumber(2.25, { maximumFractionDigits: 1 })).toBe('2.3')
    setLanguage(view('fr', fr))
    expect(formatNumber(1.5)).toBe('1,5')
    expect(formatNumber(1234.5)).toBe('1 234,5')
  })

  it('offers System, then each language by its own name', () => {
    setLanguage(view('en', en, 'fr'))
    expect(languageOptions('system')).toEqual([
      { value: 'system', label: 'System (Français)' },
      { value: 'en', label: 'English' },
      { value: 'fr', label: 'Français' },
    ])
    setLanguage(view('fr', fr, 'en'))
    expect(languageOptions('fr')[0]).toEqual({ value: 'system', label: 'Système (English)' })
    // A code saved whose pack is gone stays shown as it is.
    expect(languageOptions('de').at(-1)).toEqual({ value: 'de', label: 'de' })
    expect(languageOptions('de')).toHaveLength(4)
  })

  it('never breaks on a language code Intl refuses', () => {
    for (const code of ['de-ab1', 'de-x1', 'not a code', '']) {
      setLanguage({ ...view('fr', fr), code })
      expect(tn('common.clip_count', 2)).toBe('2 clips')
      expect(formatNumber(1.5)).toBe('1.5')
      expect(formatNumber(1.25, { maximumFractionDigits: 1 })).toBe('1.3')
    }
  })

  it('knows a saved code whatever its case', () => {
    setLanguage({ ...view('en', en), languages: [...LANGUAGES, { code: 'pt-BR', name: 'Português' }] })
    expect(languageOptions('pt-br')).toHaveLength(4)
    expect(languageOptions('FR')).toHaveLength(4)
    expect(languageOptions('de')).toHaveLength(5)
  })

  it('lists the languages, System first', () => {
    setLanguage(view('en', en, 'fr'))
    expect(language().system).toBe('fr')
    expect(language().languages.map((l) => l.name)).toEqual(['English', 'Français'])
  })
})

/// Every `.ts` and `.svelte` source of `app/src`, tests left out.
function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name)
    if (statSync(path).isDirectory()) return sources(path)
    return /\.(ts|svelte)$/.test(name) && !/\.test\.ts$/.test(name) ? [path] : []
  })
}

describe('the catalogs', () => {
  it('every key the front uses is in English', () => {
    const english = en as Record<string, string>
    const missing: string[] = []
    let used = 0
    for (const file of sources(join(import.meta.dirname, '..'))) {
      const text = readFileSync(file, 'utf8')
      for (const match of text.matchAll(/(?<![\w.])tn?\(\s*['"`]([\w.-]+)['"`]/g)) {
        used++
        const key = match[1]
        if (!(key in english) && !(`${key}.other` in english)) missing.push(`${file}: ${key}`)
      }
    }
    expect(used).toBeGreaterThan(0)
    expect(missing).toEqual([])
  })

  it('French has no key English lacks', () => {
    const english = en as Record<string, string>
    expect(Object.keys(fr).filter((key) => !(key in english))).toEqual([])
  })
})
