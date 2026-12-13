<script lang="ts">
  // A switch of mockup B: « Activé » / « Désactivé » then the switch. Its
  // name is the title of its `Row` (same `id`).
  let { id, checked = $bindable(), disabled = false }: { id: string; checked: boolean; disabled?: boolean } = $props()
</script>

<span class="state" aria-hidden="true">{checked ? 'Activé' : 'Désactivé'}</span>
<input type="checkbox" role="switch" class="tg" {id} {disabled} bind:checked aria-describedby="{id}-d {id}-e" />

<style>
  .state {
    font-size: 13.5px;
    min-width: 64px;
    text-align: right;
  }
</style>
