<script lang="ts">
  import { onMount, tick } from 'svelte'

  import ContextMenu, { type MenuEntry } from '../library/ContextMenu.svelte'
  import {
    coverUrl,
    libraryClearCover,
    libraryGameTiles,
    librarySetCover,
    onConfigChanged,
    onEngineStatus,
    onLibraryChanged,
    pickExe,
    pickImage,
    profileAdd,
    thumbUrl,
    type Unlisten,
  } from '../lib/api'
  import { formatBytes } from '../lib/format'
  import { t, tn } from '../lib/i18n.svelte'
  import Icon from '../lib/Icon.svelte'
  import Notices, { type Notice } from '../lib/Notices.svelte'
  import type { GameTile } from '../lib/types'
  import type { GameTab } from '../main/nav'
  import { isExcluded, readExclusions, saveExclusion } from './exclusion'
  import GameIcon from './GameIcon.svelte'
  import { filterTiles, gameLabel, isDesktop, tileImage } from './tiles'

  // The page Jeux: a tile per game (its cover, else the thumbnail of its
  // latest clip), like the game shelves of the media servers; a game with
  // a profile and no media has its tile too. A tile opens the page of its
  // game; its menu changes its image, opens its profile or the library on
  // it, or takes its executable out of the detection (Settings ›
  // Detection). « Ajouter un jeu… » makes the profile of an executable
  // picked.
  let {
    onopen,
    onlibrary,
  }: {
    /// The page of the game of `tile`, on `tab`.
    onopen: (tile: GameTile, tab: GameTab) => void
    /// The library, filtered on `game`.
    onlibrary: (game: string) => void
  } = $props()

  /// Wait after the last change of the library before reading the tiles.
  const RELOAD_DELAY_MS = 500

  let tiles = $state.raw<GameTile[]>([])
  let loading = $state(true)
  let failure = $state<string | null>(null)
  /// What the last action could not do; computed when shown (language).
  let actionError = $state<(() => string) | null>(null)
  let search = $state('')
  let shown = $derived(filterTiles(tiles, search))
  let menu = $state<{ x: number; y: number; entries: MenuEntry[]; tile: HTMLElement } | null>(null)
  /// Images that did not load (a cover or a thumbnail gone): the icon.
  let broken = $state.raw<ReadonlySet<string>>(new Set())
  /// `[detection] exclude` as saved: the menu offers to exclude or not.
  let exclude = $state.raw<string[]>([])
  /// The executable just excluded or let back in, said with « Undo ».
  let excluding = $state<{ exe: string; excluded: boolean } | null>(null)

  let reading = 0
  async function load() {
    const call = ++reading
    try {
      const next = await libraryGameTiles()
      if (call !== reading) return
      tiles = next
      failure = null
    } catch (e) {
      if (call === reading) failure = String(e)
    } finally {
      if (call === reading) loading = false
    }
  }

  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    const later = () => {
      clearTimeout(timer)
      timer = setTimeout(() => void load(), RELOAD_DELAY_MS)
    }
    const changed: Promise<Unlisten> = onLibraryChanged(later)
    // A game detected gets its profile (and so its tile) before any media:
    // the tiles are read again when the game changes.
    let gameExe: string | null | undefined
    const status: Promise<Unlisten> = onEngineStatus((next) => {
      if (gameExe !== undefined && next.game_exe && next.game_exe !== gameExe) later()
      gameExe = next.game_exe ?? null
    })
    // The exclusions, saved here or in Settings.
    const config: Promise<Unlisten> = onConfigChanged((next) => (exclude = next.detection.exclude))
    void readExclusions().then((list) => (exclude = list))
    void load()
    return () => {
      clearTimeout(timer)
      void changed.then((unlisten) => unlisten())
      void status.then((unlisten) => unlisten())
      void config.then((unlisten) => unlisten())
    }
  })

  const urls = { cover: coverUrl, thumb: thumbUrl }

  async function changeImage(tile: GameTile) {
    actionError = null
    try {
      const path = await pickImage(t('games.pick_image_of', { game: gameLabel(tile.game) }))
      if (path === null) return
      await librarySetCover(tile.game, path)
      await load()
    } catch (e) {
      const error = String(e)
      actionError = () => t('games.error.image', { error })
    }
  }

  async function clearImage(tile: GameTile) {
    actionError = null
    try {
      await libraryClearCover(tile.game)
      await load()
    } catch (e) {
      const error = String(e)
      actionError = () => error
    }
  }

  /// `exe` out of the detection (`excluded`) or back in, saved at once
  /// with the settings as they are on disk.
  async function setExcluded(exe: string, excluded: boolean) {
    actionError = null
    excluding = null
    try {
      exclude = await saveExclusion(exe, excluded)
      excluding = { exe, excluded }
    } catch (e) {
      const error = String(e)
      actionError = () => t('games.error.exclude', { error })
    }
  }

  let adding = $state(false)

  /// A game from its executable: its profile, empty (its tile appears).
  async function addGame() {
    actionError = null
    try {
      const exe = await pickExe(t('games.pick_exe'))
      if (exe === null) return
      adding = true
      await profileAdd(exe, null)
      await load()
    } catch (e) {
      const error = String(e)
      actionError = () => t('games.error.add', { error })
    } finally {
      adding = false
    }
  }

  function openMenu(tile: GameTile, x: number, y: number, element: HTMLElement) {
    menu = {
      x,
      y,
      tile: element,
      entries: [
        { label: t('library.action.open'), icon: 'open', run: () => onopen(tile, 'media') },
        ...(isDesktop(tile.game)
          ? []
          : [{ label: t('games.menu.profile'), icon: 'gear' as const, run: () => onopen(tile, 'profile') }]),
        { label: t('shares.show_in_library'), icon: 'lib', run: () => onlibrary(tile.game) },
        null,
        { label: t('games.menu.change_image'), icon: 'image', run: () => void changeImage(tile) },
        ...(tile.cover
          ? [{ label: t('games.menu.default_image'), icon: 'retry' as const, run: () => void clearImage(tile) }]
          : []),
        ...exclusionEntry(tile),
      ],
    }
  }

  /// « Exclude from detection », or « Detect again » once excluded; none
  /// for a tile without an executable (the desktop, media only).
  function exclusionEntry(tile: GameTile): (MenuEntry | null)[] {
    const exe = tile.exe
    if (!exe || isDesktop(tile.game)) return []
    const excluded = isExcluded(exclude, exe)
    return [
      null,
      excluded
        ? { label: t('games.menu.include', { exe }), icon: 'check', run: () => void setExcluded(exe, false) }
        : { label: t('games.menu.exclude', { exe }), icon: 'x', run: () => void setExcluded(exe, true) },
    ]
  }

  async function closeMenu() {
    const element = menu?.tile
    menu = null
    await tick()
    element?.focus()
  }

  function keydown(event: KeyboardEvent, tile: GameTile) {
    const element = event.currentTarget as HTMLElement
    if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
      event.preventDefault()
      const box = element.getBoundingClientRect()
      openMenu(tile, box.left + 24, box.top + 24, element)
    }
  }

  let notices = $derived.by(() => {
    const list: Notice[] = []
    if (failure) list.push({ key: 'failure', tone: 'danger', title: t('games.unavailable'), detail: failure })
    if (actionError) list.push({ key: 'action', tone: 'danger', text: actionError(), dismiss: () => (actionError = null) })
    if (excluding) {
      const { exe, excluded } = excluding
      list.push({
        key: 'exclusion',
        tone: 'info',
        text: t(excluded ? 'games.excluded' : 'games.included', { exe }),
        action: { label: t('editor.undo'), run: () => void setExcluded(exe, !excluded) },
        dismiss: () => (excluding = null),
      })
    }
    return list
  })
