<script lang="ts">
  import { onMount } from 'svelte'

  import { t } from '../lib/i18n.svelte'

  // Before the first share to a ShareX host (catbox.moe…): its files are
  // public. Accepted once per uploader (`shareAcceptPublic`). The settings
  // ask it too, when an uploader is picked for the automatic uploads: their
  // own title, button and a line on what follows.
  let {
    name,
    title,
    confirmLabel,
    note = null,
    onconfirm,
    onclose,
  }: {
    name: string
    /// Default: « Ce fichier sera public sur <name> ».
    title?: string
    confirmLabel?: string
    /// A second paragraph (what the choice does).
    note?: string | null
    onconfirm: () => void
    onclose: () => void
  } = $props()

  let dialog: HTMLDialogElement
  let cancel: HTMLButtonElement

  onMount(() => {
    dialog.showModal()
    // Enter must not publish by mistake.
    cancel.focus()
  })
</script>

<dialog data-part="dialog" bind:this={dialog} onclose={onclose} aria-labelledby="public-title" aria-describedby="public-text">
  <h2 data-part="dialog-title" id="public-title" class="display">{title ?? t('library.public.title', { name })}</h2>
  <p data-part="dialog-text" id="public-text">
    {t('library.public.text', { name })}
  </p>
  {#if note}<p class="note" data-part="dialog-text">{note}</p>{/if}
  <div class="actions" data-part="dialog-actions">
    <button
      class="btn pri"
      onclick={() => {
        onconfirm()
        dialog.close()
      }}>{confirmLabel ?? t('library.action.share')}</button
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
      border-radius: var(--radius-dialog);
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

    .note {
      margin-top: 8px;
    }

    .actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 20px;
    }
  }
</style>
