<script lang="ts">
  import { onMount, setContext } from 'svelte'

  import type { AddonsTab } from '../addons/addons'
  import AddonsInstalled from '../addons/Installed.svelte'
  import AddonsStore from '../addons/Store.svelte'
  import EditorPage from '../editor/App.svelte'
  import GamePage from '../games/GamePage.svelte'
  import GameProfile from '../games/GameProfile.svelte'
  import GamesPage from '../games/GamesPage.svelte'
  import { tileOf } from '../games/tiles'
  import LibraryPage from '../library/App.svelte'
  import SessionHead from '../sessions/SessionHead.svelte'
  import SessionsPage from '../sessions/SessionsPage.svelte'
  import SettingsPage from '../settings/App.svelte'
  import AppFrame, { type NavEntry } from '../lib/AppFrame.svelte'
  import Icon from '../lib/Icon.svelte'
  import { t } from '../lib/i18n.svelte'
  import {
    addonsInstalled,
    appPendingPage,
    editorOpen,
    libraryGameTiles,
    onAddonsChanged,
    onAppNavigate,
    onEditorExport,
    onLibraryChanged,
    onSessionSelect,
    openPage,
    sessionGet,
    sessionPending,
    settingsGet,
    type Unlisten,
  } from '../lib/api'
  import { STYLE_CONTEXT, type StyleControl, type StyleSwitch } from '../lib/style'
  import type { ExportEvent, GameTile, MediaKind, Page, SessionDetail, SettingsView, Theme } from '../lib/types'
  import LeaveSettings from './LeaveSettings.svelte'
  import { exportNote, navEntries, type GameTab, type Route } from './nav'
  import Onboarding from './Onboarding.svelte'
  import UpdateBar from './UpdateBar.svelte'
  import { followAppUpdate } from './appUpdate.svelte'
  import { ONBOARDING_CONTEXT, shouldShow, type OnboardingControl } from './onboarding'

  // The one window of the app: the column, the bar, and the page shown.
  // The library stays mounted (its list, selection and scroll are kept);
  // the editor and the settings are mounted while shown. Every way to a
  // page (the column, a link of a page, the tray, « Éditer ») goes through
  // the core, which sends `app-navigate`: the window follows.
  let { theme, style }: { theme: { set(setting: Theme): void }; style: StyleControl } = $props()
  // The hand-install warning turns the style off while it shows.
  setContext<StyleSwitch>(STYLE_CONTEXT, { suspend: () => style.suspend(), resume: () => style.resume() })

  // The welcome screens: at the first opening of the window of a new
  // install, then whenever Settings › General asks (the settings read
  // again: what was saved since shows).
  let welcome = $state.raw<SettingsView | null>(null)
  function openWelcome(always: boolean) {
    settingsGet()
      .then((view) => {
        if (view.config && (always || shouldShow(view))) welcome = view
      })
      .catch(() => {})
  }
  setContext<OnboardingControl>(ONBOARDING_CONTEXT, { open: () => openWelcome(true) })
  onMount(() => openWelcome(false))
  // A newer version of the app: the bar above every page (UpdateBar).
  onMount(followAppUpdate)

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
  /// How `leaving` was asked: by the column (`go`, the core not asked yet)
  /// or by the core (`show`).
  let leavingVia: 'go' | 'show' = 'show'
  /// What « Quitter sans enregistrer ? » says would be lost.
  let leavingText = $derived(route.page === 'game' ? t('app.leave.profile') : undefined)
  let navError = $state<string | null>(null)
  /// The clip selected alone in the library (« Éditer » would open it).
  let editable = $state<number | null>(null)
  let library = $state<ReturnType<typeof LibraryPage>>()

  // The page of a game (a route of the window, not of the core): its tile,
  // read again when the library changes (gone: back to Jeux), and whether
  // its tab Profil has edits not saved.
  let gameTile = $state.raw<GameTile | null>(null)
  let profileDirty = $state(false)
  /// Wait after the last change of the library before reading the tile.
  const TILE_RELOAD_MS = 500

  // The page of a session (a route of the window too): read again when the
  // library changes. Its id moves with its start: the one answered is kept.
  let session = $state.raw<SessionDetail | null>(null)

  /// The page of the session `id`; gone since: the list.
  let sessionReading = 0
  async function openSession(id: string) {
    const call = ++sessionReading
    navError = null
    try {
      const found = await sessionGet(id)
      if (call !== sessionReading) return
      if (!found) return show({ page: 'sessions', kind: null })
      // Kept until shown: leaving the settings may be refused.
      asked = found
      show({ page: 'session', kind: null, session: found.id })
    } catch (e) {
      if (call === sessionReading) navError = String(e)
    }
  }
  /// The session read for the route asked last.
  let asked: SessionDetail | null = null

  async function readSession() {
    const id = route.page === 'session' ? route.session : undefined
    if (!id) return
    const call = ++sessionReading
    try {
      const found = await sessionGet(id, session?.id === id ? session.end : undefined)
      if (call !== sessionReading || route.page !== 'session') return
      if (!found) return show({ page: 'sessions', kind: null })
      session = found
      if (found.id !== id) route = { ...route, session: found.id }
    } catch {
      // The library cannot be read: the page keeps the session it has.
    }
  }

  let reload: ReturnType<typeof setTimeout> | undefined
  /// The library has changed: the game or the session shown is read again.
  function readShownLater() {
    if (route.page !== 'game' && route.page !== 'session') return
    clearTimeout(reload)
    reload = setTimeout(() => {
      void readGameTile()
      void readSession()
    }, TILE_RELOAD_MS)
  }

  /// Whether leaving the route shown for `next` would lose edits.
  function losesEdits(next: Route): boolean {
    if (route.page === 'settings') return next.page !== 'settings' && settingsDirty
    if (route.page === 'game' && route.tab === 'profile' && profileDirty) {
      return !(next.page === 'game' && next.tab === 'profile' && next.game === route.game)
    }
    return false
  }

  /// Shows `next` (a page with edits not saved asks first).
  function show(next: Route) {
    if (losesEdits(next)) {
      leaving = next
      leavingVia = 'show'
      return
    }
    route = next
    if (next.page === 'library') kind = next.kind
    if (next.page === 'library' && next.reset) library?.resetFilters()
    if (next.page !== 'settings') settingsSections = null
    if (next.page !== 'game') {
      gameTile = null
      profileDirty = false
    }
    session = next.page === 'session' ? asked : null
    // A session still being read is no longer waited for.
    if (next.page !== 'session') sessionReading++
  }

  /// The page of the game of `tile`, on `tab`.
  function openGame(tile: GameTile, tab: GameTab) {
    navError = null
    gameTile = tile
    show({ page: 'game', kind: null, game: tile.game, tab })
  }

  /// The profile of the game named `name` (« Profil » beside its name in
  /// the library).
  async function openGameProfile(name: string) {
    navError = null
    try {
      const tile = tileOf(await libraryGameTiles(), name)
      if (tile) openGame(tile, 'profile')
      else navError = t('app.error.game_gone', { name })
    } catch (e) {
      navError = String(e)
    }
  }

  /// The tile of the game shown, read again: by its name, else by its
  /// executable (a game with no media is named after its profile, which
  /// the tab Profil may have just renamed); none: back to Jeux.
  let tileReading = 0
  async function readGameTile() {
    const name = route.page === 'game' ? route.game : undefined
    if (!name) return
    const exe = gameTile?.exe?.toLowerCase() ?? null
    const call = ++tileReading
    try {
      const tiles = await libraryGameTiles()
      if (call !== tileReading || route.page !== 'game' || route.game !== name) return
      const tile = tileOf(tiles, name) ?? (exe ? tiles.find((t) => t.exe?.toLowerCase() === exe) : undefined)
      if (tile) {
        gameTile = tile
        if (tile.game !== name) route = { ...route, game: tile.game }
      } else {
        profileDirty = false
        go({ page: 'games', kind: null })
      }
    } catch {
      // The library cannot be read: the page keeps the tile it has.
    }
  }

  /// An entry of the column: a library view needs no round trip; a page
  /// is asked of the core (the window follows its `app-navigate`).
  function go(next: Route) {
    navError = null
    if (next.page === 'game' || next.page === 'session') return show(next)
    if (next.page === 'library' && route.page === 'library') return show(next)
    // From a session back to the list: the core is on that page already.
    if (next.page === 'sessions' && route.page === 'session') return show(next)
    // A tab of Add-ons: the page is there already.
    if (next.page === 'addons' && route.page === 'addons') return show(next)
    // Éditeur, from the library with one clip selected alone: that clip,
    // as « Éditer » does.
    if (next.page === 'editor' && route.page === 'library' && editable !== null) {
      editorOpen(editable).catch((e) => (navError = String(e)))
      return
    }
    // The page of a game is the window's own: its edits are asked about
    // before the core is (« Quitter » asks it then). Nothing is kept for
    // the page asked until then: « Annuler » leaves no view waiting.
    if (route.page === 'game' && losesEdits(next)) {
      leaving = next
      leavingVia = 'go'
      return
    }
    pendingKind = next.page === 'library' ? next.kind : undefined
    pendingReset = next.page === 'library' && !!next.reset
    pendingAddons = next.page === 'addons' ? next.addons : undefined
    openPage(next.page).catch((e) => (navError = String(e)))
  }

  /// The view of the library asked with the page, until it shows
  /// (`undefined`: none asked, the library keeps its own).
  let pendingKind: MediaKind | null | undefined = undefined
  /// The library asked by « Bibliothèque », its filters to clear.
  let pendingReset = false
  /// The tab of Add-ons asked with the page (Installed when none).
  let pendingAddons: AddonsTab | undefined = undefined

  onMount(() => {
    let stop: Unlisten | null = null
    let gone = false
    // Listened to before asking what was asked before (a window just made).
    void onAppNavigate(({ page }) => arrive(page)).then((unlisten) => {
      if (gone) unlisten()
      else stop = unlisten
    })
    const changed = onLibraryChanged(readShownLater)
    // « See the session » of a notification: the page Sessions is asked,
    // then the session. Taken from the core either way: asked once.
    const selected = onSessionSelect(({ id }) => {
      void sessionPending().catch(() => {})
      void openSession(id)
    })
    appPendingPage()
      .then((page) => page && arrive(page))
      .then(() => selected)
      .then(() => sessionPending())
      .then((id) => (id ? openSession(id) : undefined))
      .catch(() => {})
    return () => {
      gone = true
      stop?.()
      clearTimeout(reload)
      void changed.then((unlisten) => unlisten())
      void selected.then((unlisten) => unlisten())
    }
  })

  function arrive(page: Page) {
    const next: Route = {
      page,
      kind: page === 'library' ? (pendingKind === undefined ? kind : pendingKind) : null,
      reset: page === 'library' && pendingReset,
      ...(page === 'addons' ? { addons: pendingAddons ?? 'installed' } : {}),
    }
    pendingKind = undefined
    pendingReset = false
    pendingAddons = undefined
    // The page Sessions asked for one of its sessions, shown already.
    if (page === 'sessions' && (route.page === 'session' || leaving?.page === 'session')) return
    // Already there: the library keeps its view.
    if (page === route.page && page !== 'library') return
    show(page === 'library' && route.page === 'library' ? { page, kind } : next)
  }

  // The export of the app, under « Editor » while another page shows. A
  // copy done stays said for a while; a failure until the editor is seen
  // (it tells why).
  let exportEvent = $state.raw<ExportEvent | null>(null)
  const EXPORT_DONE_SHOWN_MS = 8000
  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    const stop = onEditorExport((event) => {
      exportEvent = event
      clearTimeout(timer)
      if (event.phase === 'done') timer = setTimeout(() => (exportEvent = null), EXPORT_DONE_SHOWN_MS)
    })
    return () => {
      clearTimeout(timer)
      void stop.then((unlisten) => unlisten())
    }
  })
  $effect(() => {
    // The editor shows the export itself: what has ended is seen there.
    if (route.page === 'editor' && exportEvent && exportEvent.phase !== 'waiting' && exportEvent.phase !== 'running') {
      exportEvent = null
    }
  })
  let exporting = $derived(route.page === 'editor' ? null : exportNote(exportEvent))

  // The updates of the add-ons, the badge of Add-ons: as the store was
  // last read (at start, once a day, or by the page Store).
  let addonUpdates = $state(0)
  onMount(() => {
    addonsInstalled()
      .then((view) => (addonUpdates = view.updates))
      .catch(() => {})
    const stop = onAddonsChanged((view) => (addonUpdates = view.updates))
    return () => void stop.then((unlisten) => unlisten())
  })

  let nav = $derived(
    navEntries(
      { ...route, kind: route.page === 'library' ? kind : null },
      settingsSections,
      go,
      exporting,
      addonUpdates,
    ),
  )
  /// The library shows: its own page, or the tab Médias of a game.
  let libraryShown = $derived(
    route.page === 'library' || (route.page === 'game' && route.tab === 'media' && !!gameTile) || (route.page === 'session' && !!session),
  )
  let lockedGame = $derived(route.page === 'game' && gameTile ? gameTile.game : null)
  /// The media of the session shown, with the copies made of them.
  let lockedIds = $derived(
    route.page === 'session' && session ? new Set([...session.media.map((item) => item.id), ...session.copies]) : null,
  )
