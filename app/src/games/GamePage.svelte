<script lang="ts">
  import { formatBytes } from '../lib/format'
  import { t, tn } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import type { GameTile } from '../lib/types'
  import type { GameTab } from '../main/nav'
  import GameIcon from './GameIcon.svelte'
  import { gameLabel } from './tiles'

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

  const TABS: { id: GameTab; icon: 'all' | 'gear' }[] = [
    { id: 'media', icon: 'all' },
    { id: 'profile', icon: 'gear' },
  ]
  const tabLabel = (id: GameTab) => (id === 'media' ? t('games.tab.media') : t('games.tab.profile'))

  /// Arrows move between the tabs, as in the tab lists of Windows.
  function keydown(event: KeyboardEvent) {
    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
    event.preventDefault()
    const index = TABS.findIndex((entry) => entry.id === tab)
    const next = TABS[(index + (event.key === 'ArrowRight' ? 1 : TABS.length - 1)) % TABS.length]
    ontab(next.id)
    document.getElementById(`game-tab-${next.id}`)?.focus()
  }
</script>

<div class="gh" data-part="game-page">
  <button class="back" data-part="game-back" onclick={onback}><Icon name="back" size={14} />{t('games.title')}</button>
  <div class="who" data-part="game-identity">
    <GameIcon icon={tile.icon} name={gameLabel(tile.game)} size={56} />
    <div class="text" data-part="game-heading">
      <h1 class="display" data-part="game-title">{gameLabel(tile.game)}</h1>
      <p class="meta" data-part="game-meta">
        {tn('library.item_count', tile.count)} · {formatBytes(tile.bytes)}{#if tile.exe}{' · '}<span
            class="exe" data-part="game-exe">{tile.exe}</span
          >{/if}
      </p>
    </div>
  </div>
  <div class="tabs" data-part="game-tabs" role="tablist" aria-label={t('games.tab.list')} tabindex="-1" onkeydown={keydown}>
    {#each TABS as entry (entry.id)}
      <button
        id="game-tab-{entry.id}"
        role="tab"
        class="tab"
        data-part="game-tab"
        class:on={tab === entry.id}
        aria-selected={tab === entry.id}
        tabindex={tab === entry.id ? 0 : -1}
        onclick={() => ontab(entry.id)}><Icon name={entry.icon} size={14} />{tabLabel(entry.id)}</button
      >
    {/each}
  </div>
</div>

<style>
  @layer windows11 {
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
      border-radius: var(--radius-ctl);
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
      border-radius: var(--radius-ctl);
    }
  }
</style>
