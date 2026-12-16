<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import { HOTSAMPLE_KEYS } from '../lib/settingsForm'
  import type { HotkeyConfig } from '../lib/types'
  import HotkeyPicker from './HotkeyPicker.svelte'

  // Shortcuts: the six hotkeys of the engine.
  let { hotkeys = $bindable() }: { hotkeys: HotkeyConfig } = $props()

  let names: Record<keyof HotkeyConfig, string> = $derived({
    clip: t('settings.hotkeys.clip'),
    screenshot: t('settings.hotkeys.screenshot'),
    toggle_buffer: t('settings.hotkeys.toggle_buffer'),
    hotsample_x2: t('settings.hotkeys.hotsample', { factor: 2 }),
    hotsample_x3: t('settings.hotkeys.hotsample', { factor: 3 }),
    hotsample_x4: t('settings.hotkeys.hotsample', { factor: 4 }),
  })
  // The enlarged screenshots under the normal one, as before.
  const ORDER: (keyof HotkeyConfig)[] = ['clip', 'screenshot', ...HOTSAMPLE_KEYS.map((x) => x.key), 'toggle_buffer']
</script>

{#each ORDER as which (which)}
  <HotkeyPicker bind:hotkeys {which} title={names[which]} {names} />
{/each}
