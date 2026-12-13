<script lang="ts">
  import { onMount } from 'svelte'

  // Before the first share to a ShareX host (catbox.moe…): its files are
  // public. Accepted once per uploader (`shareAcceptPublic`).
  let { name, onconfirm, onclose }: { name: string; onconfirm: () => void; onclose: () => void } = $props()

  let dialog: HTMLDialogElement
  let cancel: HTMLButtonElement

  onMount(() => {
    dialog.showModal()
    // Enter must not publish by mistake.
    cancel.focus()
  })
</script>

<dialog bind:this={dialog} onclose={onclose} aria-labelledby="public-title" aria-describedby="public-text">
  <h2 id="public-title" class="display">Ce fichier sera public sur {name}</h2>
  <p id="public-text">
    Les fichiers envoyés à {name} sont publics : toute personne qui a le lien peut les voir, et ils restent en ligne. Raidtech
    Clipper ne peut pas les supprimer ensuite.
  </p>
  <div class="actions">
    <button
      class="btn pri"
      onclick={() => {
        onconfirm()
        dialog.close()
      }}>Partager</button
    >
    <button class="btn" bind:this={cancel} onclick={() => dialog.close()}>Annuler</button>
  </div>
</dialog>

<style>
  dialog {
    width: 460px;
    padding: 22px 24px 20px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--main);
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
