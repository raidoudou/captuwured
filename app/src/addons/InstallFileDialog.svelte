<script lang="ts">
  import { onMount } from 'svelte'

  import { t } from '../lib/i18n.svelte'
  import type { FileInstallPreview } from '../lib/types'
  import { fileDialogLines } from './addons'

  // « Install from a file… »: the add-on read and checked, not installed
  // yet. Anything installed by hand is not verified: said before it is.
  // Cancelling is the safe choice: it has the focus, `Escape` does it.
  let {
    preview,
    oninstall,
    onclose,
  }: {
    preview: FileInstallPreview
    oninstall: () => void
    onclose: () => void
  } = $props()

  let dialog: HTMLDialogElement
  let cancel: HTMLButtonElement
  let install = false
  let lines = $derived(fileDialogLines(preview))

  onMount(() => {
    dialog.showModal()
    cancel.focus()
  })
</script>

<dialog
  bind:this={dialog}
  onclose={() => (install ? oninstall() : onclose())}
  aria-labelledby="addon-file-title"
  aria-describedby="addon-file-text"
>
  <h2 id="addon-file-title" class="display">{t('addons.file.title')}</h2>
  <div id="addon-file-text">
    <p class="what">{lines[0]}</p>
    {#each lines.slice(1) as line (line)}<p>{line}</p>{/each}
  </div>
  <div class="actions">
    <button
      class="btn danger"
      onclick={() => {
        install = true
        dialog.close()
      }}>{t('addons.install')}</button
    >
    <button class="btn" bind:this={cancel} onclick={() => dialog.close()}>{t('common.cancel')}</button>
  </div>
</dialog>

<style>
  @layer windows11 {
    dialog {
      width: 460px;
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
      margin: 0 0 8px;
      color: var(--mut);
      font-size: 13.5px;
    }

    .what {
      color: var(--tx);
      font-weight: 600;
    }

    .actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 20px;
    }
  }
</style>
