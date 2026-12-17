<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import { libraryList, libraryReveal } from '../lib/api'
  import { formatNumber, t, tn } from '../lib/i18n.svelte'
  import type { MoveProgress, MoveReport } from '../lib/types'

  // The files of the library moving to the new folder, after « Enregistrer »
  // with « Déplacer les fichiers existants »: the progress, then what was
  // moved and what stayed. Above the sections, so it stays in view.
  let {
    progress,
    report,
    from,
    onclose,
  }: {
    progress: MoveProgress | null
    report: MoveReport | null
    /// The old folder, when this window asked for the move.
    from: string | null
    onclose: () => void
  } = $props()

  const fileName = (path: string) => path.slice(Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/')) + 1)

  let percent = $derived(progress && progress.total ? Math.round((progress.done / progress.total) * 100) : 0)
  let revealError = $state<string | null>(null)

  /// A file left behind is still in the library, at its old place: the
  /// Explorer opens the old folder on it.
  async function revealOld() {
    revealError = null
    const path = report?.failed[0]?.[0]
    if (!path) return
    try {
      const found = (await libraryList({ search: fileName(path) })).find(
        (item) => item.path.toLowerCase() === path.toLowerCase(),
      )
      if (!found) throw t('settings.move.not_in_library')
      await libraryReveal(found.id)
    } catch (e) {
      revealError = String(e)
    }
  }
</script>

<section class="move" aria-labelledby="move-t" data-part="library-move">
  {#if !report}
    <div class="head" data-part="library-move-header">
      <Icon name="folder" />
      <h2 id="move-t">{t('settings.move.title')}</h2>
      <span class="count"
        >{progress
          ? t('settings.move.progress', { done: formatNumber(progress.done), total: formatNumber(progress.total) })
          : t('settings.move.preparing')}</span
      >
    </div>
    <div
      class="bar"
      data-part="library-move-progress"
      role="progressbar"
      aria-labelledby="move-t"
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={percent}
    >
      <i style:width="{percent}%"></i>
    </div>
    {#if progress}
      <p class="current" title={progress.current}>{fileName(progress.current)}</p>
    {/if}
    <p class="note">{t('settings.move.note')}</p>
  {:else}
    <div class="head" class:failed={report.failed.length > 0 || report.source_kept.length > 0} data-part="library-move-header">
      <Icon name={report.failed.length || report.source_kept.length ? 'warn' : 'check'} />
      <h2 id="move-t">
        {tn('settings.move.moved', report.moved.length)}{report.failed.length
          ? ', ' + tn('settings.move.left', report.failed.length)
          : ''}.
      </h2>
      <button class="btn ghost close" aria-label={t('common.close')} onclick={onclose}><Icon name="x" size={14} /></button>
    </div>
    {#if report.failed.length}
      <p class="sub">
        {from ? t('settings.move.left_in', { folder: from }) : t('settings.move.left_in_unknown')}
      </p>
      <ul data-part="library-move-list">
        {#each report.failed as [path, reason] (path)}
          <li>
            <span class="name" title={path}>{fileName(path)}</span>{t('common.colon')}<span class="reason">{reason}</span>
          </li>
        {/each}
      </ul>
    {/if}
    {#if report.source_kept.length}
      <p class="sub">{t('settings.move.kept')}</p>
      <ul data-part="library-move-list">
        {#each report.source_kept as path (path)}<li><span class="name">{path}</span></li>{/each}
      </ul>
    {/if}
    {#if report.failed.length}
      <div class="actions" data-part="library-move-actions">
        <button class="btn" onclick={revealOld}><Icon name="folder" size={14} />{t('settings.move.open_old')}</button>
        <span class="err" aria-live="polite">{revealError ?? ''}</span>
      </div>
    {/if}
  {/if}
  <p class="visually-hidden" role="status">
    {report
      ? t('settings.move.done', { moved: tn('settings.move.moved', report.moved.length) })
      : t('settings.move.running')}
  </p>
</section>

<style>
  @layer base {
    ul {
      overflow: auto !important;
    }
  }

  @layer windows11 {
    .move {
      margin: 8px 32px 0;
      padding: 12px 16px;
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: 6px;
      box-shadow: var(--shadow);
      font-size: 13.5px;
    }

    .head {
      display: flex;
      align-items: center;
      gap: 10px;
    }

    .head > :global(.ic) {
      color: var(--acc);
    }

    .head.failed > :global(.ic) {
      color: var(--danger);
    }

    h2 {
      flex: 1;
      margin: 0;
      font-size: 14px;
      font-weight: 600;
    }

    .count {
      color: var(--mut);
    }

    .bar {
      height: 4px;
      margin: 10px 0 6px;
      border-radius: 2px;
      background: var(--line-strong);
      overflow: hidden;
    }

    .bar i {
      display: block;
      height: 100%;
      background: var(--acc);
    }

    p {
      margin: 0;
    }

    .current {
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .note,
    .reason {
      color: var(--mut);
      font-size: 12.5px;
    }

    .sub {
      margin-top: 8px;
    }

    ul {
      margin: 4px 0 0;
      padding-left: 18px;
      max-height: 160px;
    }

    .name {
      font-weight: 600;
      word-break: break-all;
    }

    .actions {
      display: flex;
      align-items: center;
      gap: 10px;
      margin-top: 10px;
    }

    .err {
      color: var(--danger);
      font-size: 12.5px;
    }

    .close {
      height: 24px;
      padding: 0 6px;
      color: var(--mut);
    }
  }
</style>
