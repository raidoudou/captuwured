import { mount } from 'svelte'

import '../lib/theme.css'
import { onConfigChanged, settingsGet } from '../lib/api'
import { startLanguage } from '../lib/i18n.svelte'
import { rememberedTheme, startTheme } from '../lib/theme'
import Shell from './Shell.svelte'

// The theme is applied before the first render: the one of the last start
// (`theme-boot.js` showed it already; a first launch: the one it would
// choose) at once, then the one of `config.toml` (an unreadable file:
// that same one). The settings page shows the theme picked before it is
// saved.
const theme = startTheme(rememberedTheme())
const setting = await settingsGet()
  .then((view) => view.config?.ui.theme ?? 'auto')
  .catch(() => 'auto' as const)
theme.set(setting, { remember: true })
void onConfigChanged((config) => theme.set(config.ui.theme, { remember: true }))
// The texts in the language of the app from the first render, then live.
await startLanguage()

export default mount(Shell, { target: document.getElementById('app')!, props: { theme } })