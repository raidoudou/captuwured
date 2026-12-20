// A theme picked spreads from where it was picked: the new colours grow as
// a circle from the control over the whole window (View Transitions of
// WebView2). Without them, or with reduced motion, the theme just changes.

const DURATION_MS = 650
const CLASS = 'theme-reveal'

type Transitioning = Document & {
  startViewTransition?: (change: () => void) => { ready: Promise<void>; finished: Promise<void> }
}

/// The circle that covers the window from (`x`, `y`): to its farthest corner.
export function revealRadius(x: number, y: number, width: number, height: number): number {
  return Math.hypot(Math.max(x, width - x), Math.max(y, height - y))
}

/// Runs `change` (which must show the new theme before it returns), the new
/// theme revealed from the middle of `from` (none: the middle of the window).
export function revealTheme(change: () => void, from?: Element | null): void {
  const doc = document as Transitioning
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches
  if (!doc.startViewTransition || still) {
    change()
    return
  }
  const box = from?.getBoundingClientRect()
  const x = box ? box.left + box.width / 2 : innerWidth / 2
  const y = box ? box.top + box.height / 2 : innerHeight / 2
  const radius = revealRadius(x, y, innerWidth, innerHeight)
  const root = document.documentElement
  root.classList.add(CLASS)
  const transition = doc.startViewTransition(change)
  transition.ready
    .then(() => {
      root.animate(
        { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${radius}px at ${x}px ${y}px)`] },
        { duration: DURATION_MS, easing: 'cubic-bezier(0.4, 0, 0.2, 1)', pseudoElement: '::view-transition-new(root)' },
      )
    })
    .catch(() => {})
  transition.finished.finally(() => root.classList.remove(CLASS)).catch(() => {})
}
