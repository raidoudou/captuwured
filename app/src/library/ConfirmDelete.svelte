<script lang="ts">
  import { onMount } from 'svelte'

  import { formatCount } from '../lib/format'

  // Before sending media to the recycle bin (never deleted for good).
  let { count, onconfirm, onclose }: { count: number; onconfirm: () => void; onclose: () => void } = $props()

  let dialog: HTMLDialogElement
  let cancel: HTMLButtonElement

  onMount(() => {
    dialog.showModal()
    // Enter must not send to the recycle bin by mistake.
    cancel.focus()
  })
</script>

<dialog bind:this={dialog} onclose={onclose} aria-labelledby="delete-title" aria-describedby="delete-text">
  <h2 id="delete-title" class="display">Mettre {formatCount(count, 'élément', 'éléments')} à la corbeille ?</h2>
  <p id="delete-text">Les fichiers vont dans la corbeille de Windows ; vous pourrez les y restaurer.</p>
  <div class="actions">
    <button
      class="btn danger"
      onclick={() => {
        onconfirm()
        dialog.close()
      }}>Mettre à la corbeille</button
    >
    <button class="btn" bind:this={cancel} onclick={() => dialog.close()}>Annuler</button>
  </div>
</dialog>

<style>
  dialog {
    width: 440px;
    padding: 22px 24px 20px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--dialog);
    color: var(--tx);
    box-shadow: var(--shadow-menu);
  }

  dialog::backdrop {
    background: var(--backdrop);
  }

  h2 {
    margin: 0 0 8px;
    font-size: 20px;
    line-height: 28px;
  }

  p {
    margin: 0;
    color: var(--mut);
    font-size: 13.5px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 20px;
  }
</style>
