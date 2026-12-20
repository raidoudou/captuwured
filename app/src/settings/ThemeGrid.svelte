<script lang="ts">
  import { flushSync } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import { revealTheme } from '../lib/themeReveal'
  import type { Theme } from '../lib/types'
  import MiniApp from './MiniApp.svelte'
  import { chooseTile, modeLabel, moveTile, selectedTile, settingOf, type Family, type Mode } from './themeGrid'

  // The themes as a grid of tiles, four per row (mockup « apparence-picker »,
  // variant A): a family with its light and dark modes side by side, and
  // Light / Dark under it. The tiles are a radio group: the arrows move,
  // Space or Enter chooses (the tile's light or dark as shown now).
  let { list, value = $bindable() }: { list: Family[]; value: Theme } = $props()

  let selected = $derived(selectedTile(list, value))
  /// The tile that has the focus of the group (the chosen one, else the first).
  let focusIndex = $state<number | null>(null)
  let current = $derived(focusIndex ?? selected?.index ?? 0)
  let tiles: HTMLElement[] = $state([])

  function keydown(event: KeyboardEvent, index: number) {
    const next = moveTile(index, event.key, list.length)
    if (next === null) return
    event.preventDefault()
    focusIndex = next
    tiles[next]?.focus()
  }

  /// The theme picked spreads from the control clicked (`from`): the
  /// change and the effects that show it run inside the transition.
  function pick(family: Family, mode: Mode | undefined, from: Element) {
    const next = mode ? settingOf(family, mode) : chooseTile(family, value)
    if (next === value) return
    revealTheme(() => {
      value = next
      flushSync()
    }, from)
  }
</script>

<div class="grid" role="radiogroup" aria-label={t('settings.appearance.theme')} data-part="theme-grid">
  {#each list as family, index (family.key)}
    {@const on = selected?.index === index}
    {@const only = modeLabel(family)}
    <div class="tile" class:on data-part="theme-tile">
      <button
        bind:this={tiles[index]}
        class="pick"
        data-part="theme-tile-pick"
        role="radio"
        aria-checked={on}
        tabindex={index === current ? 0 : -1}
        onclick={(e) => pick(family, undefined, e.currentTarget)}
        onkeydown={(e) => keydown(e, index)}
        onfocus={() => (focusIndex = index)}
      >
        <span class="pair" data-part="theme-tile-previews">
          {#if family.modes.light}<MiniApp tokens={family.modes.light} />{/if}
          {#if family.modes.dark}<MiniApp tokens={family.modes.dark} />{/if}
        </span>
        <span class="name" data-part="theme-tile-name"
          >{family.name}{#if family.addon}<span class="tag" data-part="theme-tile-tag">{t('settings.appearance.addon')}</span>{/if}{#if on}<span
              class="check" data-part="theme-tile-check"><Icon name="check" size={12} /><span class="visually-hidden">{t('settings.appearance.chosen')}</span></span
            >{/if}</span
        >
      </button>
      {#if only}
        <span class="only" data-part="theme-tile-mode-only">{only}</span>
      {:else}
        <!-- The mode of the tile: its own buttons, in the tab order of the
             tile chosen only (the others are reached by the arrows). -->
        <div class="seg" role="group" aria-label={t('settings.appearance.modes')} data-part="theme-tile-modes">
          {#each ['light', 'dark'] as const as mode (mode)}
            <button
              data-part="theme-tile-mode"
              class:on={on && selected?.mode === mode}
              aria-pressed={on && selected?.mode === mode}
              tabindex={on ? 0 : -1}
              onclick={(e) => pick(family, mode, e.currentTarget)}>{t(`settings.appearance.${mode}`)}</button
            >
          {/each}
        </div>
      {/if}
    </div>
  {/each}
</div>

<style>
  @layer windows11 {
    .grid {
      display: grid;
      grid-template-columns: repeat(4, minmax(0, 1fr));
      gap: 12px;
    }

    .tile {
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 8px;
      background: var(--card);
      border: 1px solid var(--card-line);
      border-radius: 6px;
    }

    .tile.on {
      border-color: var(--acc);
      box-shadow: inset 0 0 0 1px var(--acc);
    }

    .pick {
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 0;
      border: 0;
      background: transparent;
      color: var(--tx);
      text-align: left;
      border-radius: var(--radius-ctl);
    }

    .pick:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 2px;
    }

    .pair {
      display: flex;
      gap: 4px;
    }

    .name {
      display: flex;
      align-items: center;
      gap: 6px;
      font-size: 13px;
      font-weight: 600;
    }

    .tag {
      padding: 0 6px;
      border-radius: var(--radius-ctl);
      background: var(--ctl);
      color: var(--mut);
      font-size: 11px;
      font-weight: 400;
    }

    .check {
      margin-left: auto;
      color: var(--acc);
      display: inline-flex;
    }

    .seg {
      display: flex;
      gap: 2px;
      padding: 2px;
      border-radius: var(--radius-ctl);
      background: var(--ctl);
    }

    .seg button {
      flex: 1;
      height: 24px;
      border: 0;
      border-radius: 3px;
      background: transparent;
      color: var(--mut);
      font-size: 12px;
    }

    .seg button:hover {
      color: var(--tx);
    }

    .seg button.on {
      background: var(--acc);
      color: var(--on-acc);
      font-weight: 600;
    }

    .seg button:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 1px;
    }

    .only {
      height: 28px;
      display: grid;
      place-items: center;
      color: var(--mut);
      font-size: 12px;
    }
  }
</style>
