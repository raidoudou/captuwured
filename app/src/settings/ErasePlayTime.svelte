<script lang="ts">
  import { onMount } from 'svelte'

  import { t } from '../lib/i18n.svelte'

  // Before erasing the time played (for good: it is in no file of its own).
  let { onconfirm, onclose }: { onconfirm: () => void; onclose: () => void } = $props()

  let dialog: HTMLDialogElement
  let cancel: HTMLButtonElement

  onMount(() => {
    dialog.showModal()
    // Enter must not erase by mistake.
    cancel.focus()
  })
</script>

<dialog data-part="dialog" bind:this={dialog} onclose={onclose} aria-labelledby="erase-title" aria-describedby="erase-text">
  <h2 data-part="dialog-title" id="erase-title" class="display">{t('settings.general.play_time.confirm_title')}</h2>
  <p data-part="dialog-text" id="erase-text">{t('settings.general.play_time.confirm_text')}</p>
  <div class="actions" data-part="dialog-actions">
    <button
      class="btn danger"
      onclick={() => {
        onconfirm()
        dialog.close()
      }}>{t('settings.general.play_time.confirm')}</button
    >
    <button class="btn" bind:this={cancel} onclick={() => dialog.close()}>{t('common.cancel')}</button>
  </div>
</dialog>

<style>
  @layer windows11 {
    dialog {
      width: 440px;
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
