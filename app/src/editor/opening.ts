// The media the library is about to open in the editor: its thumbnail and
// kind are known there, long before the editor has read the file. The scene
// of the wait (`Opening.svelte`) shows them.

import { thumbUrl } from '../lib/api'
import type { MediaItem, MediaKind } from '../lib/types'

export interface Opened {
  kind: MediaKind
  /// Its thumbnail, already in the cache of the window most of the time.
  picture: string
}

let last: { id: number; opened: Opened } | null = null

/// « Edit » is asked, or would be, on `item`.
export function aboutToEdit(item: MediaItem): void {
  last = { id: item.id, opened: { kind: item.kind, picture: thumbUrl(item) } }
}

/// What is known of the media `id`; `null` when it was asked from elsewhere
/// (a notification).
export function openedAs(id: number | null): Opened | null {
  return last !== null && last.id === id ? last.opened : null
}
