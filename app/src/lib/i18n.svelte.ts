// The texts of the front, in the language of the app.
//
// The catalogs are `app/locales/<code>.json`, shared with the Rust app,
// which holds the language in use: `startLanguage()` asks it once
// (`language_get`, packs included) and follows `language-changed`, so every
// window switches at once, without a restart. Until the app answers (and in
// the tests), the texts are English.
//
// How to add a string
//
// 1. Add the key to `app/locales/en.json` (English, sentence case) and to
//    `app/locales/fr.json` (French). Keys: `<area>.<part>.<item>`, lower
//    snake case segments: `library.empty.title`, `settings.general.theme.title`.
// 2. In a component or a module: `t('settings.general.theme.title')`. It is
//    reactive: a template or a `$derived` that calls it follows a change of
//    language. A constant computed once at module load does not: compute
//    labels in the component (`$derived`) or in a function.
// 3. Parameters: `{name}` in the text, `t('tray.save_clip', { hotkey })`.
//    Every language uses the parameters English uses (the Rust tests check).
// 4. A text that depends on a number: keys `<key>.one` and `<key>.other`,
//    read with `tn('common.clip_count', n)`; `{count}` is `n` written as the
//    language writes numbers. The category is that of `Intl.PluralRules`
//    (French: « 0 clip »), `.other` when the catalog lacks it.
// 5. Numbers in a text: `formatNumber(1.5)` (`1.5`, `1,5` in French), then
//    pass it as a parameter.
//
// A key used with a literal in `t('…')` / `tn('…')` must exist in
// `en.json`: `i18n.test.ts` reads the sources and fails otherwise.

import en from '../../locales/en.json'
import { languageGet, onLanguageChanged } from './api'
import type { LanguageChoice, LanguageView } from './types'

/// The values of the parameters of a text.
export type Params = Record<string, string | number>

const english: Record<string, string> = Object.fromEntries(
  Object.entries(en as Record<string, string>).filter(([key]) => !key.startsWith('_')),
)

/// The language in use and its texts. Raw: replaced whole by `setLanguage`,
/// never changed in place (the catalogs are large, nothing to proxy).
let current = $state.raw<{
  code: string
  system: string
  languages: LanguageChoice[]
  catalog: Record<string, string>
  fallback: Record<string, string>
  antiUwu: boolean
}>({
  code: 'en',
  system: 'en',
  languages: [{ code: 'en', name: (en as Record<string, string>)._language }],
  catalog: english,
  fallback: english,
  antiUwu: false,
})

/// Formatters by language; `Intl` objects are costly to build.
const plurals = new Map<string, Intl.PluralRules>()
const numbers = new Map<string, Intl.NumberFormat>()

/// `make` for the language in use, or for English when `Intl` refuses its
/// code (a pack with an odd tag must never break a window). Every `Intl`
/// object of the front is built through it (dates, times, collation…).
export function intl<T>(make: (code: string) => T): T {
  try {
    return make(current.code)
  } catch {
    return make('en')
  }
}

function pluralRules(): Intl.PluralRules {
  let rules = plurals.get(current.code)
  if (!rules) plurals.set(current.code, (rules = intl((code) => new Intl.PluralRules(code))))
  return rules
}

/// `text` with its `{name}` replaced by the values of `params`, in one pass
/// (a value is never read for parameters). One without a value stays.
function fill(text: string, params?: Params): string {
  if (!params) return text
  return text.replace(/\{(\w+)\}/g, (whole, name: string) =>
    Object.hasOwn(params, name) ? String(params[name]) : whole,
  )
}

/// The text of `key` in the language in use, with `params` in it. English
/// when the language lacks it, the key itself when English does too.
export function t(key: string, params?: Params): string {
  const text = current.catalog[key] ?? current.fallback[key] ?? english[key]
  if (text === undefined) {
    console.warn(`no text for the key ${key}`)
    return key
  }
  return fill(text, params)
}

/// The text of `key.<category>` for `n` (`.one`, `.other`…), `{count}`
/// being `n` written as the language writes numbers.
export function tn(key: string, n: number, params?: Params): string {
  const chosen = `${key}.${pluralRules().select(n)}`
  const other = `${key}.other`
  const text =
    current.catalog[chosen] ??
    current.catalog[other] ??
    current.fallback[chosen] ??
    current.fallback[other] ??
    english[chosen] ??
    english[other]
  if (text === undefined) {
    console.warn(`no text for the key ${other}`)
    return chosen
  }
  return fill(text, { count: formatNumber(n), ...params })
}

/// `value` as the language in use writes it (`1,234.5`, `1 234,5`).
export function formatNumber(value: number, options?: Intl.NumberFormatOptions): string {
  if (options) return intl((code) => new Intl.NumberFormat(code, options)).format(value)
  let format = numbers.get(current.code)
  if (!format) numbers.set(current.code, (format = intl((code) => new Intl.NumberFormat(code))))
  return format.format(value)
}

/// The language in use (`code`), the one `system` stands for, and those to
/// choose from (English, French, then the packs). Reactive.
export function language(): { code: string; system: string; languages: LanguageChoice[] } {
  return { code: current.code, system: current.system, languages: current.languages }
}

/// The name of the app as its logo writes it, in three parts: the middle
/// one has the accent. « Anti-UwU » changes it. Reactive.
export function appName(): [start: string, face: string, end: string] {
  return current.antiUwu ? ['Capt', 'uuu', 'Red'] : ['Capt', 'UwU', 'red']
}

/// The choices of the Language setting: « System (<its language>) », then
/// each language by its own name; `saved`, the value of `config.toml`, is
/// added as it is when no catalog has it, whatever the case (a pack
/// removed). Reactive.
export function languageOptions(saved: string): { value: string; label: string }[] {
  const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase()
  const nameOf = (code: string) => current.languages.find((l) => same(l.code, code))?.name ?? code
  const options = [
    { value: 'system', label: t('settings.general.language.system', { language: nameOf(current.system) }) },
    ...current.languages.map((l) => ({ value: l.code, label: l.name })),
  ]
  if (!options.some((o) => same(o.value, saved))) options.push({ value: saved, label: saved })
  return options
}

/// Takes the catalog the app sent. Also for the tests and the fake backend.
export function setLanguage(view: LanguageView): void {
  current = {
    code: view.code,
    system: view.system,
    languages: view.languages,
    catalog: view.catalog,
    fallback: view.fallback,
    antiUwu: view.anti_uwu,
  }
  if (typeof document !== 'undefined') document.documentElement.lang = view.code
}

/// Asks the app for its language, then follows its changes. A page outside
/// the app stays in English.
export async function startLanguage(): Promise<void> {
  /// Set once `language-changed` came: the older answer of `languageGet`
  /// is dropped.
  let changed = false
  // Listening first: a change made while `languageGet` is on its way is
  // not lost.
  await onLanguageChanged((view) => {
    changed = true
    setLanguage(view)
  }).catch(() => undefined)
  try {
    const view = await languageGet()
    if (!changed) setLanguage(view)
  } catch {
    // Outside the app: English.
  }
}
