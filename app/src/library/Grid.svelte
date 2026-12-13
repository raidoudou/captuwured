<script lang="ts">
  import { tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import type { GameGroup } from '../lib/filters'
  import { formatBytes, formatCount } from '../lib/format'
  import type { MediaItem } from '../lib/types'
  import MediaCard from './MediaCard.svelte'
  import type { Badge } from './share'

  // The grid, grouped by game (mockup B). Every card is in the page (no
  // virtualisation): off screen, `content-visibility: auto` skips their
  // layout and paint, and their thumbnails are only asked for near the
  // screen (`nearScreen`, then `loading="lazy"`). One card is the focus
  // stop (`tabStop`); the page moves it with the arrows.
  let {
    groups,
    badge,
    folded,
    selected,
    tabStop,
    onfold,
    onpick,
    ontoggle,
    onopen,
    onmenu,
    onkey,
    onclear,
  }: {
    groups: GameGroup[]
    /// The share badge of a card (`badgeFor`).
    badge: (item: MediaItem) => Badge | null
    /// Games folded by their header: their cards are not shown.
    folded: ReadonlySet<string>
    selected: ReadonlySet<number>
    tabStop: number | null
    onfold: (game: string) => void
    onpick: (item: MediaItem, event: MouseEvent) => void
    ontoggle: (item: MediaItem) => void
    onopen: (item: MediaItem) => void
    onmenu: (item: MediaItem, x: number, y: number) => void
    onkey: (item: MediaItem, event: KeyboardEvent) => void
    /// A click beside the cards.
    onclear: () => void
  } = $props()

  let scroller: HTMLDivElement

  /// Cards per row (all groups have the same width).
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
<div class="scroll" data-near-root bind:this={scroller} onclick={(e) => e.target === e.currentTarget && onclear()}>
  {#each groups as group (group.game)}
    <section>
      <h2 class="gh">
        <button class="fold" aria-expanded={!folded.has(group.game)} onclick={() => onfold(group.game)}>
          <Icon name={folded.has(group.game) ? 'chevr' : 'chev'} size={14} />
          <span class="display">{group.game}</span>
        </button>
        <span class="meta">{formatCount(group.count, 'élément', 'éléments')}, {formatBytes(group.bytes)}</span>
      </h2>
      {#if !folded.has(group.game)}
        <!-- A click beside the cards clears the selection (Escape does it from the keyboard). -->
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <div class="grid" role="group" aria-label={group.game} onclick={(e) => e.target === e.currentTarget && onclear()}>
          {#each group.items as item (item.id)}
            <MediaCard
              {item}
              badge={badge(item)}
              selected={selected.has(item.id)}
              tabbable={item.id === tabStop}
              onpick={(event) => onpick(item, event)}
              ontoggle={() => ontoggle(item)}
              onopen={() => onopen(item)}
              onmenu={(x, y) => onmenu(item, x, y)}
              onkey={(event) => onkey(item, event)}
            />
          {/each}
        </div>
      {/if}
    </section>
  {/each}
</div>

<style>
  .scroll {
    flex: 1;
    overflow: auto;
    padding: 0 32px 32px;
    min-height: 0;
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

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 12px;
  }
</style>
