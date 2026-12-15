<script lang="ts">
  import { onMount } from 'svelte'

  import EditorPage from '../editor/App.svelte'
  import GamesPage from '../games/GamesPage.svelte'
  import LibraryPage from '../library/App.svelte'
  import SettingsPage from '../settings/App.svelte'
  import AppFrame, { type NavEntry } from '../lib/AppFrame.svelte'
  import Icon from '../lib/Icon.svelte'
  import { appPendingPage, editorOpen, onAppNavigate, openPage, settingsGet, type Unlisten } from '../lib/api'
  import type { MediaKind, Page, Theme } from '../lib/types'
  import LeaveSettings from './LeaveSettings.svelte'
  import { navEntries, type Route } from './nav'

  // The one window of the app: the column, the bar, and the page shown.
  // The library stays mounted (its list, selection and scroll are kept);
  // the editor and the settings are mounted while shown. Every way to a
  // page (the column, a link of a page, the tray, « Éditer ») goes through
  // the core, which sends `app-navigate`: the window follows.
  let { theme }: { theme: { set(setting: Theme): void } } = $props()

  let route = $state<Route>({ page: 'library', kind: null })
  /// The Type filter of the library (`null`: all), the field of the bar.
  let kind = $state<MediaKind | null>(null)
  /// The Jeu filter of the library (a tile of the page Jeux sets it).
  let game = $state<string | null>(null)
  let search = $state('')
  let settingsSections = $state<NavEntry[] | null>(null)
  let settingsDirty = $state(false)
  /// A page asked while the settings have changes: « Quitter sans
  /// enregistrer ? » decides.
  let leaving = $state<Route | null>(null)
  let navError = $state<string | null>(null)
  /// The clip selected alone in the library (« Éditer » would open it).
  let editable = $state<number | null>(null)
  let library = $state<ReturnType<typeof LibraryPage>>()

  /// Shows `next` (the settings with changes ask first).
  function show(next: Route) {
    if (route.page === 'settings' && next.page !== 'settings' && settingsDirty) {
      leaving = next
      return
    }
    route = next
    if (next.page === 'library') kind = next.kind
    if (next.page === 'library' && next.reset) library?.resetFilters()
    if (next.page !== 'settings') settingsSections = null
  }

  /// An entry of the column: a library view needs no round trip; a page
  /// is asked of the core (the window follows its `app-navigate`).
  function go(next: Route) {
    navError = null
    if (next.page === 'library' && route.page === 'library') return show(next)
    // Éditeur, from the library with one clip selected alone: that clip,
    // as « Éditer » does.
    if (next.page === 'editor' && route.page === 'library' && editable !== null) {
      editorOpen(editable).catch((e) => (navError = String(e)))
      return
    }
    pendingKind = next.page === 'library' ? next.kind : undefined
    pendingReset = next.page === 'library' && !!next.reset
    openPage(next.page).catch((e) => (navError = String(e)))
  }

  /// The view of the library asked with the page, until it shows
  /// (`undefined`: none asked, the library keeps its own).
  let pendingKind: MediaKind | null | undefined = undefined
  /// The library asked by « Bibliothèque », its filters to clear.
  let pendingReset = false

  onMount(() => {
    let stop: Unlisten | null = null
    let gone = false
    // Listened to before asking what was asked before (a window just made).
    void onAppNavigate(({ page }) => arrive(page)).then((unlisten) => {
      if (gone) unlisten()
      else stop = unlisten
    })
    appPendingPage()
      .then((page) => page && arrive(page))
      .catch(() => {})
    return () => {
      gone = true
      stop?.()
    }
  })

  function arrive(page: Page) {
    const next: Route = {
      page,
      kind: page === 'library' ? (pendingKind === undefined ? kind : pendingKind) : null,
      reset: page === 'library' && pendingReset,
    }
    pendingKind = undefined
    pendingReset = false
    // Already there: the library keeps its view.
    if (page === route.page && page !== 'library') return
    show(page === 'library' && route.page === 'library' ? { page, kind } : next)
  }

  let nav = $derived(navEntries({ page: route.page, kind: route.page === 'library' ? kind : null }, settingsSections, go))
</script>

<AppFrame {nav}>
  {#snippet top()}
    {#if route.page === 'library'}
      <label class="search">
        <Icon name="search" size={14} />
        <input
          type="search"
          placeholder="Rechercher par nom"
          aria-label="Rechercher par nom"
          bind:value={search}
          onkeydown={(e) => e.key === 'Escape' && (search = '')}
        />
      </label>
    {/if}
  {/snippet}

  {#if navError}<p class="nav-error" role="alert">{navError}</p>{/if}
  <LibraryPage bind:this={library} active={route.page === 'library'} bind:kind bind:game bind:search bind:editable />
  {#if route.page === 'games'}
    <GamesPage
      onopen={(name) => {
        // The whole library of the game: « Tout », no search.
        game = name
        search = ''
        go({ page: 'library', kind: null })
      }}
    />
  {:else if route.page === 'editor'}
    <EditorPage />
  {:else if route.page === 'settings'}
    {#await settingsGet().catch((e: unknown) => String(e)) then initial}
      <SettingsPage {theme} {initial} bind:sections={settingsSections} bind:dirty={settingsDirty} />
    {/await}
  {/if}
</AppFrame>

{#if leaving}
  <LeaveSettings
    onleave={() => {
      // Read before `leaving` is cleared.
      const next = leaving
      leaving = null
      settingsDirty = false
      if (next) show(next)
    }}
    onclose={() => (leaving = null)}
  />
{/if}

<style>
  .search {
    flex: 1;
    height: 36px;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    background: var(--field);
    border: 1px solid var(--line);
    border-bottom-color: var(--line-strong);
    border-radius: 5px;
    color: var(--mut);
    font-size: 13.5px;
  }

  .search:has(input:focus-visible) {
    border-bottom: 2px solid var(--acc);
  }

  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--tx);
    font-size: 13.5px;
  }

  .search input:focus-visible {
    outline: 2px solid transparent;
  }

  .search input::placeholder {
    color: var(--mut);
  }

  .nav-error {
    margin: 12px 32px 0;
    color: var(--danger);
    font-size: 13px;
  }
</style>
