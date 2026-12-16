// The tiles of the page Jeux, without the page.

import { t } from '../lib/i18n.svelte'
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

/// The tiles whose name, as shown or as the folder says, holds `search`
/// (case and accents ignored).
export function filterTiles(tiles: GameTile[], search: string): GameTile[] {
  const wanted = fold(search.trim())
  return wanted
    ? tiles.filter((tile) => fold(tile.game).includes(wanted) || fold(gameLabel(tile.game)).includes(wanted))
    : tiles
}

/// The tile of the game `game` (its folder: case ignored, as Windows);
/// `null` when it has none (no media and no profile left).
export function tileOf(tiles: GameTile[], game: string): GameTile | null {
  const wanted = game.toLowerCase()
  return tiles.find((tile) => tile.game.toLowerCase() === wanted) ?? null
}

/// The folder of what is recorded outside a game
/// (`clipper_core::library::DESKTOP_NAME`): a name on disk, not a text of
/// the window (`gameLabel` shows it in the language in use).
export const DESKTOP = 'Bureau'

/// Whether `game` is the desktop: no game, so no profile of its own.
export function isDesktop(game: string): boolean {
  return game.toLowerCase() === DESKTOP.toLowerCase()
}

/// The name a game is shown by: its folder, the desktop's in the language
/// in use.
export function gameLabel(game: string): string {
  return isDesktop(game) ? t('games.desktop') : game
}

/// One or two letters for a game without an icon.
export function nameInitials(name: string): string {
  const words = name.split(/[\s_\-.:]+/).filter(Boolean)
  const letters = words.length > 1 ? words[0][0] + words[1][0] : (words[0] ?? '?').slice(0, 2)
  return letters.toUpperCase()
}
