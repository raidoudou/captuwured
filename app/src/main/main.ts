import '../styles/layers.css'
import { mount } from 'svelte'

import '../lib/theme.css'
import '../styles/base.css'
import '../styles/windows11/tokens.css'
import '../styles/windows11/controls.css'
import '../styles/windows11/motion.css'
import { addonThemeTokens, onAddonsChanged, onConfigChanged, settingsGet, styleBroken } from '../lib/api'
import { startLanguage } from '../lib/i18n.svelte'
import { rememberedStyle, startStyle } from '../lib/style'
import { afterTwoFrames, healthFailures, partsToCheck, probeParts } from '../lib/styleHealth'
import { rememberedTheme, rememberedTokens, startTheme, withAddonTokens } from '../lib/theme'
import type { Style } from '../lib/types'
import Shell from './Shell.svelte'

// The computed styles of the page, to prove CSS moves change nothing.
if (import.meta.env.DEV) void import('../dev/styleSnapshot')

// The theme is applied before the first render: the one of the last start
// (`theme-boot.js` showed it already; a first launch: the one it would
// choose) at once, then the one of `config.toml` (an unreadable file:
// that same one). The settings page shows the theme picked before it is
// saved. A theme add-on: its colours kept by the last start at once, then
// those the core reads from the add-on. The style likewise: its CSS kept by
// the last start, then the one the core reads; an add-on installed,
// updated or removed is read again (a style removed: Windows 11).
const theme = withAddonTokens(startTheme(rememberedTheme(), rememberedTokens() ?? undefined), addonThemeTokens)
const kept = rememberedStyle()
// A style that hides the navigation, its Settings entry or the window
// buttons is taken off at once (the core saves Windows 11 and says so),
// checked once the page is mounted.
let markMounted: () => void = () => {}
const mounted = new Promise<void>((resolve) => (markMounted = resolve))
const style = startStyle(kept.setting, kept.css ?? undefined, undefined, undefined, undefined, {
  probe: () => healthFailures(probeParts(document, partsToCheck(document))),
  afterFrames: () => mounted.then(() => afterTwoFrames()),
  onBroken: (id, failures) => {
    console.warn(`style ${id} hid:`, failures)
    void styleBroken(id).catch((e) => console.warn('style not put back:', e))
  },
})
// A theme add-on in use updated or removed: its colours read again.
void onAddonsChanged(() => theme.refresh())
const ui = await settingsGet()
  .then((view) => ({ theme: view.config?.ui.theme ?? 'auto', style: view.config?.ui.style ?? kept.setting }))
  .catch(() => ({ theme: 'auto' as const, style: kept.setting }))
theme.set(ui.theme, { remember: true })
let savedStyle: Style = ui.style
void style.set(savedStyle, { remember: true })
void onConfigChanged((config) => {
  theme.set(config.ui.theme, { remember: true })
  savedStyle = config.ui.style
  void style.set(savedStyle, { remember: true })
})
void onAddonsChanged(() => void style.set(savedStyle, { remember: true }))
// The texts in the language of the app from the first render, then live.
await startLanguage()

const app = mount(Shell, { target: document.getElementById('app')!, props: { theme, style } })
markMounted()
export default app
