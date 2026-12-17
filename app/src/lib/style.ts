// The style (skin) of a page: Windows 11, built in, or the CSS of a style
// add-on in one `<style id="captuwured-style">` of `<head>`. That CSS is
// all in `@layer style` (the core wraps it): it beats the Windows 11 look
// (`@layer windows11`) and never what `@layer base` keeps `!important`.

import { addonStyleCss } from './api'
import type { Style, StyleCssView } from './types'

/// The setting `[ui] style` of `config.toml`.
export type StyleSetting = Style

/// Where the last style setting is kept for the next start, and its CSS
/// (JSON `StyleCssView`): `theme-boot.js` shows it before the first paint.
/// Kept in step with `theme-boot.js`.
export const STYLE_STORAGE_KEY = 'captuwured.style'
export const STYLE_CSS_KEY = 'captuwured.style.css'

/// The `<style>` the style is written to (also by `theme-boot.js`).
export const STYLE_ELEMENT_ID = 'captuwured-style'

/// The order of the layers, written before the CSS of a style: a style
/// read before `layers.css` must not take the first place (the lowest).
const LAYER_ORDER = '@layer base, windows11, style;\n'

/// `addon:<id>` read: its id; `null` for any other. The id as the core
/// allows it (`clipper_addons::id_ok`).
export function addonStyle(setting: string): string | null {
  const found = /^addon:([a-z0-9][a-z0-9-]{1,46}[a-z0-9])$/.exec(setting)
  return found ? found[1] : null
}

function cssView(value: unknown): StyleCssView | null {
  const v = value as StyleCssView | null
  return v && typeof v.id === 'string' && typeof v.version === 'string' && typeof v.css === 'string' ? v : null
}

/// The style kept by the last start, with its CSS when it is that of the
/// same add-on; Windows 11 when none or unreadable.
export function rememberedStyle(storage: Pick<Storage, 'getItem'> | undefined = globalThis.localStorage): {
  setting: StyleSetting
  css: StyleCssView | null
} {
  try {
    const value = storage?.getItem(STYLE_STORAGE_KEY) ?? null
    const id = value ? addonStyle(value) : null
    if (!id) return { setting: 'windows11', css: null }
    let css: StyleCssView | null = null
    try {
      css = cssView(JSON.parse(storage?.getItem(STYLE_CSS_KEY) ?? 'null'))
    } catch {
      css = null
    }
    return { setting: `addon:${id}`, css: css && css.id === id ? css : null }
  } catch {
    return { setting: 'windows11', css: null }
  }
}

function rememberStyle(
  setting: StyleSetting,
  css: StyleCssView | null,
  storage: Pick<Storage, 'setItem' | 'removeItem'> | undefined,
) {
  try {
    storage?.setItem(STYLE_STORAGE_KEY, setting)
    if (css) storage?.setItem(STYLE_CSS_KEY, JSON.stringify(css))
    else storage?.removeItem(STYLE_CSS_KEY)
  } catch {
    // Storage refused: the next start shows Windows 11 for a moment.
  }
}

/// What a page needs of `document`.
type StyleDocument = {
  getElementById(id: string): unknown
  createElement(tag: 'style'): unknown
  head: { appendChild(node: never): unknown }
}

type Sheet = { id: string; textContent: string | null; disabled: boolean }

export type StyleControl = {
  /// Shows `setting` (the CSS read from the core); `remember`: the saved
  /// setting, kept for the next start. Resolves once shown; a CSS that
  /// cannot be read leaves Windows 11.
  set(setting: StyleSetting, options?: { remember?: boolean }): Promise<void>
  /// The style off (Windows 11 shows) until `resume`.
  suspend(): void
  resume(): void
  /// The style shown (Windows 11 after a failure).
  current(): StyleSetting
}

/// Applies `initial` now with the CSS `initialCss` kept by the last start
/// (call it before mounting the page). `set` on `config-changed` with
/// `remember`; without it (a style tried in Settings), only shown.
export function startStyle(
  initial: StyleSetting,
  initialCss?: StyleCssView,
  read: (id: string) => Promise<StyleCssView> = addonStyleCss,
  doc: StyleDocument = document as unknown as StyleDocument,
  storage: Pick<Storage, 'setItem' | 'removeItem'> | undefined = globalThis.localStorage,
): StyleControl {
  let sheet = doc.getElementById(STYLE_ELEMENT_ID) as Sheet | null
  if (!sheet) {
    sheet = doc.createElement('style') as Sheet
    sheet.id = STYLE_ELEMENT_ID
    doc.head.appendChild(sheet as never)
  }
  const element = sheet
  let setting: StyleSetting = initial
  let asked = 0
  const show = (css: StyleCssView | null) => {
    element.textContent = css ? LAYER_ORDER + css.css : ''
  }
  show(addonStyle(initial) && initialCss?.id === addonStyle(initial) ? initialCss : null)
  return {
    async set(next, options) {
      const call = ++asked
      const id = addonStyle(next)
      if (!id) {
        setting = 'windows11'
        show(null)
        if (options?.remember) rememberStyle('windows11', null, storage)
        return
      }
      let css: StyleCssView | null = null
      try {
        css = await read(id)
      } catch (e) {
        console.warn('style not read:', e)
      }
      if (call !== asked) return
      setting = css ? next : 'windows11'
      show(css)
      if (options?.remember) rememberStyle(setting, css, storage)
    },
    suspend() {
      element.disabled = true
    },
    resume() {
      element.disabled = false
    },
    current: () => setting,
  }
}
