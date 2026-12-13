// The contract between the core and the front: the fixtures are written by
// the Rust test `commands::contract` (`UPDATE_FIXTURES=1 cargo test -p
// raidtech-clipper`) from the Rust types serialized. Here they are checked
// against `types.ts`: their shape at type level (`npm run check` and the
// Vitest transform), the values of the unions at run time.

import { describe, expect, it } from 'vitest'

import * as api from './api'
import config from './fixtures/config.json'
import deleteResult from './fixtures/delete_result.json'
import engineStatus from './fixtures/engine_status.json'
import gameCount from './fixtures/game_count.json'
import libraryChange from './fixtures/library_change.json'
import mediaItem from './fixtures/media_item.json'
import moveProgress from './fixtures/move_progress.json'
import moveReport from './fixtures/move_report.json'
import profilesView from './fixtures/profiles_view.json'
import libraryRescan from './fixtures/library_rescan.json'
import settingsView from './fixtures/settings_view.json'
import { MOCK_MEDIA_COUNT } from './mock'
import type {
  Codec,
  Config,
  DeleteResult,
  EngineStatus,
  GameCount,
  LibraryChange,
  MediaItem,
  MediaKind,
  MoveProgress,
  MoveReport,
  ProfilesView,
  Resolution,
  LibraryRescan,
  SettingsView,
  Theme,
  Track,
  UploadStatus,
} from './types'

/// `T` with its string unions widened to `string`, as TypeScript types an
/// imported JSON file: what a fixture must satisfy. The unions themselves
/// are checked at run time below.
type Loose<T> = T extends string
  ? string
  : T extends (infer U)[]
    ? Loose<U>[]
    : T extends object
      ? { [K in keyof T]: Loose<T[K]> }
      : T

// Type-level part: a missing field, a wrong type or a misnamed field of a
// fixture fails `npm run check`.
const fixtures = {
  config: config satisfies Loose<Config>,
  deleteResult: deleteResult satisfies Loose<DeleteResult>,
  engineStatus: engineStatus satisfies Loose<EngineStatus>,
  gameCount: gameCount satisfies Loose<GameCount[]>,
  libraryChange: libraryChange satisfies Loose<LibraryChange>,
  mediaItem: mediaItem satisfies Loose<MediaItem>,
  moveProgress: moveProgress satisfies Loose<MoveProgress>,
  moveReport: moveReport satisfies Loose<MoveReport>,
  profilesView: profilesView satisfies Loose<ProfilesView>,
  libraryRescan: libraryRescan satisfies Loose<LibraryRescan>,
  settingsView: settingsView satisfies Loose<SettingsView>,
}

/// The fields of the type `T` a fixture must have, no more, no less.
type Keys<T> = { [K in keyof Required<T>]: true }

function expectKeys<T>(value: object, keys: Keys<T>): void {
  expect(Object.keys(value).sort()).toEqual(Object.keys(keys).sort())
}

const MEDIA_KINDS: MediaKind[] = ['clip', 'screenshot']
const UPLOAD_STATUSES: UploadStatus[] = ['none', 'queued', 'uploading', 'done', 'failed']
const CODECS: Codec[] = ['hevc', 'h264', 'av1']
const TRACKS: Track[] = ['mix', 'game', 'voice', 'mic', 'gvm']
const RESOLUTIONS: Resolution[] = ['native', '720p', '1080p', '1440p', '2160p']
const THEMES: Theme[] = ['system', 'light', 'dark']

function expectMedia(item: Loose<MediaItem>): void {
  expectKeys<MediaItem>(item, {
    id: true,
    path: true,
    name: true,
    game: true,
    kind: true,
    taken_at: true,
    duration_ms: true,
    bytes: true,
    width: true,
    height: true,
    hdr: true,
    upload_status: true,
    share_url: true,
    mtime_ms: true,
  })
  expect(MEDIA_KINDS).toContain(item.kind)
  expect(UPLOAD_STATUSES).toContain(item.upload_status)
  expect(item.taken_at).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/)
}

