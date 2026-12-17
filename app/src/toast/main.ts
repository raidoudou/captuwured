import { mount } from 'svelte'

import '../lib/theme.css'
import { addonThemeTokens, onAddonsChanged, onConfigChanged, settingsGet } from '../lib/api'
import { startLanguage } from '../lib/i18n.svelte'
import { rememberedTheme, rememberedTokens, startTheme, withAddonTokens } from '../lib/theme'
import Toasts from './Toasts.svelte'

// The notification window. The cards first: the core waits for them
// (`toast_layout`) and gives the page up if they are late. Then the theme of
// the app, as the main window, without holding them: `settings_get` waits
// while settings are being saved or the engine restarts.
const app = mount(Toasts, { target: document.getElementById('app')! })

const theme = withAddonTokens(startTheme(rememberedTheme(), rememberedTokens() ?? undefined), addonThemeTokens)
// A theme add-on in use updated or removed: its colours read again.
void onAddonsChanged(() => theme.refresh())
/// Set once `config-changed` came: the answer of `settingsGet`, older, is
/// dropped.
let changed = false
void onConfigChanged((config) => {
  changed = true
  theme.set(config.ui.theme, { remember: true })
})
void settingsGet()
  .then((view) => {
    if (!changed) theme.set(view.config?.ui.theme ?? 'auto', { remember: true })
  })
  .catch(() => undefined)

// The texts of the cards the window writes itself follow the app's language.
void startLanguage()

export default app
