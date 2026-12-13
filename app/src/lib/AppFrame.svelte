<script lang="ts" module>
  import type { IconName } from './Icon.svelte'

  /// An entry of the navigation column. `bottom`: at the foot of the column.
  export type NavEntry = {
    label: string
    icon: IconName
    active?: boolean
    bottom?: boolean
    onclick?: () => void
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'

  import Icon from './Icon.svelte'

  // The frame of the library and settings windows (mockup B): a bar of
  // 48 px (logo, name, `top` in the middle), the navigation column, and
  // the main area with its rounded corner.
  let { nav, top, children }: { nav: NavEntry[]; top?: Snippet; children: Snippet } = $props()
</script>

{#snippet entry(item: NavEntry)}
  <button class="nav" class:on={item.active} aria-current={item.active ? 'page' : undefined} onclick={item.onclick}>
    <Icon name={item.icon} />{item.label}
  </button>
{/snippet}

<div class="frame">
  <header class="tb">
    <svg class="logo" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="square" aria-hidden="true"
      ><path d="M1.5 5V1.5H5M11 1.5h3.5V5M14.5 11v3.5H11M5 14.5H1.5V11" /><circle cx="8" cy="8" r="2.3" fill="currentColor" stroke="none" /></svg
    >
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
    color: var(--acc);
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
