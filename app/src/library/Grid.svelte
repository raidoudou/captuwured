<script lang="ts">
  import Icon from '../lib/Icon.svelte'
  import type { GameGroup } from '../lib/filters'
  import { formatBytes, formatCount } from '../lib/format'
  import type { MediaItem } from '../lib/types'
  import MediaCard from './MediaCard.svelte'

  // The grid, grouped by game (mockup B). Every card is in the page (no
  // virtualisation): off screen, `content-visibility: auto` skips their
  // layout and paint, and their thumbnails are only asked for near the
  // screen (`nearScreen`, then `loading="lazy"`).
  let {
    groups,
    selected,
    onpick,
    ontoggle,
    onopen,
    onmenu,
    onclear,
  }: {
    groups: GameGroup[]
    selected: ReadonlySet<number>
    onpick: (item: MediaItem, event: MouseEvent) => void
    ontoggle: (item: MediaItem) => void
    onopen: (item: MediaItem) => void
    onmenu: (item: MediaItem, x: number, y: number) => void
    /// A click beside the cards.
    onclear: () => void
  } = $props()

  /// Games folded by their header.
  let folded = $state(new Set<string>())

  function fold(game: string) {
    const next = new Set(folded)
    if (!next.delete(game)) next.add(game)
    folded = next
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scroll" data-near-root onclick={(e) => e.target === e.currentTarget && onclear()}>
  {#each groups as group (group.game)}
    <section>
      <h2 class="gh">
        <button class="fold" aria-expanded={!folded.has(group.game)} onclick={() => fold(group.game)}>
          <Icon name={folded.has(group.game) ? 'chevr' : 'chev'} size={14} />
          <span class="display">{group.game}</span>
        </button>
        <span class="meta">{formatCount(group.count, 'élément', 'éléments')}, {formatBytes(group.bytes)}</span>
      </h2>
      {#if !folded.has(group.game)}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div
          class="grid"
          role="listbox"
          aria-multiselectable="true"
          aria-label={group.game}
          tabindex="-1"
          onclick={(e) => e.target === e.currentTarget && onclear()}
        >
          {#each group.items as item (item.id)}
            <MediaCard
              {item}
              selected={selected.has(item.id)}
              onpick={(event) => onpick(item, event)}
              ontoggle={() => ontoggle(item)}
              onopen={() => onopen(item)}
              onmenu={(x, y) => onmenu(item, x, y)}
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

  .grid:focus {
    outline: none;
  }
</style>
