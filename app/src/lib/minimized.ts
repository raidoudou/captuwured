import { getCurrentWindow } from '@tauri-apps/api/window'

import { isTauri } from './api'

/// Tells `callback` when the window is minimised, and when it is back: for
/// its page it stays visible (`document.hidden` does not change). Answers how
/// to stop.
export function onMinimized(callback: (minimized: boolean) => void): () => void {
  if (!isTauri()) return () => {}
  const window = getCurrentWindow()
  const warn = (e: unknown) => console.warn('is_minimized:', e)
  const unlisten = window.onResized(() => void window.isMinimized().then(callback, warn))
  return () => void unlisten.then((stop) => stop(), warn)
}