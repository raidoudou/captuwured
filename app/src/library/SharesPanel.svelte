<script lang="ts">
  import { onMount, tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { thumbUrl } from '../lib/api'
  import { stem } from '../lib/format'
  import { t, tn } from '../lib/i18n.svelte'
  import type { MediaItem, ShareItem } from '../lib/types'
  import { clearable, destinationIcon, focusAfterClear, isOpen, shareStatus, splitShares } from './share'

  // The « Partages » panel: a flyout over the grid, on the right, drawn as
  // the export panel of the editor. The shares in progress, then the recent
  // ones, with their actions on hover (or focus): Annuler, Réessayer,
  // Copier le lien, Afficher. At the foot, « Retirer les indisponibles »
  // and « Effacer l'historique » (confirmed in place).
  let {
    shares,
    media,
    oncancel,
    onretry,
    oncopy,
    onshow,
    onclear,
    onclose,
  }: {
    /// Most recent first (`shares_list`, then `share-changed`).
    shares: ShareItem[]
    /// The media of the library shown, for the thumbnails.
    media: ReadonlyMap<number, MediaItem>
    oncancel: (share: ShareItem) => void
    onretry: (share: ShareItem) => void
    /// « Copier le lien », or for Discord « Copier à nouveau ».
    oncopy: (share: ShareItem) => void
    onshow: (share: ShareItem) => void
    /// `shares_clear`: how many shares went; rejects with the reason.
    onclear: (which: 'history' | 'unavailable') => Promise<number>
    onclose: () => void
  } = $props()

  let panel: HTMLElement
  let heading: HTMLHeadingElement
  let closeButton: HTMLButtonElement
  let unavailableButton = $state<HTMLButtonElement>()
  let historyButton = $state<HTMLButtonElement>()
  let cancelButton = $state<HTMLButtonElement>()
  let parts = $derived(splitShares(shares))
  let counts = $derived(clearable(shares))
  /// « Effacer l'historique » asked: the row of actions is its confirmation.
  let confirming = $state(false)
  let clearing = $state(false)
  /// What the last action did: how many shares it removed (said in the
  /// language in use when shown).
  let said = $state<number | null>(null)
  let failure = $state<string | null>(null)

  onMount(() => closeButton.focus())

  /// `origin`: the button that started the action (« Retirer les
  /// indisponibles », or « Effacer » of the confirmation). Once done (the
  /// list read again), the focus stays in the panel: on that button while
  /// it is still there and enabled, else on the button that stays, else on
  /// the heading (`focusAfterClear`). The panel must keep the focus, or the
  /// library's shortcuts (Suppr, E, P) would act behind it.
  async function clear(which: 'history' | 'unavailable', origin: HTMLButtonElement): Promise<void> {
    if (clearing) return
    clearing = true
    said = null
    failure = null
    try {
      const n = await onclear(which)
      said = n
    } catch (e) {
      failure = String(e)
    } finally {
      clearing = false
      confirming = false
      await tick()
      // The panel closed meanwhile: nothing to give the focus to. Moved
      // elsewhere in the panel meanwhile: left there.
      if (panel?.isConnected) {
        const active = document.activeElement
        const elsewhere = active !== null && active !== origin && panel.contains(active)
        if (!elsewhere) {
          const buttons = which === 'history' ? [historyButton, unavailableButton] : [unavailableButton, historyButton]
          focusAfterClear(buttons, heading).focus()
        }
      }
    }
  }

  async function askHistory(): Promise<void> {
    said = null
    failure = null
    confirming = true
    await tick()
    cancelButton?.focus()
  }

  async function keepHistory(): Promise<void> {
    confirming = false
    await tick()
    historyButton?.focus()
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault()
      event.stopPropagation()
      onclose()
    }
  }
</script>

