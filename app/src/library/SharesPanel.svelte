<script lang="ts">
  import { onMount } from 'svelte'

  import Icon, { type IconName } from '../lib/Icon.svelte'
  import { thumbUrl } from '../lib/api'
  import { stem } from '../lib/format'
  import type { MediaItem, ShareItem } from '../lib/types'
  import { isOpen, shareStatus, splitShares } from './share'

  // The « Partages » panel (mockup 1 bis): over the grid, on the right. The
  // shares in progress, then the recent ones, with their actions on hover
  // (or focus): Annuler, Réessayer, Copier le lien, Afficher.
  let {
    shares,
    media,
    oncancel,
    onretry,
    oncopy,
    onshow,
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
    onclose: () => void
  } = $props()

  let closeButton: HTMLButtonElement
  let parts = $derived(splitShares(shares))

  onMount(() => closeButton.focus())

  const destIcon = (destination: string): IconName =>
    destination === 'fireshare' ? 'cloud' : destination === 'discord' ? 'copy' : 'share'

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
  {@const sending = (share.stage === 'copying' || share.stage === 'uploading') && !share.waits_for_game}
  <div class="it">
    <span class="mini">{#if item}<img src={thumbUrl(item)} alt="" loading="lazy" draggable="false" />{/if}</span>
    <div class="n" title={share.media_name}>{stem(share.media_name)}</div>
    <span class="act">
      {#if share.stage === 'done' && share.destination === 'discord'}
        <button class="ib" title="Copier à nouveau" aria-label="Copier à nouveau" onclick={() => oncopy(share)}><Icon name="copy" /></button>
      {:else if share.stage === 'done' && share.url}
        <button class="ib" title="Copier le lien" aria-label="Copier le lien" onclick={() => oncopy(share)}><Icon name="link" /></button>
      {/if}
      {#if share.stage === 'failed' || share.stage === 'cancelled'}
        <button class="ib" title="Réessayer" aria-label="Réessayer" onclick={() => onretry(share)}><Icon name="retry" /></button>
      {:else if isOpen(share.stage) && share.next_try_ms !== null}
        <button class="ib" title="Réessayer maintenant" aria-label="Réessayer maintenant" onclick={() => onretry(share)}
          ><Icon name="retry" /></button
        >
      {/if}
      {#if isOpen(share.stage)}
        <button class="ib" title="Annuler" aria-label="Annuler" onclick={() => oncancel(share)}><Icon name="x" /></button>
      {/if}
      <button class="ib" title="Afficher dans la bibliothèque" aria-label="Afficher dans la bibliothèque" onclick={() => onshow(share)}
        ><Icon name="lib" /></button
      >
    </span>
    <div class="st" class:ok={status.tone === 'ok'} class:ko={status.tone === 'ko'}>
      <span class="dest"><Icon name={destIcon(share.destination)} size={12} />{share.destination_label}</span>
      <span class="txt" title={status.text}>{status.text}</span>
    </div>
    {#if sending}
      <div class="bar" role="progressbar" aria-label="Progression" aria-valuenow={Math.round(share.progress * 100)} aria-valuemin={0} aria-valuemax={100}>
        <i style:width="{Math.round(share.progress * 100)}%"></i>
      </div>
    {/if}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside class="panel shares-panel" aria-label="Partages" onkeydown={keydown}>
  <div class="ph">
    <div class="title display">Partages</div>
    <button class="ib" bind:this={closeButton} title="Fermer (Échap)" aria-label="Fermer" onclick={onclose}><Icon name="x" /></button>
  </div>
  <div class="pl">
    {#if parts.open.length}
      <div class="ps">En cours</div>
      {#each parts.open as share (share.id)}{@render line(share)}{/each}
    {/if}
    {#if parts.recent.length}
      <div class="ps">Récents</div>
      {#each parts.recent as share (share.id)}{@render line(share)}{/each}
    {/if}
    {#if !shares.length}
      <div class="empty">Aucun partage pour l'instant.</div>
    {/if}
  </div>
  <div class="pf">Les envois reprennent tout seuls après une coupure ou un redémarrage.</div>
</aside>

<style>
  .panel {
    position: fixed;
    top: 48px;
    right: 0;
    bottom: 0;
    z-index: 4;
    width: 372px;
    max-width: 100%;
    display: flex;
    flex-direction: column;
    background: var(--card);
    border-left: 1px solid var(--line-strong);
    box-shadow: var(--shadow-menu);
  }

  .ph {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 10px 8px 16px;
  }

  .title {
    flex: 1;
    font-size: 15px;
    font-weight: 600;
  }

  .pl {
    flex: 1;
    overflow: auto;
    padding: 0 8px 8px;
  }

  .ps {
    font-size: 11.5px;
    color: var(--dim);
    font-weight: 600;
    margin: 10px 8px 4px;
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
    display: grid;
    place-items: center;
    border-radius: 5px;
    color: var(--mut);
  }

  .ib:hover,
  .ib:focus-visible {
    background: var(--hover);
    color: var(--tx);
  }

  .ib:focus-visible {
    outline: 2px solid var(--acc);
  }

  .st {
    display: flex;
    gap: 6px;
    align-items: center;
    min-width: 0;
    font-size: 11.5px;
    color: var(--mut);
  }

  .st.ok {
    color: var(--ok);
  }

  .st.ko {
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
    padding: 0 6px;
    height: 18px;
    border-radius: 9px;
    background: var(--sub);
    font-size: 11px;
    color: var(--mut);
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
    font-size: 13px;
    text-align: center;
  }

  .pf {
    padding: 10px 16px;
    border-top: 1px solid var(--line);
    color: var(--dim);
    font-size: 12px;
  }
</style>
