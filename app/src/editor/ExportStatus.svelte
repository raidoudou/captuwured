<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import type { ExportEvent } from '../lib/types'
  import { refusal } from './exporting'

  // Where the export is (`editor-export`): waiting for the encoder of the
  // replay buffer (with « Mettre le buffer en pause »), running (progress,
  // « Annuler »), done (« Afficher dans la bibliothèque »), failed or
  // cancelled. The export belongs to the app: it may be the one of another
  // clip, started before this one was opened.
  let {
    event,
    name,
    onpause,
    oncancel,
    onshow,
    ondismiss,
  }: {
    event: ExportEvent
    /// The name of the copy, when this window started the export.
    name: string | null
    onpause: () => Promise<void>
    oncancel: () => void
    onshow: (id: number) => Promise<void>
    ondismiss: () => void
  } = $props()

  let problem = $state<string | null>(null)
  let pausing = $state(false)

  let percent = $derived(Math.round(Math.min(1, Math.max(0, event.progress)) * 100))
  /// The file name of the copy, once done.
  let file = $derived(event.path ? event.path.slice(event.path.lastIndexOf('\\') + 1) : null)
  let label = $derived(name ? `Export de « ${name}.mp4 »` : 'Export en cours')

  async function pause(): Promise<void> {
    pausing = true
    problem = null
    try {
      await onpause()
    } catch (e) {
      problem = refusal('Le buffer n’a pas été mis en pause', e)
    } finally {
      pausing = false
    }
  }

  async function show(id: number): Promise<void> {
    problem = null
    try {
      await onshow(id)
    } catch (e) {
      problem = String(e)
    }
  }
</script>

<div
  class="status"
  class:danger={event.phase === 'failed'}
  role={event.phase === 'failed' ? 'alert' : 'status'}
  aria-live="polite"
>
  {#if event.phase === 'waiting'}
    <Icon name="info" />
    <span class="text"><b>En attente :</b> le replay buffer utilise l’encodeur.</span>
    <button class="btn sm" disabled={pausing} onclick={pause}>Mettre le buffer en pause</button>
    <button class="btn sm" onclick={oncancel}>Annuler</button>
  {:else if event.phase === 'running'}
    <span class="text">{label}</span>
    <progress max="100" value={percent} aria-label="Progression de l’export"></progress>
    <span class="pct">{percent} %</span>
    <button class="btn sm" onclick={oncancel}>Annuler</button>
  {:else if event.phase === 'done'}
    <span class="ok"><Icon name="check" /></span>
    <span class="text"><b>Copie exportée</b>{#if file}&nbsp;: {file}{/if}</span>
    {#if event.copy_id !== null}
      {@const id = event.copy_id}
      <button class="btn sm" onclick={() => show(id)}>Afficher dans la bibliothèque</button>
    {/if}
    <button class="btn ghost x" aria-label="Fermer" onclick={ondismiss}><Icon name="x" size={14} /></button>
  {:else if event.phase === 'failed'}
    <Icon name="warn" />
    <span class="text">{event.error ?? 'L’export a échoué.'}</span>
    <button class="btn ghost x" aria-label="Fermer" onclick={ondismiss}><Icon name="x" size={14} /></button>
  {:else}
    <Icon name="info" />
    <span class="text">Export annulé : aucun fichier n’a été écrit.</span>
    <button class="btn ghost x" aria-label="Fermer" onclick={ondismiss}><Icon name="x" size={14} /></button>
  {/if}
</div>
{#if problem}<p class="problem" role="alert">{problem}</p>{/if}

<style>
  .status {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px 6px 12px;
    min-height: 40px;
    background: var(--sub);
    border: 1px solid var(--line);
    border-radius: 5px;
    font-size: 13px;
  }

  .status.danger {
    background: var(--danger-bg);
  }

  .status > :global(.ic) {
    color: var(--mut);
  }

  .status.danger > :global(.ic) {
    color: var(--danger);
  }

  .ok {
    display: grid;
    color: var(--ok);
  }

  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status.danger .text {
    white-space: normal;
  }

  b {
    font-weight: 600;
  }

  progress {
    flex: 0 1 260px;
    min-width: 80px;
    height: 4px;
    appearance: none;
    border: 0;
    border-radius: 2px;
    overflow: hidden;
    background: var(--line-strong);
  }

  progress::-webkit-progress-bar {
    background: var(--line-strong);
  }

  progress::-webkit-progress-value {
    background: var(--acc);
  }

  .pct {
    width: 40px;
    text-align: right;
    font-size: 12px;
    color: var(--mut);
  }

  .btn.sm {
    height: 28px;
    padding: 0 10px;
    font-size: 12.5px;
  }

  .x {
    height: 26px;
    padding: 0 6px;
    color: var(--mut);
  }

  .problem {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: var(--danger);
  }
</style>
