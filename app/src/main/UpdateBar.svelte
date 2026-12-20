<script lang="ts">
  import { formatNumber, t } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import { appUpdate, downloadShare, installAppUpdate } from './appUpdate.svelte'

  // The bar of the main window when a newer version is out: its number,
  // its notes on demand, « Install and restart ». While it downloads, a
  // progress bar; then the installer closes the app and starts the new one.
  let notesOpen = $state(false)
  let found = $derived(appUpdate.found)
  let share = $derived(downloadShare(appUpdate.progress))
  let shown = $derived(!!found && (appUpdate.installing || appUpdate.dismissed !== found.version))
</script>

{#if shown && found}
  <div class="bar" role="status" data-part="update-bar">
    <div class="line">
      <Icon name="import" size={16} />
      <p class="text" data-part="update-text">
        {#if appUpdate.installing}
          {share === null ? t('update.downloading') : t('update.downloading_share', { percent: formatNumber(Math.round(share * 100)) })}
        {:else}
          <b>{t('update.available', { version: found.version })}</b>
          {t('update.available_note', { current: found.current })}
        {/if}
      </p>
      {#if !appUpdate.installing}
        {#if found.notes}
          <button class="btn ghost" data-part="update-notes-toggle" aria-expanded={notesOpen} onclick={() => (notesOpen = !notesOpen)}
            >{notesOpen ? t('update.hide_notes') : t('update.show_notes')}</button
          >
        {/if}
        <button class="btn pri" data-part="update-install" onclick={() => void installAppUpdate()}
          >{t('update.install')}</button
        >
        <button
          class="btn ghost close"
          data-part="update-close"
          aria-label={t('update.later')}
          title={t('update.later')}
          onclick={() => (appUpdate.dismissed = found.version)}><Icon name="x" size={14} /></button
        >
      {/if}
    </div>
    {#if appUpdate.installing}
      <div class="track" data-part="update-progress" class:unknown={share === null}>
        <span class="fill" style:transform="scaleX({share ?? 1})"></span>
      </div>
    {/if}
    {#if appUpdate.error}<p class="error" role="alert" data-part="update-error">{appUpdate.error}</p>{/if}
    {#if notesOpen && found.notes && !appUpdate.installing}
      <pre class="notes" data-part="update-notes">{found.notes}</pre>
    {/if}
  </div>
{/if}

<style>
  @layer windows11 {
    .bar {
      margin: 12px 32px 0;
      padding: 10px 14px;
      background: var(--sub);
      border: 1px solid var(--line);
      border-left: 3px solid var(--acc);
      border-radius: 5px;
      font-size: 13px;
    }

    .line {
      display: flex;
      align-items: center;
      gap: 10px;
    }

    .line > :global(.ic) {
      color: var(--acc);
      flex: none;
    }

    .text {
      flex: 1;
      min-width: 0;
      margin: 0;
    }

    b {
      font-weight: 600;
      margin-right: 4px;
    }

    .close {
      height: 28px;
      padding: 0 6px;
      color: var(--mut);
    }

    .track {
      height: 4px;
      margin-top: 10px;
      border-radius: 2px;
      background: var(--line);
      overflow: hidden;
    }

    .fill {
      display: block;
      height: 100%;
      background: var(--acc);
      transform-origin: left;
      transition: transform 0.2s ease-out;
    }

    .unknown .fill {
      animation: pulse 1.2s ease-in-out infinite alternate;
    }

    @keyframes pulse {
      from {
        opacity: 0.35;
      }
      to {
        opacity: 1;
      }
    }

    @media (prefers-reduced-motion: reduce) {
      .fill {
        transition: none;
      }
      .unknown .fill {
        animation: none;
      }
    }

    .error {
      margin: 8px 0 0;
      color: var(--danger);
    }

    .notes {
      max-height: 240px;
      overflow: auto;
      margin: 10px 0 0;
      padding: 10px 12px;
      background: var(--card);
      border: 1px solid var(--line);
      border-radius: var(--radius-ctl);
      font-family: inherit;
      font-size: 13px;
      white-space: pre-wrap;
    }
  }
</style>
