import { describe, expect, it } from 'vitest'

import tilesFixture from '../lib/fixtures/game_tiles.json'
import type { GameTile } from '../lib/types'
import { filterTiles, isDesktop, isDesktopTarget, nameInitials, tileImage, tileOf } from './tiles'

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

  it('a game with a profile and no media: no image', () => {
    const hades: GameTile = { ...tiles[1], game: 'Hades', exe: 'Hades.exe', latest: null, cover: null }
    expect(tileImage(hades, urls)).toBeNull()
  })
})

describe('the tile of a game', () => {
  it('found by its folder, case ignored', () => {
    const all: GameTile[] = [{ ...tiles[1], game: 'ARC Raiders' }, tiles[0]]
    expect(tileOf(all, 'arc raiders')?.game).toBe('ARC Raiders')
    expect(tileOf(all, 'Star Citizen')).toBe(tiles[0])
    expect(tileOf(all, 'Hades')).toBeNull()
  })

  it('the desktop is no game, under its name or the one a library kept', () => {
    expect(isDesktop('Desktop')).toBe(true)
    expect(isDesktop('desktop')).toBe(true)
    expect(isDesktop('Bureau')).toBe(true)
    expect(isDesktop('bureau')).toBe(true)
    expect(isDesktop('Bureau 2')).toBe(false)
    expect(isDesktop('Desktop Goose')).toBe(false)
  })

  it('the capture target of the desktop is told from a window', () => {
    expect(isDesktopTarget('Desktop (monitor 1)')).toBe(true)
    expect(isDesktopTarget('Bureau (monitor 0)')).toBe(true)
    expect(isDesktopTarget('Desktop Goose')).toBe(false)
    expect(isDesktopTarget('Star Citizen')).toBe(false)
  })

  it('initials when there is no icon', () => {
    expect(nameInitials('Star Citizen')).toBe('SC')
    expect(nameInitials('hades')).toBe('HA')
    expect(nameInitials('The Witcher 3: Wild Hunt')).toBe('TW')
    expect(nameInitials('')).toBe('?')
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
