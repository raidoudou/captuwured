// A game taken out of the detection from its tile: its executable added to
// `[detection] exclude` (Settings › Detection), or taken back out. An
// excluded executable is never a game, its profile included.

import { settingsGet, settingsSave } from '../lib/api'
import type { Config } from '../lib/types'

/// The file name of `exe` (a path or a name alone), as the core compares it.
const key = (exe: string) => exe.trim().split(/[\\/]/).pop()!.trim().toLowerCase()

/// Whether `exe` is in `exclude`, whatever the case.
export function isExcluded(exclude: readonly string[], exe: string): boolean {
  const wanted = key(exe)
  return exclude.some((x) => key(x) === wanted)
}

/// `config` with `exe` excluded (added once, by its file name) or no longer
/// (every spelling of it removed).
export function withExclusion(config: Config, exe: string, excluded: boolean): Config {
  const name = exe.trim().split(/[\\/]/).pop()!.trim()
  const others = config.detection.exclude.filter((x) => key(x) !== key(exe))
  const exclude = excluded ? [...others, name] : others
  return { ...config, detection: { ...config.detection, exclude } }
}

/// The exclusions as saved (none when the settings cannot be read).
export async function readExclusions(): Promise<string[]> {
  try {
    return (await settingsGet()).config?.detection.exclude ?? []
  } catch {
    return []
  }
}

/// Saves `exe` excluded or not, on the settings as they are on disk; the
/// exclusions saved.
export async function saveExclusion(exe: string, excluded: boolean): Promise<string[]> {
  const view = await settingsGet()
  if (!view.config) throw new Error(view.error ?? 'config.toml')
  const saved = await settingsSave(withExclusion(view.config, exe, excluded), view.autostart, false)
  return saved.config?.detection.exclude ?? []
}
