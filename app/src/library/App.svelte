<script lang="ts">
  import { onMount, tick, untrack, type Snippet } from 'svelte'

  import { aboutToEdit } from '../editor/opening'
  import Icon from '../lib/Icon.svelte'
  import StatusBanner from '../lib/StatusBanner.svelte'
  import {
    editorOpen,
    engineStatus,
    libraryAssignGame,
    libraryCopyFiles,
    libraryDelete,
    libraryExportImage,
    libraryGames,
    libraryList,
    libraryOpen,
    libraryPendingSelect,
    libraryRename,
    libraryRescan,
    libraryReveal,
    libraryShow,
    libraryRevealPath,
    librarySetFavourite,
    libraryUndelete,
    onConfigChanged,
    onEngineStatus,
    onLibraryChanged,
    onLibrarySelect,
    onMoveDone,
    onMoveProgress,
    onShareBatchDone,
    onShareChanged,
    onSharesCleared,
    openPage,
    settingsGet,
    shareAcceptPublic,
    shareBatchAlbum,
    shareBatchCopyNext,
    shareCancel,
    shareCopyLink,
    shareDestinations,
    shareRetry,
    shareStart,
    shareStartMany,
    sharesClear,
    sharesList,
    type Unlisten,
  } from '../lib/api'
  import {
    NO_FILTERS,
    applyChange,
    groupByGame,
    inOneGroup,
    isFiltered,
    localDay,
    rootMissingAfter,
    sortItems,
    toQuery,
    type FilterState,
    type SortKey,
  } from '../lib/filters'
  import { hotkeyKeys, stem } from '../lib/format'
  import { formatNumber, t, tn } from '../lib/i18n.svelte'
  import { gameLabel } from '../games/tiles'
  import type {
    Config,
    EngineStatus,
    GameCount,
    HotkeyConfig,
    ImageFormat,
    LibraryChange,
    MediaItem,
    MediaKind,
    MoveProgress,
    ShareBatch,
    ShareItem,
    ShareStartResult,
  } from '../lib/types'
  import {
    actionsFor,
    copyShortcut,
    editShortcut,
    editTarget,
    favouriteAsk,
    favouriteShortcut,
    undoShortcut,
    type Action,
  } from './actions'
  import ConfirmDelete from './ConfirmDelete.svelte'
  import ConfirmPublic from './ConfirmPublic.svelte'
  import SharesPanel from './SharesPanel.svelte'
  import YoutubeDialog from './YoutubeDialog.svelte'
  import {
    YOUTUBE,
    badgeFor,
    batchNotice,
    clearShares,
    defaultDestination,
    destinationIcon,
    isOpen,
    menuFor,
    mergeShare,
    removeShares,
    requestShare,
    requestShareMany,
    setupNotice,
    shareShortcut,
  } from './share'
  import ContextMenu, { type MenuEntry } from './ContextMenu.svelte'
  import Filters from './Filters.svelte'
  import Grid from './Grid.svelte'
  import Notices, { type Notice } from '../lib/Notices.svelte'
  import RenameDialog from './RenameDialog.svelte'
  import AssignGameDialog from './AssignGameDialog.svelte'
  import { DEFAULT_VIEW, loadArrangement, loadView, saveArrangement, saveView, step, type View } from './view'
  import ViewMenu from './ViewMenu.svelte'
  import {
    MOVE_KEYS,
    NONE,
    extendTo,
    keepPresent,
    move,
    nextAfterRemoval,
    pick,
    selectAll,
    selectedIn,
    toggle,
    type MoveKey,
    type Selection,
  } from './selection'

  /// Wait after the last key of the search before asking the core.
  const SEARCH_DELAY_MS = 200
  /// How often the day of the date filters is checked (past midnight).
  const DAY_CHECK_MS = 60_000
  /// Shares the « Partages » panel lists.
  const SHARES_SHOWN = 50

  // The page of the library, always mounted (hidden while another page is
  // shown: its list, selection and scroll stay). `kind`: the Type filter,
  // which the entries « Clips » and « Screenshots » of the column set;
  // `game`: the Jeu filter, which a tile of the page Jeux sets; `search`:
  // the field of the bar of the window. `editable`: the clip selected
  // alone (the one « Éditer » would open), for the entry Éditeur.
  // On the page of a game (tab Médias), `header` is the head of that page,
  // in place of the title, and `lockedGame` the game: the list shows it
  // alone, its menu Jeu hidden; the Jeu filter of the library is kept for
  // when the library shows again.
  // On the page of a session, `header` is its head and `lockedIds` its
  // media: the list shows them alone, oldest first, without the filters nor
  // the search of the library, which are kept too.
  let {
    active,
    kind = $bindable(null),
    game = $bindable(null),
    search: searchText = $bindable(''),
    editable = $bindable(null),
    header,
    lockedGame = null,
    lockedIds = null,
    ongame,
    onedited,
  }: {
    active: boolean
    kind?: MediaKind | null
    game?: string | null
    search?: string
    editable?: number | null
    header?: Snippet
    lockedGame?: string | null
    lockedIds?: ReadonlySet<number> | null
    /// « Profil » beside the name of a game: the profile of that game.
    ongame?: (game: string) => void
    /// Media renamed, moved or deleted from here: no event tells it.
    onedited?: () => void
  } = $props()

  /// « Bibliothèque » in the column: the whole library again, without the
  /// filters Jeu, Type, Date and Favoris (the search and the sort stay).
  export function resetFilters() {
    filters.game = null
    filters.kind = null
    filters.date = 'all'
    filters.from = undefined
    filters.to = undefined
    filters.favourites = false
  }

  // The list, as `library_list` answers it (most recent first), and how it
  // is shown.
  let items = $state.raw<MediaItem[]>([])
  let games = $state.raw<GameCount[]>([])
  let filters = $state<FilterState>({ ...NO_FILTERS })
  const arrangement = loadArrangement()
  let sort = $state<SortKey>(arrangement.sort)
  /// The list cut by game; else every game in one list. Both kept for the
  /// next session.
  let grouped = $state(arrangement.grouped)
  /// Cards of a size, list or details; kept for the next session.
  let view = $state<View>(loadView())
  let today = $state(localDay())
  /// The filters as applied: the game of the page shown, if any.
  let applied = $derived<FilterState>(lockedIds ? NO_FILTERS : lockedGame ? { ...filters, game: lockedGame } : filters)
  let query = $derived(toQuery(applied, today))
  /// The media listed: those of the session shown, if any.
  let listed = $derived(lockedIds ? items.filter((item) => lockedIds.has(item.id)) : items)
  /// The order on the page of a session: oldest first each time one opens
  /// (the headers of the view Details change it).
  let lockedSort = $state<SortKey>('oldest')
  $effect(() => {
    if (!lockedIds) lockedSort = 'oldest'
  })
  let shownSort = $derived(lockedIds ? lockedSort : sort)
  /// One list of every game: not on the page of a game nor of a session.
  let flat = $derived(!grouped && !lockedGame && !lockedIds)
  let groups = $derived((flat ? inOneGroup : groupByGame)(sortItems(listed, shownSort)))
  /// Games folded by their header: out of the keyboard moves, the Shift
  /// ranges and the actions.
  let folded = $state.raw<ReadonlySet<string>>(new Set())
  /// The ids shown, by group, then in one list.
  let layout = $derived(groups.filter((g) => !folded.has(g.game)).map((g) => g.items.map((item) => item.id)))
  let order = $derived(layout.flat())
  let byId = $derived(new Map(items.map((item) => [item.id, item])))

  // States of the page.
  let loading = $state(true)
  /// The library cannot be read (index not opened…): French message.
  let failure = $state<string | null>(null)
  let rootMissing = $state(false)
  /// The library moves to another folder (rescan skipped meanwhile).
  let moving = $state<MoveProgress | 'started' | null>(null)
  /// What the last action (or the rescan) could not do.
  let actionError = $state<string | null>(null)
  /// Media the recycle bin did not take, with the reason.
  let kept = $state<{ name: string; reason: string }[]>([])

  // Engine and settings.
  let status = $state<EngineStatus | null>(null)
  let hotkeys = $state<HotkeyConfig | null>(null)
  let libraryDir = $state('')
  let config = $state.raw<Config | null>(null)

  // Shares: the last ones (most recent first), the panel, the « fichier
  // public » warning, and what a share or a copy put on the clipboard.
  let shares = $state.raw<ShareItem[]>([])
  let panelOpen = $state(false)
  let openShares = $derived(shares.filter((s) => isOpen(s.stage)).length)
  let confirming = $state<{
    name: string
    /// For several files, or the album: its own title, button and note.
    title?: string
    confirmLabel?: string
    note?: string
    answer: (yes: boolean) => void
  } | null>(null)
  /// The last batch of shares over (« Partager (n) »): its notice.
  let batch = $state<ShareBatch | null>(null)
  /// Computed when shown, so it follows a change of language.
  let shareInfo = $state<(() => string) | null>(null)
  /// The last copy « Exporter en… » wrote (not indexed: « Ouvrir le
  /// dossier » shows it).
  let exported = $state<string | null>(null)
  /// The last deletion « Undo » can take back, and whether its notice shows
  /// (Ctrl+Z works without it).
  let deleted = $state<{ undo: number; count: number; shown: boolean } | null>(null)

  // Selection, keyboard focus, menu, dialogs.
  let sel = $state.raw<Selection>(NONE)
  /// The card that has (or last had) the keyboard focus.
  let focused = $state<number | null>(null)
  let tabStop = $derived(focused !== null && order.includes(focused) ? focused : (order[0] ?? null))
  /// What the actions act on: the selected media shown.
  let selection = $derived(selectedIn(sel, order).flatMap((id) => byId.get(id) ?? []))
  let menu = $state<{ x: number; y: number; entries: MenuEntry[] } | null>(null)
  let renaming = $state<MediaItem | null>(null)
  let deleting = $state<number[] | null>(null)
  /// The media « Attribuer à un jeu » acts on.
  let assigning = $state<number[] | null>(null)
  /// The action whose « kept » notice shows: what it left in place.
  let keptBy = $state<'delete' | 'assign'>('delete')
  let grid = $state<ReturnType<typeof Grid>>()

  // Loading.

  let loadCount = 0
  let started = false
  /// Changes pushed while a list is being read: applied to it once read.
  let pending: LibraryChange[] | null = null

  /// The last list being read (`load`).
  let reading: Promise<void> = Promise.resolve()

  /// Reads the list again for the current filters; the last call wins.
  function load(): Promise<void> {
    reading = read()
    return reading
  }

  /// Once the filters changed are applied and the list read for them.
  async function settled() {
    await tick()
    while (loading) await reading
  }

  async function read() {
    const token = ++loadCount
    pending = []
    loading = true
    try {
      const list = await libraryList(query)
      if (token !== loadCount) return
      items = pending.reduce((acc, change) => applyChange(acc, change, query), list)
      failure = null
      pruneSelection()
    } catch (e) {
      if (token === loadCount) failure = String(e)
    } finally {
      if (token === loadCount) {
        loading = false
        pending = null
      }
    }
  }

  async function loadGames() {
    try {
      games = await libraryGames()
    } catch {
      // The list says it already (`failure`).
    }
  }

  /// Catches up what the index missed (a `ClipSaved` lost while the queue
  /// of the engine was full, files changed by hand). Its changes come back
  /// as `library-changed`. A failure does not hide a list already shown.
  async function rescan() {
    try {
      const report = await libraryRescan()
      if (report.skipped) moving ??= 'started'
      else rootMissing = report.root_missing
    } catch (e) {
      if (!failure) actionError = String(e)
    }
  }

  /// « Refresh »: reads the folder again now (files added, renamed or
  /// deleted by hand), then the list and the games.
  let refreshing = $state(false)
  async function refresh() {
    if (refreshing) return
    refreshing = true
    try {
      await rescan()
      await Promise.all([load(), loadGames()])
    } finally {
      refreshing = false
    }
  }

  async function readSettings() {
    try {
      const view = await settingsGet()
      hotkeys = view.config?.hotkeys ?? null
      config = view.config
      libraryDir = view.library_dir
    } catch {
      hotkeys = null
      config = null
    }
  }

  async function loadShares() {
    try {
      const list = await sharesList(SHARES_SHOWN)
      // Events received meanwhile are newer than the list.
      shares = shares.reduce((acc, item) => mergeShare(acc, item, SHARES_SHOWN), list)
    } catch {
      // The badges fall back on the media; the panel stays empty.
    }
  }

  /// A change of the index: on the list shown, and on the one being read.
  function absorb(change: LibraryChange) {
    items = applyChange(items, change, query)
    pending?.push(change)
    if (change.removed.length || change.updated.length) pruneSelection()
  }

  function changed(change: LibraryChange) {
    // The notice of a missing folder follows the rescan behind the change.
    rootMissing = rootMissingAfter(rootMissing, change)
    if (change.reset) {
      // The core has rescanned already: no second walk of the disk here.
      moving = null
      void load()
    } else {
      absorb(change)
    }
    void loadGames()
  }

  // The filters ask the core again; the search after a pause.
  $effect(() => {
    JSON.stringify(query)
    if (started) void load()
  })

  $effect(() => saveView({ mode: view.mode, size: view.size }))
  $effect(() => saveArrangement({ sort, grouped }))

  /// Ctrl + wheel, Ctrl + / Ctrl −: one step along the scale of the view
  /// (`0`: back to the default view). The card or row that had the focus
  /// keeps it (it is drawn anew).
  async function zoom(direction: 1 | -1 | 0) {
    view = direction === 0 ? { ...DEFAULT_VIEW } : step(view, direction)
    await restoreFocus()
  }

  // Another page shown (tray, « Éditer », a link): what floats over the
  // library (the « Partages » panel, a menu, a dialog) closes with it, a
  // public share asked is answered « no ».
  $effect(() => {
    if (active) return
    untrack(() => {
      panelOpen = false
      menu = null
      renaming = null
      assigning = null
      deleting = null
      confirming?.answer(false)
    })
  })

  $effect(() => {
    editable = editTarget(selection)
    // « Editor » of the column would open it: its scene knows the media.
    const item = editable === null ? undefined : byId.get(editable)
    if (item) aboutToEdit(item)
  })

  // The Jeu filter and the page Jeux, both ways.
  $effect(() => {
    const next = game
    untrack(() => {
      if (filters.game !== next) filters.game = next
    })
  })
  $effect(() => {
    const next = filters.game
    untrack(() => {
      if (game !== next) game = next
    })
  })

  // The Type filter and the column, both ways.
  $effect(() => {
    const next = kind
    untrack(() => {
      if (filters.kind !== next) filters.kind = next
    })
  })
  $effect(() => {
    const next = filters.kind
    untrack(() => {
      if (kind !== next) kind = next
    })
  })

  $effect(() => {
    const text = searchText
    const timer = setTimeout(() => (filters.search = text), SEARCH_DELAY_MS)
    return () => clearTimeout(timer)
  })

  onMount(() => {
    const subscriptions: Promise<Unlisten>[] = [
      onLibraryChanged(changed),
      onEngineStatus((next) => (status = next)),
      onConfigChanged(() => void readSettings()),
      onMoveProgress((progress) => (moving = progress)),
      onMoveDone(() => (moving = null)),
      onShareChanged((item) => (shares = mergeShare(shares, item, SHARES_SHOWN))),
      onShareBatchDone((view) => (batch = view)),
      onSharesCleared((ids) => (shares = removeShares(shares, ids))),
    ]
    // « Afficher dans la bibliothèque »: listened to before asking what was
    // sent before (a window created by it was not listening yet).
    const selecting = onLibrarySelect(({ id }) => void showMedia(id))
    subscriptions.push(selecting)
    void selecting
      .then(() => libraryPendingSelect())
      .then((id) => {
        if (id !== null) void showMedia(id)
      })
      .catch(() => {})
    started = true
    void readSettings()
    void loadShares()
    engineStatus()
      .then((next) => (status = next))
      .catch(() => {})
    void loadGames()
    // The list first (shown at once), then the rescan, whose changes apply
    // to it.
    void load().then(rescan)
    // "Aujourd'hui", "7 derniers jours"… move on at midnight.
    const checkDay = () => (today = localDay())
    const dayTimer = setInterval(checkDay, DAY_CHECK_MS)
    addEventListener('focus', checkDay)
    document.addEventListener('visibilitychange', checkDay)
    return () => {
      subscriptions.forEach((s) => s.then((unlisten) => unlisten()))
      clearInterval(dayTimer)
      removeEventListener('focus', checkDay)
      document.removeEventListener('visibilitychange', checkDay)
    }
  })

  // Selection and focus.

  function pruneSelection() {
    sel = keepPresent(sel, new Set(items.map((item) => item.id)))
  }

  function focusOn(id: number | null) {
    if (id === null) return
    focused = id
    void grid?.focusCard(id)
  }

  let showing = 0

  /// `library-select`: the media `id` alone selected, scrolled to and
  /// focused; the filters are cleared when they hide it, its game unfolded.
  /// The last call wins.
  async function showMedia(id: number) {
    const call = ++showing
    await settled()
    if (call !== showing) return
    // A search typed but not applied yet would hide it a moment later.
    const hidden = !byId.has(id) || searchText !== filters.search
    if (hidden && (isFiltered(filters) || searchText)) {
      clearFilters()
      await settled()
      if (call !== showing) return
    }
    const item = byId.get(id)
    if (item) await pickOut(item)
  }

  /// A point of the timeline of the session shown: its media alone selected,
  /// scrolled to and focused, its game unfolded.
  export async function showItem(id: number) {
    const item = byId.get(id)
    if (item) await pickOut(item)
  }

  /// `item`, listed, alone selected, scrolled to and focused.
  async function pickOut(item: MediaItem) {
    if (folded.has(item.game)) {
      const next = new Set(folded)
      next.delete(item.game)
      folded = next
      await tick()
    }
    sel = { ids: new Set([item.id]), anchor: item.id }
    menu = null
    // A dialog open keeps the focus; it gives it to this card when it closes.
    if (renaming || deleting || assigning) focused = item.id
    else focusOn(item.id)
  }

  /// After a dialog or the menu: back to the card, unless the focus went
  /// somewhere on purpose.
  async function restoreFocus() {
    await tick()
    const active = document.activeElement
    if (!active || active === document.body || active.closest('.scroll')) focusOn(tabStop)
  }

  function cardPicked(item: MediaItem, event: MouseEvent) {
    sel = pick(sel, order, item.id, { ctrl: event.ctrlKey, shift: event.shiftKey })
    focused = item.id
  }

  function cardToggled(item: MediaItem) {
    sel = toggle(sel, item.id)
    focused = item.id
  }

  /// Arrows, Home, End: the focus moves; alone it selects the card, with
  /// Shift it extends from the anchor, with Ctrl it only moves.
  function cardKey(item: MediaItem, event: KeyboardEvent) {
    if (!MOVE_KEYS.includes(event.key)) return
    event.preventDefault()
    const to = move(layout, item.id, event.key as MoveKey, grid?.columns() ?? 1)
    if (to === null) return
    if (event.shiftKey) sel = extendTo(sel, order, item.id, to)
    else if (!event.ctrlKey) sel = { ids: new Set([to]), anchor: to }
    focusOn(to)
  }

  function fold(game: string) {
    const next = new Set(folded)
    if (!next.delete(game)) next.add(game)
    folded = next
  }

  // Actions.

  async function attempt(action: () => Promise<unknown>) {
    actionError = null
    try {
      await action()
    } catch (e) {
      actionError = String(e)
    }
  }

  const open = (item: MediaItem) => attempt(() => libraryOpen(item.id))
  const edit = (id: number) => {
    const item = byId.get(id)
    if (item) aboutToEdit(item)
    return attempt(() => editorOpen(id))
  }
  const reveal = (item: MediaItem | null) => attempt(() => libraryReveal(item?.id ?? null))

  /// « Exporter en… » : a copy of the screenshot `id` beside it; the copy is
  /// not a media, a notice names it and opens its folder.
  async function exportImage(id: number, format: ImageFormat) {
    exported = null
    await attempt(async () => {
      exported = await libraryExportImage(id, format)
    })
  }

  async function rename(item: MediaItem, name: string) {
    const renamed = await libraryRename(item.id, name)
    // No event for a rename: the answer is the change.
    absorb({ added: [], updated: [renamed], removed: [], reset: false, root_missing: null })
    onedited?.()
  }

  function askDelete(ids: number[]) {
    if (ids.length) deleting = ids
  }

  async function remove(ids: number[]) {
    const names = new Map(items.map((item) => [item.id, stem(item.name)]))
    const shown = order
    await attempt(async () => {
      const result = await libraryDelete(ids)
      // No event for a delete: only what went to the recycle bin leaves.
      const gone = new Set(result.deleted)
      const next = nextAfterRemoval(shown, gone, focused)
      const lostFocus = focused !== null && gone.has(focused)
      absorb({ added: [], updated: [], removed: result.deleted, reset: false, root_missing: null })
      onedited?.()
      keptBy = 'delete'
      kept = result.kept.map((k) => ({ name: names.get(k.id) ?? `#${k.id}`, reason: k.reason }))
      if (result.undo !== null) deleted = { undo: result.undo, count: result.deleted.length, shown: true }
      if (lostFocus) {
        focused = next
        await restoreFocus()
      }
      void loadGames()
    })
  }

  /// « Undo » (the notice, Ctrl+Z): the media of the last deletion back
  /// where they were, selected. They come through `library-changed`.
  let undoing = false
  async function undelete() {
    if (!deleted || undoing) return
    undoing = true
    try {
      await attempt(async () => {
        const back = await libraryUndelete(deleted!.undo)
        deleted = null
        await tick()
        const ids = back.map((item) => item.id).filter((id) => byId.has(id))
        sel = { ids: new Set(ids), anchor: ids[0] ?? null }
        if (ids.length) focusOn(ids[0])
      })
    } finally {
      undoing = false
    }
    onedited?.()
    void loadShares()
  }

  /// Ctrl+C: the files, to paste in a folder or a conversation.
  async function copyFiles(ids: number[]) {
    shareInfo = null
    await attempt(async () => {
      const count = await libraryCopyFiles(ids)
      shareInfo = () => tn('library.notice.copied_files', count)
    })
  }

  /// The star, `F` or the menu: in the favourites or out of them. Among the
  /// favourites alone, those taken out leave the list, as deleted ones do.
  async function favourite({ ids, on }: { ids: number[]; on: boolean }) {
    const shown = order
    await attempt(async () => {
      const updated = await librarySetFavourite(ids, on)
      const next = nextAfterRemoval(shown, new Set(ids), focused)
      absorb({ added: [], updated, removed: [], reset: false, root_missing: null })
      onedited?.()
      if (focused !== null && !byId.has(focused)) {
        focused = next
        await restoreFocus()
      }
    })
  }

  /// « Attribuer à un jeu » : the media moved are shown in their game (its
  /// group unfolded), the selection and the focus stay on them. Rejects with
  /// the message of the core (the dialog shows it).
  async function assign(ids: number[], game: string) {
    const names = new Map(items.map((item) => [item.id, stem(item.name)]))
    const result = await libraryAssignGame(ids, game)
    absorb({ added: [], updated: result.moved, removed: [], reset: false, root_missing: null })
    onedited?.()
    const target = result.moved[0]?.game
    if (target && folded.has(target)) {
      const next = new Set(folded)
      next.delete(target)
      folded = next
    }
    keptBy = 'assign'
    kept = result.kept.map((k) => ({ name: names.get(k.id) ?? `#${k.id}`, reason: k.reason }))
    void loadGames()
  }

  // Sharing.

  /// The « fichier public » dialog: answered once (`true`: share). `extra`:
  /// its own title, button and note (several files, the album).
  function confirmPublic(
    name: string,
    extra: { title?: string; confirmLabel?: string; note?: string } = {},
  ): Promise<boolean> {
    return new Promise((resolve) => {
      confirming = {
        name,
        ...extra,
        answer: (yes) => {
          if (!confirming) return
          confirming = null
          resolve(yes)
        },
      }
    })
  }

  /// « Partager » `id` to `destination` (`null`: that of its profile),
  /// `publicVideo` for Fireshare (`null`: as its profile says). The core
  /// says when a ShareX host must be accepted first, and when the
  /// destination is to be configured (the share settings open).
  async function startShare(id: number, destination: string | null, publicVideo: boolean | null = null) {
    shareInfo = null
    await attempt(async () => {
      const result = await requestShare(
        id,
        destination,
        {
          start: shareStart,
          acceptPublic: shareAcceptPublic,
          confirmPublic,
        },
        publicVideo,
      )
      if (result) await shareStarted(result)
    })
  }

  /// What the page says of a share just asked.
  async function shareStarted(result: ShareStartResult) {
    if (result.kind === 'already_done') {
      // Nothing sent again: the link (Discord: the copy) is on the clipboard.
      const url = result.url
      shareInfo = () => (url ? t('library.notice.link_copied', { url }) : t('library.notice.copied_again'))
    } else if (result.kind === 'in_progress') {
      panelOpen = true
    } else if (result.kind === 'needs_setup') {
      const name = result.name
      shareInfo = () => setupNotice(name)
      await goToSettings()
    }
  }

  /// The clip whose YouTube dialog is open.
  let toYoutube = $state.raw<MediaItem | null>(null)

  /// « YouTube… » for the clip `id`: its dialog; sent already (`done`) or
  /// on its way, its link or the panel, as for the other destinations.
  function askYoutube(id: number, done: boolean) {
    const open = shares.some((s) => s.media_id === id && s.destination === YOUTUBE && isOpen(s.stage))
    if (done || open) return void startShare(id, YOUTUBE)
    shareInfo = null
    toYoutube = byId.get(id) ?? null
  }

  /// « Partager (n) »: the media `ids` together, to `destination` (`null`:
  /// that of the profile of each). Their end comes as `onShareBatchDone`.
  async function startShareMany(ids: number[], destination: string | null, publicVideo: boolean | null = null) {
    if (ids.length === 1) return startShare(ids[0], destination, publicVideo)
    shareInfo = null
    batch = null
    await attempt(async () => {
      const result = await requestShareMany(
        ids,
        destination,
        {
          start: shareStartMany,
          acceptPublic: shareAcceptPublic,
          confirmPublic: (name) =>
            confirmPublic(name, { title: tn('library.public.title_many', ids.length, { name }) }),
        },
        publicVideo,
      )
      if (result?.kind === 'queued') {
        panelOpen = true
      } else if (result?.kind === 'needs_setup') {
        const name = result.name
        shareInfo = () => setupNotice(name)
        await goToSettings()
      }
    })
  }

  /// The button of the notice of the last batch: its next Discord files,
  /// or its catbox.moe album (asked first: it can never be deleted).
  async function batchAction(view: ShareBatch, action: 'next' | 'album') {
    await attempt(async () => {
      if (action === 'next') {
        batch = await shareBatchCopyNext(view.batch)
        return
      }
      const yes = await confirmPublic('catbox.moe', {
        title: t('library.album.title', { count: formatNumber(view.links.length) }),
        confirmLabel: t('library.album.confirm'),
        note: t('library.album.note'),
      })
      if (!yes) return
      const url = await shareBatchAlbum(view.batch)
      batch = { ...view, album_url: url }
    })
  }

  async function copyLink(id: number) {
    shareInfo = null
    await attempt(async () => {
      const url = await shareCopyLink(id)
      shareInfo = () => t('library.notice.link_copied', { url })
    })
  }

  /// « Partager » with the destination of its profile.
  const shareDefault = (item: MediaItem) => void startShare(item.id, null)

  const hasLink = (item: MediaItem) =>
    Boolean(item.share_url) || shares.some((s) => s.media_id === item.id && s.stage === 'done' && s.url)

  /// The entries of « Partager vers… » once the destinations are read, for
  /// the media `ids` (one: checked where it is shared already).
  async function fillShareMenu(ids: number[], entry: NonNullable<MenuEntry>) {
    try {
      const list = await shareDestinations(ids.length === 1 ? ids[0] : null)
      const only = ids.length === 1 ? (byId.get(ids[0])?.kind ?? null) : null
      entry.submenu = [
        ...menuFor(list, defaultDestination(config), config?.profile.fireshare_public ?? false, only).map(
          (d): MenuEntry => ({
            label: d.label,
            icon: destinationIcon(d.id),
            hint: d.hint ?? undefined,
            checked: d.done,
            run: () => (d.id === YOUTUBE ? askYoutube(ids[0], d.done) : void startShareMany(ids, d.id, d.public)),
          }),
        ),
        null,
        { label: t('library.menu.add_uploader'), icon: 'plus', dim: true, run: () => void goToSettings() },
      ]
    } catch (e) {
      entry.submenu = [{ label: String(e), icon: 'warn', dim: true }]
    }
  }

  function showMenu(item: MediaItem, x: number, y: number) {
    if (!sel.ids.has(item.id)) sel = { ids: new Set([item.id]), anchor: item.id }
    focused = item.id
    const targets = selectedIn(sel, order)
    const media = targets.flatMap((id) => byId.get(id) ?? [])
    const asked = favouriteAsk(media)
    const shareTo: MenuEntry = { label: t('library.action.share_to'), icon: 'share', submenu: null }
    const entry: Record<Action, MenuEntry[]> = {
      open: [{ label: t('library.action.open'), icon: 'open', shortcut: t('common.key.enter'), run: () => open(item) }],
      edit: [{ label: t('library.action.edit'), icon: 'scissors', shortcut: 'E', run: () => edit(item.id) }],
      favourite: [
        {
          label: asked.on ? t('library.action.favourite') : t('library.action.unfavourite'),
          icon: 'star',
          shortcut: 'F',
          run: () => void favourite(asked),
        },
      ],
      share:
        targets.length > 1
          ? [
              null,
              {
                label: tn('library.action.share_many', targets.length),
                icon: 'share',
                shortcut: 'P',
                run: () => void startShareMany(targets, null),
              },
              shareTo,
              null,
            ]
          : [
              null,
              { label: t('library.action.share'), icon: 'share', shortcut: 'P', run: () => shareDefault(item) },
              shareTo,
              ...(hasLink(item) ? [{ label: t('library.action.copy_link'), icon: 'link', run: () => void copyLink(item.id) } as const] : []),
              null,
            ],
      copy: [{ label: tn('library.action.copy', targets.length), icon: 'copy', shortcut: 'Ctrl+C', run: () => void copyFiles(targets) }],
      rename: [{ label: t('library.action.rename'), icon: 'rename', shortcut: 'F2', run: () => (renaming = item) }],
      assign: [{ label: t('library.action.assign'), icon: 'game', run: () => (assigning = targets) }],
      reveal: [{ label: t('library.action.reveal'), icon: 'folder', run: () => reveal(item) }],
      export: [
        {
          label: t('library.action.export'),
          icon: 'image',
          submenu: [
            { label: 'JPEG', icon: 'image', hint: '.jpg', run: () => void exportImage(item.id, 'jpeg') },
            { label: 'WebP', icon: 'image', hint: '.webp', run: () => void exportImage(item.id, 'webp') },
          ],
        },
      ],
      delete: [
        null,
        { label: t('library.action.delete'), icon: 'trash', shortcut: t('common.key.delete'), danger: true, run: () => askDelete(targets) },
      ],
    }
    const actions = actionsFor(media)
    menu = { x, y, entries: actions.flatMap((action) => entry[action]) }
    // Through the state of the menu, so that the submenu shows once read.
    const proxied = menu.entries.find((e) => e?.submenu === null)
    if (proxied) void fillShareMenu(targets, proxied)
  }

  async function closeMenu() {
    menu = null
    await tick()
    // An entry that opens a dialog: the dialog takes the focus, then gives
    // it back to the card when it closes.
    if (!renaming && !deleting && !confirming && !assigning && !toYoutube) await restoreFocus()
  }

  function clearFilters() {
    // On the page of a game, the Jeu filter of the library is not shown:
    // it stays for when the library shows again.
    filters = { ...NO_FILTERS, game: lockedGame ? filters.game : null }
    searchText = ''
  }

  function keydown(event: KeyboardEvent) {
    if (!active) return
    if (menu || renaming || deleting || confirming || assigning) return
    // A dialog of the head (the picture of a session) has its own keys.
    if (document.querySelector('dialog[open]')) return
    const target = event.target as HTMLElement
    // Ctrl + / Ctrl − / Ctrl 0: the size of the view, from anywhere. The 0
    // by its place (« à » on an AZERTY keyboard), + and − by their sign.
    const reset = event.code === 'Digit0' || event.code === 'Numpad0'
    if (event.ctrlKey && !event.altKey && (reset || ['+', '=', '-'].includes(event.key))) {
      event.preventDefault()
      void zoom(reset ? 0 : event.key === '-' ? -1 : 1)
      return
    }
    // The panel has its own keys (Escape closes it).
    if (target.closest('input, select, textarea, .shares-panel')) return
    const toEdit = editShortcut(event, selection)
    const toShare = shareShortcut(event, selection)
    const toStar = favouriteShortcut(event, selection)
    const toCopy = copyShortcut(event, selection, getSelection()?.toString())
    if (toCopy) {
      event.preventDefault()
      void copyFiles(toCopy)
    } else if (undoShortcut(event) && deleted) {
      event.preventDefault()
      void undelete()
    } else if (toEdit !== null) {
      event.preventDefault()
      focused = toEdit
      void edit(toEdit)
    } else if (toShare !== null) {
      event.preventDefault()
      if (toShare.length === 1) focused = toShare[0]
      void startShareMany(toShare, null)
    } else if (toStar) {
      event.preventDefault()
      void favourite(toStar)
    } else if (event.key === 'Escape' && panelOpen) {
      panelOpen = false
    } else if (event.key === 'F2' && selection.length === 1) {
      event.preventDefault()
      focused = selection[0].id
      renaming = selection[0]
    } else if (event.key === 'Delete' && selection.length) {
      event.preventDefault()
      askDelete(selection.map((item) => item.id))
    } else if (event.key === 'Escape' && sel.ids.size) {
      sel = NONE
    } else if ((event.key === 'a' || event.key === 'A') && event.ctrlKey && order.length) {
      event.preventDefault()
      sel = selectAll(order)
    }
  }

  const goToSettings = () => attempt(() => openPage('settings'))

  let notices = $derived.by(() => {
    const list: Notice[] = []
    if (rootMissing)
      list.push({
        key: 'root',
        tone: 'danger',
        title: t('library.notice.root_missing.title'),
        text: t('library.notice.root_missing.text'),
        detail: libraryDir,
        action: { label: t('library.notice.open_settings'), run: goToSettings },
      })
    if (moving) {
      list.push({
        key: 'moving',
        tone: 'info',
        text:
          moving !== 'started' && moving.total
            ? t('library.notice.moving_progress', { done: formatNumber(moving.done), total: formatNumber(moving.total) })
            : t('library.notice.moving'),
      })
    }
    if (kept.length)
      list.push({
        key: 'kept',
        tone: 'danger',
        title: keptBy === 'delete' ? t('library.notice.kept_delete.title') : t('library.notice.kept_assign.title'),
        text: keptBy === 'delete' ? t('library.notice.kept_delete.text') : t('library.notice.kept_assign.text'),
        lines: kept,
        dismiss: () => (kept = []),
      })
    if (deleted?.shown)
      list.push({
        key: 'deleted',
        tone: 'info',
        text: tn('library.notice.deleted', deleted.count),
        action: { label: t('library.action.undo'), run: () => void undelete() },
        dismiss: () => deleted && (deleted.shown = false),
      })
    if (shareInfo) list.push({ key: 'share', tone: 'info', text: shareInfo(), dismiss: () => (shareInfo = null) })
    if (batch) {
      const view = batch
      const notice = batchNotice(view)
      list.push({
        key: 'batch',
        tone: view.done ? 'info' : 'danger',
        text: notice.text,
        action:
          notice.action && notice.label
            ? { label: notice.label, run: () => void batchAction(view, notice.action!) }
            : undefined,
        dismiss: () => (batch = null),
      })
    }
    if (exported) {
      const path = exported
      list.push({
        key: 'exported',
        tone: 'info',
        text: t('library.notice.exported', { name: path.slice(path.lastIndexOf('\\') + 1) }),
        action: { label: t('library.action.reveal'), run: () => void attempt(() => libraryRevealPath(path)) },
        dismiss: () => (exported = null),
      })
    }
    if (actionError) list.push({ key: 'error', tone: 'danger', text: actionError, dismiss: () => (actionError = null) })
    return list
  })

