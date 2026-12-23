// A card that joins a grid already shown (a clip just saved, a filter
// lifted) grows into its place. The cards that come with the grid do not:
// a transition of Svelte is local, it only plays for the change of its own
// list.

import type { TransitionConfig } from 'svelte/transition'

/// More at once is another list, not arrivals: no motion, and no cost.
export const AT_ONCE = 24

let batch = 0

export function arrive(node: Element): TransitionConfig {
  if (batch++ === 0) queueMicrotask(() => (batch = 0))
  const still =
    typeof node.animate !== 'function' ||
    typeof matchMedia !== 'function' ||
    matchMedia('(prefers-reduced-motion: reduce)').matches
  if (still || batch > AT_ONCE) return { duration: 0 }
  return {
    duration: 280,
    easing: (x) => 1 - (1 - x) ** 4,
    css: (t) => `opacity: ${t}; scale: ${0.92 + 0.08 * t}`,
  }
}
