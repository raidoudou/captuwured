import { describe, expect, it } from 'vitest'

import tilesFixture from '../lib/fixtures/game_tiles.json'
import type { GameTile } from '../lib/types'
import { filterTiles, tileImage } from './tiles'

const tiles = tilesFixture as unknown as GameTile[]
const urls = {
  cover: (cover: { key: string; mtime_ms: number }) => `cover:${cover.key}`,
  thumb: (item: { id: number }) => `thumb:${item.id}`,
}

describe('the image of a tile', () => {
  it('the cover first', () => {
    expect(tileImage(tiles[0], urls)).toBe(`cover:${tiles[0].cover!.key}`)
  })

  it('else the thumbnail of its latest media', () => {
    expect(tileImage({ ...tiles[0], cover: null }, urls)).toBe(`thumb:${tiles[0].latest!.id}`)
  })

  it('neither: no image', () => {
    expect(tileImage(tiles[1], urls)).toBeNull()
  })
})

describe('the search of the games', () => {
  it('a part of the name, case and accents ignored', () => {
    const named = (game: string): GameTile => ({ ...tiles[1], game })
    const all = [named('Élite Dangerous'), named('Star Citizen'), named('Bureau')]
    expect(filterTiles(all, 'elite').map((t) => t.game)).toEqual(['Élite Dangerous'])
    expect(filterTiles(all, '  CIT ').map((t) => t.game)).toEqual(['Star Citizen'])
    expect(filterTiles(all, '')).toEqual(all)
  })
})
