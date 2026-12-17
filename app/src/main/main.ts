import '../styles/layers.css'
import { mount } from 'svelte'

import '../lib/theme.css'
import '../styles/base.css'
import '../styles/windows11/tokens.css'
import '../styles/windows11/controls.css'
import { addonThemeTokens, onAddonsChanged, onConfigChanged, settingsGet } from '../lib/api'
import { startLanguage } from '../lib/i18n.svelte'
import { rememberedStyle, startStyle } from '../lib/style'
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
const style = startStyle(kept.setting, kept.css ?? undefined)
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

export default mount(Shell, { target: document.getElementById('app')!, props: { theme, style } })
