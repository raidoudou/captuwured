// A style tried in Settings › Appearance: shown at once, and back to the
// one before after `TRIAL_SECONDS` without an answer, so a style that made
// the app unreadable undoes itself.

import type { StyleSetting } from './style'

export const TRIAL_SECONDS = 15

export type StyleTrial = {
  /// Whole seconds before going back (rounded up).
  secondsLeft(): number
  /// The style tried stays (`onEnd(true)`).
  keep(): void
  /// Back to the style before (`onEnd(false)`).
  goBack(): void
  /// Stops the countdown, nothing applied (the page goes away).
  dispose(): void
}

export function startTrial(opts: {
  previous: StyleSetting
  next: StyleSetting
  apply: (s: StyleSetting) => void
  onEnd: (kept: boolean) => void
  now?: () => number
}): StyleTrial {
  const now = opts.now ?? (() => Date.now())
  const end = now() + TRIAL_SECONDS * 1000
  let over = false
  const finish = (kept: boolean) => {
    if (over) return
    over = true
    clearTimeout(timer)
    if (!kept) opts.apply(opts.previous)
    opts.onEnd(kept)
  }
  opts.apply(opts.next)
  const timer = setTimeout(() => finish(false), TRIAL_SECONDS * 1000)
  return {
    secondsLeft: () => (over ? 0 : Math.max(0, Math.ceil((end - now()) / 1000))),
    keep: () => finish(true),
    goBack: () => finish(false),
    dispose() {
      over = true
      clearTimeout(timer)
    },
  }
}
