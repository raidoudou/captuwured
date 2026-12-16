// The navigation column of the window: what it lists for the page shown.

import type { NavEntry, NavNote } from '../lib/AppFrame.svelte'
import { formatNumber, t } from '../lib/i18n.svelte'
import type { ExportEvent, MediaKind, Page } from '../lib/types'

/// Where the window is: its page and, for the library, the kind of media
/// it lists (`null`: all). `reset`: asked by « Bibliothèque », whose
/// library comes back without its filters Jeu, Type and Date. `game`: the
/// page of one game (a route of the window only, not a page of the core),
/// `game` its folder and `tab` its tab.
export type Route = {
  page: Page | 'game'
  kind: MediaKind | null
  reset?: boolean
  game?: string
  tab?: GameTab
}

/// The tabs of the page of a game.
export type GameTab = 'media' | 'profile'

/// Library (children: All, Clips, Screenshots, Games), Editor, then
/// Settings at the foot, whose children are the sections of the settings
/// while they are shown (`settingsSections`). Each entry asks `go` for its
/// route. `exporting`: the export of the app, shown under Editor. The labels
/// are in the language in use: call it from a `$derived`.
export function navEntries(
  route: Route,
  settingsSections: NavEntry[] | null,
  go: (route: Route) => void,
  exporting: NavNote | null = null,
): NavEntry[] {
  const library = route.page === 'library'
  const games = route.page === 'games' || route.page === 'game'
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
      active: library || games,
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