import { afterEach, describe, expect, it } from 'vitest'

import type { NavEntry } from '../lib/AppFrame.svelte'
import { speak } from '../lib/testLanguage'
import type { ExportEvent } from '../lib/types'
import { exportNote, navEntries, type Route } from './nav'

const go = () => {}
const labels = (entries: NavEntry[] | undefined) => (entries ?? []).map((e) => e.label)
const active = (entries: NavEntry[] | undefined) => (entries ?? []).filter((e) => e.active).map((e) => e.label)
const at = (route: Route, sections: NavEntry[] | null = null) => navEntries(route, sections, go)

afterEach(() => speak('en'))

describe('the navigation column', () => {
  it('Library has its views as children, Settings sits at the foot', () => {
    const nav = at({ page: 'library', kind: 'clip' })
    expect(labels(nav)).toEqual(['Library', 'Editor', 'Add-ons', 'Settings'])
    expect(active(nav)).toEqual(['Library'])
    expect(labels(nav[0].children)).toEqual(['All', 'Clips', 'Screenshots', 'Games', 'Sessions'])
    expect(active(nav[0].children)).toEqual(['Clips'])
    expect(nav[3].bottom).toBe(true)
    expect(nav[3].children).toBeUndefined()
  })

  it('is in French when the app is', () => {
    speak('fr')
    const nav = at({ page: 'library', kind: null })
    expect(labels(nav)).toEqual(['Bibliothèque', 'Éditeur', 'Add-ons', 'Réglages'])
    expect(labels(nav[2].children)).toEqual(['Installés', 'Boutique'])
    expect(labels(nav[0].children)).toEqual(['Tout', 'Clips', 'Screenshots', 'Jeux', 'Sessions'])
  })

  it('the whole library: « All »', () => {
    expect(active(at({ page: 'library', kind: null })[0].children)).toEqual(['All'])
    expect(active(at({ page: 'library', kind: 'screenshot' })[0].children)).toEqual(['Screenshots'])
  })

  it('the games page: « Games » under Library', () => {
    const nav = at({ page: 'games', kind: null })
    expect(active(nav)).toEqual(['Library'])
    expect(active(nav[0].children)).toEqual(['Games'])
  })

  it('the page of a game: « Games » under Library, not « All »', () => {
    for (const tab of ['media', 'profile'] as const) {
      const nav = at({ page: 'game', kind: null, game: 'Hades', tab })
      expect(active(nav)).toEqual(['Library'])
      expect(active(nav[0].children)).toEqual(['Games'])
    }
  })

  it('the sessions, and the page of one: « Sessions » under Library', () => {
    for (const route of [
      { page: 'sessions', kind: null },
      { page: 'session', kind: null, session: '2026-12-20 21:00:00' },
    ] as const) {
      const nav = at(route)
      expect(active(nav)).toEqual(['Library'])
      expect(active(nav[0].children)).toEqual(['Sessions'])
    }
  })

  it('the settings show their sections as children', () => {
    const sections: NavEntry[] = [
      { label: 'General', icon: 'home', active: true },
      { label: 'Shortcuts', icon: 'kbd' },
    ]
    const nav = at({ page: 'settings', kind: null }, sections)
    expect(active(nav)).toEqual(['Settings'])
    expect(nav[3].children).toBe(sections)
    expect(active(nav[0].children)).toEqual([])
  })

  it('Add-ons sits at the foot with Installed and Store, the store tab marked', () => {
    const nav = at({ page: 'addons', kind: null, addons: 'store' })
    expect(active(nav)).toEqual(['Add-ons'])
    expect(nav[2].bottom).toBe(true)
    expect(labels(nav[2].children)).toEqual(['Installed', 'Store'])
    expect(active(nav[2].children)).toEqual(['Store'])
    // Installed when no tab is said.
    expect(active(at({ page: 'addons', kind: null })[2].children)).toEqual(['Installed'])
    // Shown on every page.
    expect(labels(at({ page: 'editor', kind: null })[2].children)).toEqual(['Installed', 'Store'])
  })

  it('nav shows Add-ons with its badge', () => {
    const nav = navEntries({ page: 'library', kind: null }, null, go, null, 2)
    expect(nav[2].badge).toBe(2)
    expect(nav.filter((entry) => entry.badge !== undefined)).toHaveLength(1)
  })

  it('badge hidden at 0', () => {
    expect(navEntries({ page: 'library', kind: null }, null, go, null, 0)[2].badge).toBeUndefined()
    expect(at({ page: 'library', kind: null })[2].badge).toBeUndefined()
  })

  it('the editor: no child active anywhere', () => {
    const nav = at({ page: 'editor', kind: null })
    expect(active(nav)).toEqual(['Editor'])
    expect(active(nav[0].children)).toEqual([])
  })

  it('Library asks for the whole library, filters cleared; « All » keeps them', () => {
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
    nav[2].children?.forEach((child) => child.onclick?.())
    nav[3].onclick?.()
    expect(asked).toEqual([
      { page: 'library', kind: null, reset: true },
      { page: 'library', kind: null },
      { page: 'library', kind: 'clip' },
      { page: 'library', kind: 'screenshot' },
      { page: 'games', kind: null },
      { page: 'sessions', kind: null },
      { page: 'editor', kind: null },
      { page: 'addons', kind: null, addons: 'installed' },
      { page: 'addons', kind: null, addons: 'installed' },
      { page: 'addons', kind: null, addons: 'store' },
      { page: 'settings', kind: null },
    ])
  })
})

describe('the export under Editor', () => {
  const event = (phase: ExportEvent['phase'], progress = 0): ExportEvent => ({
    media_id: 1,
    phase,
    progress,
    path: null,
    copy_id: null,
    error: null,
    replaced: false,
  })

  it('says where an export is, with its progress while it runs', () => {
    expect(exportNote(event('waiting'))).toEqual({ text: 'Export waiting', progress: null, tone: 'info' })
    expect(exportNote(event('running', 0.426))).toEqual({ text: 'Exporting · 43%', progress: 0.426, tone: 'info' })
    expect(exportNote(event('done', 1))).toEqual({ text: 'Copy exported', progress: null, tone: 'ok' })
    expect(exportNote(event('failed'))).toEqual({ text: 'Export failed', progress: null, tone: 'danger' })
  })

  it('says nothing without an export, or once it is canceled', () => {
    expect(exportNote(null)).toBeNull()
    expect(exportNote(event('cancelled'))).toBeNull()
  })

  it('sits under Editor only', () => {
    const note = exportNote(event('running', 0.5))
    const nav = navEntries({ page: 'library', kind: null }, null, go, note)
    expect(nav[1].note).toEqual(note)
    expect(nav[0].note).toBeUndefined()
    expect(navEntries({ page: 'library', kind: null }, null, go)[1].note).toBeUndefined()
  })

  it('is in French when the app is', () => {
    speak('fr')
    expect(exportNote(event('running', 0.426))?.text).toBe('Export · 43 %')
    expect(exportNote(event('waiting'))?.text).toBe('Export en attente')
  })
})