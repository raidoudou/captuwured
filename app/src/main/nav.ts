// The navigation column of the window: what it lists for the page shown.

import type { AddonsTab } from '../addons/addons'
import type { NavEntry, NavNote } from '../lib/AppFrame.svelte'
import { formatNumber, t } from '../lib/i18n.svelte'
import type { ExportEvent, MediaKind, Page } from '../lib/types'

/// Where the window is: its page and, for the library, the kind of media
/// it lists (`null`: all). `reset`: asked by « Bibliothèque », whose
/// library comes back without its filters Jeu, Type and Date. `game`: the
/// page of one game (a route of the window only, not a page of the core),
/// `game` its folder and `tab` its tab. `session`: the page of one session
/// (the window's own too), `session` its id.
export type Route = {
  page: Page | 'game' | 'session'
  kind: MediaKind | null
  reset?: boolean
  game?: string
  tab?: GameTab
  session?: string
  addons?: AddonsTab
}

/// The tabs of the page of a game.
export type GameTab = 'media' | 'profile'

/// Library (children: All, Clips, Screenshots, Games, Sessions), Editor, then at the
/// foot Add-ons (children: Installed, Store; `updates`: its badge) and
/// Settings, whose children are the sections of the settings
/// while they are shown (`settingsSections`). Each entry asks `go` for its
/// route. `exporting`: the export of the app, shown under Editor. The labels
/// are in the language in use: call it from a `$derived`.
export function navEntries(
  route: Route,
  settingsSections: NavEntry[] | null,
  go: (route: Route) => void,
  exporting: NavNote | null = null,
  updates = 0,
): NavEntry[] {
  const library = route.page === 'library'
  const games = route.page === 'games' || route.page === 'game'
  const sessions = route.page === 'sessions' || route.page === 'session'
  const addons = route.page === 'addons'
  const addonsTab = (label: string, tab: AddonsTab): NavEntry => ({
    label,
    icon: tab === 'store' ? 'store' : 'tiles',
    active: addons && (route.addons ?? 'installed') === tab,
    onclick: () => go({ page: 'addons', kind: null, addons: tab }),
  })
  const view = (label: string, kind: MediaKind | null): NavEntry => ({
    label,
    icon: kind === 'clip' ? 'clip' : kind === 'screenshot' ? 'cam' : 'all',
    active: library && route.kind === kind,
    onclick: () => go({ page: 'library', kind }),
  })
  return [
    {
      label: t('library.title'),
      icon: 'lib',
      active: library || games || sessions,
      onclick: () => go({ page: 'library', kind: null, reset: true }),
      children: [
        view(t('app.nav.all'), null),
        view(t('library.filter.kind.clips'), 'clip'),
        view(t('library.filter.kind.screenshots'), 'screenshot'),
        {
          label: t('games.title'),
          icon: 'game',
          active: games,
          onclick: () => go({ page: 'games', kind: null }),
        },
        {
          label: t('sessions.title'),
          icon: 'sessions',
          active: sessions,
          onclick: () => go({ page: 'sessions', kind: null }),
        },
      ],
    },
    {
      label: t('editor.title'),
      icon: 'scissors',
      active: route.page === 'editor',
      onclick: () => go({ page: 'editor', kind: null }),
      ...(exporting ? { note: exporting } : {}),
    },
    {
      label: t('addons.title'),
      icon: 'puzzle',
      bottom: true,
      active: addons,
      onclick: () => go({ page: 'addons', kind: null, addons: 'installed' }),
      children: [addonsTab(t('addons.installed.nav'), 'installed'), addonsTab(t('addons.store.title'), 'store')],
      ...(updates > 0 ? { badge: updates } : {}),
    },
    {
      label: t('settings.title'),
      icon: 'gear',
      bottom: true,
      active: route.page === 'settings',
      onclick: () => go({ page: 'settings', kind: null }),
      ...(route.page === 'settings' && settingsSections ? { children: settingsSections } : {}),
    },
  ]
}

/// The line under Editor for the export of the app: where it is, its
/// progress while it runs. `null`: no export, or one canceled (the editor
/// said so).
export function exportNote(event: ExportEvent | null): NavNote | null {
  switch (event?.phase) {
    case 'waiting':
      return { text: t('app.nav.export.waiting'), progress: null, tone: 'info' }
    case 'running':
      return {
        text: t('app.nav.export.running', { percent: formatNumber(event.progress, { style: 'percent' }) }),
        progress: event.progress,
        tone: 'info',
      }
    case 'done':
      return { text: t('editor.status.done'), progress: null, tone: 'ok' }
    case 'failed':
      return { text: t('app.nav.export.failed'), progress: null, tone: 'danger' }
    default:
      return null
  }
}