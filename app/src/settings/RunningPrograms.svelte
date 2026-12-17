<script lang="ts">
  import { onMount } from 'svelte'

  import GameIcon from '../games/GameIcon.svelte'
  import { runningPrograms } from '../lib/api'
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import type { RunningProgram } from '../lib/types'

  // The programs with a window open, to exclude one in a click: the game
  // detected first (« Game detected »), those already excluded greyed out.
  // Escape or « Close » closes it; the caller gives the focus back.
  let {
    exclude,
    onpick,
    onclose,
  }: {
    exclude: readonly string[]
    /// The executable picked (its file name).
    onpick: (exe: string) => void
    onclose: () => void
  } = $props()

  let dialog: HTMLDialogElement
  let title: HTMLHeadingElement
  let programs = $state.raw<RunningProgram[] | null>(null)
  let error = $state<string | null>(null)

  const excluded = (exe: string) => exclude.some((x) => x.toLowerCase() === exe.toLowerCase())

  async function load() {
    error = null
    try {
      programs = await runningPrograms()
    } catch (e) {
      programs = []
      error = t('settings.running.error', { error: String(e) })
    }
  }

  onMount(() => {
    dialog.showModal()
    // Not on a program: Enter must not exclude the first one (the game
    // detected) by mistake.
    title.focus()
    void load()
  })

  function pick(exe: string) {
    onpick(exe)
    dialog.close()
  }
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="running-title" aria-describedby="running-text" data-part="dialog">
  <h2 id="running-title" class="display" tabindex="-1" bind:this={title} data-part="dialog-title">{t('settings.running.title')}</h2>
  <p id="running-text" data-part="dialog-text">{t('settings.running.text')}</p>
  {#if programs === null}
    <p class="state" aria-live="polite">{t('settings.running.loading')}</p>
  {:else if error}
    <p class="state err" role="alert">{error}</p>
  {:else if !programs.length}
    <p class="state">{t('settings.running.empty')}</p>
  {:else}
    <ul aria-labelledby="running-title" data-part="program-list">
      {#each programs as program (program.exe)}
        {@const done = excluded(program.exe)}
        <li>
          <button class="row" disabled={done} onclick={() => pick(program.exe)} data-part="program-item">
            <GameIcon icon={program.icon} name={program.exe} size={20} />
            <span class="text">
              <span class="exe">{program.exe}</span>
              <span class="title">{program.title}</span>
            </span>
            {#if program.current}<span class="badge" data-part="program-badge">{t('settings.running.detected')}</span>{/if}
            {#if done}<span class="done">{t('settings.running.excluded')}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <div class="actions" data-part="dialog-actions">
    <button class="btn ghost" onclick={() => void load()}><Icon name="retry" size={14} />{t('settings.running.refresh')}</button>
    <button class="btn" onclick={() => dialog.close()}>{t('common.close')}</button>
  </div>
</dialog>

<style>
  @layer base {
    ul {
      overflow-y: auto !important;
    }
  }

  @layer windows11 {
    dialog {
      width: 520px;
      max-height: min(560px, 85vh);
      padding: 22px 24px 20px;
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
      background: var(--dialog);
      color: var(--tx);
      box-shadow: var(--shadow-menu);
    }

    dialog[open] {
      display: flex;
      flex-direction: column;
    }

    dialog::backdrop {
      background: var(--backdrop);
    }

    h2 {
      margin: 0 0 4px;
      font-size: 20px;
      line-height: 28px;
    }

    p {
      margin: 0;
      color: var(--mut);
      font-size: 13.5px;
    }

    .state {
      padding: 18px 0;
    }

    .err {
      color: var(--danger);
    }

    ul {
      flex: 1;
      min-height: 0;
      list-style: none;
      margin: 12px -8px 0;
      padding: 0;
    }

    .row {
      display: flex;
      align-items: center;
      gap: 10px;
      width: 100%;
      min-height: 44px;
      padding: 4px 8px;
      border: 0;
      border-radius: var(--radius-ctl);
      background: none;
      color: inherit;
      font: inherit;
      text-align: left;
      cursor: pointer;
    }

    .row:hover:not(:disabled) {
      background: var(--hover);
    }

    .row:focus-visible {
      outline-offset: -2px;
    }

    .row:disabled {
      cursor: default;
      opacity: 0.5;
    }

    .text {
      flex: 1;
      min-width: 0;
      display: flex;
      flex-direction: column;
    }

    .exe {
      font-size: 13.5px;
    }

    .title {
      color: var(--mut);
      font-size: 12px;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .badge {
      flex: none;
      padding: 1px 8px;
      border-radius: var(--radius-pill);
      background: var(--acc-bg);
      color: var(--acc);
      font-size: 12px;
    }

    .done {
      flex: none;
      color: var(--mut);
      font-size: 12px;
    }

    .actions {
      display: flex;
      justify-content: flex-end;
      gap: 8px;
      margin-top: 16px;
    }
  }
</style>
