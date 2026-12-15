<script lang="ts">
  import { onMount, tick } from 'svelte'

  import { hasForbiddenCharacter, stem, stripExtension } from '../lib/format'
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

<dialog bind:this={dialog} onclose={onclose} aria-labelledby="rename-title">
  <form onsubmit={submit}>
    <h2 id="rename-title" class="display">Renommer</h2>
    <div class="field" class:bad={error}>
      <input
        bind:this={input}
        bind:value={name}
        maxlength={MAX_LENGTH}
        aria-label="Nouveau nom"
        aria-invalid={error !== null}
        aria-describedby={described}
        spellcheck="false"
      />
      <span class="ext">{extension}</span>
    </div>
    {#if error}<p class="error" id="rename-error" role="alert">{error}</p>{/if}
    {#if typedExtension}<p class="hint" id="rename-ext">L'extension {extension} est ajoutée d'office : elle sera retirée du nom.</p>{/if}
    {#if forbidden}<p class="hint" id="rename-chars">Les caractères &lt; &gt; : " / \ | ? * seront retirés du nom.</p>{/if}
    <div class="actions">
      <button class="btn pri" type="submit" disabled={busy || !stripExtension(name, extension)}>Renommer</button>
      <button class="btn" type="button" onclick={() => dialog.close()}>Annuler</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: 440px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: 8px;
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
</style>
