// The navigation column of the window: what it lists for the page shown.

import type { NavEntry } from '../lib/AppFrame.svelte'
import type { MediaKind, Page } from '../lib/types'

/// Where the window is: its page and, for the library, the kind of media
/// it lists (`null`: all). `reset`: asked by « Bibliothèque », whose
/// library comes back without its filters Jeu, Type and Date.
export type Route = { page: Page; kind: MediaKind | null; reset?: boolean }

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
      active: library || route.page === 'games',
      onclick: () => go({ page: 'library', kind: null, reset: true }),
      children: [
        view('Tout', null),
        view('Clips', 'clip'),
        view('Screenshots', 'screenshot'),
        {
          label: 'Jeux',
          icon: 'game',
          active: route.page === 'games',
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
