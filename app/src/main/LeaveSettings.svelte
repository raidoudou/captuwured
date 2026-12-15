<script lang="ts">
  import { onMount } from 'svelte'

  // Another page asked while the settings (or the profile of a game) have
  // changes not saved. `text`: what would be lost.
  let {
    text = 'Vos modifications des réglages seront perdues.',
    onleave,
    onclose,
  }: { text?: string; onleave: () => void; onclose: () => void } = $props()

  let dialog: HTMLDialogElement
  let cancel: HTMLButtonElement
  let leave = false

  onMount(() => {
    dialog.showModal()
    // Cancelling loses nothing: it has the focus.
    cancel.focus()
  })
</script>

<dialog
  bind:this={dialog}
  onclose={() => (leave ? onleave() : onclose())}
  aria-labelledby="leave-title"
  aria-describedby="leave-text"
>
  <h2 id="leave-title" class="display">Quitter sans enregistrer ?</h2>
  <p id="leave-text">{text}</p>
  <div class="actions">
    <button
      class="btn danger"
      onclick={() => {
        leave = true
        dialog.close()
      }}>Quitter</button
    >
    <button class="btn" bind:this={cancel} onclick={() => dialog.close()}>Annuler</button>
  </div>
</dialog>

<style>
  dialog {
    width: 420px;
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
