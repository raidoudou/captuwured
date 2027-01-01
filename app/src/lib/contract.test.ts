// The contract between the core and the front: the fixtures are written by
// the Rust test `commands::contract` (`UPDATE_FIXTURES=1 cargo test -p
// captuwured`) from the Rust types serialized. Here they are checked
// against `types.ts`: their shape at type level (`npm run check` and the
// Vitest transform), the values of the unions at run time.

import { describe, expect, it } from 'vitest'

import * as api from './api'
import addonFilePreview from './fixtures/addon_file_preview.json'
import addonsInstalled from './fixtures/addons_installed.json'
import addonsStore from './fixtures/addons_store.json'
import addonsThemes from './fixtures/addons_themes.json'
import appUpdate from './fixtures/app_update.json'
import appUpdateProgress from './fixtures/app_update_progress.json'
import audioDevices from './fixtures/audio_devices.json'
import assignResult from './fixtures/assign_result.json'
import commandError from './fixtures/command_error.json'
import config from './fixtures/config.json'
import deleteResult from './fixtures/delete_result.json'
import editState from './fixtures/edit-state.json'
import editorView from './fixtures/editor_view.json'
import exportPlan from './fixtures/export_plan.json'
import gameTiles from './fixtures/game_tiles.json'
import engineStatus from './fixtures/engine_status.json'
import gameCount from './fixtures/game_count.json'
import imageEditorView from './fixtures/image_editor_view.json'
import imageExport from './fixtures/image_export.json'
import languageView from './fixtures/language_view.json'
import libraryChange from './fixtures/library_change.json'
import mediaItem from './fixtures/media_item.json'
import moveProgress from './fixtures/move_progress.json'
import moveReport from './fixtures/move_report.json'
import presets from './fixtures/presets.json'
import runningPrograms from './fixtures/running_programs.json'
import profilesView from './fixtures/profiles_view.json'
import libraryRescan from './fixtures/library_rescan.json'
import looksView from './fixtures/looks_view.json'
import recapEvent from './fixtures/recap_event.json'
import cleaning from './fixtures/cleaning.json'
import periodRecap from './fixtures/period_recap.json'
import session from './fixtures/session.json'
import sessions from './fixtures/sessions.json'
import settingsView from './fixtures/settings_view.json'
import shareEvent from './fixtures/share_event.json'
import shareItem from './fixtures/share_item.json'
import shareSettings from './fixtures/share_settings.json'
import shareStartFixture from './fixtures/share_start.json'
import shareStartManyFixture from './fixtures/share_start_many.json'
import shareBatchFixture from './fixtures/share_batch.json'
import sxcuPreviewFixture from './fixtures/sxcu_preview.json'
import youtubeDraftFixture from './fixtures/youtube_draft.json'
import youtubeStatusFixture from './fixtures/youtube_status.json'
import { MOCK_MEDIA_COUNT } from './mock'
import type {
  AddonOrigin,
  AddonType,
  AppUpdate,
  AssignResult,
  FileInstallPreview,
  InstalledAddon,
  InstalledView,
  StoreAddon,
  StoreAvailability,
  StoreView,
  ThemeChoice,
  ThemeTokensView,
  AudioCodec,
  AudioDevice,
  AudioDevicesView,
  CommandError,
  AudioMode,
  Codec,
  Config,
  Container,
  Cover,
  DeleteResult,
  EditorView,
  EditState,
  EngineStatus,
  ExeIcon,
  ExportPlan,
  FormatKind,
  HotkeyConfig,
  ImageEditorView,
  ImageEditState,
  GameCount,
  LanguageChoice,
  LanguageView,
  GameTile,
  LibraryChange,
  LooksView,
  MediaItem,
  MediaKind,
  MoveProgress,
  MoveReport,
  Preset,
  PresetAudio,
  PresetCodec,
  ProfilesView,
  Quality,
  Resolution,
  LibraryRescan,
  RunningProgram,
  RecapEvent,
  CleaningRules,
  CleaningSuggestion,
  PeriodBucket,
  PeriodGame,
  PeriodRecap,
  SessionDetail,
  SessionGame,
  SessionStretch,
  SessionSummary,
  SettingsView,
  ShareBatch,
  ShareConfig,
  ShareItem,
  ShareManyResult,
  ShareSettingsView,
  ShareStartResult,
  ShareStage,
  Theme,
  Track,
  SxcuPreview,
  UpdateProgress,
  UploaderView,
  YoutubeDraft,
  YoutubeStatus,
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
  addonFilePreview: addonFilePreview satisfies Loose<FileInstallPreview>,
  addonsInstalled: addonsInstalled satisfies Loose<InstalledView>,
  addonsStore: addonsStore satisfies Loose<StoreView>,
  addonsThemes: addonsThemes satisfies Loose<ThemeChoice[]>,
  appUpdate: appUpdate satisfies Loose<AppUpdate>,
  appUpdateProgress: appUpdateProgress satisfies Loose<UpdateProgress>,
  assignResult: assignResult satisfies Loose<AssignResult>,
  commandError: commandError satisfies Loose<CommandError>,
  config: config satisfies Loose<Config>,
  deleteResult: deleteResult satisfies Loose<DeleteResult>,
  // Written by the tests of `clipper-edit`, not by `commands::contract`.
  editState: editState satisfies Loose<EditState>,
  editorView: editorView satisfies Loose<EditorView>,
  gameTiles: gameTiles satisfies Loose<GameTile[]>,
  cleaning: cleaning satisfies Loose<CleaningSuggestion[]>,
  periodRecap: periodRecap satisfies Loose<PeriodRecap>,
  session: session satisfies Loose<SessionDetail>,
  sessions: sessions satisfies Loose<SessionSummary[]>,
  recap_event: recapEvent satisfies Loose<RecapEvent>,
  exportPlan: exportPlan satisfies Loose<ExportPlan>,
  engineStatus: engineStatus satisfies Loose<EngineStatus>,
  gameCount: gameCount satisfies Loose<GameCount[]>,
  imageEditorView: imageEditorView satisfies Loose<ImageEditorView>,
  imageExport: imageExport satisfies string,
  languageView: languageView satisfies Loose<LanguageView>,
  libraryChange: libraryChange satisfies Loose<LibraryChange>,
  mediaItem: mediaItem satisfies Loose<MediaItem>,
  moveProgress: moveProgress satisfies Loose<MoveProgress>,
  moveReport: moveReport satisfies Loose<MoveReport>,
  presets: presets satisfies Loose<Preset[]>,
  looksView: looksView satisfies Loose<LooksView>,
  profilesView: profilesView satisfies Loose<ProfilesView>,
  audioDevices: audioDevices satisfies Loose<AudioDevicesView>,
  runningPrograms: runningPrograms satisfies Loose<RunningProgram[]>,
  libraryRescan: libraryRescan satisfies Loose<LibraryRescan>,
  settingsView: settingsView satisfies Loose<SettingsView>,
  shareItem: shareItem satisfies Loose<ShareItem>,
  shareEvent: shareEvent satisfies Loose<ShareItem>,
  shareSettings: shareSettings satisfies Loose<ShareSettingsView>,
  shareStart: shareStartFixture satisfies Loose<ShareStartResult>,
  shareStartMany: shareStartManyFixture satisfies Loose<ShareManyResult>,
  shareBatch: shareBatchFixture satisfies Loose<ShareBatch>,
  sxcuPreview: sxcuPreviewFixture satisfies Loose<SxcuPreview>,
  youtubeDraft: youtubeDraftFixture satisfies Loose<YoutubeDraft>,
  youtubeStatus: youtubeStatusFixture satisfies Loose<YoutubeStatus>,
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
const RESOLUTIONS: Resolution[] = ['native', '720p', '900p', '1080p', '1440p', '2160p']
const THEMES: Theme[] = ['auto', 'system-light', 'system-dark', 'captuwured-light', 'captuwured-dark']
const FORMAT_KINDS: FormatKind[] = ['original', 'vertical_crop', 'vertical_blur']
const AUDIO_MODES: AudioMode[] = ['original', 'separate']
const QUALITIES: Quality[] = ['fast', 'precise']
const CONTAINERS: Container[] = ['mp4', 'mkv', 'webm', 'gif', 'm4a']
const AUDIO_CODECS: AudioCodec[] = ['aac', 'opus']
const PRESET_CODECS: PresetCodec[] = ['same', 'h264', 'hevc']
const PRESET_AUDIOS: PresetAudio[] = ['all_tracks', 'mix_only']
const SHARE_STAGES: ShareStage[] = [
  'pending',
  'copying',
  'uploading',
  'linking',
  'publishing',
  'done',
  'failed',
  'cancelled',
]

function expectShareItem(item: Loose<ShareItem>): void {
  expectKeys<ShareItem>(item, {
    id: true,
    media_id: true,
    media_name: true,
    destination: true,
    destination_label: true,
    stage: true,
    progress: true,
    error: true,
    note: true,
    url: true,
    attempts: true,
    next_try_ms: true,
    updated_ms: true,
    public: true,
    waits_for_game: true,
    waits_for_account: true,
    can_cancel: true,
  })
  expect(typeof item.public).toBe('boolean')
  expect(typeof item.waits_for_game).toBe('boolean')
  expect(typeof item.waits_for_account).toBe('boolean')
  expect(typeof item.can_cancel).toBe('boolean')
  expect(SHARE_STAGES).toContain(item.stage)
  expect(item.destination).toMatch(/^(fireshare|discord|youtube|sxcu:.+)$/)
  expect(item.progress).toBeGreaterThanOrEqual(0)
  expect(item.progress).toBeLessThanOrEqual(1)
}

function expectEditState(state: Loose<EditState>): void {
  expectKeys<EditState>(state, {
    version: true,
    source: true,
    start_ms: true,
    end_ms: true,
    splits_ms: true,
    removed_ms: true,
    format: true,
    audio: true,
    quality: true,
    preset: true,
    container: true,
    look: true,
    look_name: true,
    fade_in_ms: true,
    fade_out_ms: true,
    normalize: true,
    speeds: true,
    overlays: true,
    frame_keys: true,
  })
  for (const key of state.frame_keys) expectKeys<EditState['frame_keys'][number]>(key, { at_ms: true, center_x: true })
  expectKeys<EditState['look']>(state.look, {
    exposure: true,
    contrast: true,
    saturation: true,
    vibrance: true,
    temperature: true,
    sharpness: true,
    vignette: true,
    grain: true,
  })
  for (const piece of state.speeds) expectKeys<EditState['speeds'][number]>(piece, { start_ms: true, speed: true })
  for (const overlay of state.overlays) {
    expectKeys<EditState['overlays'][number]>(overlay, { content: true, x: true, y: true, width: true, opacity: true })
    expect(['text', 'image', 'game_date']).toContain(overlay.content.kind)
  }
  expect(state.version).toBe(1)
  expect(CONTAINERS).toContain(state.container)
  expectKeys<EditState['source']>(state.source, { bytes: true, mtime_ms: true, duration_ms: true })
  expect(FORMAT_KINDS).toContain(state.format.kind)
  expectKeys<EditState['audio']>(state.audio, { mode: true, mix: true, game: true, voice: true, mic: true })
  expect(AUDIO_MODES).toContain(state.audio.mode)
  expect(state.audio.mix).toEqual({ gain: 1, muted: false })
  expect(QUALITIES).toContain(state.quality)
}

function expectPreset(preset: Loose<Preset>): void {
  expectKeys<Preset>(preset, {
    name: true,
    format: true,
    width: true,
    height: true,
    codec: true,
    video_bitrate_bps: true,
    max_duration_s: true,
    max_size_mb: true,
    audio: true,
    own: true,
  })
  expect(FORMAT_KINDS).toContain(preset.format)
  expect(PRESET_CODECS).toContain(preset.codec)
  expect(PRESET_AUDIOS).toContain(preset.audio)
}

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
    favourite: true,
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
    expect(view.config.ui.theme).toBe('auto')
    expect(view.config.ui.language).toBe('system')
    expect(view.config.library_dir).toBeNull()
    expect(view.error).toBeNull()
  })

  it('the language and its catalog (language_get, language-changed)', () => {
    const view = fixtures.languageView
    expectKeys<LanguageView>(view, { code: true, system: true, languages: true, catalog: true, fallback: true, anti_uwu: true })
    for (const choice of view.languages) expectKeys<LanguageChoice>(choice, { code: true, name: true })
    expect(view.languages.map((l) => l.code)).toEqual(['en', 'fr'])
    for (const texts of [view.catalog, view.fallback]) {
      for (const text of Object.values(texts)) expect(typeof text).toBe('string')
    }
  })

  it('the settings sent with config-changed', () => {
    expectKeys<Config>(fixtures.config, {
      library_dir: true,
      feedback_sound: true,
      hotkeys: true,
      screenshots: true,
      detection: true,
      audio: true,
      profile: true,
      share: true,
      ui: true,
      sessions: true,
      cleaning: true,
      remote: true,
      addons: true,
    })
    expect(fixtures.config.remote).toEqual({ enabled: true })
    expect(fixtures.config.audio).toEqual({ input: null, input_name: null, output: null, output_name: null })
    expectKeys<CleaningRules>(fixtures.config.cleaning, { duplicates: true, poor: true, old_months: true, large_mb: true })
    expect(fixtures.config.addons).toEqual({ check_updates: true })
    expectKeys<ShareConfig>(fixtures.config.share, {
      default_destination: true,
      fireshare_url: true,
      fireshare_user: true,
      discord_limit_mib: true,
      upload_limit_mbps: true,
      public_ok: true,
      youtube_channel: true,
      youtube_visibility: true,
    })
    expect(THEMES).toContain(fixtures.config.ui.theme)
    expect(fixtures.config.hotkeys.clip).toBe('Ctrl+Shift+F10')
    expectKeys<HotkeyConfig>(fixtures.config.hotkeys, {
      clip: true,
      screenshot: true,
      toggle_buffer: true,
      hotsample_x2: true,
      hotsample_x3: true,
      hotsample_x4: true,
    })
    // One enlarged screenshot hotkey per factor (Alt+F4 skipped): no
    // profile setting.
    expect([fixtures.config.hotkeys.hotsample_x2, fixtures.config.hotkeys.hotsample_x3, fixtures.config.hotkeys.hotsample_x4]).toEqual(['Alt+F2', 'Alt+F3', 'Alt+F5'])
    expect(fixtures.config.hotkeys).not.toHaveProperty('hotsample_screenshot')
    expect(fixtures.config.profile).not.toHaveProperty('hotsampling')
    expect(fixtures.config.profile).not.toHaveProperty('hotsampling_factor')
    for (const track of fixtures.config.profile.tracks) expect(TRACKS).toContain(track)
  })

  it('a game profile leaves its unset keys out', () => {
    const [profile] = fixtures.profilesView.profiles
    expect(profile.overrides).toEqual({
      bitrate_mbps: 80,
      codec: 'h264',
      fps: 120,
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
    expectKeys<DeleteResult>(fixtures.deleteResult, { deleted: true, kept: true, undo: true })
    expect(fixtures.deleteResult.kept[0]).toEqual({ id: 43, reason: 'the file is open in another program' })
    expectKeys<AssignResult>(fixtures.assignResult, { moved: true, kept: true })
    for (const item of fixtures.assignResult.moved) expectMedia(item)
    expect(fixtures.assignResult.kept[0]).toEqual({ id: 43, reason: 'the file is open in another program' })
    for (const tile of fixtures.gameTiles) {
      expectKeys<GameTile>(tile, { game: true, count: true, bytes: true, latest: true, cover: true, exe: true, icon: true })
      if (tile.latest) expectMedia(tile.latest)
    }
    expectKeys<Cover>(fixtures.gameTiles[0].cover!, { key: true, mtime_ms: true })
    expectKeys<ExeIcon>(fixtures.gameTiles[0].icon!, { key: true, mtime_ms: true })
    expect(fixtures.gameTiles[1]).toMatchObject({ latest: null, cover: null, exe: null, icon: null })
    expectKeys<AudioDevicesView>(fixtures.audioDevices, { inputs: true, outputs: true })
    for (const device of [...fixtures.audioDevices.inputs, ...fixtures.audioDevices.outputs]) {
      expectKeys<AudioDevice>(device, { id: true, name: true })
    }
    for (const program of fixtures.runningPrograms) {
      expectKeys<RunningProgram>(program, { exe: true, title: true, current: true, icon: true })
    }
    expect(fixtures.runningPrograms.map((p) => p.current)).toEqual([true, false])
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

describe('fixtures of the sessions', () => {
  const summary = { id: true, start: true, end: true, seconds: true, games: true, clips: true, screenshots: true, covers: true } as const

  it('a session of the list, and its page', () => {
    for (const s of fixtures.sessions) {
      expectKeys<SessionSummary>(s, summary)
      s.covers.forEach(expectMedia)
      expectKeys<SessionGame>(s.games[0], { game: true, icon: true })
    }
    expectKeys<SessionDetail>(fixtures.session, { ...summary, stretches: true, media: true, copies: true })
    expectKeys<SessionStretch>(fixtures.session.stretches[0], { game: true, start: true, end: true, recorded: true })
    fixtures.session.media.forEach(expectMedia)
  })

  it('what the cleaning assistant proposes', () => {
    for (const s of fixtures.cleaning) {
      expectKeys<CleaningSuggestion>(s, { item: true, reasons: true, same_as: true })
      expectMedia(s.item)
      expectMedia(s.same_as)
    }
  })

  it('the recap of a period', () => {
    const recap = fixtures.periodRecap
    expectKeys<PeriodRecap>(recap, {
      kind: true,
      from: true,
      to: true,
      previous: true,
      next: true,
      seconds: true,
      played_since: true,
      days: true,
      games: true,
      clips: true,
      screenshots: true,
      favourites: true,
      hour: true,
      chart: true,
      biggest: true,
      media: true,
    })
    expectKeys<PeriodGame>(recap.games[0], { game: true, seconds: true, clips: true, screenshots: true, new: true, icon: true })
    expectKeys<PeriodBucket>(recap.chart[0], { start: true, end: true, seconds: true, captures: true, game: true })
    expectKeys<SessionSummary>(recap.biggest, summary)
    recap.media.forEach(expectMedia)
  })
})

describe('fixtures of the shares', () => {
  it('a line of the « Partages » panel, and the payload of share-changed', () => {
    expectShareItem(fixtures.shareItem)
    expect(fixtures.shareItem.stage).toBe('done')
    expect(fixtures.shareItem.url).toMatch(/^https:\/\//)
    expectShareItem(fixtures.shareEvent)
    expect(fixtures.shareEvent.stage).toBe('uploading')
    expect(fixtures.shareEvent.destination_label).toBe('catbox.moe')
  })

  it('« Partager » refused until the public warning of a ShareX host is accepted', () => {
    expectKeys<ShareStartResult>(fixtures.shareStart, { kind: true, share_id: true, url: true, name: true })
    expect(fixtures.shareStart).toEqual({ kind: 'needs_public_ok', share_id: null, url: null, name: 'catbox.moe' })
  })

  it('« Partager (n) »: a batch, and its end', () => {
    expectKeys<ShareManyResult>(fixtures.shareStartMany, { kind: true, batch: true, count: true, name: true })
    expect(fixtures.shareStartMany).toEqual({ kind: 'queued', batch: 4, count: 3, name: null })
    expectKeys<ShareBatch>(fixtures.shareBatch, {
      batch: true,
      done: true,
      failed: true,
      links: true,
      files: true,
      files_copied: true,
      album: true,
      album_url: true,
    })
    expect(fixtures.shareBatch.batch).toBe(fixtures.shareStartMany.batch)
    expect(fixtures.shareBatch.links.every((l) => l.startsWith('https://files.catbox.moe/'))).toBe(true)
  })

  it('the « Partage » section of the settings, without a secret value', () => {
    const view = fixtures.shareSettings
    expectKeys<ShareSettingsView>(view, {
      config: true,
      fireshare_token_set: true,
      fireshare_password_set: true,
      uploaders: true,
    })
    expectKeys<ShareConfig>(view.config, {
      default_destination: true,
      fireshare_url: true,
      fireshare_user: true,
      discord_limit_mib: true,
      upload_limit_mbps: true,
      public_ok: true,
      youtube_channel: true,
      youtube_visibility: true,
    })
    expect(typeof view.fireshare_token_set).toBe('boolean')
    for (const uploader of view.uploaders) {
      expectKeys<UploaderView>(uploader, { name: true, url: true, secrets: true, secrets_saved: true, addon: true })
      expect(uploader.url).not.toContain('?')
    }
    expect(view.uploaders[0].secrets).toEqual(['Authorization'])
    expect(view.uploaders[0].secrets_saved).toEqual(['Authorization'])
    expect(view.uploaders[0].addon).toBeNull()
    expect(view.uploaders[1].addon).toBe('Discord webhook')
  })

  it('the YouTube account, and what the dialog of a video starts with', () => {
    expectKeys<YoutubeStatus>(fixtures.youtubeStatus, { phase: true, channel: true, message: true })
    expect(['absent', 'signed_out', 'waiting', 'connected', 'sign_in_again']).toContain(fixtures.youtubeStatus.phase)
    const draft = fixtures.youtubeDraft
    expectKeys<YoutubeDraft>(draft, {
      title: true,
      description: true,
      visibility: true,
      sounds: true,
      sound: true,
      sound_missing: true,
      long: true,
    })
    expect(['public', 'unlisted', 'private']).toContain(draft.visibility)
    for (const sound of [...draft.sounds, draft.sound]) expect(['voices', 'everything', 'game']).toContain(sound)
  })

  it('the preview of a .sxcu before its import: names, never a value', () => {
    const preview = fixtures.sxcuPreview
    expectKeys<SxcuPreview>(preview, {
      name: true,
      host: true,
      method: true,
      body: true,
      secrets: true,
      builtin: true,
      replaces: true,
    })
    expect(preview.host).toMatch(/^https:\/\/[^/?#@]+$/)
    expect(['multipart', 'binary']).toContain(preview.body)
    expect(preview.secrets).toEqual(['Authorization'])
  })
})

describe('fixtures of the editor', () => {
  it('the edit settings of a clip', () => {
    expectEditState(fixtures.editState)
    expect(fixtures.editState.format).toEqual({ kind: 'vertical_crop', center_x: 0.625 })
    expect(fixtures.editState.preset).toBe('Vertical · rognage')
    expectEditState(fixtures.editorView.state)
    expect(fixtures.editorView.state.format).toEqual({ kind: 'original', crop: null })
    expect(fixtures.editorView.state.preset).toBeNull()
  })

  it('the looks', () => {
    const looks = fixtures.looksView.looks
    for (const look of looks) {
      expectKeys<LooksView['looks'][number]>(look, { name: true, label: true, builtin: true, values: true })
      expectKeys<EditState['look']>(look.values, {
        exposure: true,
        contrast: true,
        saturation: true,
        vibrance: true,
        temperature: true,
        sharpness: true,
        vignette: true,
        grain: true,
      })
    }
    expect(looks.map((l) => l.name)).toEqual(['Neutral', 'Vivid', 'Cinema', 'Cold', 'Warm', 'Black and white', 'Moody'])
    expect(looks.map((l) => l.builtin)).toEqual([true, true, true, true, true, true, false])
  })

  it('a clip loaded in the editor', () => {
    const view = fixtures.editorView
    expectKeys<EditorView>(view, {
      item: true,
      duration_ms: true,
      width: true,
      height: true,
      fps: true,
      codec: true,
      source_url: true,
      filmstrip_url: true,
      tracks: true,
      state: true,
      warning: true,
      presets: true,
    })
    expectMedia(view.item)
    expect(view.item.kind).toBe('clip')
    expect(view.fps).toEqual([60, 1])
    expect(CODECS).toContain(view.codec)
    expect(view.source_url).toMatch(/^http:\/\/edit\.localhost\/[0-9a-f]{16}\/source$/)
    expect(view.filmstrip_url).toMatch(/^http:\/\/edit\.localhost\/[0-9a-f]{16}\/filmstrip\.jpg$/)
    expect(view.tracks.map((t) => t.track)).toEqual(['mix', 'game', 'mic'])
    for (const track of view.tracks) {
      expectKeys<EditorView['tracks'][number]>(track, { track: true, url: true, waveform: true })
      expect(TRACKS).toContain(track.track)
      expect(track.url).toMatch(/^http:\/\/edit\.localhost\/[0-9a-f]{16}\/track-\d+\.m4a$/)
      expect(track.waveform.every((level) => Number.isInteger(level) && level >= 0 && level <= 255)).toBe(true)
    }
    expect(view.state.end_ms).toBe(view.duration_ms)
    expect(view.warning).toBeNull()
    expect(view.presets).toEqual(fixtures.presets)
  })

  it('a screenshot loaded in the screenshot editor', () => {
    const view = fixtures.imageEditorView
    expectKeys<ImageEditorView>(view, {
      id: true,
      name: true,
      width: true,
      height: true,
      url: true,
      state: true,
      looks: true,
      game: true,
      taken_at: true,
      warning: true,
    })
    expectKeys<ImageEditState>(view.state, {
      version: true,
      source: true,
      crop: true,
      blurs: true,
      look: true,
      look_name: true,
      overlays: true,
      scale: true,
      output: true,
    })
    expectKeys<ImageEditState['source']>(view.state.source, { bytes: true, mtime_ms: true, width: true, height: true })
    expect(view.state.version).toBe(1)
    expect(view.url).toMatch(/^http:\/\/edit\.localhost\/[0-9a-f]{16}\/screenshot\.jpg$/)
    expect([view.width, view.height]).toEqual([view.state.source.width, view.state.source.height])
    expect(['original', 'half', 'third', 'quarter', 'double']).toContain(view.state.scale)
    expect(['png', 'jpeg', 'webp']).toContain(view.state.output)
    expect(view.state.crop).toEqual({ x: 320, y: 0, w: 1920, h: 1080 })
    expect(view.state.blurs).toHaveLength(1)
    expect(view.looks).toEqual(fixtures.looksView.looks)
    expect(view.warning).toBeNull()
    // A JPEG or a WebP copy: its path.
    expect(fixtures.imageExport).toMatch(/\(edited\)\.webp$/)
  })

  it('the built-in presets, one per format, then one per format for Discord', () => {
    for (const preset of fixtures.presets) expectPreset(preset)
    expect(fixtures.presets.map((p) => p.format)).toEqual([...FORMAT_KINDS, ...FORMAT_KINDS])
    expect(fixtures.presets.map((p) => p.name)).toEqual([
      'Original',
      'Vertical · crop',
      'Vertical · blurred background',
      'Original · Discord',
      'Vertical · crop · Discord',
      'Vertical · blurred background · Discord',
    ])
    expect(fixtures.presets.map((p) => p.max_size_mb)).toEqual([null, null, null, 20, 20, 20])
    expect(fixtures.presets.every((p) => p.own === false)).toBe(true)
  })

  it('a load overtaken by another clip, told by its code', () => {
    expectKeys<CommandError>(fixtures.commandError, { code: true, message: true })
    expect(api.errorCode(fixtures.commandError)).toBe(api.EDITOR_OVERTAKEN)
    expect(api.errorText(fixtures.commandError)).toBe('Another clip was opened in the Editor')
    // A plain error: its text, no code.
    expect(api.errorCode('boom')).toBeNull()
    expect(api.errorText('boom')).toBe('boom')
  })

  it('the plan of an export', () => {
    const plan = fixtures.exportPlan
    expectKeys<ExportPlan>(plan, {
      quality: true,
      fast_allowed: true,
      segments_us: true,
      start_extra_ms: true,
      removals_dropped: true,
      duration_ms: true,
      width: true,
      height: true,
      codec: true,
      video_bitrate_bps: true,
      video_filter: true,
      audio: true,
      audio_codec: true,
      has_video: true,
      container: true,
      faststart: true,
      file_stem: true,
      warnings: true,
    })
    expect(QUALITIES).toContain(plan.quality)
    expect(CODECS).toContain(plan.codec)
    expect(plan.container).toBe('mkv')
    expect(CONTAINERS).toContain(plan.container)
    expect(AUDIO_CODECS).toContain(plan.audio_codec)
    expect(plan.has_video).toBe(true)
    for (const segment of plan.segments_us) expect(segment).toHaveLength(2)
    expect(plan.removals_dropped).toBe(1)
    expect(plan.warnings).toHaveLength(1)
    for (const track of plan.audio) {
      expectKeys<ExportPlan['audio'][number]>(track, { title: true, track: true, sources: true, default: true })
      expect(TRACKS).toContain(track.track)
      for (const source of track.sources) expect(source).toHaveLength(2)
    }
    expect(plan.audio.map((t) => t.default)).toEqual([true, false, false])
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

  it('with the sessions of its library', async () => {
    const list = await api.sessionsList()
    expect(list.length).toBe(3)
    expect(list.some((s) => s.games.length === 2)).toBe(true)
    expect(list.some((s) => s.seconds === null)).toBe(true)
    expect(list.some((s) => s.start.slice(0, 10) !== s.end.slice(0, 10))).toBe(true)
    const detail = (await api.sessionGet(list[0].id))!
    expect(detail.media).toHaveLength(list[0].clips + list[0].screenshots)
    expect(detail.media.map((m) => m.taken_at)).toEqual(detail.media.map((m) => m.taken_at).sort())
    expect(await api.sessionGet('2020-01-01 00:00:00')).toBeNull()
    for (const [kind, bars] of [['week', 7], ['month', 31], ['year', 12]] as const) {
      const recap = (await api.periodRecap(kind, null))!
      expect(recap.chart).toHaveLength(bars)
      expect(recap.next).toBeNull()
      if (recap.previous) expect((await api.periodRecap(kind, recap.previous))!.to < recap.from).toBe(true)
    }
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

  it('with a clip for the editor, its settings and its events', async () => {
    const items = await api.libraryList()
    const clip = items.find((i) => i.kind === 'clip')!
    const shot = items.find((i) => i.kind === 'screenshot')!
    // A screenshot goes to the screenshot editor, by a code.
    const toImage = await api.editorLoad(shot.id).catch((e: unknown) => e)
    expect(api.errorCode(toImage)).toBe(api.EDITOR_IMAGE)
    await expect(api.editorLoad(-1)).rejects.toEqual({
      code: null,
      message: 'This media is no longer in the library',
    })

    const view = await api.editorLoad(clip.id)
    expect(view.item).toEqual(clip)
    expect(view.state.end_ms).toBe(clip.duration_ms)
    const cut: EditState = { ...view.state, start_ms: 2000, quality: 'precise' }
    await api.editorSave(clip.id, cut)
    expect((await api.editorLoad(clip.id)).state).toEqual(cut)
    const plan = await api.editorPlan(clip.id, cut, 'Original')
    expect(plan.duration_ms).toBe(clip.duration_ms! - 2000)
    expect(plan.quality).toBe('precise')
    await expect(api.editorPlan(clip.id, cut, 'Inconnu')).rejects.toBe('Unknown preset: Inconnu')
    expect(await api.editorReset(clip.id)).toEqual(view.state)
    expect((await api.editorLoad(clip.id)).state).toEqual(view.state)

    const seen: number[] = []
    const unlisten = await api.onEditorProxyProgress((p) => seen.push(p.progress))
    expect(await api.editorProxy(clip.id)).toMatch(/\/proxy\.mp4$/)
    unlisten()
    expect(seen[0]).toBe(0)
    expect(seen.at(-1)).toBe(1)
  })

  it('with the fast export refused as the core does', async () => {
    const clip = (await api.libraryList()).find((i) => i.kind === 'clip')!
    const view = await api.editorLoad(clip.id)
    // Cut at 10 s, the second piece removed: a speed there changes nothing.
    const base: EditState = {
      ...view.state,
      container: 'mp4',
      quality: 'fast',
      splits_ms: [10_000, 20_000],
      removed_ms: [10_000],
    }
    const fastOf = async (s: EditState) => {
      const plan = await api.editorPlan(clip.id, s, 'Original')
      return [plan.fast_allowed, plan.quality]
    }
    expect(await fastOf(base)).toEqual([true, 'fast'])
    const refused: [string, EditState][] = [
      ['a look', { ...base, look: { ...base.look, exposure: 0.5 } }],
      ['a fade in', { ...base, fade_in_ms: 500 }],
      ['a fade out', { ...base, fade_out_ms: 500 }],
      ['a speed', { ...base, speeds: [{ start_ms: 0, speed: 2 }] }],
    ]
    for (const [what, s] of refused) expect([what, await fastOf(s)]).toEqual([what, [false, 'precise']])
    // Normalisation, a neutral look named, a speed on a removed piece: kept.
    const kept: [string, EditState][] = [
      ['normalisation', { ...base, normalize: true }],
      ['a neutral look', { ...base, look_name: 'Neutral' }],
      ['a removed speed', { ...base, speeds: [{ start_ms: 10_000, speed: 2 }] }],
    ]
    for (const [what, s] of kept) expect([what, await fastOf(s)]).toEqual([what, [true, 'fast']])
  })

  it('with a screenshot for the screenshot editor', async () => {
    const items = await api.libraryList()
    const clip = items.find((i) => i.kind === 'clip')!
    const shot = items.find((i) => i.kind === 'screenshot')!
    const refused = await api.imageEditorLoad(clip.id).catch((e: unknown) => e)
    expect(api.errorText(refused)).toBe('Only screenshots open in the screenshot editor')

    const view = await api.imageEditorLoad(shot.id)
    expect([view.width, view.height]).toEqual([shot.width, shot.height])
    expect(view.state.crop).toBeNull()
    const edit: ImageEditState = {
      ...view.state,
      crop: { x: 0, y: 0, w: 1280, h: 720 },
      blurs: [{ x: 10, y: 10, w: 200, h: 60 }],
      scale: 'half',
    }
    await api.imageEditorSave(shot.id, edit)
    expect((await api.imageEditorLoad(shot.id)).state).toEqual(edit)
    expect(await api.imageEditorPreview(shot.id, edit)).toMatch(/^data:image\/svg\+xml,/)
    expect(await api.imageEditorReset(shot.id)).toEqual(view.state)

    // A PNG joins the library; a WebP is only written.
    const copy = await api.imageEditorExport(shot.id, edit)
    expect(typeof copy === 'object' && copy.name).toMatch(/\(edited\)\.png$/)
    expect(typeof copy === 'object' && [copy.width, copy.height]).toEqual([640, 360])
    const webp = await api.imageEditorExport(shot.id, { ...edit, output: 'webp' })
    expect(webp).toMatch(/\(edited\)\.webp$/)
    const huge = await api.imageEditorExport(shot.id, { ...edit, crop: null, scale: 'double', source: { ...edit.source, width: 9000 } }).catch((e: unknown) => e)
    expect(api.errorCode(huge)).toBe(api.IMAGE_TOO_LARGE)
    // In the place of the screenshot: the same media, nothing left to apply.
    const over = await api.imageEditorExport(shot.id, edit, true)
    expect(typeof over === 'object' && [over.id, over.name, over.width]).toEqual([shot.id, shot.name, 640])
    expect((await api.imageEditorLoad(shot.id)).state.scale).toBe('original')
  })

  it('with looks, overlay images and the overlay layer', async () => {
    const listed = await api.looksList()
    expect(listed).toEqual(fixtures.looksView)
    const values = listed.looks[0].values
    const saved = await api.lookSave(' Punchy ', { ...values, contrast: 0.4 })
    expect(saved).toEqual({ name: 'Punchy', label: 'Punchy', builtin: false, values: { ...values, contrast: 0.4 } })
    await expect(api.lookSave('Noir et blanc', values)).rejects.toEqual({
      code: null,
      message: 'The look wasn\'t saved: the name “Noir et blanc” is that of a built-in look',
    })
    await expect(api.lookDelete('Vivid')).rejects.toEqual({
      code: null,
      message: 'The look wasn\'t deleted: the name “Vivid” is that of a built-in look',
    })
    expect((await api.lookImport())?.name).toBe('Night')
    await api.lookDelete('Punchy')
    expect((await api.looksList()).looks.map((l) => l.name)).not.toContain('Punchy')
    // A file left out is deleted by its file name, once.
    expect(listed.left_out).toEqual([{ file: 'broken.toml', reason: 'grain: between 0 and 1' }])
    expectKeys<LooksView['left_out'][number]>(listed.left_out[0], { file: true, reason: true })
    await api.lookFileDelete('broken.toml')
    expect((await api.looksList()).left_out).toEqual([])
    await expect(api.lookFileDelete('broken.toml')).rejects.toEqual({
      code: null,
      message: 'The file wasn\'t deleted: the looks folder has no file “broken.toml”',
    })

    const image = (await api.overlayImageAdd())!
    expect(image.data_url).toMatch(/^data:image\/png;base64,/)
    expect(await api.overlayImageRead(image.file)).toBe(image.data_url)
    // Refused as a `CommandError` without a code.
    const refused = await api.overlayImageRead('../secret.png').catch((e: unknown) => e)
    expect(refused).toEqual({ code: null, message: "“../secret.png” isn't the name of an overlay image" })
    expect(api.errorCode(refused)).toBeNull()
    expect(api.errorText(refused)).toBe("“../secret.png” isn't the name of an overlay image")

    // A layer of another size than the copy: `overlay_size`, then the right one.
    const items = await api.libraryList()
    const clip = items.find((i) => i.kind === 'clip')!
    const view = await api.editorLoad(clip.id)
    const edit: EditState = {
      ...view.state,
      quality: 'precise',
      overlays: [{ content: { kind: 'game_date' }, x: 0.5, y: 0.9, width: 0.3, opacity: 1 }],
    }
    const plan = await api.editorPlan(clip.id, edit, 'Original')
    const png = (width: number, height: number) => {
      const bytes = new Uint8Array(33)
      bytes.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52])
      new DataView(bytes.buffer).setUint32(16, width)
      new DataView(bytes.buffer).setUint32(20, height)
      return bytes
    }
    await api.editorOverlayPut(png(64, 36))
    const stale = await api.editorExport(clip.id, edit, 'Original', 'with overlay').catch((e: unknown) => e)
    expect(api.errorCode(stale)).toBe(api.OVERLAY_SIZE)
    await api.editorOverlayPut(png(plan.width, plan.height))
    expect(await api.editorExport(clip.id, edit, 'Original', 'with overlay')).toBe('with overlay')
    await api.editorExportCancel()
    await api.editorOverlayPut(null)
    await expect(api.editorOverlayPut(new Uint8Array([1, 2, 3]))).rejects.toEqual({
      code: null,
      message: "The overlay layer isn't a valid PNG",
    })
  })

  it('to every share command', async () => {
    const listed = await api.sharesList()
    expect(listed.map((s) => s.id)).toEqual([shareEvent.id, shareItem.id])
    expect(await api.sharesList(1)).toHaveLength(1)

    const items = await api.libraryList()
    const clip = items.find((i) => i.kind === 'clip' && i.upload_status === 'none')!
    const seen: ShareItem[] = []
    const unlisten = await api.onShareChanged((item) => seen.push(item))
    const started = await api.shareStart(clip.id, 'sxcu:catbox.moe')
    expect(started.kind).toBe('queued')
    expect(seen[0]).toMatchObject({ id: started.share_id, stage: 'pending', destination_label: 'catbox.moe' })
    expect((await api.shareStart(clip.id, 'sxcu:catbox.moe')).kind).toBe('in_progress')
    await api.shareCancel(started.share_id!)
    expect(seen.at(-1)?.stage).toBe('cancelled')
    await api.shareRetry(started.share_id!)
    expect(seen.at(-1)?.stage).toBe('pending')
    unlisten()
    await expect(api.shareRetry(-1)).rejects.toBe('This share no longer exists')
    expect((await api.editorShare(clip.id)).kind).toBe('queued')
    await expect(api.shareStart(-1)).rejects.toBe('This media is no longer in the library')
    // Fireshare, its visibility chosen when sharing.
    const other = items.find((i) => i.kind === 'clip' && i.id !== clip.id && i.upload_status === 'none')!
    const publicSeen: ShareItem[] = []
    const unlistenPublic = await api.onShareChanged((item) => publicSeen.push(item))
    expect((await api.shareStart(other.id, 'fireshare', true)).kind).toBe('queued')
    unlistenPublic()
    expect(publicSeen[0]).toMatchObject({ destination: 'fireshare', public: true, waits_for_game: false })

    const shared = items.find((i) => i.share_url !== null)!
    expect(await api.shareCopyLink(shared.id)).toBe(shared.share_url)
    await expect(api.shareCopyLink(clip.id)).rejects.toBe('This media has no link yet')

    const destinations = await api.shareDestinations(null)
    expect(destinations.map((d) => d.id)).toEqual([
      'fireshare',
      'discord',
      'youtube',
      'sxcu:catbox.moe',
      'sxcu:Zipline',
      'sxcu:Discord webhook',
    ])
    expect(destinations.every((d) => !d.done)).toBe(true)

    // YouTube: asked with its title, never from « Partager » alone.
    await expect(api.shareStart(clip.id, 'youtube')).rejects.toMatch('Choose YouTube')
    const draft = await api.youtubeDraft(clip.id)
    const meta = { title: draft.title, description: '', visibility: draft.visibility, made_for_kids: false }
    expect((await api.youtubeSend(clip.id, meta, draft.sound)).kind).toBe('queued')
    expect((await api.shareStart(clip.id, 'youtube')).kind).toBe('in_progress')
    const phases: string[] = []
    const unlistenYoutube = await api.onYoutubeChanged((status) => phases.push(status.phase))
    expect((await api.youtubeDisconnect()).channel).toBeNull()
    expect((await api.sharesList()).find((s) => s.destination === 'youtube')?.stage).toBe('cancelled')
    expect((await api.youtubeConnect()).phase).toBe('waiting')
    expect((await api.youtubeCancel()).phase).toBe('signed_out')
    expect((await api.youtubeStatus()).phase).toBe('signed_out')
    expect(phases).toEqual(['signed_out', 'waiting', 'signed_out'])
    unlistenYoutube()

    const settings = await api.shareSettings()
    expect(settings).toEqual(shareSettings)
    await api.shareSetSecret('fireshare/password', 'x')
    expect((await api.shareSettings()).fireshare_password_set).toBe(true)
    await expect(api.shareSetSecret('uploader/Zipline/Format', 'x')).rejects.toBe(
      'Unknown secret: uploader/Zipline/Format',
    )
    const test = await api.shareTestFireshare()
    expect(test.token.status).toBe('ok')
    expect(test.login).toBe('ok')

    const path = await api.pickSxcu('Importer un uploader')
    const preview = await api.sharePreviewSxcu(path!)
    expect(preview).toMatchObject({ name: 'Zipline', secrets: ['Authorization'], builtin: false, replaces: true })
    expect((await api.sharePreviewSxcu('C:\\catbox.moe.sxcu')).builtin).toBe(true)
    const imported = await api.shareImportSxcu(path!)
    expect(imported.name).toBe('Zipline')
    await expect(api.shareImportSxcu('C:\\catbox.moe.sxcu')).rejects.toMatch('already built into the app')
    const configs: Config[] = []
    const unlistenConfig = await api.onConfigChanged((c) => configs.push(c))
    expect(await api.shareStart(clip.id, 'sxcu:Zipline')).toEqual({
      kind: 'needs_public_ok',
      share_id: null,
      url: null,
      name: 'Zipline',
    })
    await api.shareAcceptPublic('Zipline')
    expect(configs[0].share.public_ok).toEqual(['catbox.moe', 'Zipline'])
    expect((await api.shareStart(clip.id, 'sxcu:Zipline')).kind).toBe('queued')
    // Removed: its warning is forgotten (the others stay).
    await api.shareRemoveUploader('Zipline')
    unlistenConfig()
    expect(configs.at(-1)?.share.public_ok).toEqual(['catbox.moe'])
    // The add-on one stays: it is removed from Add-ons.
    expect((await api.shareSettings()).uploaders.map((u) => u.name)).toEqual(['Discord webhook'])
    await expect(api.shareRemoveUploader('Zipline')).rejects.toMatch("isn't imported")
    await expect(api.shareRemoveUploader('Discord webhook')).rejects.toMatch('remove it from Add-ons')

    // Clearing: the failed and cancelled ones, then every share over; the
    // open ones stay. `shares-cleared` only when something went.
    const cleared: number[][] = []
    const unlistenCleared = await api.onSharesCleared((ids) => cleared.push(ids))
    await api.shareCancel(started.share_id!)
    const before = await api.sharesList(500)
    const isOver = (s: ShareItem) => !['pending', 'copying', 'uploading', 'linking', 'publishing'].includes(s.stage)
    const dead = before.filter((s) => s.stage === 'failed' || s.stage === 'cancelled').map((s) => s.id)
    expect(dead).toContain(started.share_id)
    expect((await api.sharesClear('unavailable')).sort()).toEqual([...dead].sort())
    const over = (await api.sharesList(500)).filter(isOver).map((s) => s.id)
    const removed = await api.sharesClear('history')
    expect(removed.sort()).toEqual([...over].sort())
    expect((await api.sharesList(500)).every((s) => !isOver(s))).toBe(true)
    expect(await api.sharesClear('history')).toEqual([])
    unlistenCleared()
    expect(cleared.map((ids) => [...ids].sort())).toEqual([dead.sort(), removed].filter((ids) => ids.length))
  })

  it('to « Partager (n) »', async () => {
    const items = await api.libraryList()
    // « Partager (n) »: one batch, its end told once its shares are over.
    const pair = items.filter((i) => i.upload_status === 'none' && i.kind === 'clip').slice(0, 2)
    const ended = new Promise<ShareBatch>((resolve) => void api.onShareBatchDone(resolve))
    const many = await api.shareStartMany(
      pair.map((i) => i.id),
      'sxcu:catbox.moe',
    )
    expect(many).toMatchObject({ kind: 'queued', count: 2 })
    const ending = await ended
    expect(ending).toMatchObject({ batch: many.batch, done: 2, failed: 0, album: true })
    expect(await api.shareBatchAlbum(ending.batch)).toMatch(/^https:\/\/catbox\.moe\/c\//)
    await expect(api.shareBatchCopyNext(ending.batch)).rejects.toBe('This group of shares has no files for Discord')
    await expect(api.shareBatchAlbum(-1)).rejects.toBe('This group of shares is no longer known: share it again')
  })

  it('with the errors of the core', async () => {
    const hotkeys = { clip: 'Alt+F10', screenshot: 'Alt+F1', toggle_buffer: 'Alt+F9' }
    const none = { hotsample_x2: '', hotsample_x3: '', hotsample_x4: '' }
    await expect(
      api.hotkeysCheck({ ...hotkeys, ...none, screenshot: 'Alt+F10' }),
    ).rejects.toMatch('screenshot')
    await expect(api.hotkeysCheck({ ...hotkeys, ...none, hotsample_x3: 'Alt+F1' })).rejects.toMatch('hotsample_x3')
    await expect(
      api.hotkeysCheck({ ...hotkeys, hotsample_x2: 'Alt+F2', hotsample_x3: 'Alt+F3', hotsample_x4: 'alt+f2' }),
    ).rejects.toMatch('hotsample_x4')
    // Empty: no enlarged screenshot hotkey, never a duplicate. The others
    // need a combination.
    await expect(api.hotkeysCheck({ ...hotkeys, ...none, screenshot: 'Alt+F2' })).resolves.toBeUndefined()
    await expect(api.hotkeysCheck({ ...hotkeys, ...none, clip: '' })).rejects.toMatch('clip')
    await expect(api.profileSave({ exe: 'None.exe', name: null, overrides: {}, file: '' })).rejects.toBe(
      'No profile for None.exe',
    )
    const profile = await api.profileAdd('C:\\Games\\Game.exe', 'Le Jeu')
    expect(profile.exe).toBe('Game.exe')
  })
})

describe('the add-ons', () => {
  const TYPES: AddonType[] = ['theme', 'sharing', 'language', 'style', 'tool']
  const ORIGINS: AddonOrigin[] = ['store', 'file']
  const AVAILABILITIES: StoreAvailability[] = ['install', 'installed', 'update', 'needs_app']

  it('have the fields of their types', () => {
    for (const addon of fixtures.addonsInstalled.addons) {
      expectKeys<InstalledAddon>(addon, {
        id: true,
        name: true,
        type: true,
        version: true,
        author: true,
        description: true,
        origin: true,
        update: true,
        in_use: true,
        note: true,
        preview: true,
      })
      expect(TYPES).toContain(addon.type)
      expect(ORIGINS).toContain(addon.origin)
    }
    expect(fixtures.addonsInstalled.updates).toBe(
      fixtures.addonsInstalled.addons.filter((a) => a.update !== null).length,
    )
    for (const addon of fixtures.addonsStore.addons) {
      expectKeys<StoreAddon>(addon, {
        id: true,
        name: true,
        type: true,
        version: true,
        author: true,
        description: true,
        size: true,
        preview: true,
        availability: true,
        needs: true,
      })
      expect(AVAILABILITIES).toContain(addon.availability)
      expect(addon.needs !== null).toBe(addon.availability === 'needs_app')
    }
    expect(fixtures.addonsStore.addons.map((a) => a.availability).sort()).toEqual([...AVAILABILITIES].sort())
    expectKeys<FileInstallPreview>(fixtures.addonFilePreview, {
      id: true,
      name: true,
      type: true,
      version: true,
      author: true,
      description: true,
      replaces: true,
      sha256: true,
    })
    expect(ORIGINS).toContain(fixtures.addonFilePreview.replaces?.origin)
    for (const theme of fixtures.addonsThemes) {
      for (const mode of [theme.modes.light, theme.modes.dark]) {
        if (!mode) continue
        expectKeys<ThemeTokensView>(mode, { base: true, tokens: true })
        expect(['system-light', 'system-dark']).toContain(mode.base)
      }
    }
  })

  it('install, update and remove in the fake backend as in the app', async () => {
    const changes: InstalledView[] = []
    const unlisten = await api.onAddonsChanged((view) => changes.push(view))
    const before = await api.addonsInstalled()
    expect(before.updates).toBe(1)
    const store = await api.addonsStore()
    expect(store.addons.find((a) => a.id === 'theme-nuit')?.availability).toBe('install')

    const nuit = await api.addonInstall('theme-nuit')
    expect(nuit.origin).toBe('store')
    expect((await api.addonsThemes()).map((t) => t.id)).toContain('theme-nuit')
    await expect(api.addonThemeTokens('theme-nuit', false)).rejects.toMatch("isn't installed")
    expect((await api.addonThemeTokens('theme-nuit', true)).base).toBe('system-dark')
    await expect(api.addonInstall('language-es')).rejects.toMatch('0.9.0')

    const updated = await api.addonsUpdateAll()
    expect(updated.map((a) => a.id)).toEqual(['theme-sauge'])
    expect((await api.addonsInstalled()).updates).toBe(0)

    // The Discord webhook removed: its uploader goes with it.
    await api.addonRemove('discord-webhook')
    const sharing = await api.shareSettings()
    expect(sharing.uploaders.some((u) => u.addon !== null)).toBe(false)
    await expect(api.addonRemove('discord-webhook')).rejects.toMatch("isn't installed")

    const preview = await api.addonInspectFile('C:\\Downloads\\sauge.cwaddon')
    expect(preview.replaces?.origin).toBe('store')
    expect((await api.addonInstallFile('C:\\Downloads\\sauge.cwaddon', preview.sha256)).origin).toBe('file')
    await expect(api.addonInspectFile('C:\\Downloads\\notes.txt')).rejects.toMatch("can't be installed")
    expect(changes.length).toBeGreaterThanOrEqual(5)
    unlisten()
  })
})
