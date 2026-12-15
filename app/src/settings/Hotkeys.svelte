<script lang="ts">
  import type { HotkeyConfig } from '../lib/types'
  import HotkeyPicker from './HotkeyPicker.svelte'

  // Raccourcis: the four hotkeys of the engine.
  let { hotkeys = $bindable() }: { hotkeys: HotkeyConfig } = $props()

  const NAMES: Record<keyof HotkeyConfig, string> = {
    clip: 'Sauvegarder un clip',
    screenshot: 'Screenshot',
    hotsample_screenshot: 'Capture agrandie (hotsampling)',
    toggle_buffer: 'Activer ou désactiver le buffer',
  }
  const ORDER: (keyof HotkeyConfig)[] = ['clip', 'screenshot', 'hotsample_screenshot', 'toggle_buffer']
</script>

{#each ORDER as which (which)}
  <HotkeyPicker bind:hotkeys {which} title={NAMES[which]} names={NAMES} />
{/each}
