<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { formatNumber, t } from '../lib/i18n.svelte'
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
  let label = $derived(name ? t('editor.status.exporting_name', { name }) : t('editor.status.exporting'))
  /// A copy done that the library does not index: its folder is opened instead.
  let unindexed = $derived(event.phase === 'done' && event.copy_id === null ? event.path : null)

  async function pause(): Promise<void> {
    pausing = true
    problem = null
    try {
      await onpause()
    } catch (e) {
      problem = refusal(t('editor.status.error.pause'), e)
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
      problem = refusal(t('editor.status.error.reveal'), e)
    }
  }

  async function shareCopy(id: number): Promise<void> {
    problem = null
    try {
      await onshare(id)
    } catch (e) {
      problem = refusal(t('editor.status.error.share'), e)
    }
  }

  async function cancelShare(id: number): Promise<void> {
    problem = null
    try {
      await onsharecancel(id)
    } catch (e) {
      problem = refusal(t('editor.status.error.share_cancel'), e)
    }
  }
</script>

<div
  class="status"
  data-part="export-status"
  class:danger={event.phase === 'failed'}
  role={event.phase === 'failed' ? 'alert' : 'status'}
  aria-live="polite"
>
  {#if event.phase === 'waiting'}
    <Icon name="info" />
    <span class="text"><b>{t('editor.status.waiting')}</b> {t('editor.status.waiting_why')}</span>
    <button class="btn sm" disabled={pausing} onclick={pause}>{t('editor.status.pause_buffer')}</button>
    <button class="btn sm" onclick={oncancel}>{t('common.cancel')}</button>
  {:else if event.phase === 'running'}
    <span class="text">{label}</span>
    <progress data-part="export-progress" max="100" value={percent} aria-label={t('editor.status.progress')}></progress>
    <span class="pct">{formatNumber(percent / 100, { style: 'percent' })}</span>
    <button class="btn sm" onclick={oncancel}>{t('common.cancel')}</button>
  {:else if event.phase === 'done'}
    {#if event.error}
      <!-- The copy is there; the original was not replaced, as asked. -->
      <Icon name="warn" />
      <span class="text wrap">{event.error}</span>
    {:else}
      <span class="ok"><Icon name="check" /></span>
      <span class="text"
        ><b>{event.replaced ? t('editor.status.replaced') : t('editor.status.done')}</b>{#if file}{t('common.colon')}{file}{/if}</span
      >
    {/if}
    {#if offer !== null}
      {@const id = offer}
      <button class="btn sm ghost" onclick={() => show(id)}>{t('shares.show_in_library')}</button>
      <button class="btn sm pri" disabled={shareBusy} onclick={() => shareCopy(id)}
        ><Icon name="share" size={14} />{t('library.action.share')}</button
      >
    {:else if unindexed !== null}
      {@const path = unindexed}
      <button class="btn sm ghost" onclick={() => reveal(path)}>{t('library.action.reveal')}</button>
    {/if}
    <button class="btn ghost x" aria-label={t('common.close')} onclick={ondismiss}><Icon name="x" size={14} /></button>
  {:else if event.phase === 'failed'}
    <Icon name="warn" />
    <span class="text">{event.error ?? t('editor.status.failed')}</span>
    <button class="btn ghost x" aria-label={t('common.close')} onclick={ondismiss}><Icon name="x" size={14} /></button>
  {:else}
    <Icon name="info" />
    <span class="text">{t('editor.status.cancelled')}</span>
    <button class="btn ghost x" aria-label={t('common.close')} onclick={ondismiss}><Icon name="x" size={14} /></button>
  {/if}
</div>
{#if offer !== null && (shareInfo || line)}
  <div
    class="status share"
    data-part="export-share-status"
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
        <progress data-part="export-share-progress" max="100" value={Math.round(line.progress * 100)} aria-label={t('editor.status.share_progress')}></progress>
      {/if}
      {#if line.open}
        <button class="btn sm ghost" onclick={() => cancelShare(shareId)}>{t('common.cancel')}</button>
      {/if}
    {/if}
  </div>
{/if}
{#if problem}<p class="problem" data-part="export-problem" role="alert">{problem}</p>{/if}

<style>
  @layer windows11 {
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

    .text.wrap,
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
  }
</style>