{#snippet line(share: ShareItem)}
  {@const status = shareStatus(share)}
  {@const item = media.get(share.media_id)}
  {@const sending = (share.stage === 'copying' || share.stage === 'uploading') && !share.waits_for_game && !share.waits_for_account}
  <div class="it" data-part="share-item">
    <span class="mini" data-part="share-thumb">{#if item}<img src={thumbUrl(item)} alt="" loading="lazy" draggable="false" />{/if}</span>
    <div class="n" data-part="share-name" title={share.media_name}>{stem(share.media_name)}</div>
    <span class="act" data-part="share-actions">
      {#if share.stage === 'done' && share.destination === 'discord'}
        <button class="btn ghost ib" data-part="share-action" title={t('shares.copy_again')} aria-label={t('shares.copy_again')} onclick={() => oncopy(share)}
          ><Icon name="copy" size={14} /></button
        >
      {:else if share.stage === 'done' && share.url}
        <button class="btn ghost ib" data-part="share-action" title={t('library.action.copy_link')} aria-label={t('library.action.copy_link')} onclick={() => oncopy(share)}
          ><Icon name="link" size={14} /></button
        >
      {/if}
      {#if share.stage === 'failed' || share.stage === 'cancelled'}
        <button class="btn ghost ib" data-part="share-action" title={t('common.retry')} aria-label={t('common.retry')} onclick={() => onretry(share)}
          ><Icon name="retry" size={14} /></button
        >
      {:else if isOpen(share.stage) && share.next_try_ms !== null}
        <button class="btn ghost ib" data-part="share-action" title={t('shares.retry_now')} aria-label={t('shares.retry_now')} onclick={() => onretry(share)}
          ><Icon name="retry" size={14} /></button
        >
      {/if}
      {#if share.can_cancel}
        <button class="btn ghost ib" data-part="share-action" title={t('common.cancel')} aria-label={t('common.cancel')} onclick={() => oncancel(share)}
          ><Icon name="x" size={14} /></button
        >
      {/if}
      <button
        class="btn ghost ib"
        data-part="share-action"
        title={t('shares.show_in_library')}
        aria-label={t('shares.show_in_library')}
        onclick={() => onshow(share)}><Icon name="lib" size={14} /></button
      >
    </span>
    <div class="st" data-part="share-status" class:ok={status.tone === 'ok'} class:ko={status.tone === 'ko'}>
      <span class="dest" data-part="share-destination"><Icon name={destinationIcon(share.destination)} size={12} />{share.destination_label}</span>
      <span class="sep" aria-hidden="true">·</span>
      <span class="txt" data-part="share-status-text" title={status.text}>{status.text}</span>
    </div>
    {#if sending}
      <div
        class="bar"
        data-part="share-progress"
        role="progressbar"
        aria-label={t('shares.progress')}
        aria-valuenow={Math.round(share.progress * 100)}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <i style:width="{Math.round(share.progress * 100)}%"></i>
      </div>
    {/if}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside class="panel shares-panel" data-part="shares-panel" aria-labelledby="shares-t" bind:this={panel} onkeydown={keydown}>
  <header data-part="shares-header">
    <h2 id="shares-t" class="display" data-part="shares-title" tabindex="-1" bind:this={heading}>{t('shares.title')}</h2>
    <button
      class="btn ghost x"
      data-part="shares-close"
      bind:this={closeButton}
      title={t('common.with_shortcut', { label: t('common.close'), shortcut: t('common.key.escape') })}
      aria-label={t('shares.close')}
      onclick={onclose}><Icon name="x" size={14} /></button
    >
  </header>
  <div class="pl" data-part="shares-list">
    {#if parts.open.length}
      <h3 class="grp" data-part="shares-group-title">{t('shares.open')}</h3>
      {#each parts.open as share (share.id)}{@render line(share)}{/each}
    {/if}
    {#if parts.recent.length}
      <h3 class="grp" data-part="shares-group-title">{t('shares.recent')}</h3>
      {#each parts.recent as share (share.id)}{@render line(share)}{/each}
    {/if}
    {#if !shares.length}
      <div class="empty" data-part="shares-empty">{t('shares.empty')}</div>
    {/if}
  </div>
  <footer data-part="shares-footer">
    <p class="note" data-part="shares-note">{t('shares.resume_note')}</p>
    {#if confirming}
      <div class="confirm" data-part="shares-confirm" role="group" aria-labelledby="shares-confirm">
        <p id="shares-confirm">{t('shares.clear_history.confirm')}</p>
        <div class="actions" data-part="shares-actions">
          <button class="btn danger" disabled={clearing} onclick={(e) => void clear('history', e.currentTarget)}>{t('shares.clear_history.yes')}</button>
          <button class="btn" bind:this={cancelButton} disabled={clearing} onclick={() => void keepHistory()}>{t('common.cancel')}</button>
        </div>
      </div>
    {:else}
      <div class="actions" data-part="shares-actions">
        <!-- aria-disabled, not disabled, while clearing: a disabled button
             drops the focus to <body> (the `clearing` guard refuses the click). -->
        <button
          class="btn"
          data-part="shares-remove-unavailable"
          bind:this={unavailableButton}
          disabled={counts.history === 0}
          aria-disabled={clearing}
          onclick={(e) => void clear('unavailable', e.currentTarget)}>{t('shares.remove_unavailable')}</button
        >
        <button
          class="btn ghost danger-text"
          data-part="shares-clear-history"
          bind:this={historyButton}
          disabled={clearing || counts.history === 0}
          onclick={() => void askHistory()}>{t('shares.clear_history')}</button
        >
      </div>
    {/if}
    <p class="said" data-part="shares-message" role="status">{said === null ? '' : said === 0 ? t('shares.removed_none') : tn('shares.removed', said)}</p>
    {#if failure}
      <p class="error" data-part="shares-error" role="alert">{failure}</p>
    {/if}
  </footer>
</aside>

<style>
  @layer base {
    .panel {
      position: fixed !important;
    }
  }

  @layer windows11 {
    .panel {
      top: 56px;
      right: 8px;
      bottom: 8px;
      z-index: 4;
      width: 372px;
      max-width: calc(100% - 16px);
      display: flex;
      flex-direction: column;
      background: var(--menu);
      color: var(--tx);
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
      box-shadow: var(--shadow-menu);
      font-size: 13px;
      overflow: hidden;
    }

    header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 14px 12px 6px 16px;
    }

    h2 {
      margin: 0;
      font-size: 16px;
    }

    /* Focused by the code only (after a clear), as a landmark: no ring. */
    h2:focus {
      outline: none;
    }

    .x {
      height: 26px;
      padding: 0 6px;
      color: var(--mut);
    }

    /* On a very low window, the list and the foot share what is left, each
       scrolling, instead of the foot spilling out of the panel. */
    .pl {
      flex: 1 1 64px;
      min-height: 0;
      overflow: auto;
      padding: 0 8px 8px;
    }

    .grp {
      margin: 12px 8px 4px;
      font-size: 13.5px;
      font-weight: 600;
      color: var(--tx);
    }

    .it {
      display: grid;
      grid-template-columns: 44px minmax(0, 1fr) auto;
      gap: 4px 10px;
      padding: 9px 8px;
      border-radius: 6px;
      align-items: center;
    }

    .it:hover,
    .it:focus-within {
      background: var(--hover);
    }

    .mini {
      grid-row: span 2;
      width: 44px;
      height: 25px;
      border-radius: 3px;
      overflow: hidden;
      background: var(--sub);
    }

    .mini img {
      width: 100%;
      height: 100%;
      object-fit: cover;
      display: block;
    }

    .n {
      font-weight: 600;
      font-size: 12.5px;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .act {
      grid-row: span 2;
      display: flex;
      gap: 2px;
      opacity: 0;
    }

    .it:hover .act,
    .it:focus-within .act {
      opacity: 1;
    }

    .ib {
      width: 28px;
      height: 28px;
      padding: 0;
      justify-content: center;
      color: var(--mut);
    }

    .ib:hover,
    .ib:focus-visible {
      color: var(--tx);
    }

    .st {
      display: flex;
      gap: 6px;
      align-items: center;
      min-width: 0;
      font-size: 11.5px;
      color: var(--mut);
    }

    .st.ok .txt {
      color: var(--ok);
    }

    .st.ko .txt {
      color: var(--danger);
    }

    .txt {
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .dest {
      flex: none;
      display: inline-flex;
      align-items: center;
      gap: 4px;
      color: var(--mut);
    }

    .sep {
      color: var(--dim);
    }

    .bar {
      grid-column: 2;
      height: 4px;
      border-radius: 2px;
      background: var(--line-strong);
      overflow: hidden;
    }

    .bar i {
      display: block;
      height: 100%;
      background: var(--acc);
    }

    .empty {
      padding: 24px 8px;
      color: var(--mut);
      text-align: center;
    }

    footer {
      flex: 0 1 auto;
      min-height: 0;
      overflow-y: auto;
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 10px 16px 12px;
      border-top: 1px solid var(--line);
    }

    footer p {
      margin: 0;
    }

    .note {
      color: var(--dim);
      font-size: 12px;
    }

    .confirm {
      display: flex;
      flex-direction: column;
      gap: 8px;
    }

    .actions {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
    }

    .danger-text {
      color: var(--danger);
    }

    .said {
      font-size: 12.5px;
      color: var(--mut);
    }

    /* Kept in the page (a live region), without its gap while empty. */
    .said:empty {
      margin-top: -8px;
    }

    .error {
      font-size: 12.5px;
      color: var(--danger);
      word-break: break-word;
    }
  }
</style>
