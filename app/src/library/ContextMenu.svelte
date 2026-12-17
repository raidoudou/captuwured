<script lang="ts" module>
  import type { IconName } from '../lib/Icon.svelte'

  /// An entry of the menu; `null` draws a line. `submenu`: its entries open
  /// beside it (`null`: still being read).
  export type MenuEntry = {
    label: string
    icon: IconName
    shortcut?: string
    /// Muted text on the right, before the shortcut.
    hint?: string
    danger?: boolean
    /// Checked (a destination already done).
    checked?: boolean
    /// Muted (an entry that leads elsewhere).
    dim?: boolean
    run?: () => void
    submenu?: MenuEntry[] | null
  } | null
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte'

  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'

  // The Fluent context menu of a card (mockup B): rounded 8 px, entries of
  // 34 px, shortcut on the right. Arrows move, Enter runs, Escape or a
  // click elsewhere closes it. An entry with a submenu opens it on hover,
  // Enter or the right arrow; the left arrow or Escape closes it.
  let { x, y, entries, onclose }: { x: number; y: number; entries: MenuEntry[]; onclose: () => void } = $props()

  let menu: HTMLDivElement
  let sub = $state<HTMLDivElement>()
  let left = $state(0)
  let top = $state(0)
  /// The entry whose submenu is open, and where.
  let open = $state<{ index: number; left: number; top: number } | null>(null)

  const itemsOf = (box: HTMLElement | undefined) => (box ? [...box.querySelectorAll<HTMLButtonElement>('button')] : [])

  onMount(() => {
    // Kept inside the window.
    const box = menu.getBoundingClientRect()
    left = Math.max(4, Math.min(x, innerWidth - box.width - 4))
    top = Math.max(4, Math.min(y, innerHeight - box.height - 4))
    itemsOf(menu)[0]?.focus()
  })

  /// The keyboard opened a submenu still being read: its first entry takes
  /// the focus once it is there.
  let focusWhenRead = false

  /// Puts the open submenu beside its entry: on the right, or on the left
  /// near the edge of the window; kept inside the window.
  function place() {
    if (!open || !sub) return
    const row = menu.querySelector(`[data-index="${open.index}"]`)!.getBoundingClientRect()
    const box = sub.getBoundingClientRect()
    const parent = menu.getBoundingClientRect()
    open.left = row.right + 2 + box.width > innerWidth - 4 ? Math.max(4, parent.left - box.width - 2) : row.right + 2
    open.top = Math.max(4, Math.min(row.top - 5, innerHeight - box.height - 4))
  }

  const focusFirst = () => itemsOf(sub).find((b) => !b.disabled)?.focus()

  /// Opens the submenu of the entry `index` beside it; `focus`: from the
  /// keyboard, its first entry takes the focus.
  async function openSub(index: number, button: HTMLElement, focus: boolean) {
    if (open?.index !== index) {
      const row = button.getBoundingClientRect()
      focusWhenRead = false
      open = { index, left: row.right + 2, top: row.top - 5 }
      await tick()
      if (open?.index !== index) return
      place()
    }
    if (focus) {
      if (entries[index]?.submenu) {
        await tick()
        focusFirst()
      } else {
        focusWhenRead = true
      }
    }
  }

  // A submenu read after it opened (« Chargement… »): placed again for its
  // new size, and focused if the keyboard opened it.
  $effect(() => {
    if (!open) return
    const list = entries[open.index]?.submenu
    if (!list) return
    void tick().then(() => {
      place()
      if (focusWhenRead) {
        focusWhenRead = false
        focusFirst()
      }
    })
  })

  function closeSub() {
    const index = open?.index
    focusWhenRead = false
    open = null
    if (index !== undefined) menu.querySelector<HTMLButtonElement>(`[data-index="${index}"]`)?.focus()
  }

  function cycle(event: KeyboardEvent, box: HTMLElement | undefined) {
    const list = itemsOf(box).filter((b) => !b.disabled)
    const at = list.indexOf(document.activeElement as HTMLButtonElement)
    const step = event.key === 'ArrowDown' ? 1 : -1
    list[(at + step + list.length) % list.length]?.focus()
  }

  function close(event: KeyboardEvent) {
    // Only the menu closes: the page would also clear the selection.
    event.preventDefault()
    event.stopPropagation()
    onclose()
  }

  function keydown(event: KeyboardEvent) {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      open = null
      cycle(event, menu)
    } else if (event.key === 'ArrowRight' || event.key === 'Enter') {
      const button = document.activeElement as HTMLButtonElement
      const index = Number(button?.dataset.index)
      if (entries[index]?.submenu !== undefined) {
        event.preventDefault()
        void openSub(index, button, true)
      }
    } else if (event.key === 'Escape' || event.key === 'Tab') {
      close(event)
    }
  }

  function subKeydown(event: KeyboardEvent) {
    event.stopPropagation()
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      cycle(event, sub)
    } else if (event.key === 'ArrowLeft' || event.key === 'Escape') {
      event.preventDefault()
      closeSub()
    } else if (event.key === 'Tab') {
      close(event)
    }
  }

  function outside(event: PointerEvent) {
    const target = event.target as Node
    if (!menu.contains(target) && !sub?.contains(target)) onclose()
  }

  function run(entry: NonNullable<MenuEntry>) {
    onclose()
    entry.run?.()
  }
