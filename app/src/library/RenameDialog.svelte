<script lang="ts">
  import { onMount, tick } from 'svelte'

  import { hasForbiddenCharacter, stem, stripExtension } from '../lib/format'
  import { t } from '../lib/i18n.svelte'
  import type { MediaItem } from '../lib/types'

  // Renaming a media: the name without its extension (the core keeps it
  // and cleans the name; the page only warns). A refusal of the core (name
  // taken, not valid) stays in the dialog.
  let {
    item,
    onrename,
    onclose,
  }: {
    item: MediaItem
    /// Rejects with the French message of the core.
    onrename: (name: string) => Promise<void>
    /// Once the dialog is closed.
    onclose: () => void
  } = $props()

  /// Longest name offered (the core accepts longer; Windows paths do not
  /// like it).
  const MAX_LENGTH = 80

  let dialog: HTMLDialogElement
  let input: HTMLInputElement
  let name = $state('')
  let extension = $derived(item.name.slice(stem(item.name).length))
  let error = $state<string | null>(null)
  let busy = $state(false)

  let typedExtension = $derived(extension !== '' && stripExtension(name, extension) !== name.trim())
  let forbidden = $derived(hasForbiddenCharacter(name))
  let described = $derived(
    [error && 'rename-error', typedExtension && 'rename-ext', forbidden && 'rename-chars'].filter(Boolean).join(' ') ||
      undefined,
  )

  onMount(async () => {
    name = stem(item.name)
    dialog.showModal()
    await tick()
    input.select()
  })

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (busy) return
    busy = true
    error = null
    try {
      await onrename(stripExtension(name, extension))
      dialog.close()
    } catch (e) {
      error = String(e)
      input.focus()
    } finally {
      busy = false
    }
  }
</script>

<dialog data-part="dialog" bind:this={dialog} onclose={onclose} aria-labelledby="rename-title">
  <form data-part="dialog-form" onsubmit={submit}>
    <h2 data-part="dialog-title" id="rename-title" class="display">{t('library.action.rename')}</h2>
    <div class="field" data-part="dialog-field" class:bad={error}>
      <input
        bind:this={input}
        data-part="dialog-input"
        bind:value={name}
        maxlength={MAX_LENGTH}
        aria-label={t('library.rename.label')}
        aria-invalid={error !== null}
        aria-describedby={described}
        spellcheck="false"
      />
      <span class="ext" data-part="dialog-input-suffix">{extension}</span>
    </div>
    {#if error}<p class="error" data-part="dialog-error" id="rename-error" role="alert">{error}</p>{/if}
    {#if typedExtension}<p class="hint" data-part="dialog-hint" id="rename-ext">{t('library.rename.extension', { extension })}</p>{/if}
    {#if forbidden}<p class="hint" data-part="dialog-hint" id="rename-chars">{t('library.rename.forbidden')}</p>{/if}
    <div class="actions" data-part="dialog-actions">
      <button class="btn pri" type="submit" disabled={busy || !stripExtension(name, extension)}>{t('library.action.rename')}</button>
      <button class="btn" type="button" onclick={() => dialog.close()}>{t('common.cancel')}</button>
    </div>
  </form>
</dialog>

<style>
  @layer windows11 {
    dialog {
      width: 440px;
      padding: 0;
      border: 1px solid var(--line);
      border-radius: var(--radius-dialog);
      background: var(--dialog);
      color: var(--tx);
      box-shadow: var(--shadow-menu);
    }

    dialog::backdrop {
      background: var(--backdrop);
    }

    form {
      padding: 22px 24px 20px;
    }

    h2 {
      margin: 0 0 14px;
      font-size: 20px;
      line-height: 28px;
    }

    .field {
      height: 32px;
      display: flex;
      align-items: center;
      padding: 0 11px;
      background: var(--field);
      border: 1px solid var(--line);
      border-bottom-color: var(--line-strong);
      border-radius: 5px;
      font-size: 13.5px;
    }

    .field:focus-within {
      border-bottom: 2px solid var(--acc);
    }

    .field.bad {
      border-bottom: 2px solid var(--danger);
    }

    input {
      flex: 1;
      min-width: 0;
      border: 0;
      background: transparent;
      font-size: 13.5px;
    }

    /* The field shows the focus (accent bottom line, as Windows does). */
    input:focus-visible {
      outline: 2px solid transparent;
    }

    .ext {
      color: var(--dim);
    }

    .error,
    .hint {
      margin: 8px 0 0;
      font-size: 12.5px;
    }

    .error {
      color: var(--danger);
    }

    .hint {
      color: var(--mut);
    }

    .actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 20px;
    }
  }
</style>
