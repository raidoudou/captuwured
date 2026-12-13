<script lang="ts" module>
  import type { IconName } from '../lib/Icon.svelte'

  /// An entry of the menu; `null` draws a line.
  export type MenuEntry = {
    label: string
    icon: IconName
    shortcut?: string
    danger?: boolean
    run: () => void
  } | null
</script>

<script lang="ts">
  import { onMount } from 'svelte'

  import Icon from '../lib/Icon.svelte'

  // The Fluent context menu of a card (mockup B): rounded 8 px, entries of
  // 34 px, shortcut on the right. Arrows move, Enter runs, Escape or a
  // click elsewhere closes it.
  let { x, y, entries, onclose }: { x: number; y: number; entries: MenuEntry[]; onclose: () => void } = $props()

  let menu: HTMLDivElement
  let left = $state(0)
  let top = $state(0)

  const items = () => [...menu.querySelectorAll<HTMLButtonElement>('button')]

  onMount(() => {
    // Kept inside the window.
    const box = menu.getBoundingClientRect()
    left = Math.max(4, Math.min(x, innerWidth - box.width - 4))
    top = Math.max(4, Math.min(y, innerHeight - box.height - 4))
    items()[0]?.focus()
  })

  function keydown(event: KeyboardEvent) {
    const list = items()
    const at = list.indexOf(document.activeElement as HTMLButtonElement)
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      const step = event.key === 'ArrowDown' ? 1 : -1
      list[(at + step + list.length) % list.length]?.focus()
    } else if (event.key === 'Escape' || event.key === 'Tab') {
      // Only the menu closes: the page would also clear the selection.
      event.preventDefault()
      event.stopPropagation()
      onclose()
    }
  }

  function outside(event: PointerEvent) {
    if (!menu.contains(event.target as Node)) onclose()
  }
</script>

<svelte:window onpointerdown={outside} onblur={onclose} onresize={onclose} />

<div class="ctx" role="menu" tabindex="-1" bind:this={menu} style:left="{left}px" style:top="{top}px" onkeydown={keydown}>
  {#each entries as entry, i (i)}
    {#if entry}
      <button
        role="menuitem"
        class:danger={entry.danger}
        onclick={() => {
          onclose()
          entry.run()
        }}
      >
        <Icon name={entry.icon} />{entry.label}{#if entry.shortcut}<em>{entry.shortcut}</em>{/if}
      </button>
    {:else}
      <hr />
    {/if}
  {/each}
</div>

<style>
  .ctx {
    position: fixed;
    z-index: 10;
    min-width: 250px;
    background: var(--menu);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 4px;
    box-shadow: var(--shadow-menu);
    font-size: 13.5px;
  }

  button {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 34px;
    padding: 0 10px;
    border-radius: 4px;
    text-align: left;
    white-space: nowrap;
  }

  button:hover,
  button:focus-visible {
    background: var(--hover);
    outline: 2px solid transparent;
  }

  button:focus {
    background: var(--hover);
  }

  button :global(.ic) {
    color: var(--mut);
  }

  em {
    font-style: normal;
    margin-left: auto;
    padding-left: 24px;
    color: var(--dim);
    font-size: 12px;
  }

  .danger,
  .danger :global(.ic) {
    color: var(--danger);
  }

  hr {
    border: 0;
    border-top: 1px solid var(--line);
    margin: 3px -4px;
  }
</style>
