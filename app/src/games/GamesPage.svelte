<script lang="ts">
  import { onMount, tick } from 'svelte'

  import ContextMenu, { type MenuEntry } from '../library/ContextMenu.svelte'
  import {
    coverUrl,
    libraryClearCover,
    libraryGameTiles,
    librarySetCover,
    onEngineStatus,
    onLibraryChanged,
    pickExe,
    pickImage,
    profileAdd,
    thumbUrl,
    type Unlisten,
  } from '../lib/api'
  import { formatBytes, formatCount } from '../lib/format'
  import Icon from '../lib/Icon.svelte'
  import Notices, { type Notice } from '../lib/Notices.svelte'
  import type { GameTile } from '../lib/types'
  import type { GameTab } from '../main/nav'
  import GameIcon from './GameIcon.svelte'
  import { filterTiles, isDesktop, tileImage } from './tiles'

  // The page Jeux: a tile per game (its cover, else the thumbnail of its
  // latest clip), like the game shelves of the media servers; a game with
  // a profile and no media has its tile too. A tile opens the page of its
  // game; its menu changes its image, opens its profile or the library on
  // it. « Ajouter un jeu… » makes the profile of an executable picked.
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
  let actionError = $state<string | null>(null)
  let search = $state('')
  let shown = $derived(filterTiles(tiles, search))
  let menu = $state<{ x: number; y: number; entries: MenuEntry[]; tile: HTMLElement } | null>(null)
  /// Images that did not load (a cover or a thumbnail gone): the icon.
  let broken = $state.raw<ReadonlySet<string>>(new Set())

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
    void load()
    return () => {
      clearTimeout(timer)
      void changed.then((unlisten) => unlisten())
      void status.then((unlisten) => unlisten())
    }
  })

  const urls = { cover: coverUrl, thumb: thumbUrl }

  async function changeImage(tile: GameTile) {
    actionError = null
    try {
      const path = await pickImage(`Image de ${tile.game}`)
      if (path === null) return
      await librarySetCover(tile.game, path)
      await load()
    } catch (e) {
      actionError = `L'image n'a pas été changée : ${String(e)}`
    }
  }

  async function clearImage(tile: GameTile) {
    actionError = null
    try {
      await libraryClearCover(tile.game)
      await load()
    } catch (e) {
      actionError = String(e)
    }
  }

  let adding = $state(false)

  /// A game from its executable: its profile, empty (its tile appears).
  async function addGame() {
    actionError = null
    try {
      const exe = await pickExe('Exécutable du jeu')
      if (exe === null) return
      adding = true
      await profileAdd(exe, null)
      await load()
    } catch (e) {
      actionError = `Le jeu n'a pas été ajouté : ${String(e)}`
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
        { label: 'Ouvrir', icon: 'open', run: () => onopen(tile, 'media') },
        ...(isDesktop(tile.game)
          ? []
          : [{ label: 'Profil du jeu', icon: 'gear' as const, run: () => onopen(tile, 'profile') }]),
        { label: 'Afficher dans la bibliothèque', icon: 'lib', run: () => onlibrary(tile.game) },
        null,
        { label: "Changer l'image…", icon: 'image', run: () => void changeImage(tile) },
        ...(tile.cover ? [{ label: 'Image par défaut', icon: 'retry' as const, run: () => void clearImage(tile) }] : []),
      ],
    }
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
    if (failure) list.push({ key: 'failure', tone: 'danger', title: 'Les jeux ne sont pas disponibles.', detail: failure })
    if (actionError) list.push({ key: 'action', tone: 'danger', text: actionError, dismiss: () => (actionError = null) })
    return list
  })
</script>

<div class="page">
  <div class="ph">
    <h1 class="display">Jeux</h1>
    <label class="search">
      <Icon name="search" size={14} />
      <input type="search" placeholder="Rechercher un jeu" aria-label="Rechercher un jeu" bind:value={search} />
    </label>
    <button class="btn" disabled={adding} aria-busy={adding} onclick={addGame}
      ><Icon name="plus" size={14} />{adding ? 'Ajout…' : 'Ajouter un jeu…'}</button
    >
  </div>
  <Notices {notices} />

  <div class="scroll">
    {#if loading}
      <p class="muted">Lecture des jeux…</p>
    {:else if !tiles.length && !failure}
      <div class="empty">
        <Icon name="game" size={32} weight={1.2} />
        <p>Aucun jeu pour l'instant : vos clips et vos screenshots se rangent ici par jeu.</p>
      </div>
    {:else if !shown.length}
      <p class="muted">Aucun jeu ne correspond à « {search.trim()} ».</p>
    {:else}
      <ul class="grid" aria-label="Jeux">
        {#each shown as tile (tile.game)}
          {@const image = tileImage(tile, urls)}
          {@const pictured = !!image && !broken.has(image)}
          <li>
            <button
              class="tile"
              aria-label="{tile.game}, {formatCount(tile.count, 'élément', 'éléments')}"
              onclick={() => onopen(tile, 'media')}
              oncontextmenu={(e) => {
                e.preventDefault()
                openMenu(tile, e.clientX, e.clientY, e.currentTarget)
              }}
              onkeydown={(e) => keydown(e, tile)}
            >
              {#if image && pictured}
                <img
                  src={image}
                  alt=""
                  loading="lazy"
                  decoding="async"
                  onerror={() => (broken = new Set([...broken, image]))}
                />
              {:else}
                <span class="none">
                  {#if tile.icon || tile.exe}
                    <GameIcon icon={tile.icon} name={tile.game} size={64} />
                  {:else}
                    <Icon name="game" size={40} weight={1.1} />
                  {/if}
                </span>
              {/if}
              <span class="shade"></span>
              <span class="text">
                <span class="name">
                  {#if tile.icon && pictured}<span class="badge"><GameIcon icon={tile.icon} name={tile.game} size={28} /></span>{/if}
                  <span class="label">{tile.game}</span>
                </span>
                <span class="meta">{formatCount(tile.count, 'élément', 'éléments')} · {formatBytes(tile.bytes)}</span>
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
    border-radius: 8px;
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
</style>
