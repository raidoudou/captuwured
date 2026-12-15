// The navigation column of the window: what it lists for the page shown.

import type { NavEntry } from '../lib/AppFrame.svelte'
import type { MediaKind, Page } from '../lib/types'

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

/// Bibliothèque (children: Tout, Clips, Screenshots, Jeux), Éditeur, then
/// Réglages at the foot, whose children are the sections of the settings
/// while they are shown (`settingsSections`). Each entry asks `go` for its
/// route.
export function navEntries(
  route: Route,
  settingsSections: NavEntry[] | null,
  go: (route: Route) => void,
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
      label: 'Bibliothèque',
      icon: 'lib',
      active: library || games,
      onclick: () => go({ page: 'library', kind: null, reset: true }),
      children: [
        view('Tout', null),
        view('Clips', 'clip'),
        view('Screenshots', 'screenshot'),
        {
          label: 'Jeux',
          icon: 'game',
          active: games,
          onclick: () => go({ page: 'games', kind: null }),
        },
      ],
    },
    {
      label: 'Éditeur',
      icon: 'scissors',
      active: route.page === 'editor',
      onclick: () => go({ page: 'editor', kind: null }),
    },
    {
      label: 'Réglages',
      icon: 'gear',
      bottom: true,
      active: route.page === 'settings',
      onclick: () => go({ page: 'settings', kind: null }),
      ...(route.page === 'settings' && settingsSections ? { children: settingsSections } : {}),
    },
  ]
}
