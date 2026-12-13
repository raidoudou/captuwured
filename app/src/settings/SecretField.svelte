<script lang="ts">
  import { tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'

  // A secret (Fireshare token or password, header of an uploader): only
  // « Enregistré » or not is shown, never the value, which the core never
  // gives back. « Remplacer » opens an empty password field; once saved, the
  // field is emptied. The value only goes to `onsave`: never kept, logged
  // nor shown.
  let {
    id,
    set,
    savedLabel = 'Enregistré',
    label,
    describedby,
    onsave,
    onclear,
    onerror,
  }: {
    /// The id of the control (the title of its `Row` names it).
    id: string
    /// Saved in the Windows Credential Manager.
    set: boolean
    savedLabel?: string
    /// The name of the field (`aria-label`), for a row that has others.
    label?: string
    /// Ids that describe the field (its row's description and error): only ids that exist.
    describedby?: string
    onsave: (value: string) => Promise<void>
    /// `Effacer`; none: no such button.
    onclear?: () => Promise<void>
    onerror: (message: string | null) => void
  } = $props()

  let editing = $state(false)
  let value = $state('')
  let busy = $state(false)

  async function open() {
    onerror(null)
    value = ''
    editing = true
    await tick()
    document.getElementById(id)?.focus()
  }

  async function close() {
    value = ''
    editing = false
    await tick()
    document.getElementById(id)?.focus()
  }

  async function run(action: () => Promise<void>) {
    busy = true
    onerror(null)
    try {
      await action()
      await close()
    } catch (e) {
      onerror(String(e))
    } finally {
      busy = false
    }
  }

  function save() {
    const secret = value
    if (secret === '') return
    // The field is emptied whatever the answer: the value is typed again.
    value = ''
    void run(() => onsave(secret))
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault()
      save()
    } else if (event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      void close()
    }
  }
</script>

{#if editing}
  <input
    {id}
    class="fld secret"
    type="password"
    autocomplete="new-password"
    spellcheck="false"
    aria-label={label}
    aria-describedby={describedby}
    bind:value
    disabled={busy}
    onkeydown={keydown}
  />
  <button class="btn sm pri" disabled={busy || value === ''} aria-busy={busy} onclick={save}>Enregistrer</button>
  <button class="btn sm ghost" disabled={busy} onclick={() => void close()}>Annuler</button>
{:else}
  {#if set}
    <span class="saved"><Icon name="check" size={13} />{savedLabel}</span>
  {:else}
    <span class="unset">Non enregistré</span>
  {/if}
  <button
    {id}
    class="btn sm"
    disabled={busy}
    aria-label={label ? `${set ? 'Remplacer' : 'Renseigner'} : ${label}` : undefined}
    aria-describedby={describedby}
    onclick={() => void open()}>{set ? 'Remplacer' : 'Renseigner'}</button
  >
  {#if set && onclear}
    {@const clear = onclear}
    <button
      class="btn sm ghost"
      disabled={busy}
      aria-label={label ? `Effacer : ${label}` : undefined}
      onclick={() => void run(clear)}>Effacer</button
    >
  {/if}
{/if}

<style>
  .secret {
    width: 220px;
  }

  .saved,
  .unset {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    white-space: nowrap;
  }

  .saved {
    color: var(--ok);
  }

  .unset {
    color: var(--dim);
  }

  .sm {
    height: 26px;
    padding: 0 9px;
    font-size: 12px;
  }
</style>
