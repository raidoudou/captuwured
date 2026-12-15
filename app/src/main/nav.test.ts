import { describe, expect, it } from 'vitest'

import type { NavEntry } from '../lib/AppFrame.svelte'
import { navEntries, type Route } from './nav'

const go = () => {}
const labels = (entries: NavEntry[] | undefined) => (entries ?? []).map((e) => e.label)
const active = (entries: NavEntry[] | undefined) => (entries ?? []).filter((e) => e.active).map((e) => e.label)
const at = (route: Route, sections: NavEntry[] | null = null) => navEntries(route, sections, go)

describe('the navigation column', () => {
  it('Bibliothèque has its views as children, Réglages sits at the foot', () => {
    const nav = at({ page: 'library', kind: 'clip' })
    expect(labels(nav)).toEqual(['Bibliothèque', 'Éditeur', 'Réglages'])
    expect(active(nav)).toEqual(['Bibliothèque'])
    expect(labels(nav[0].children)).toEqual(['Tout', 'Clips', 'Screenshots', 'Jeux'])
    expect(active(nav[0].children)).toEqual(['Clips'])
    expect(nav[2].bottom).toBe(true)
    expect(nav[2].children).toBeUndefined()
  })

  it('the whole library: « Tout »', () => {
    expect(active(at({ page: 'library', kind: null })[0].children)).toEqual(['Tout'])
    expect(active(at({ page: 'library', kind: 'screenshot' })[0].children)).toEqual(['Screenshots'])
  })

  it('the games page: « Jeux » under Bibliothèque', () => {
    const nav = at({ page: 'games', kind: null })
    expect(active(nav)).toEqual(['Bibliothèque'])
    expect(active(nav[0].children)).toEqual(['Jeux'])
  })

  it('the page of a game: « Jeux » under Bibliothèque, not « Tout »', () => {
    for (const tab of ['media', 'profile'] as const) {
      const nav = at({ page: 'game', kind: null, game: 'Hades', tab })
      expect(active(nav)).toEqual(['Bibliothèque'])
      expect(active(nav[0].children)).toEqual(['Jeux'])
    }
  })

  it('the settings show their sections as children', () => {
    const sections: NavEntry[] = [
      { label: 'Général', icon: 'home', active: true },
      { label: 'Raccourcis', icon: 'kbd' },
    ]
    const nav = at({ page: 'settings', kind: null }, sections)
    expect(active(nav)).toEqual(['Réglages'])
    expect(nav[2].children).toBe(sections)
    expect(active(nav[0].children)).toEqual([])
  })

  it('the editor: no child active anywhere', () => {
    const nav = at({ page: 'editor', kind: null })
    expect(active(nav)).toEqual(['Éditeur'])
    expect(active(nav[0].children)).toEqual([])
  })

  it('Bibliothèque asks for the whole library, filters cleared; « Tout » keeps them', () => {
    const asked: Route[] = []
    const nav = navEntries({ page: 'library', kind: 'clip' }, null, (route) => asked.push(route))
    nav[0].onclick?.()
    nav[0].children?.[0].onclick?.()
    expect(asked).toEqual([
      { page: 'library', kind: null, reset: true },
      { page: 'library', kind: null },
    ])
  })

  it('each entry goes to its route', () => {
    const asked: Route[] = []
    const nav = navEntries({ page: 'editor', kind: null }, null, (route) => asked.push(route))
    nav[0].onclick?.()
    nav[0].children?.forEach((child) => child.onclick?.())
    nav[1].onclick?.()
    nav[2].onclick?.()
    expect(asked).toEqual([
      { page: 'library', kind: null, reset: true },
      { page: 'library', kind: null },
      { page: 'library', kind: 'clip' },
      { page: 'library', kind: 'screenshot' },
      { page: 'games', kind: null },
      { page: 'editor', kind: null },
      { page: 'settings', kind: null },
    ])
  })
})
