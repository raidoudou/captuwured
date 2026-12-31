<script lang="ts">
  import { tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import type { GameGroup, SortKey } from '../lib/filters'
  import { formatBytes } from '../lib/format'
  import { t, tn } from '../lib/i18n.svelte'
  import { gameLabel } from '../games/tiles'
  import type { MediaItem } from '../lib/types'
  import MediaCard from './MediaCard.svelte'
  import MediaRow from './MediaRow.svelte'
  import type { Badge } from './share'
  import { columnSort, sortByColumn, type SortColumn, type View } from './view'

  // The media grouped by game (mockup B), as `view` says: cards of its
  // size, a list, or details under headers that sort. Every card or row
  // is in the page (no virtualisation): off screen, `content-visibility:
  // auto` skips their layout and paint, and their thumbnails are only
  // asked for near the screen (`nearScreen`, then `loading="lazy"`). One
  // is the focus stop (`tabStop`); the page moves it with the arrows.
  let {
    view,
    sort,
    onsort,
    onzoom,
    groups,
    flat = false,
    badge,
    folded,
    selected,
    tabStop,
    onfold,
    onpick,
    ontoggle,
    onfavourite,
    onopen,
    onmenu,
    onkey,
    onclear,
    onprofile,
  }: {
    view: View
    sort: SortKey
    /// A header of the details clicked.
    onsort: (sort: SortKey) => void
    /// Ctrl + wheel: `1` larger, `-1` smaller.
    onzoom: (direction: 1 | -1) => void
    groups: GameGroup[]
    /// One list of every game (`inOneGroup`): no header, and each media
    /// says its game.
    flat?: boolean
    /// The share badge of a card (`badgeFor`).
    badge: (item: MediaItem) => Badge | null
    /// Games folded by their header: their cards are not shown.
    folded: ReadonlySet<string>
    selected: ReadonlySet<number>
    tabStop: number | null
    onfold: (game: string) => void
    onpick: (item: MediaItem, event: MouseEvent) => void
    ontoggle: (item: MediaItem) => void
    onfavourite: (item: MediaItem) => void
    onopen: (item: MediaItem) => void
    onmenu: (item: MediaItem, x: number, y: number) => void
    onkey: (item: MediaItem, event: KeyboardEvent) => void
    /// A click beside the cards.
    onclear: () => void
    /// « Profil » beside a game's name: its page, tab Profil. Not given on
    /// the page of a game (its profile is a tab away).
    onprofile?: (game: string) => void
  } = $props()

  let scroller: HTMLDivElement

  let columnList: { key: SortColumn | null; label: string }[] = $derived([
    { key: 'name', label: t('library.column.name') },
    { key: 'date', label: t('library.column.date') },
    { key: 'duration', label: t('library.column.duration') },
    { key: null, label: t('library.column.resolution') },
    { key: 'size', label: t('library.column.size') },
    { key: null, label: t('library.column.share') },
  ])

  /// The tooltip of a sortable column: one whole sentence per column, so a
  /// language never has to change the case of a column name.
  function sortTitle(key: SortColumn): string {
    switch (key) {
      case 'name':
        return t('library.column.sort_by_name')
      case 'date':
        return t('library.column.sort_by_date')
      case 'duration':
        return t('library.column.sort_by_duration')
      case 'size':
        return t('library.column.sort_by_size')
    }
  }

  // Ctrl + wheel resizes instead of scrolling (a listener that is not
  // passive, to stop the scroll). A touchpad sends many small deltas: one
  // step per notch-sized move.
  let wheelDelta = 0
  $effect(() => {
    const node = scroller
    const wheel = (event: WheelEvent) => {
      if (!event.ctrlKey) return
      event.preventDefault()
      wheelDelta += event.deltaY
      if (Math.abs(wheelDelta) < 50) return
      onzoom(wheelDelta < 0 ? 1 : -1)
      wheelDelta = 0
    }
    node.addEventListener('wheel', wheel, { passive: false })
    return () => node.removeEventListener('wheel', wheel)
  })

  /// Cards per row (all groups have the same width); 1 for the rows.
  export function columns(): number {
    const grid = scroller?.querySelector<HTMLElement>('.grid')
    if (!grid) return 1
    return Math.max(1, getComputedStyle(grid).gridTemplateColumns.split(' ').filter(Boolean).length)
  }

  /// Puts the keyboard focus on the card of `id` (once rendered).
  export async function focusCard(id: number | null) {
    if (id === null) return
    await tick()
    scroller?.querySelector<HTMLElement>(`[data-id="${id}"] .hit`)?.focus()
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div
  class="scroll"
  data-part="media-scroll"
  data-near-root
  bind:this={scroller}
  style:--card-size="{view.size}px"
  onclick={(e) => e.target === e.currentTarget && onclear()}
>
  {#if view.mode === 'details'}
    <div class="heads" data-part="media-columns">
      <span></span><span></span>
      {#each columnList as column (column.label)}
        {#if column.key}
          {@const key = column.key}
          {@const way = columnSort(sort, key)}
          <button class="head" data-part="media-column" class:on={way !== 'none'} title={sortTitle(key)} onclick={() => onsort(sortByColumn(sort, key))}
            >{column.label}{#if way !== 'none'}<Icon name={way === 'ascending' ? 'chevu' : 'chev'} size={12} /><span class="sr"
                >, {way === 'ascending' ? t('library.column.ascending') : t('library.column.descending')}</span
              >{/if}</button
          >
        {:else}
          <span class="head opt" data-part="media-column">{column.label}</span>
        {/if}
      {/each}
      <span></span><span></span>
    </div>
  {/if}
  {#each groups as group (group.game)}
    {@const label = flat ? t('library.title') : gameLabel(group.game)}
    <section data-part="media-group" class:flat>
      {#if !flat}
      <h2 class="gh" data-part="media-group-header">
        <button class="fold" data-part="media-group-toggle" aria-expanded={!folded.has(group.game)} onclick={() => onfold(group.game)}>
          <Icon name={folded.has(group.game) ? 'chevr' : 'chev'} size={14} />
          <span class="display" data-part="media-group-title">{gameLabel(group.game)}</span>
        </button>
        <span class="meta" data-part="media-group-meta">{tn('library.item_count', group.count)}, {formatBytes(group.bytes)}</span>
        {#if onprofile}
          {@const profileOf = t('library.group.profile_of', { game: gameLabel(group.game) })}
          <button class="btn ghost prof" data-part="media-group-profile" aria-label={profileOf} title={profileOf} onclick={() => onprofile(group.game)}
            ><Icon name="gear" size={14} />{t('library.group.profile')}</button
          >
        {/if}
      </h2>
      {/if}
      {#if !folded.has(group.game)}
        <!-- A click beside the cards clears the selection (Escape does it from the keyboard). -->
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        {#if view.mode === 'grid'}
          <div class="grid" data-part="media-grid" role="group" aria-label={label} onclick={(e) => e.target === e.currentTarget && onclear()}>
            {#each group.items as item (item.id)}
              <MediaCard
                {item}
                showGame={flat}
                badge={badge(item)}
                selected={selected.has(item.id)}
                tabbable={item.id === tabStop}
                onpick={(event) => onpick(item, event)}
                ontoggle={() => ontoggle(item)}
                onfavourite={() => onfavourite(item)}
                onopen={() => onopen(item)}
                onmenu={(x, y) => onmenu(item, x, y)}
                onkey={(event) => onkey(item, event)}
              />
            {/each}
          </div>
        {:else}
          <div class="rows" data-part="media-list" role="group" aria-label={label}>
            {#each group.items as item (item.id)}
              <MediaRow
                {item}
                showGame={flat}
                details={view.mode === 'details'}
                badge={badge(item)}
                selected={selected.has(item.id)}
                tabbable={item.id === tabStop}
                onpick={(event) => onpick(item, event)}
                ontoggle={() => ontoggle(item)}
                onfavourite={() => onfavourite(item)}
                onopen={() => onopen(item)}
                onmenu={(x, y) => onmenu(item, x, y)}
                onkey={(event) => onkey(item, event)}
              />
            {/each}
          </div>
        {/if}
      {/if}
    </section>
  {/each}
</div>

<style>
  @layer base {
    .scroll {
      overflow: auto !important;
    }
  }

  @layer windows11 {
    .scroll {
      flex: 1;
      padding: 0 32px 32px;
      min-height: 0;
    }

    .flat {
      padding-top: 16px;
    }

    .gh {
      display: flex;
      align-items: center;
      gap: 10px;
      margin: 0;
      padding: 18px 0 10px;
      font-weight: 400;
    }

    .fold {
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 0 6px 0 2px;
      margin-left: -2px;
      border-radius: 5px;
    }

    .fold:hover,
    .fold:focus-visible {
      background: var(--hover);
    }

    .fold :global(.ic) {
      color: var(--mut);
    }

    .fold .display {
      font-size: 20px;
      line-height: 28px;
    }

    .meta {
      color: var(--mut);
      font-size: 13px;
    }

    .prof {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      height: 28px;
      padding: 0 8px;
      font-size: 13px;
    }

    .prof :global(.ic) {
      color: var(--mut);
    }

    .grid {
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(min(var(--card-size), 100%), 1fr));
      gap: 12px;
    }

    .rows {
      display: flex;
      flex-direction: column;
      gap: 1px;
    }

    /* The columns of the details, shared by the headers and the rows; when
       narrow, without the resolution and the share. */
    .scroll {
      container-type: inline-size;
    }

    .heads,
    .rows {
      --details-columns: 28px 48px minmax(160px, 1fr) minmax(0, 150px) minmax(0, 64px) minmax(0, 92px) minmax(0, 80px)
        minmax(0, 96px) 28px 36px;
    }

    @container (max-width: 760px) {
      .heads,
      .rows {
        --details-columns: 28px 48px minmax(100px, 1fr) minmax(0, 140px) minmax(0, 56px) minmax(0, 72px) 28px 36px;
      }

      .heads .opt,
      .rows :global(.opt) {
        display: none;
      }
    }

    .heads {
      position: sticky;
      top: 0;
      z-index: 3;
      display: grid;
      grid-template-columns: var(--details-columns);
      gap: 0 10px;
      align-items: center;
      height: 34px;
      margin: 0 -32px;
      padding: 0 36px 0 38px;
      background: var(--main);
      border-bottom: 1px solid var(--line);
    }

    .head {
      display: flex;
      align-items: center;
      gap: 4px;
      min-width: 0;
      height: 26px;
      padding: 0;
      color: var(--mut);
      font-size: 12.5px;
      font-weight: 600;
      text-align: left;
      white-space: nowrap;
      overflow: hidden;
    }

    button.head:hover,
    button.head:focus-visible {
      color: var(--tx);
    }

    button.head:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 2px;
      border-radius: 3px;
    }

    .head.on {
      color: var(--tx);
    }

    .sr {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
  }
</style>