</script>

<svelte:window onpointerdown={outside} onblur={onclose} onresize={onclose} />

{#snippet item(entry: NonNullable<MenuEntry>)}
  <Icon name={entry.icon} />{entry.label}
  {#if entry.checked}<span class="chk" data-part="context-menu-check"><Icon name="check" size={14} weight={2} /><span class="sr">, {t('library.menu.already_shared')}</span></span>{/if}
  {#if entry.hint || entry.shortcut || entry.submenu !== undefined}
    <span class="r" data-part="context-menu-hint">
      {#if entry.hint}{entry.hint}{/if}{#if entry.hint && entry.shortcut}{' · '}{/if}{#if entry.shortcut}<em>{entry.shortcut}</em>{/if}
      {#if entry.submenu !== undefined}<Icon name="chevr" size={12} />{/if}
    </span>
  {/if}
{/snippet}

<div class="ctx" data-part="context-menu" role="menu" tabindex="-1" bind:this={menu} style:left="{left}px" style:top="{top}px" onkeydown={keydown}>
  {#each entries as entry, i (i)}
    {#if entry}
      {#if entry.submenu !== undefined}
        <button
          role="menuitem"
          data-part="context-menu-item"
          data-index={i}
          aria-haspopup="menu"
          aria-expanded={open?.index === i}
          class:on={open?.index === i}
          onpointerenter={(e) => void openSub(i, e.currentTarget, false)}
          onclick={(e) => void openSub(i, e.currentTarget, true)}
        >
          {@render item(entry)}
        </button>
      {:else}
        <button
          role="menuitem"
          data-part="context-menu-item"
          data-index={i}
          class:danger={entry.danger}
          class:dim={entry.dim}
          onpointerenter={() => (open = null)}
          onclick={() => run(entry)}
        >
          {@render item(entry)}
        </button>
      {/if}
    {:else}
      <hr data-part="context-menu-separator" />
    {/if}
  {/each}
</div>

{#if open}
  {@const parent = entries[open.index]}
  <div class="ctx sub" data-part="context-submenu" role="menu" tabindex="-1" bind:this={sub} style:left="{open.left}px" style:top="{open.top}px" onkeydown={subKeydown}>
    {#if parent?.submenu}
      {#each parent.submenu as entry, i (i)}
        {#if entry}
          <button role="menuitem" data-part="context-menu-item" class:danger={entry.danger} class:dim={entry.dim} onclick={() => run(entry)}>
            {@render item(entry)}
          </button>
        {:else}
          <hr data-part="context-menu-separator" />
        {/if}
      {/each}
    {:else}
      <button role="menuitem" data-part="context-menu-item" disabled>{t('library.menu.loading')}</button>
    {/if}
  </div>
{/if}

<style>
  @layer base {
    .ctx {
      position: fixed !important;
    }
  }

  @layer windows11 {
    .ctx {
      z-index: 10;
      min-width: 250px;
      background: var(--menu);
      border: 1px solid var(--line);
      border-radius: var(--radius-card);
      padding: 4px;
      box-shadow: var(--shadow-menu);
      font-size: 13.5px;
    }

    .sub {
      z-index: 11;
    }

    button {
      width: 100%;
      display: flex;
      align-items: center;
      gap: 12px;
      height: 34px;
      padding: 0 10px;
      border-radius: var(--radius-ctl);
      text-align: left;
      white-space: nowrap;
    }

    button:hover,
    button:focus-visible,
    button.on {
      background: var(--hover);
      outline: 2px solid transparent;
    }

    button:focus {
      background: var(--hover);
    }

    button:disabled {
      color: var(--dim);
      background: transparent;
    }

    button :global(.ic) {
      color: var(--mut);
    }

    .r {
      margin-left: auto;
      padding-left: 24px;
      display: flex;
      align-items: center;
      gap: 6px;
      color: var(--dim);
      font-size: 12px;
    }

    em {
      font-style: normal;
    }

    .chk,
    .chk :global(.ic) {
      display: flex;
      color: var(--ok);
    }

    .sr {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }

    .dim {
      color: var(--dim);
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
  }
</style>
