<script lang="ts" module>
  import type { IconName } from './Icon.svelte'

  /// An entry of the navigation column. `bottom`: at the foot of the column.
  /// `children`: shown under it, set in.
  export type NavEntry = {
    label: string
    icon: IconName
    active?: boolean
    bottom?: boolean
    onclick?: () => void
    children?: NavEntry[]
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'

  import Icon from './Icon.svelte'
  import Logo from './Logo.svelte'

  // The frame of the window (mockup B): a bar of
  // 48 px (logo, name, `top` in the middle), the navigation column, and
  // the main area with its rounded corner.
  let { nav, top, children }: { nav: NavEntry[]; top?: Snippet; children: Snippet } = $props()
</script>

{#snippet entry(item: NavEntry)}
  <!-- A parent whose child is active is only marked by its text: the bar
       goes to the child. -->
  {@const inChild = !!item.children?.some((child) => child.active)}
  <button
    class="nav"
    class:on={item.active && !inChild}
    class:parent={item.active && inChild}
    aria-current={item.active && !inChild ? 'page' : undefined}
    onclick={item.onclick}
  >
    <Icon name={item.icon} />{item.label}
  </button>
  {#if item.children?.length}
    <div class="children" role="group" aria-label={item.label}>
      {#each item.children as child (child.label)}
        <button
          class="nav child"
          class:on={child.active}
          aria-current={child.active ? 'page' : undefined}
          onclick={child.onclick}
        >
          <Icon name={child.icon} size={14} />{child.label}
        </button>
      {/each}
    </div>
  {/if}
{/snippet}

<div class="frame">
  <header class="tb">
    <span class="logo"><Logo /></span>
    <span class="title">Raidtech Clipper</span>
    <div class="center">{@render top?.()}</div>
  </header>
  <div class="body">
    <nav class="side">
      {#each nav.filter((n) => !n.bottom) as item (item.label)}{@render entry(item)}{/each}
      <span class="grow"></span>
      {#each nav.filter((n) => n.bottom) as item (item.label)}{@render entry(item)}{/each}
    </nav>
    <main class="main">{@render children()}</main>
  </div>
</div>

<style>
  .frame {
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--mica);
  }

  .tb {
    height: 48px;
    flex: none;
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    font-size: 12px;
    user-select: none;
  }

  .logo {
    width: 16px;
    height: 16px;
    margin: 0 10px 0 16px;
    grid-column: 1;
    grid-row: 1;
  }

  .title {
    grid-column: 1;
    grid-row: 1;
    margin-left: 42px;
  }

  .center {
    grid-column: 2;
    width: 420px;
  }

  .body {
    flex: 1;
    display: grid;
    grid-template-columns: 248px 1fr;
    min-height: 0;
  }

  .side {
    padding: 4px 6px 8px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .grow {
    flex: 1;
  }

  .nav {
    position: relative;
    display: flex;
    align-items: center;
    gap: 14px;
    height: 36px;
    padding: 0 14px;
    border-radius: 5px;
    text-align: left;
    color: var(--tx);
  }

  .nav:hover,
  .nav:focus-visible {
    background: var(--hover);
  }

  .nav.on {
    background: var(--hover);
  }

  .nav.on::before {
    content: '';
    position: absolute;
    left: 0;
    top: 10px;
    bottom: 10px;
    width: 3px;
    border-radius: 2px;
    background: var(--acc);
  }

  .nav :global(.ic) {
    color: var(--mut);
  }

  .nav.parent {
    font-weight: 600;
  }

  .children {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin-bottom: 4px;
  }

  .nav.child {
    height: 32px;
    padding-left: 32px;
    gap: 12px;
    font-size: 13px;
  }

  .main {
    background: var(--main);
    border-top-left-radius: 8px;
    border: 1px solid var(--line);
    border-right: 0;
    border-bottom: 0;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
</style>
