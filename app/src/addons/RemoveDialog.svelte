<script lang="ts">
  import { onMount } from 'svelte'

  import { t } from '../lib/i18n.svelte'
  import type { InstalledAddon } from '../lib/types'

  // « Remove »: what goes with it said first (the secrets of a share
  // destination, a file to keep). Cancelling has the focus.
  let {
    addon,
    onremove,
    onclose,
  }: {
    addon: InstalledAddon
    onremove: () => void
    onclose: () => void
  } = $props()

  let dialog: HTMLDialogElement
  let cancel: HTMLButtonElement
  let remove = false

  onMount(() => {
    dialog.showModal()
    cancel.focus()
  })
</script>

<dialog
  bind:this={dialog}
  onclose={() => (remove ? onremove() : onclose())}
  aria-labelledby="addon-remove-title"
  aria-describedby="addon-remove-text"
  data-part="dialog"
>
  <h2 id="addon-remove-title" class="display" data-part="dialog-title">{t('addons.remove.title', { name: addon.name })}</h2>
  <div id="addon-remove-text" data-part="dialog-text">
    <p>{addon.origin === 'file' ? t('addons.remove.file') : t('addons.remove.text')}</p>
    {#if addon.type === 'sharing'}<p>{t('addons.remove.sharing')}</p>{/if}
  </div>
  <div class="actions" data-part="dialog-actions">
    <!-- ui-craft-detect-ignore-rule: dark-pattern/destructive-no-confirm (this dialog is the confirmation) -->
    <button
      class="btn danger"
      onclick={() => {
        remove = true
        dialog.close()
      }}>{t('addons.remove')}</button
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
      margin: 0 0 8px;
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
