// The tiles of the page Jeux, without the page.

import type { Cover, GameTile, MediaItem } from '../lib/types'

/// How a tile addresses its images (`coverUrl` and `thumbUrl` of the api).
export type TileUrls = {
  cover: (cover: Cover) => string
  thumb: (item: MediaItem) => string
}

/// The image of the tile: its cover, else the thumbnail of its latest
/// media, else none (the page draws the game icon).
export function tileImage(tile: GameTile, urls: TileUrls): string | null {
  if (tile.cover) return urls.cover(tile.cover)
  if (tile.latest) return urls.thumb(tile.latest)
  return null
}

/// Lower case, without accents.
const fold = (text: string) =>
  text
    .normalize('NFD')
    .replace(/\p{Diacritic}/gu, '')
    .toLowerCase()

/// The tiles whose name holds `search` (case and accents ignored).
export function filterTiles(tiles: GameTile[], search: string): GameTile[] {
  const wanted = fold(search.trim())
  return wanted ? tiles.filter((tile) => fold(tile.game).includes(wanted)) : tiles
}
