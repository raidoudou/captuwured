// What the selection allows, without the page: the entries of the context
// menu, the media « Éditer » acts on, and its key.

import type { MediaItem } from '../lib/types'

type Media = Pick<MediaItem, 'id' | 'kind'>

export type Action = 'open' | 'edit' | 'share' | 'rename' | 'assign' | 'reveal' | 'export' | 'delete'

/// The media selected alone (a clip, or a screenshot for the screenshot
/// editor); else `null`.
export function editTarget(selection: readonly Media[]): number | null {
  return selection.length === 1 ? selection[0].id : null
}

/// The actions of the selection, in the order of the menu: one media is
/// opened, edited, renamed and exported in another picture format (a
/// screenshot only); any are shared (together), given to a game, revealed
/// and deleted.
export function actionsFor(selection: readonly Media[]): Action[] {
  if (!selection.length) return []
  if (selection.length > 1) return ['share', 'assign', 'reveal', 'delete']
  const edit: Action[] = editTarget(selection) !== null ? ['edit'] : []
  const exportAs: Action[] = selection[0].kind === 'screenshot' ? ['export'] : []
  return ['open', ...edit, 'share', 'rename', 'assign', 'reveal', ...exportAs, 'delete']
}

/// `E` (Shift or not, no other modifier): the media to edit, if any. A key
/// held (its repeats) opens it once.
export function editShortcut(
  event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'altKey' | 'metaKey' | 'repeat'>,
  selection: readonly Media[],
): number | null {
  if (event.repeat) return null
  if (event.key.toLowerCase() !== 'e' || event.ctrlKey || event.altKey || event.metaKey) return null
  return editTarget(selection)
}
