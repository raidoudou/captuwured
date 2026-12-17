<script lang="ts">
  import { tick } from 'svelte'

  import { pickExe } from '../lib/api'
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import { addExclusion } from '../lib/settingsForm'
  import RunningPrograms from './RunningPrograms.svelte'

  // Détection: executables never taken for a game (on top of the built-in
  // list of the engine): typed, picked among the programs open, or chosen
  // on the disk.
  let { exclude = $bindable() }: { exclude: string[] } = $props()

  let typed = $state('')
  let error = $state<string | null>(null)
  let input = $state<HTMLInputElement>()
  let running = $state(false)
  let runningButton = $state<HTMLButtonElement>()

  /// Adds `path` (a name or a path); true when it was.
  function include(path: string): boolean {
    const added = addExclusion(exclude, path)
    if ('error' in added) {
      error = added.error
      return false
    }
    exclude = added.list
    error = null
    return true
  }

  function add(e: SubmitEvent) {
    e.preventDefault()
    if (!typed.trim()) return
    if (include(typed)) typed = ''
  }

  async function choose() {
    try {
      const exe = await pickExe(t('settings.detection.field'))
      if (exe !== null) include(exe)
    } catch (e) {
      error = t('settings.detection.error.pick', { error: String(e) })
    }
  }

  async function remove(i: number) {
    exclude = exclude.filter((_, j) => j !== i)
    await tick()
    // The focus goes to the next « Retirer », else to the field.
    const buttons = document.querySelectorAll<HTMLButtonElement>('.excluded button')
    ;(buttons[Math.min(i, buttons.length - 1)] ?? input)?.focus()
  }
</script>

<div class="card" data-part="exclusions">
  <div class="head" data-part="exclusions-header">
    <span class="title" id="exclude-t">{t('settings.detection.title')}</span>
    <span class="desc" id="exclude-d">{t('settings.detection.description')}</span>
  </div>
  {#if exclude.length}
    <ul class="excluded" aria-labelledby="exclude-t" data-part="exclusions-list">
      {#each exclude as exe, i (i)}
        <li data-part="exclusions-item">
          <span class="exe">{exe}</span>
          <!-- An edit of the form, undone until « Save »: no confirmation. ui-craft-detect-ignore-next-line -->
          <button class="btn ghost" aria-label={t('settings.detection.remove_label', { exe })} onclick={() => remove(i)}><Icon name="x" size={14} />{t('settings.detection.remove')}</button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty" data-part="exclusions-empty">{t('settings.detection.empty')}</p>
  {/if}
  <form class="add" onsubmit={add} data-part="exclusions-add">
    <input
      bind:this={input}
      class="fld"
      placeholder={t('settings.detection.placeholder')}
      aria-label={t('settings.detection.field')}
      aria-describedby="exclude-d exclude-e"
      aria-invalid={!!error}
      bind:value={typed}
      oninput={() => (error = null)}
    />
    <button class="btn" type="submit" disabled={!typed.trim()}
      ><Icon name="plus" size={14} />{t('settings.detection.add')}</button
    >
  </form>
  <div class="more" data-part="exclusions-more">
    <button class="btn" bind:this={runningButton} aria-haspopup="dialog" onclick={() => (running = true)}
      ><Icon name="game" size={14} />{t('settings.detection.running')}</button
    >
    <button class="btn" onclick={choose}><Icon name="folder" size={14} />{t('settings.detection.choose')}</button>
  </div>
  <span class="err" id="exclude-e" aria-live="polite">{error ?? ''}</span>
</div>

{#if running}
  <RunningPrograms
    {exclude}
    onpick={(exe) => include(exe)}
    onclose={() => {
      running = false
      runningButton?.focus()
    }}
  />
{/if}

<style>
  @layer windows11 {
    .card {
      padding: 12px 18px 14px;
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: 6px;
    }

    .head {
      display: flex;
      flex-direction: column;
      margin-bottom: 8px;
    }

    .title {
      font-size: 14px;
    }

    .desc,
    .empty {
      color: var(--mut);
      font-size: 12px;
    }

    ul {
      list-style: none;
      margin: 0 0 10px;
      padding: 0;
    }

    li {
      display: flex;
      align-items: center;
      justify-content: space-between;
      min-height: 40px;
      border-top: 1px solid var(--line);
    }

    .exe {
      font-size: 13.5px;
    }

    .empty {
      margin: 0 0 10px;
    }

    .add {
      display: flex;
      align-items: center;
      gap: 8px;
    }

    .add .fld {
      width: 240px;
    }

    .more {
      display: flex;
      gap: 8px;
      margin-top: 8px;
    }

    .err {
      display: block;
      min-height: 18px;
      margin-top: 4px;
      color: var(--danger);
      font-size: 12.5px;
    }
  }
</style>
