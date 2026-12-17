<script lang="ts">
  import { onMount } from 'svelte'

  import { t } from '../lib/i18n.svelte'

  // Another page asked while the settings (or the profile of a game) have
  // changes not saved. `text`: what would be lost.
  let {
    text,
    onleave,
    onclose,
  }: {
    /// What would be lost; the settings' changes by default.
    text?: string
    onleave: () => void
    onclose: () => void
  } = $props()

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
  data-part="dialog"
  onclose={() => (leave ? onleave() : onclose())}
  aria-labelledby="leave-title"
  aria-describedby="leave-text"
>
  <h2 id="leave-title" class="display" data-part="dialog-title">{t('app.leave.title')}</h2>
  <p id="leave-text" data-part="dialog-text">{text ?? t('app.leave.settings')}</p>
  <div class="actions" data-part="dialog-actions">
    <button
      class="btn danger"
      onclick={() => {
        leave = true
        dialog.close()
      }}>{t('app.leave.confirm')}</button
    >
    <button class="btn" bind:this={cancel} onclick={() => dialog.close()}>{t('common.cancel')}</button>
  </div>
</dialog>

<style>
  @layer windows11 {
    dialog {
      width: 420px;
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

    .actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 20px;
    }
  }
</style>
