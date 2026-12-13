// "Near the screen" for the thumbnails: `loading="lazy"` alone is not
// enough. When the grid moves a group (a delete that changes which game
// has the most recent media), Chromium loads the lazy images of the moved
// cards at once: thousands of thumbnails asked for, and made by the core,
// for nothing. The card itself is watched instead (it has its size even
// while `content-visibility` skips its content), by one observer per
// scrolling area (the one marked `data-near-root`): a margin only widens
// the root, not the clip of a scrolling area inside it.

/// How far from the visible area a thumbnail is already asked for.
const MARGIN = '600px 0px'

const observers = new WeakMap<Element, IntersectionObserver>()
const callbacks = new WeakMap<Element, () => void>()

function observerOf(root: Element | null): IntersectionObserver {
  const key = root ?? document.documentElement
  let observer = observers.get(key)
  if (!observer) {
    const created = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue
          created.unobserve(entry.target)
          callbacks.get(entry.target)?.()
          callbacks.delete(entry.target)
        }
      },
      { root, rootMargin: MARGIN },
    )
    observers.set(key, created)
    observer = created
  }
  return observer
}

/// Svelte action: calls `onnear` once, the first time `node` comes near
/// the visible part of its scrolling area.
export function nearScreen(node: Element, onnear: () => void) {
  const observer = observerOf(node.closest('[data-near-root]'))
  callbacks.set(node, onnear)
  observer.observe(node)
  return {
    destroy() {
      callbacks.delete(node)
      observer.unobserve(node)
    },
  }
}