</script>

<div class="page" data-part="games-page">
  <div class="ph" data-part="games-header">
    <h1 class="display" data-part="games-title">{t('games.title')}</h1>
    <label class="search" data-part="games-search">
      <Icon name="search" size={14} />
      <input data-part="games-search-input" type="search" placeholder={t('games.search')} aria-label={t('games.search')} bind:value={search} />
    </label>
    <button class="btn" data-part="games-add" disabled={adding} aria-busy={adding} onclick={addGame}
      ><Icon name="plus" size={14} />{adding ? t('games.adding') : t('games.add')}</button
    >
  </div>
  <Notices {notices} />

  <div class="scroll" data-part="games-scroll">
    {#if loading}
      <p class="muted" data-part="games-message">{t('games.loading')}</p>
    {:else if !tiles.length && !failure}
      <div class="empty" data-part="games-empty">
        <Icon name="game" size={32} weight={1.2} />
        <p>{t('games.empty')}</p>
      </div>
    {:else if !shown.length}
      <p class="muted" data-part="games-message">{t('games.no_match', { search: search.trim() })}</p>
    {:else}
      <ul class="grid" data-part="games-grid" aria-label={t('games.title')}>
        {#each shown as tile (tile.game)}
          {@const image = tileImage(tile, urls)}
          {@const pictured = !!image && !broken.has(image)}
          <li data-part="games-grid-item">
            <button
              class="tile"
              data-part="game-tile"
              aria-label="{gameLabel(tile.game)}, {tn('library.item_count', tile.count)}"
              onclick={() => onopen(tile, 'media')}
              oncontextmenu={(e) => {
                e.preventDefault()
                openMenu(tile, e.clientX, e.clientY, e.currentTarget)
              }}
              onkeydown={(e) => keydown(e, tile)}
            >
              {#if image && pictured}
                <img
                  data-part="game-tile-image"
                  src={image}
                  alt=""
                  loading="lazy"
                  decoding="async"
                  onerror={() => (broken = new Set([...broken, image]))}
                />
              {:else}
                <span class="none" data-part="game-tile-placeholder">
                  {#if tile.icon || tile.exe}
                    <GameIcon icon={tile.icon} name={tile.game} size={64} />
                  {:else}
                    <Icon name="game" size={40} weight={1.1} />
                  {/if}
                </span>
              {/if}
              <span class="shade" data-part="game-tile-shade"></span>
              <span class="text" data-part="game-tile-text">
                <span class="name" data-part="game-tile-name">
                  {#if tile.icon && pictured}<span class="badge" data-part="game-tile-icon"><GameIcon icon={tile.icon} name={tile.game} size={28} /></span>{/if}
                  <span class="label" data-part="game-tile-label">{gameLabel(tile.game)}</span>
                </span>
                <span class="meta" data-part="game-tile-meta">{tn('library.item_count', tile.count)} · {formatBytes(tile.bytes)}</span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

{#if menu}
  <ContextMenu x={menu.x} y={menu.y} entries={menu.entries} onclose={closeMenu} />
{/if}

<style>
  @layer windows11 {
    .page {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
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

    .search {
      width: 280px;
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

    .scroll {
      flex: 1;
      min-height: 0;
      overflow: auto;
      padding: 18px 32px 32px;
    }

    .grid {
      list-style: none;
      margin: 0;
      padding: 0;
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(340px, 1fr));
      gap: 16px;
    }

    .tile {
      position: relative;
      display: block;
      width: 100%;
      aspect-ratio: 16 / 9;
      padding: 0;
      border-radius: var(--radius-card);
      overflow: hidden;
      background: var(--sub);
      border: 1px solid var(--line);
      text-align: left;
      color: var(--on-scrim);
    }

    .tile:focus-visible {
      outline: 2px solid var(--acc);
      outline-offset: 2px;
    }

    img {
      position: absolute;
      inset: 0;
      width: 100%;
      height: 100%;
      object-fit: cover;
      transition: transform 0.25s ease;
    }

    .tile:hover img {
      transform: scale(1.03);
    }

    @media (prefers-reduced-motion: reduce) {
      img {
        transition: none;
      }

      .tile:hover img {
        transform: none;
      }
    }

    .none {
      position: absolute;
      inset: 0;
      display: grid;
      place-items: center;
      padding-bottom: 36px;
      color: var(--dim);
      background: var(--acc-bg);
    }

    .shade {
      position: absolute;
      inset: 40% 0 0;
      background: linear-gradient(to bottom, transparent, var(--scrim));
    }

    .text {
      position: absolute;
      left: 16px;
      right: 16px;
      bottom: 12px;
      display: flex;
      flex-direction: column;
      gap: 2px;
    }

    .name {
      display: flex;
      align-items: center;
      gap: 10px;
      min-width: 0;
      font-size: 20px;
      font-weight: 700;
      line-height: 28px;
      text-shadow: 0 1px 3px var(--scrim);
    }

    .label {
      min-width: 0;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }

    .badge {
      flex: none;
      filter: drop-shadow(0 1px 2px var(--scrim));
    }

    .meta {
      font-size: 12.5px;
      opacity: 0.85;
    }

    .muted {
      color: var(--mut);
      font-size: 13.5px;
    }

    .empty {
      margin-top: 48px;
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 12px;
      color: var(--mut);
      text-align: center;
    }
  }
</style>
