<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import type { ExportEvent, ShareItem } from '../lib/types'
  import { refusal, shareLine, shareOffer } from './exporting'

  // Where the export is (`editor-export`): waiting for the encoder of the
  // replay buffer (with « Mettre le buffer en pause »), running (progress,
  // « Annuler »), done (« Afficher dans la bibliothèque », « Partager »),
  // failed or cancelled; a copy the library does not index (MKV, WebM, GIF,
  // M4A) gets « Ouvrir le dossier » instead, and no « Partager ». The export belongs to the app: it may be the one
  // of another clip, started before this one was opened. Under it, once
  // « Partager » is asked, where the share of the copy is (`share-changed`).
  let {
    event,
    name,
    share,
    shareInfo,
    sharing,
    onpause,
    oncancel,
    onshow,
    onreveal,
    onshare,
    onsharecancel,
    ondismiss,
  }: {
    event: ExportEvent
    /// The file name of the copy (extension included), when this window
    /// started the export.
    name: string | null
    /// The share of the copy followed (`followShare`), if any.
    share: ShareItem | null
    /// What « Partager » did when nothing was sent (`shareAnswer`).
    shareInfo: string | null
    /// « Partager » is being asked (the « fichier public » dialog included).
    sharing: boolean
    onpause: () => Promise<void>
    oncancel: () => void
    onshow: (id: number) => Promise<void>
    /// « Ouvrir le dossier » of a copy the library does not index (MKV,
    /// WebM, GIF, M4A): Explorer on the file.
    onreveal: (path: string) => Promise<void>
    /// « Partager » the copy `id` (`editor_share`), as exported.
    onshare: (id: number) => Promise<void>
    onsharecancel: (shareId: number) => Promise<void>
    ondismiss: () => void
  } = $props()

  let problem = $state<string | null>(null)
  let pausing = $state(false)

  let offer = $derived(shareOffer(event))
  let line = $derived(share ? shareLine(share) : null)
  let shareBusy = $derived(sharing || line?.open === true)
  let percent = $derived(Math.round(Math.min(1, Math.max(0, event.progress)) * 100))
  /// The file name of the copy, once done.
  let file = $derived(event.path ? event.path.slice(event.path.lastIndexOf('\\') + 1) : null)
  let label = $derived(name ? `Export de « ${name} »` : 'Export en cours')
  /// A copy done that the library does not index: its folder is opened instead.
  let unindexed = $derived(event.phase === 'done' && event.copy_id === null ? event.path : null)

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

  async function reveal(path: string): Promise<void> {
    problem = null
    try {
      await onreveal(path)
    } catch (e) {
      problem = refusal('Le dossier n’a pas été ouvert', e)
    }
  }

  async function shareCopy(id: number): Promise<void> {
    problem = null
    try {
      await onshare(id)
    } catch (e) {
      problem = refusal('Le partage n’a pas été lancé', e)
    }
  }

  async function cancelShare(id: number): Promise<void> {
    problem = null
    try {
      await onsharecancel(id)
    } catch (e) {
      problem = refusal('Le partage n’a pas été annulé', e)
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
    {#if offer !== null}
      {@const id = offer}
      <button class="btn sm ghost" onclick={() => show(id)}>Afficher dans la bibliothèque</button>
      <button class="btn sm pri" disabled={shareBusy} onclick={() => shareCopy(id)}><Icon name="share" size={14} />Partager</button>
    {:else if unindexed !== null}
      {@const path = unindexed}
      <button class="btn sm ghost" onclick={() => reveal(path)}>Ouvrir le dossier</button>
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
{#if offer !== null && (shareInfo || line)}
  <div
    class="status share"
    class:danger={!shareInfo && line?.tone === 'ko'}
    role={!shareInfo && line?.tone === 'ko' ? 'alert' : 'status'}
    aria-live="polite"
  >
    {#if shareInfo}
      <span class="ok"><Icon name="check" /></span>
      <span class="text">{shareInfo}</span>
    {:else if line && share}
      {@const shareId = share.id}
      {#if line.tone === 'ok'}
        <span class="ok"><Icon name="check" /></span>
      {:else if line.tone === 'ko'}
        <Icon name="warn" />
      {:else}
        <span class="acc"><Icon name="share" /></span>
      {/if}
      <span class="text" title={line.text}>{line.text}</span>
      {#if line.progress !== null}
        <progress max="100" value={Math.round(line.progress * 100)} aria-label="Progression du partage"></progress>
      {/if}
      {#if line.open}
        <button class="btn sm ghost" onclick={() => cancelShare(shareId)}>Annuler</button>
      {/if}
    {/if}
  </div>
{/if}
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

  .status.share {
    margin-top: 6px;
  }

  .ok {
    display: grid;
    color: var(--ok);
  }

  .acc {
    display: grid;
    color: var(--acc);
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