describe('fixtures of the core', () => {
  it('a media item', () => {
    expectMedia(fixtures.mediaItem)
    expect(fixtures.mediaItem.kind).toBe('clip')
    for (const item of [...fixtures.libraryRescan.added, ...fixtures.libraryRescan.updated]) {
      expectMedia(item)
    }
    for (const item of fixtures.libraryChange.added) expectMedia(item)
  })

  it('the default settings', () => {
    const view = fixtures.settingsView
    expectKeys<SettingsView>(view, {
      config: true,
      error: true,
      config_file: true,
      library_dir: true,
      autostart: true,
      stale: true,
    })
    expect(view.stale).toBe(false)
    const profile = view.config.profile
    expect(profile.codec).toBe('hevc')
    expect(profile.resolution).toBe('native')
    expect(profile.bitrate_mbps).toBe('auto')
    expect(profile.tracks).toEqual(['mix', 'game', 'voice', 'mic', 'gvm'])
    expect(view.config.ui.theme).toBe('system')
    expect(view.config.library_dir).toBeNull()
    expect(view.error).toBeNull()
  })

  it('the settings sent with config-changed', () => {
    expectKeys<Config>(fixtures.config, {
      library_dir: true,
      feedback_sound: true,
      hotkeys: true,
      screenshots: true,
      detection: true,
      profile: true,
      ui: true,
    })
    expect(THEMES).toContain(fixtures.config.ui.theme)
    expect(fixtures.config.hotkeys.clip).toBe('Ctrl+Shift+F10')
    for (const track of fixtures.config.profile.tracks) expect(TRACKS).toContain(track)
  })

  it('a game profile leaves its unset keys out', () => {
    const [profile] = fixtures.profilesView.profiles
    expect(profile.overrides).toEqual({
      bitrate_mbps: 80,
      codec: 'h264',
      fps: 120,
      hotsampling: true,
      resolution: '1440p',
    })
    expect(CODECS).toContain(profile.overrides.codec)
    expect(RESOLUTIONS).toContain(profile.overrides.resolution)
    expect(fixtures.profilesView.warnings).toHaveLength(1)
  })

  it('the state of the engine', () => {
    const status = fixtures.engineStatus
    expectKeys<EngineStatus>(status, {
      running: true,
      error: true,
      game: true,
      game_exe: true,
      buffer: true,
      pending_settings: true,
    })
    expect(CODECS).toContain(status.buffer.codec)
  })

  it('deleting, moving, rescanning', () => {
    expect(fixtures.deleteResult.kept[0]).toEqual({ id: 43, reason: 'the file is open in another program' })
    expect(fixtures.moveProgress.moved?.id).toBe(42)
    expect(fixtures.moveReport.failed[0]).toHaveLength(2)
    expectKeys<LibraryRescan>(fixtures.libraryRescan, {
      added: true,
      updated: true,
      removed: true,
      parts_deleted: true,
      root_missing: true,
      kept_offline: true,
      incomplete: true,
      skipped: true,
    })
    expect(fixtures.libraryRescan.root_missing).toBe(false)
    expect(fixtures.libraryRescan.kept_offline).toBe(2)
    expect(fixtures.libraryRescan.incomplete).toEqual(['Elden Ring'])
    expect(fixtures.libraryRescan.skipped).toBe(false)
    expectKeys<LibraryChange>(fixtures.libraryChange, {
      added: true,
      updated: true,
      removed: true,
      reset: true,
      root_missing: true,
    })
    expect(fixtures.libraryChange.reset).toBe(false)
    expect(fixtures.libraryChange.root_missing).toBe(false)
    expect(fixtures.gameCount.map((g) => g.game)).toEqual(['Bureau', 'Star Citizen'])
  })
})

describe('outside Tauri, the fake backend answers', () => {
  it('is not Tauri here', () => {
    expect(api.isTauri()).toBe(false)
  })

  it('with a large library and its thumbnails', async () => {
    const items = await api.libraryList()
    expect(items).toHaveLength(MOCK_MEDIA_COUNT)
    expect(api.thumbUrl(items[0])).toMatch(/^data:image\/svg\+xml,/)
    const screenshots = await api.libraryList({ kind: 'screenshot', search: 'star' })
    expect(screenshots.length).toBeGreaterThan(0)
    expect(screenshots.every((i) => i.kind === 'screenshot' && i.game === 'Star Citizen')).toBe(true)
    const games = await api.libraryGames()
    expect(games.reduce((sum, g) => sum + g.count, 0)).toBe(MOCK_MEDIA_COUNT)
  })

  it('with the fixtures for the settings and their events', async () => {
    const view = await api.settingsGet()
    expect(view).toEqual(settingsView)
    const seen: Config[] = []
    const unlisten = await api.onConfigChanged((c) => seen.push(c))
    const changed = { ...view.config!, feedback_sound: false }
    await api.settingsSave(changed, true, false)
    unlisten()
    await api.settingsSave(view.config!, false, false)
    expect(seen).toEqual([changed])
  })

  it('with the errors of the core', async () => {
    await expect(
      api.hotkeysCheck({ clip: 'Alt+F10', screenshot: 'Alt+F10', toggle_buffer: 'Alt+F9' }),
    ).rejects.toMatch('screenshot')
    await expect(api.profileSave({ exe: 'None.exe', name: null, overrides: {}, file: '' })).rejects.toBe(
      'Aucun profil pour None.exe',
    )
    const profile = await api.profileAdd('C:\\Games\\Game.exe', 'Le Jeu')
    expect(profile.exe).toBe('Game.exe')
  })
})