</script>

{#snippet gameHead(tile: GameTile, tab: GameTab)}
  <GamePage
    {tile}
    {tab}
    ontab={(next) => show({ page: 'game', kind: null, game: tile.game, tab: next })}
    onback={() => go({ page: 'games', kind: null })}
  />
{/snippet}

<!-- The head of the library on the tab Médias of a game. -->
{#snippet headerOfGame()}
  {#if gameTile}{@render gameHead(gameTile, 'media')}{/if}
{/snippet}

{#snippet headerOfSession()}
  {#if session}
    <SessionHead
      {session}
      onback={() => go({ page: 'sessions', kind: null })}
      onpoint={(id) => void library?.showItem(id)}
    />
  {/if}
{/snippet}

<AppFrame {nav}>
  {#snippet top()}
    {#if libraryShown && !lockedIds}
      <label class="search" data-part="search">
        <Icon name="search" size={14} />
        <input
          type="search"
          placeholder={t('app.search')}
          aria-label={t('app.search')}
          bind:value={search}
          onkeydown={(e) => e.key === 'Escape' && (search = '')}
        />
      </label>
    {/if}
  {/snippet}

  {#if navError}<p class="nav-error" role="alert" data-part="page-error">{navError}</p>{/if}
  <UpdateBar />
  <LibraryPage
    bind:this={library}
    active={libraryShown}
    bind:kind
    bind:game
    bind:search
    bind:editable
    {lockedGame}
    {lockedIds}
    ongame={(name) => void openGameProfile(name)}
    onedited={readShownLater}
    header={lockedGame ? headerOfGame : lockedIds ? headerOfSession : undefined}
  />
  {#if route.page === 'games'}
    <GamesPage
      onopen={openGame}
      onlibrary={(name) => {
        // The whole library of the game: « Tout », no search.
        game = name
        search = ''
        go({ page: 'library', kind: null })
      }}
    />
  {:else if route.page === 'game' && route.tab === 'profile' && gameTile}
    <div class="game-page" data-part="game-page">
      {@render gameHead(gameTile, 'profile')}
      <!-- By its profile, not its name: a rename keeps the editor. -->
      {#key gameTile.exe?.toLowerCase() ?? gameTile.game}
        <GameProfile tile={gameTile} bind:dirty={profileDirty} onchanged={() => void readGameTile()} />
      {/key}
    </div>
  {:else if route.page === 'sessions'}
    <SessionsPage onopen={(id) => void openSession(id)} />
  {:else if route.page === 'editor'}
    <EditorPage />
  {:else if route.page === 'settings'}
    {#await settingsGet().catch((e: unknown) => String(e)) then initial}
      <SettingsPage {theme} {style} {initial} bind:sections={settingsSections} bind:dirty={settingsDirty} />
    {/await}
  {:else if route.page === 'addons'}
    {#if route.addons === 'store'}
      <AddonsStore />
    {:else}
      <AddonsInstalled onstore={() => go({ page: 'addons', kind: null, addons: 'store' })} />
    {/if}
  {/if}
</AppFrame>

{#if welcome}
  <Onboarding initial={welcome} {theme} onclose={() => (welcome = null)} />
{/if}

{#if leaving}
  <LeaveSettings
    text={leavingText}
    onleave={() => {
      // Read before `leaving` is cleared.
      const next = leaving
      leaving = null
      settingsDirty = false
      profileDirty = false
      if (next) (leavingVia === 'go' ? go : show)(next)
    }}
    onclose={() => (leaving = null)}
  />
{/if}

<style>
  @layer windows11 {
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

    .game-page {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
    }

    .nav-error {
      margin: 12px 32px 0;
      color: var(--danger);
      font-size: 13px;
    }
  }
</style>
