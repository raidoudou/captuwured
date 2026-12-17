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
import Toasts from './Toasts.svelte'

// The computed styles of the page, to prove CSS moves change nothing.
if (import.meta.env.DEV) void import('../dev/styleSnapshot')

// The notification window. The cards first: the core waits for them
// (`toast_layout`) and gives the page up if they are late. Then the theme and
// the style of the app, as the main window, without holding them:
// `settings_get` waits while settings are being saved or the engine
// restarts.
const app = mount(Toasts, { target: document.getElementById('app')! })

const theme = withAddonTokens(startTheme(rememberedTheme(), rememberedTokens() ?? undefined), addonThemeTokens)
const kept = rememberedStyle()
const style = startStyle(kept.setting, kept.css ?? undefined)
let savedStyle: Style = kept.setting
// A theme add-on in use updated or removed: its colours read again.
void onAddonsChanged(() => theme.refresh())
/// Set once `config-changed` came: the answer of `settingsGet`, older, is
/// dropped.
let changed = false
void onConfigChanged((config) => {
  changed = true
  theme.set(config.ui.theme, { remember: true })
  savedStyle = config.ui.style
  void style.set(savedStyle, { remember: true })
})
void settingsGet()
  .then((view) => {
    if (changed) return
    theme.set(view.config?.ui.theme ?? 'auto', { remember: true })
    savedStyle = view.config?.ui.style ?? savedStyle
    void style.set(savedStyle, { remember: true })
  })
  .catch(() => undefined)
// A style add-on updated or removed shows at once.
void onAddonsChanged(() => void style.set(savedStyle, { remember: true }))

// The texts of the cards the window writes itself follow the app's language.
void startLanguage()

export default app
