<script lang="ts" module>
  import type { IconName } from './Icon.svelte'

  /// An entry of the navigation column. `bottom`: at the foot of the column.
  /// `children`: shown under it, set in. `note`: a line under it (the export
  /// in progress under Editor). `badge`: a count after its label (the
  /// updates of Add-ons).
  export type NavEntry = {
    label: string
    icon: IconName
    active?: boolean
    bottom?: boolean
    onclick?: () => void
    children?: NavEntry[]
    note?: NavNote
    badge?: number
  }

  /// A line under an entry: its text, a bar when `progress` (0 to 1) is
  /// known, and its tone.
  export type NavNote = {
    text: string
    progress: number | null
    tone: 'info' | 'ok' | 'danger'
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'

  import Icon from './Icon.svelte'
  import { tn } from './i18n.svelte'
  import Logo from './Logo.svelte'
  import WindowControls from './WindowControls.svelte'

  // The frame of the window (mockup B): the title bar of 48 px, drawn by
  // the page (logo and name, `top` in the middle, the buttons of the
  // window; the rest drags the window, a double click maximizes it), the
  // navigation column, and the main area with its rounded corner.
  let { nav, top, children }: { nav: NavEntry[]; top?: Snippet; children: Snippet } = $props()
</script>

{#snippet entryContent(item: NavEntry)}
  <Icon name={item.icon} color />{item.label}
  {#if item.badge}<span class="badge" aria-label={tn('app.nav.updates', item.badge)} data-part="nav-badge"
      >{item.badge}</span
    >{/if}
{/snippet}

{#snippet entry(item: NavEntry)}
  <!-- A parent whose child is active is only marked by its text: the bar
       goes to the child. -->
  {@const inChild = !!item.children?.some((child) => child.active)}
  <!-- Settings (its gear) is a part of its own: a style may set it apart. -->
  {#if item.icon === 'gear'}
    <button
      class="nav"
      class:on={item.active && !inChild}
      class:parent={item.active && inChild}
      aria-current={item.active && !inChild ? 'page' : undefined}
      onclick={item.onclick}
      data-part="nav-settings"
    >
      {@render entryContent(item)}
    </button>
  {:else}
    <button
      class="nav"
      class:on={item.active && !inChild}
      class:parent={item.active && inChild}
      aria-current={item.active && !inChild ? 'page' : undefined}
      onclick={item.onclick}
      data-part="nav-item"
    >
      {@render entryContent(item)}
    </button>
  {/if}
  {#if item.note}
    {@const note = item.note}
    <!-- Only the phase is announced: the percent changes too often. -->
    <div class="note {note.tone}" data-part="nav-note">
      <span class="note-text" role={note.tone === 'danger' ? 'alert' : 'status'}>{note.text}</span>
      {#if note.progress !== null}
        <span class="bar" aria-hidden="true" data-part="nav-progress"
          ><span style:transform="scaleX({note.progress})"></span></span
        >
      {/if}
    </div>
  {/if}
  {#if item.children?.length}
    <div class="children" role="group" aria-label={item.label} data-part="nav-group">
      {#each item.children as child (child.label)}
        <button
          data-part="nav-item"
          class="nav child"
          class:on={child.active}
          aria-current={child.active ? 'page' : undefined}
          onclick={child.onclick}
        >
          <Icon name={child.icon} color />{child.label}
        </button>
      {/each}
    </div>
  {/if}
{/snippet}

<div class="frame" data-part="app-frame">
  <header class="tb" data-tauri-drag-region data-part="title-bar">
    <div class="brand" data-tauri-drag-region data-part="title-brand">
      <Logo variant="title" size={28} />
    </div>
    <div class="center" data-tauri-drag-region data-part="title-center">{@render top?.()}</div>
    <div class="end" data-tauri-drag-region data-part="title-end"><WindowControls /></div>
  </header>
  <div class="body" data-part="frame-body">
    <!-- The column around the navigation: no box of its own in Windows 11
         (`display: contents`), a style may give it one. -->
    <div class="column" data-part="nav-column">
      <nav class="side" data-part="nav">
        {#each nav.filter((n) => !n.bottom) as item (item.label)}{@render entry(item)}{/each}
        <span class="grow" data-part="nav-spacer"></span>
        {#each nav.filter((n) => n.bottom) as item (item.label)}{@render entry(item)}{/each}
      </nav>
    </div>
    <main class="main" data-part="page">{@render children()}</main>
  </div>
</div>

<style>
  @layer base {
    /* The brand drags the window: its logo and name are not targets. */
    .brand > * {
      pointer-events: none !important;
    }

    .side {
      overflow-y: auto !important;
    }

    /* The bar of the export grows from its start (scaleX set by script). */
    .bar span {
      transform-origin: left !important;
    }
  }

  @layer windows11 {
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

    .tb > * {
      height: 100%;
    }

    /* The brand drags the window: its logo and name are not targets. */
    .brand {
      display: flex;
      align-items: center;
      gap: 12px;
      padding-left: 18px;
    }

    .end {
      display: flex;
      justify-content: flex-end;
    }

    .center {
      width: 560px;
      display: flex;
      align-items: center;
    }

    /* The column of the Windows 11 Settings: entries of 36 px with the
       corner of 4 px, the selected one on a light fill with its pill of
       accent, 3 × 16 px; the page sits on the mica, as there. */
    .body {
      flex: 1;
      display: grid;
      grid-template-columns: 288px 1fr;
      min-height: 0;
    }

    .column {
      display: contents;
    }

    .side {
      padding: 4px 8px 12px 12px;
      display: flex;
      flex-direction: column;
      gap: 4px;
    }

    .grow {
      flex: 1;
    }

    .nav {
      position: relative;
      flex: none;
      display: flex;
      align-items: center;
      gap: 16px;
      height: 36px;
      padding: 0 12px;
      border-radius: var(--radius-ctl);
      text-align: left;
      color: var(--tx);
      transition: background-color 0.083s linear;
    }

    .nav:hover,
    .nav:focus-visible {
      background: var(--hover);
    }

    .nav:active {
      color: var(--mut);
    }

    .nav.on {
      background: var(--selected);
    }

    .nav.on::before {
      content: '';
      position: absolute;
      left: 0;
      top: 50%;
      height: 16px;
      margin-top: -8px;
      width: 3px;
      border-radius: 2px;
      background: var(--acc);
    }

    .nav.parent {
      font-weight: 600;
    }

    /* Under the label of its entry (after the 16 px of the icon and its gap). */
    .note {
      display: flex;
      flex-direction: column;
      gap: 4px;
      margin: -2px 12px 4px 44px;
      font-size: 12px;
      color: var(--mut);
    }

    /* The count of Windows 11 Settings (the updates of Windows Update): a
       pill of accent at the end of the entry. */
    .badge {
      margin-left: auto;
      min-width: 20px;
      height: 20px;
      padding: 0 6px;
      border-radius: 10px;
      background: var(--acc);
      color: var(--on-acc);
      font-size: 12px;
      font-weight: 600;
      line-height: 20px;
      text-align: center;
    }

    .note.ok {
      color: var(--ok);
    }

    .note.danger {
      color: var(--danger);
    }

    .bar {
      height: 3px;
      border-radius: 2px;
      background: var(--line-strong);
      overflow: hidden;
    }

    .bar span {
      display: block;
      height: 100%;
      background: var(--acc);
      transition: transform 0.2s linear;
    }

    .children {
      display: flex;
      flex-direction: column;
      gap: 4px;
      margin-bottom: 4px;
    }

    .nav.child {
      padding-left: 44px;
    }

    .main {
      background: var(--main);
      display: flex;
      flex-direction: column;
      min-width: 0;
      min-height: 0;
    }

    @media (prefers-reduced-motion: reduce) {
      .nav,
      .bar span {
        transition: none;
      }
    }
  }
</style>
