import { mount } from 'svelte'

import '../lib/theme.css'
import { onConfigChanged, settingsGet } from '../lib/api'
import { startTheme } from '../lib/theme'
import Toasts from './Toasts.svelte'

// The notification window: the theme of the app, as the main window.
const theme = startTheme('system')
const setting = await settingsGet()
  .then((view) => view.config?.ui.theme ?? 'system')
  .catch(() => 'system' as const)
theme.set(setting)
void onConfigChanged((config) => theme.set(config.ui.theme))

export default mount(Toasts, { target: document.getElementById('app')! })
