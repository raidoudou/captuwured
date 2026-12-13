<script lang="ts">
  import { onMount, tick } from 'svelte'

  import AppFrame from '../lib/AppFrame.svelte'
  import Icon from '../lib/Icon.svelte'
  import StatusBanner from '../lib/StatusBanner.svelte'
  import {
    engineStatus,
    libraryDelete,
    libraryGames,
    libraryList,
    libraryOpen,
    libraryRename,
    libraryRescan,
    libraryReveal,
    onConfigChanged,
    onEngineStatus,
    onLibraryChanged,
    onMoveDone,
    onMoveProgress,
    openWindow,
    settingsGet,
    type Unlisten,
  } from '../lib/api'
  import {
    NO_FILTERS,
    applyChange,
    groupByGame,
    isFiltered,
    localDay,
    sortItems,
    toQuery,
    type FilterState,
    type SortKey,
  } from '../lib/filters'
  import { formatCount, hotkeyKeys, stem } from '../lib/format'
  import type { EngineStatus, GameCount, HotkeyConfig, LibraryChange, MediaItem, MoveProgress } from '../lib/types'
  import ConfirmDelete from './ConfirmDelete.svelte'
  import ContextMenu, { type MenuEntry } from './ContextMenu.svelte'
  import Filters from './Filters.svelte'
  import Grid from './Grid.svelte'
  import RenameDialog from './RenameDialog.svelte'

  /// Wait after the last key of the search before asking the core.
  const SEARCH_DELAY_MS = 200

  // The list, as `library_list` answers it (most recent first), and how it
  // is shown.
  let items = $state.raw<MediaItem[]>([])
  let games = $state.raw<GameCount[]>([])
  let filters = $state<FilterState>({ ...NO_FILTERS })
  let sort = $state<SortKey>('newest')
  let searchText = $state('')
  let query = $derived(toQuery(filters, localDay()))
  let groups = $derived(groupByGame(sortItems(items, sort)))
  let shown = $derived(groups.flatMap((group) => group.items))

  // States of the page.
  let loading = $state(true)
  /// The library cannot be read (index not opened…): French message.
  let failure = $state<string | null>(null)
  let rootMissing = $state(false)
  /// The library moves to another folder (rescan skipped meanwhile).
  let moving = $state<MoveProgress | 'started' | null>(null)
  /// What the last action could not do.
  let actionError = $state<string | null>(null)
  /// Media the recycle bin did not take, with the reason.
  let kept = $state<{ name: string; reason: string }[]>([])

  // Engine and settings.
  let status = $state<EngineStatus | null>(null)
  let hotkeys = $state<HotkeyConfig | null>(null)
  let libraryDir = $state('')

  // Selection, menu, dialogs.
  let selected = $state.raw<ReadonlySet<number>>(new Set())
  let anchor: number | null = null
  let menu = $state<{ x: number; y: number; entries: MenuEntry[] } | null>(null)
  let menuReturn: HTMLElement | null = null
  let renaming = $state<MediaItem | null>(null)
  let deleting = $state<number[] | null>(null)

  let selection = $derived(items.filter((item) => selected.has(item.id)))

  // Loading.

  let loadCount = 0
  let started = false

  /// Reads the list again for the current filters; the last call wins.
  async function load() {
    const token = ++loadCount
    loading = true
    try {
      const list = await libraryList(query)
      if (token !== loadCount) return
      items = list
      failure = null
      keepSelected(new Set(list.map((item) => item.id)))
    } catch (e) {
      if (token === loadCount) failure = String(e)
    } finally {
      if (token === loadCount) loading = false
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
  /// as `library-changed`.
  async function rescan() {
    try {
      const report = await libraryRescan()
      if (report.skipped) moving ??= 'started'
      else rootMissing = report.root_missing
    } catch (e) {
      failure = String(e)
    }
  }

  async function readSettings() {
    try {
      const view = await settingsGet()
      hotkeys = view.config?.hotkeys ?? null
      libraryDir = view.library_dir
    } catch {
      hotkeys = null
    }
  }

  function changed(change: LibraryChange) {
    if (change.reset) {
      moving = null
      void load().then(rescan)
    } else {
      items = applyChange(items, change, query)
      if (change.removed.length) keepSelected(new Set(items.map((item) => item.id)))
    }
    void loadGames()
  }

  // The filters ask the core again; the search after a pause.
  $effect(() => {
    JSON.stringify(query)
    if (started) void load()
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
    ]
    started = true
    void readSettings()
    engineStatus()
      .then((next) => (status = next))
      .catch(() => {})
    void loadGames()
    // The list first (shown at once), then the rescan, whose changes apply
    // to it.
    void load().then(rescan)
    return () => subscriptions.forEach((s) => s.then((unlisten) => unlisten()))
  })

  // Selection.

  function keepSelected(present: Set<number>) {
    if ([...selected].some((id) => !present.has(id))) selected = new Set([...selected].filter((id) => present.has(id)))
  }

  function pick(item: MediaItem, event: MouseEvent) {
    const next = new Set(event.ctrlKey ? selected : [])
    if (event.shiftKey && anchor !== null) {
      const from = shown.findIndex((i) => i.id === anchor)
      const to = shown.findIndex((i) => i.id === item.id)
      if (from >= 0 && to >= 0) {
        for (const i of shown.slice(Math.min(from, to), Math.max(from, to) + 1)) next.add(i.id)
        selected = next
        return
      }
    }
    if (event.ctrlKey && next.has(item.id)) next.delete(item.id)
    else next.add(item.id)
    selected = next
    anchor = item.id
  }

  function toggle(item: MediaItem) {
    const next = new Set(selected)
    if (!next.delete(item.id)) next.add(item.id)
    selected = next
    anchor = item.id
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
  const reveal = (item: MediaItem | null) => attempt(() => libraryReveal(item?.id ?? null))

  async function rename(item: MediaItem, name: string) {
    const renamed = await libraryRename(item.id, name)
    // No event for a rename: the answer is the change.
    items = applyChange(items, { added: [], updated: [renamed], removed: [], reset: false }, query)
  }

  function askDelete(ids: number[]) {
    if (ids.length) deleting = ids
  }

  async function remove(ids: number[]) {
    const names = new Map(items.map((item) => [item.id, stem(item.name)]))
    await attempt(async () => {
      const result = await libraryDelete(ids)
      // No event for a delete: only what went to the recycle bin leaves.
      const gone = new Set(result.deleted)
      items = items.filter((item) => !gone.has(item.id))
      selected = new Set([...selected].filter((id) => !gone.has(id)))
      kept = result.kept.map((k) => ({ name: names.get(k.id) ?? `#${k.id}`, reason: k.reason }))
      void loadGames()
    })
  }

  function showMenu(item: MediaItem, x: number, y: number) {
    if (!selected.has(item.id)) {
      selected = new Set([item.id])
      anchor = item.id
    }
    menuReturn = document.activeElement instanceof HTMLElement ? document.activeElement : null
    const one = selected.size === 1
    menu = {
      x,
      y,
      entries: [
        ...(one
          ? [
              { label: 'Ouvrir', icon: 'open', shortcut: 'Entrée', run: () => open(item) } as const,
              { label: 'Renommer', icon: 'rename', shortcut: 'F2', run: () => (renaming = item) } as const,
            ]
          : []),
        { label: 'Ouvrir le dossier', icon: 'folder', run: () => reveal(item) },
        null,
        { label: 'Mettre à la corbeille', icon: 'trash', shortcut: 'Suppr', danger: true, run: () => askDelete([...selected]) },
      ],
    }
  }

  async function closeMenu() {
    menu = null
    await tick()
    if (document.activeElement === document.body) menuReturn?.focus()
  }

  function clearFilters() {
    filters = { ...NO_FILTERS }
    searchText = ''
  }

  function keydown(event: KeyboardEvent) {
    if (menu || renaming || deleting) return
    const target = event.target as HTMLElement
    if (target.closest('input, select, textarea')) return
    if (event.key === 'F2' && selection.length === 1) {
      event.preventDefault()
      renaming = selection[0]
    } else if (event.key === 'Delete' && selection.length) {
      event.preventDefault()
      askDelete(selection.map((item) => item.id))
    } else if (event.key === 'Escape' && selected.size) {
      selected = new Set()
    }
  }

  const nav = [
    { label: 'Bibliothèque', icon: 'lib', active: true },
    { label: 'Réglages', icon: 'gear', bottom: true, onclick: () => void attempt(() => openWindow('settings')) },
  ] as const
</script>

<svelte:window onkeydown={keydown} />

<AppFrame nav={[...nav]}>
  {#snippet top()}
    <label class="search">
      <Icon name="search" size={14} />
      <input
        type="search"
        placeholder="Rechercher par nom"
        aria-label="Rechercher par nom"
        bind:value={searchText}
        onkeydown={(e) => e.key === 'Escape' && (searchText = '')}
      />
    </label>
  {/snippet}

  <div class="ph">
    <h1 class="display">Bibliothèque</h1>
    <button class="btn" onclick={() => reveal(null)}><Icon name="folder" size={14} />Ouvrir le dossier de la bibliothèque</button>
  </div>

  <StatusBanner {status} {hotkeys} />

  {#if rootMissing}
    <div class="notice danger" role="alert">
      <Icon name="warn" />
      <div>
        <b>Le dossier de la bibliothèque est introuvable.</b> Disque débranché, dossier renommé ou supprimé ? Rien n'a été
        retiré de la liste.
        <span class="detail">{libraryDir}</span>
      </div>
      <button class="btn" onclick={() => attempt(() => openWindow('settings'))}>Ouvrir les réglages</button>
    </div>
  {/if}
  {#if moving}
    <div class="notice" role="status">
      <Icon name="info" />
      <div>
        Déplacement des fichiers en cours — la liste sera mise à jour à la fin{#if moving !== 'started' && moving.total}
          &nbsp;({moving.done} / {moving.total}){/if}.
      </div>
    </div>
  {/if}
  {#if kept.length}
    <div class="notice danger" role="alert">
      <Icon name="warn" />
      <div>
        <b>Certains fichiers n'ont pas été supprimés.</b> Ils sont restés dans la bibliothèque.
        <ul>
          {#each kept as k, i (i)}<li><span class="name">{k.name}</span> : <span class="detail-inline">{k.reason}</span></li>{/each}
        </ul>
      </div>
      <button class="btn ghost close" aria-label="Fermer" onclick={() => (kept = [])}><Icon name="x" size={14} /></button>
    </div>
  {/if}
  {#if actionError}
    <div class="notice danger" role="alert">
      <Icon name="warn" />
      <div>{actionError}</div>
      <button class="btn ghost close" aria-label="Fermer" onclick={() => (actionError = null)}><Icon name="x" size={14} /></button>
    </div>
  {/if}

  {#if failure}
    <div class="state">
      <Icon name="warn" size={32} weight={1.2} />
      <h2 class="display">La bibliothèque n'est pas disponible</h2>
      <p>{failure}</p>
      <button class="btn" onclick={() => void load().then(rescan)}>Réessayer</button>
    </div>
  {:else}
    <Filters bind:filters bind:sort {games}>
      {#snippet end()}
        {#if selection.length}
          <span class="picked">{formatCount(selection.length, 'sélectionné', 'sélectionnés')}</span>
          <button
            class="btn icon"
            title="Renommer (F2)"
            aria-label="Renommer"
            disabled={selection.length !== 1}
            onclick={() => (renaming = selection[0])}><Icon name="rename" size={14} /></button
          >
          <button class="btn icon" title="Ouvrir le dossier" aria-label="Ouvrir le dossier" onclick={() => reveal(selection[0])}
            ><Icon name="folder" size={14} /></button
          >
          <button
            class="btn icon"
            title="Mettre à la corbeille (Suppr)"
            aria-label="Mettre à la corbeille"
            onclick={() => askDelete(selection.map((item) => item.id))}><Icon name="trash" size={14} /></button
          >
          <button class="btn ghost icon" title="Désélectionner (Échap)" aria-label="Désélectionner" onclick={() => (selected = new Set())}
            ><Icon name="x" size={14} /></button
          >
        {:else}
          {formatCount(items.length, 'élément', 'éléments')}
        {/if}
      {/snippet}
    </Filters>

    {#if items.length}
      <Grid
        {groups}
        {selected}
        onpick={pick}
        ontoggle={toggle}
        onopen={open}
        onmenu={showMenu}
        onclear={() => (selected = new Set())}
      />
    {:else if loading}
      <div class="state quiet" role="status">Chargement de la bibliothèque…</div>
    {:else if isFiltered(filters)}
      <div class="state">
        <Icon name="search" size={32} weight={1.2} />
        <h2 class="display">Aucun résultat</h2>
        <p>Aucun clip ni screenshot ne correspond à ces filtres.</p>
        <button class="btn" onclick={clearFilters}>Effacer les filtres</button>
      </div>
    {:else}
      <div class="state">
        <Icon name="clip" size={32} weight={1.2} />
        <h2 class="display">Aucun clip pour l'instant.</h2>
        <p>
          En jeu, {#each hotkeyKeys(hotkeys?.clip ?? 'Alt+F10') as key, i (i)}{#if i > 0}<span class="plus">+</span>{/if}<span
              class="kc">{key}</span
            >{/each} enregistre les dernières secondes.
        </p>
      </div>
    {/if}
  {/if}
</AppFrame>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} entries={menu.entries} onclose={closeMenu} />
{/if}
{#if renaming}
  {@const item = renaming}
  <RenameDialog {item} onrename={(name) => rename(item, name)} onclose={() => (renaming = null)} />
{/if}
{#if deleting}
  {@const ids = deleting}
  <ConfirmDelete count={ids.length} onconfirm={() => void remove(ids)} onclose={() => (deleting = null)} />
{/if}

<style>
  .search {
    height: 32px;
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

  .ph {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 22px 32px 0;
  }

  h1 {
    margin: 0;
    font-size: 28px;
    line-height: 36px;
    flex: 1;
  }

  .notice {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin: 8px 32px 0;
    padding: 10px 14px;
    background: var(--sub);
    border: 1px solid var(--line);
    border-radius: 5px;
    font-size: 13.5px;
  }

  .notice > :global(.ic) {
    margin-top: 2px;
    color: var(--mut);
  }

  .notice > div {
    flex: 1;
    min-width: 0;
  }

  .notice.danger {
    background: var(--danger-bg);
  }

  .notice.danger > :global(.ic) {
    color: var(--danger);
  }

  .notice b {
    font-weight: 600;
  }

  .notice ul {
    margin: 6px 0 0;
    padding-left: 18px;
  }

  .name {
    font-weight: 600;
  }

  .detail,
  .detail-inline {
    color: var(--mut);
    font-size: 12.5px;
  }

  .detail {
    display: block;
    margin-top: 2px;
    word-break: break-all;
  }

  .close {
    height: 24px;
    padding: 0 6px;
    color: var(--mut);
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
</style>
