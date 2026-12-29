// For the tests: the front in English or in French, as the app would set it.
// Call `speak('en')` in an `afterEach` when a test switches to French.

import en from '../../locales/en.json'
import fr from '../../locales/fr.json'
import { setLanguage } from './i18n.svelte'

const strip = (catalog: Record<string, string>) =>
  Object.fromEntries(Object.entries(catalog).filter(([key]) => !key.startsWith('_')))

const CATALOGS = { en, fr } as const

export function speak(code: keyof typeof CATALOGS): void {
  setLanguage({
    code,
    system: 'en',
    languages: [
      { code: 'en', name: en._language },
      { code: 'fr', name: fr._language },
    ],
    catalog: strip(CATALOGS[code]),
    fallback: strip(en),
    anti_uwu: false,
  })
}

/// `text` with every kind of space (the narrow no-break space of French
/// numbers and English times) as a plain one, to compare.
export const spaces = (text: string) => text.replace(/\s/g, ' ')
