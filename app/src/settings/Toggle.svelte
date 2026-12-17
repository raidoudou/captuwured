<script lang="ts">
  import { t } from '../lib/i18n.svelte'

  // A switch of mockup B: « On » / « Off » then the switch. Its
  // name is the title of its `Row` (same `id`).
  let { id, checked = $bindable(), disabled = false }: { id: string; checked: boolean; disabled?: boolean } = $props()
</script>

<span class="state" aria-hidden="true" data-part="toggle-state">{checked ? t('common.on') : t('common.off')}</span>
<input type="checkbox" role="switch" class="tg" data-part="toggle" {id} {disabled} bind:checked aria-describedby="{id}-d {id}-e" />

<style>
  @layer windows11 {
    .state {
      font-size: 13.5px;
      min-width: 64px;
      text-align: right;
    }
  }
</style>