</script>

<svelte:window onkeydown={keydown} />

<div class="page" class:off={!active} data-part="library">
  {#if header}
    {@render header()}
  {:else}
  <div class="ph" data-part="library-header">
    <h1 class="display" data-part="library-title">{t('library.title')}</h1>
    <button
      class="btn"
      data-part="library-shares-button"
      class:on={panelOpen}
      aria-expanded={panelOpen}
      aria-label={openShares ? t('library.shares.button_open', { count: formatNumber(openShares) }) : t('library.shares.button')}
      onclick={() => (panelOpen = !panelOpen)}
      ><Icon name="share" size={14} />{t('library.shares.button')}{#if openShares}<span class="count" data-part="library-shares-count" aria-hidden="true">{openShares}</span>{/if}</button
    >
    <button class="btn" data-part="library-refresh" disabled={refreshing} aria-busy={refreshing} onclick={() => void refresh()}
      ><Icon name="retry" size={14} />{t('library.refresh')}</button
    >
    <button class="btn" data-part="library-open-folder" onclick={() => reveal(null)}><Icon name="folder" size={14} />{t('library.open_folder')}</button>
  </div>
  {/if}

  <StatusBanner {status} {hotkeys} />
  <Notices {notices} />

  {#if failure}
    <div class="state" data-part="library-state">
      <Icon name="warn" size={32} weight={1.2} />
      <h2 class="display" data-part="library-state-title">{t('library.unavailable')}</h2>
      <p data-part="library-state-text">{failure}</p>
      <button class="btn" onclick={() => void load().then(rescan)}>{t('common.retry')}</button>
    </div>
  {:else}
    <Filters bind:filters bind:sort {games} hideGame={!!lockedGame} hideLists={!!lockedIds} selection={selection.length ? selectionActions : undefined}>
      {#snippet end()}
        {#if !selection.length}{tn('library.item_count', listed.length)}{/if}
        <ViewMenu bind:view bind:grouped canGroup={!lockedGame && !lockedIds} />
      {/snippet}
    </Filters>

    <!-- In place of the lists while media are selected: the bar keeps its
         height, the grid does not move. -->
    {#snippet selectionActions()}
          {@const toEdit = editTarget(selection)}
          {@const toStar = favouriteAsk(selection)}
          {@const starLabel = toStar.on ? t('library.action.favourite') : t('library.action.unfavourite')}
          <span class="picked" data-part="library-selection-count">{tn('library.selected', selection.length)}</span>
          <button
            class="btn icon"
            data-part="library-selection-action"
            title={t('common.with_shortcut', { label: t('library.action.edit'), shortcut: 'E' })}
            aria-label={t('library.action.edit')}
            disabled={toEdit === null}
            onclick={() => toEdit !== null && void edit(toEdit)}><Icon name="scissors" size={14} /></button
          >
          <button
            class="btn icon"
            data-part="library-selection-action"
            title={t('common.with_shortcut', { label: starLabel, shortcut: 'F' })}
            aria-label={starLabel}
            onclick={() => void favourite(toStar)}><Icon name="star" size={14} /></button
          >
          <button
            class="btn icon"
            data-part="library-selection-action"
            title={t('common.with_shortcut', { label: t('library.action.rename'), shortcut: 'F2' })}
            aria-label={t('library.action.rename')}
            disabled={selection.length !== 1}
            onclick={() => {
              focused = selection[0].id
              renaming = selection[0]
            }}><Icon name="rename" size={14} /></button
          >
          <button
            class="btn icon"
            data-part="library-selection-action"
            title={t('library.assign.title')}
            aria-label={t('library.assign.title')}
            onclick={() => {
              focused = selection[0].id
              assigning = selection.map((item) => item.id)
            }}><Icon name="game" size={14} /></button
          >
          <button class="btn icon" data-part="library-selection-action" title={t('library.action.reveal')} aria-label={t('library.action.reveal')} onclick={() => reveal(selection[0])}
            ><Icon name="folder" size={14} /></button
          >
          <button
            class="btn icon"
            data-part="library-selection-action"
            title={t('common.with_shortcut', { label: t('library.action.delete'), shortcut: t('common.key.delete') })}
            aria-label={t('library.action.delete')}
            onclick={() => askDelete(selection.map((item) => item.id))}><Icon name="trash" size={14} /></button
          >
          <button
            class="btn ghost icon"
            data-part="library-selection-action"
            title={t('common.with_shortcut', { label: t('library.action.deselect'), shortcut: t('common.key.escape') })}
            aria-label={t('library.action.deselect')}
            onclick={() => (sel = NONE)}><Icon name="x" size={14} /></button
          >
    {/snippet}

    {#if listed.length}
      <Grid
        bind:this={grid}
        {view}
        sort={shownSort}
        onsort={(next) => {
          if (lockedIds) lockedSort = next
          else sort = next
        }}
        onzoom={(direction) => void zoom(direction)}
        {groups}
        {flat}
        badge={(item) => badgeFor(item, shares)}
        {folded}
        selected={sel.ids}
        {tabStop}
        onfold={fold}
        onpick={cardPicked}
        ontoggle={cardToggled}
        onfavourite={(item) => void favourite(favouriteAsk([item]))}
        onopen={open}
        onmenu={showMenu}
        onkey={cardKey}
        onclear={() => (sel = NONE)}
        onprofile={lockedGame ? undefined : ongame}
      />
    {:else if loading || lockedIds}
      <div class="state quiet" data-part="library-state" role="status">{t('library.loading')}</div>
    {:else if isFiltered({ ...filters, game: null })}
      <div class="state" data-part="library-state">
        <Icon name="search" size={32} weight={1.2} />
        <h2 class="display" data-part="library-state-title">{t('library.no_result.title')}</h2>
        <p data-part="library-state-text">{t('library.no_result.text')}</p>
        <button class="btn" onclick={clearFilters}>{t('library.clear_filters')}</button>
      </div>
    {:else if lockedGame}
      <div class="state" data-part="library-state">
        <Icon name="clip" size={32} weight={1.2} />
        <h2 class="display" data-part="library-state-title">{t('library.no_media.title')}</h2>
        <p data-part="library-state-text">{t('library.no_media.text', { game: gameLabel(lockedGame) })}</p>
      </div>
    {:else if filters.game !== null}
      <div class="state" data-part="library-state">
        <Icon name="search" size={32} weight={1.2} />
        <h2 class="display" data-part="library-state-title">{t('library.no_result.title')}</h2>
        <p data-part="library-state-text">{t('library.no_result.text')}</p>
        <button class="btn" onclick={clearFilters}>{t('library.clear_filters')}</button>
      </div>
    {:else}
      {@const [before, after] = t('library.empty.text').split('{keys}')}
      <div class="state" data-part="library-state">
        <Icon name="clip" size={32} weight={1.2} />
        <h2 class="display" data-part="library-state-title">{t('library.empty.title')}</h2>
        <p data-part="library-state-text">
          {before}{#each hotkeyKeys(hotkeys?.clip ?? 'Alt+F10') as key, i (i)}{#if i > 0}<span class="plus">+</span>{/if}<span
              class="kc">{key}</span
            >{/each}{after}
        </p>
      </div>
    {/if}
  {/if}
</div>

{#if panelOpen}
  <SharesPanel
    {shares}
    media={byId}
    oncancel={(s) => void attempt(() => shareCancel(s.id))}
    onretry={(s) => void attempt(() => shareRetry(s.id))}
    oncopy={(s) => void (s.destination === 'discord' ? startShare(s.media_id, 'discord') : copyLink(s.media_id))}
    onclear={(which) =>
      clearShares(
        () => sharesClear(which),
        (ids) => (shares = removeShares(shares, ids)),
        loadShares,
      )}
    onshow={(s) => {
      panelOpen = false
      // Through the core: it shows the whole library first (the page of a
      // game or of a session lists its own media only), and says when the
      // media is gone.
      void attempt(() => libraryShow(s.media_id))
    }}
    onclose={() => {
      panelOpen = false
      void restoreFocus()
    }}
  />
{/if}
{#if confirming}
  {@const { name, title, confirmLabel, note, answer } = confirming}
  <ConfirmPublic
    {name}
    {title}
    {confirmLabel}
    {note}
    onconfirm={() => answer(true)}
    onclose={() => {
      answer(false)
      void restoreFocus()
    }}
  />
{/if}
{#if menu}
  <ContextMenu x={menu.x} y={menu.y} entries={menu.entries} onclose={closeMenu} />
{/if}
{#if toYoutube}
  <YoutubeDialog
    item={toYoutube}
    onsent={(result) => void shareStarted(result)}
    onclose={() => {
      toYoutube = null
      void restoreFocus()
    }}
  />
{/if}
{#if renaming}
  {@const item = renaming}
  <RenameDialog
    {item}
    onrename={(name) => rename(item, name)}
    onclose={() => {
      renaming = null
      void restoreFocus()
    }}
  />
{/if}
{#if assigning}
  {@const ids = assigning}
  <AssignGameDialog
    count={ids.length}
    {games}
    onassign={(game) => assign(ids, game)}
    onclose={() => {
      assigning = null
      void restoreFocus()
    }}
  />
{/if}
{#if deleting}
  {@const ids = deleting}
  <ConfirmDelete
    count={ids.length}
    onconfirm={() => void remove(ids)}
    onclose={() => {
      deleting = null
      void restoreFocus()
    }}
  />
{/if}

<style>
  @layer windows11 {
    .page {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
    }

    .off {
      display: none;
    }

    .ph {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px 16px;
      padding: 22px 32px 0;
    }

    h1 {
      margin: 0;
      font-size: 28px;
      line-height: 36px;
      flex: 1;
    }

    .btn.on {
      background: var(--sub);
    }

    .count {
      min-width: 18px;
      height: 18px;
      padding: 0 5px;
      border-radius: 9px;
      display: inline-grid;
      place-items: center;
      background: var(--acc);
      color: var(--on-acc);
      font-size: 11px;
      font-weight: 700;
    }

    .icon {
      width: 32px;
      padding: 0;
      justify-content: center;
    }

    .picked {
      color: var(--tx);
      margin-right: 4px;
    }

    .state {
      flex: 1;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 8px;
      padding: 32px;
      text-align: center;
      color: var(--mut);
    }

    .state h2 {
      margin: 6px 0 0;
      font-size: 20px;
      line-height: 28px;
      color: var(--tx);
    }

    .state p {
      margin: 0 0 8px;
      max-width: 60ch;
    }

    .state.quiet {
      font-size: 13.5px;
    }

    .plus {
      opacity: .5;
      margin: 0 1px;
    }
  }
</style>
