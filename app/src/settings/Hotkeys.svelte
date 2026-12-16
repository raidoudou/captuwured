<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import type { HotkeyConfig } from '../lib/types'
  import HotkeyPicker from './HotkeyPicker.svelte'

  // Shortcuts: the four hotkeys of the engine.
  let { hotkeys = $bindable() }: { hotkeys: HotkeyConfig } = $props()

  let names: Record<keyof HotkeyConfig, string> = $derived({
    clip: t('settings.hotkeys.clip'),
    screenshot: t('settings.hotkeys.screenshot'),
    hotsample_screenshot: t('settings.hotkeys.hotsample_screenshot'),
    toggle_buffer: t('settings.hotkeys.toggle_buffer'),
  })
  const ORDER: (keyof HotkeyConfig)[] = ['clip', 'screenshot', 'hotsample_screenshot', 'toggle_buffer']
</script>

{#each ORDER as which (which)}
  <HotkeyPicker bind:hotkeys {which} title={names[which]} {names} />
{/each}
