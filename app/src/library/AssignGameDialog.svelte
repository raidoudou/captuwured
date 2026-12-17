<script lang="ts">
  import { onMount, tick } from 'svelte'

  import { hasForbiddenCharacter } from '../lib/format'
  import { t, tn } from '../lib/i18n.svelte'
  import type { GameCount } from '../lib/types'
  import { gameLabel } from '../games/tiles'

  // « Attribuer à un jeu » : the game typed or picked among those of the
  // library (a new name creates it). A refusal of the core stays in the
  // dialog.
  let {
    count,
    games,
    onassign,
    onclose,
  }: {
    /// Media selected.
    count: number
    games: GameCount[]
    /// Rejects with the French message of the core.
    onassign: (game: string) => Promise<void>
    onclose: () => void
  } = $props()

  /// Longest name offered (the core cuts at 80).
  const MAX_LENGTH = 80

  let dialog: HTMLDialogElement
  let input: HTMLInputElement
  let game = $state('')
  let error = $state<string | null>(null)
  let busy = $state(false)
  let forbidden = $derived(hasForbiddenCharacter(game))

  onMount(async () => {
    dialog.showModal()
    await tick()
    input.focus()
  })

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    if (busy || forbidden || !game.trim()) return
    busy = true
    error = null
    try {
      await onassign(game.trim())
      dialog.close()
    } catch (e) {
      error = String(e)
      input.focus()
    } finally {
      busy = false
    }
  }
</script>

<dialog data-part="dialog" bind:this={dialog} onclose={onclose} aria-labelledby="assign-title">
  <form data-part="dialog-form" onsubmit={submit}>
    <h2 data-part="dialog-title" id="assign-title" class="display">{t('library.assign.title')}</h2>
    <p class="lead" data-part="dialog-text">{tn('library.assign.count', count)}</p>
    <div class="field" data-part="dialog-field" class:bad={error || forbidden}>
      <input
        bind:this={input}
        data-part="dialog-input"
        bind:value={game}
        list="assign-games"
        maxlength={MAX_LENGTH}
        placeholder={t('library.assign.placeholder')}
        aria-label={t('library.assign.label')}
        aria-invalid={error !== null || forbidden}
        aria-describedby={error ? 'assign-error' : forbidden ? 'assign-chars' : 'assign-hint'}
        spellcheck="false"
        autocomplete="off"
      />
      <datalist id="assign-games">
        {#each games as g (g.game)}<option value={g.game}>{gameLabel(g.game)}</option>{/each}
      </datalist>
    </div>
    {#if error}<p class="error" data-part="dialog-error" id="assign-error" role="alert">{error}</p>{/if}
    {#if forbidden}<p class="error" data-part="dialog-error" id="assign-chars">{t('library.assign.forbidden')}</p>{/if}
    <p class="hint" data-part="dialog-hint" id="assign-hint">{t('library.assign.hint')}</p>
    <div class="actions" data-part="dialog-actions">
      <button class="btn pri" type="submit" disabled={busy || forbidden || !game.trim()}>{t('library.assign.confirm')}</button>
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
      margin: 0 0 4px;
      font-size: 20px;
      line-height: 28px;
    }

    .lead {
      margin: 0 0 14px;
      color: var(--mut);
      font-size: 13px;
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

    input:focus-visible {
      outline: 2px solid transparent;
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
