// Whether a style left the app usable: the parts without which the user
// could not leave it (the navigation, its Settings entry, the window
// buttons) must be there, of some size, in the window, visible, and the
// first thing under the pointer at their centre. A style that fails is
// undone (`style.ts`).

/// The parts every style must leave usable.
export const ESSENTIAL_PARTS = ['nav', 'nav-settings', 'window-controls'] as const

/// The parts to check now: the essential ones, and the banner of a style
/// on trial while it shows (it is the way out).
export function partsToCheck(doc: Pick<Document, 'querySelector'>): string[] {
  return doc.querySelector('[data-part="style-trial"]') ? [...ESSENTIAL_PARTS, 'style-trial'] : [...ESSENTIAL_PARTS]
}

export type PartProbe = {
  part: string
  found: boolean
  width: number
  height: number
  /// Its centre is inside the window.
  inView: boolean
  /// Not hidden by `display`, `visibility` or `opacity`.
  visible: boolean
  /// The element at its centre is the part or inside it.
  hitsItself: boolean
}

/// The parts failing, in the order probed.
export function healthFailures(probes: PartProbe[]): string[] {
  return probes
    .filter((p) => !p.found || p.width <= 0 || p.height <= 0 || !p.inView || !p.visible || !p.hitsItself)
    .map((p) => p.part)
}

/// Probes `parts` in `doc` (the first element of each part).
export function probeParts(doc: Document, parts: readonly string[]): PartProbe[] {
  const view = doc.defaultView
  return parts.map((part) => {
    const element = doc.querySelector(`[data-part="${part}"]`)
    if (!element) {
      return { part, found: false, width: 0, height: 0, inView: false, visible: false, hitsItself: false }
    }
    const box = element.getBoundingClientRect()
    const x = box.left + box.width / 2
    const y = box.top + box.height / 2
    const inView = !!view && x >= 0 && y >= 0 && x < view.innerWidth && y < view.innerHeight
    const hit = inView ? doc.elementFromPoint(x, y) : null
    return {
      part,
      found: true,
      width: box.width,
      height: box.height,
      inView,
      visible: element.checkVisibility({ opacityProperty: true, visibilityProperty: true }),
      hitsItself: !!hit && (hit === element || element.contains(hit)),
    }
  })
}

/// Two animation frames: the style is laid out and painted. A hidden window
/// draws no frame: the layout is checked after `fallbackMs` all the same.
export function afterTwoFrames(fallbackMs = 500): Promise<void> {
  return new Promise((resolve) => {
    const timer = setTimeout(resolve, fallbackMs)
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        clearTimeout(timer)
        resolve()
      }),
    )
  })
}
