<script lang="ts">
  import { formatBytes, formatCount } from '../lib/format'
  import Icon from '../lib/Icon.svelte'
  import type { GameTile } from '../lib/types'
  import type { GameTab } from '../main/nav'
  import GameIcon from './GameIcon.svelte'

  // The head of the page of a game: « Jeux » to go back, its icon (or its
  // initials), its name, what it holds, its executable, and the tabs Médias
  // and Profil. The tab shown below is the Shell's: the library, locked on
  // the game, or its profile.
  let {
    tile,
    tab,
    ontab,
    onback,
  }: { tile: GameTile; tab: GameTab; ontab: (tab: GameTab) => void; onback: () => void } = $props()

  const TABS: { id: GameTab; label: string; icon: 'all' | 'gear' }[] = [
    { id: 'media', label: 'Médias', icon: 'all' },
    { id: 'profile', label: 'Profil', icon: 'gear' },
  ]

  /// Arrows move between the tabs, as in the tab lists of Windows.
  function keydown(event: KeyboardEvent) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
    event.preventDefault()
    const index = TABS.findIndex((t) => t.id === tab)
    const next = TABS[(index + (event.key === 'ArrowRight' ? 1 : TABS.length - 1)) % TABS.length]
    ontab(next.id)
    document.getElementById(`game-tab-${next.id}`)?.focus()
  }
</script>

<div class="gh">
  <button class="back" onclick={onback}><Icon name="back" size={14} />Jeux</button>
  <div class="who">
    <GameIcon icon={tile.icon} name={tile.game} size={56} />
    <div class="text">
      <h1 class="display">{tile.game}</h1>
      <p class="meta">
        {formatCount(tile.count, 'élément', 'éléments')} · {formatBytes(tile.bytes)}{#if tile.exe}{' · '}<span
            class="exe">{tile.exe}</span
          >{/if}
      </p>
    </div>
  </div>
  <div class="tabs" role="tablist" aria-label="Page du jeu" tabindex="-1" onkeydown={keydown}>
    {#each TABS as t (t.id)}
      <button
        id="game-tab-{t.id}"
        role="tab"
        class="tab"
        class:on={tab === t.id}
        aria-selected={tab === t.id}
        tabindex={tab === t.id ? 0 : -1}
        onclick={() => ontab(t.id)}><Icon name={t.icon} size={14} />{t.label}</button
      >
    {/each}
  </div>
</div>

<style>
  .gh {
    padding: 14px 32px 0;
  }

  .back {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 28px;
    padding: 0 8px 0 4px;
    margin-left: -4px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--mut);
    font-size: 13px;
  }

  .back:hover,
  .back:focus-visible {
    background: var(--sub);
    color: var(--tx);
  }

  .who {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-top: 8px;
  }

  .text {
    min-width: 0;
  }

  h1 {
    margin: 0;
    font-size: 28px;
    line-height: 36px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .meta {
    margin: 2px 0 0;
    color: var(--mut);
    font-size: 13px;
  }

  .exe {
    font-family: Consolas, 'Cascadia Mono', monospace;
    font-size: 12.5px;
  }

  .tabs {
    display: flex;
    gap: 4px;
    margin-top: 14px;
    border-bottom: 1px solid var(--line);
  }

  .tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 14px;
    border: 0;
    background: transparent;
    color: var(--mut);
    font-size: 13.5px;
  }

  .tab:hover {
    color: var(--tx);
  }

  .tab.on {
    color: var(--tx);
    font-weight: 600;
  }

  .tab.on::after {
    content: '';
    position: absolute;
    left: 14px;
    right: 14px;
    bottom: -1px;
    height: 3px;
    border-radius: 2px;
    background: var(--acc);
  }

  .tab:focus-visible {
    outline: 2px solid var(--acc);
    outline-offset: -2px;
    border-radius: 4px;
  }
</style>
