// The update of the app, shared by the bar of the main window (UpdateBar)
// and Settings › General: the version found (at start, by the core, or by
// « Check now »), its download, what failed. One state for the window.

import { appUpdateCheck, appUpdateGet, appUpdateInstall, onAppUpdate, onAppUpdateProgress } from '../lib/api'
import type { AppUpdate, UpdateProgress } from '../lib/types'

/// What the last check said: not run, running, nothing newer, or failed.
export type CheckState = 'idle' | 'checking' | 'latest' | 'failed'

export const appUpdate = $state<{
  found: AppUpdate | null
  check: CheckState
  /// The download, once « Install » is clicked.
  progress: UpdateProgress | null
  installing: boolean
  error: string | null
  /// The bar closed: it comes back with the next version found.
  dismissed: string | null
}>({ found: null, check: 'idle', progress: null, installing: false, error: null, dismissed: null })

let started = false

/// Reads the update found at start and follows the next ones. Once.
export function followAppUpdate(): void {
  if (started) return
  started = true
  appUpdateGet()
    .then((found) => found && (appUpdate.found = found))
    .catch(() => {})
  void onAppUpdate((found) => (appUpdate.found = found))
  void onAppUpdateProgress((progress) => (appUpdate.progress = progress))
}

export async function checkAppUpdate(): Promise<void> {
  appUpdate.check = 'checking'
  appUpdate.error = null
  try {
    const found = await appUpdateCheck()
    appUpdate.found = found
    appUpdate.check = found ? 'idle' : 'latest'
  } catch (e) {
    appUpdate.error = String(e)
    appUpdate.check = 'failed'
  }
}

/// Downloads and installs: on success the app closes, the installer
/// starts the new version.
export async function installAppUpdate(): Promise<void> {
  appUpdate.installing = true
  appUpdate.error = null
  appUpdate.progress = null
  try {
    await appUpdateInstall()
  } catch (e) {
    appUpdate.error = String(e)
    appUpdate.installing = false
  }
}

/// The share of the download done, 0 to 1; null while the size is unknown.
export function downloadShare(progress: UpdateProgress | null): number | null {
  if (!progress?.total) return null
  return Math.min(1, progress.downloaded / progress.total)
}
