import { mount } from 'svelte'

import '../lib/theme.css'
import { onConfigChanged, settingsGet } from '../lib/api'
import { startTheme } from '../lib/theme'
import Shell from './Shell.svelte'

// The theme is applied before the first render: the one of Windows at
// once, then the one of `config.toml` (an unreadable file: Windows). The
// settings page shows the theme picked before it is saved.
const theme = startTheme('system')
const setting = await settingsGet()
  .then((view) => view.config?.ui.theme ?? 'system')
  .catch(() => 'system' as const)
theme.set(setting)
void onConfigChanged((config) => theme.set(config.ui.theme))

export default mount(Shell, { target: document.getElementById('app')!, props: { theme } })