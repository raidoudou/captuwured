// "Near the screen" for the thumbnails: `loading="lazy"` alone is not
// enough. When the grid moves a group (a delete that changes which game
// has the most recent media), Chromium loads the lazy images of the moved
// cards at once: thousands of thumbnails asked for, and made by the core,
// for nothing. The card itself is watched instead (it has its size even
// while `content-visibility` skips its content), by one observer per
// scrolling area (the one marked `data-near-root`): a margin only widens
// the root, not the clip of a scrolling area inside it. The observer is
// disconnected when the last card of its area goes.

/// How far from the visible area a thumbnail is already asked for.
const MARGIN = '600px 0px'

type Watcher = { observer: IntersectionObserver; count: number }

const watchers = new Map<Element, Watcher>()
const callbacks = new WeakMap<Element, (near: boolean) => void>()

function watcherOf(root: Element | null): [Element, Watcher] {
  const key = root ?? document.documentElement
  let watcher = watchers.get(key)
  if (!watcher) {
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) callbacks.get(entry.target)?.(entry.isIntersecting)
      },
      { root, rootMargin: MARGIN },
    )
    watcher = { observer, count: 0 }
    watchers.set(key, watcher)
  }
  return [key, watcher]
}

/// Svelte action: `onchange(true)` each time `node` comes near the visible
/// part of its scrolling area, `onchange(false)` each time it goes away.
export function nearScreen(node: Element, onchange: (near: boolean) => void) {
  const [key, watcher] = watcherOf(node.closest('[data-near-root]'))
  callbacks.set(node, onchange)
  watcher.observer.observe(node)
  watcher.count++
  return {
    update(next: (near: boolean) => void) {
      callbacks.set(node, next)
    },
    destroy() {
      callbacks.delete(node)
      watcher.observer.unobserve(node)
      if (--watcher.count === 0) {
        watcher.observer.disconnect()
        watchers.delete(key)
      }
    },
  }
}
