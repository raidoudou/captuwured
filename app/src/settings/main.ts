import { mount } from 'svelte'

import '../lib/theme.css'
import { settingsGet } from '../lib/api'
import { startTheme } from '../lib/theme'
import App from './App.svelte'

// The theme is applied before the first render: the one of Windows at
// once, then the one of `config.toml` (an unreadable file: Windows). The page
// then follows its form (the theme picked shows at once, before it is
// saved) and `config-changed`.
const theme = startTheme('system')
const initial = await settingsGet().catch((e: unknown) => String(e))
theme.set(typeof initial === 'string' ? 'system' : (initial.config?.ui.theme ?? 'system'))

export default mount(App, { target: document.getElementById('app')!, props: { theme, initial } })
