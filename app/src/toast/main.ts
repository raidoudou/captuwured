import { mount } from 'svelte'

import '../lib/theme.css'
import { onConfigChanged, settingsGet } from '../lib/api'
import { startTheme } from '../lib/theme'
import Toasts from './Toasts.svelte'

// The notification window. The cards first: the core waits for them
// (`toast_layout`) and gives the page up if they are late. Then the theme of
// the app, as the main window, without holding them: `settings_get` waits
// while settings are being saved or the engine restarts.
const app = mount(Toasts, { target: document.getElementById('app')! })

const theme = startTheme('system')
void settingsGet()
  .then((view) => theme.set(view.config?.ui.theme ?? 'system'))
  .catch(() => undefined)
void onConfigChanged((config) => theme.set(config.ui.theme))

export default app
