// The fake backend of `npm run dev` in a browser (outside Tauri): the
// fixtures of the contract test, 5 000 media generated for the grid, and
// thumbnails as plain-colored SVG. In memory only; for looking at the pages,
// not for testing the core.
//
// Development data, not style: the colors of the fake thumbnails are the
// only colors of the front outside `theme.css`.

import enCatalog from '../../locales/en.json'
import frCatalog from '../../locales/fr.json'
import { keptMs, keptRanges, pieces, speedOf } from '../editor/edit'
import { isNeutral } from '../editor/look'
import { packed } from './frames'
import type { Backend, InvokeArgs, Unlisten } from './api'
import addonFilePreviewFixture from './fixtures/addon_file_preview.json'
import addonsInstalledFixture from './fixtures/addons_installed.json'
import addonsStoreFixture from './fixtures/addons_store.json'
import addonsThemesFixture from './fixtures/addons_themes.json'
import audioDevicesFixture from './fixtures/audio_devices.json'
import appUpdateJson from './fixtures/app_update.json'
import editorViewFixture from './fixtures/editor_view.json'
import engineStatusFixture from './fixtures/engine_status.json'
import exportPlanFixture from './fixtures/export_plan.json'
import looksViewFixture from './fixtures/looks_view.json'
import mediaItemFixture from './fixtures/media_item.json'
import profilesViewFixture from './fixtures/profiles_view.json'
import settingsViewFixture from './fixtures/settings_view.json'
import shareEventFixture from './fixtures/share_event.json'
import shareItemFixture from './fixtures/share_item.json'
import shareSettingsFixture from './fixtures/share_settings.json'
import youtubeDraftFixture from './fixtures/youtube_draft.json'
import youtubeStatusFixture from './fixtures/youtube_status.json'
import type {
  AppUpdate,
  AssignResult,
  AudioDevicesView,
  Config,
  FileInstallPreview,
  InstalledAddon,
  InstalledView,
  StoreView,
  StyleChoice,
  StyleCssView,
  ThemeChoice,
  ThemeTokensView,
  Container,
  Cover,
  DeleteResult,
  EditorView,
  EditState,
  EngineStatus,
  ExeIcon,
  ExportEvent,
  ExportPlan,
  FireshareTest,
  GameCount,
  GameProfile,
  GameTile,
  HotkeyConfig,
  ImageEditorView,
  ImageEditState,
  ImageStamp,
  LanguageView,
  LibraryQuery,
  LibraryRescan,
  LookLeftOut,
  LooksView,
  LookValues,
  LookView,
  MediaItem,
  Move,
  MoveProgress,
  MoveReport,
  OverlayImage,
  Page,
  CleaningReason,
  CleaningRules,
  CleaningSuggestion,
  PeriodBucket,
  PeriodGame,
  PeriodKind,
  PeriodRecap,
  Preset,
  PresetFile,
  ProfileOverrides,
  ProfilesView,
  RunningProgram,
  SessionDetail,
  SessionLook,
  SessionSummary,
  SettingsView,
  ShareConfig,
  ShareBatch,
  ShareDestination,
  ShareItem,
  ShareManyResult,
  ShareSettingsView,
  ShareStage,
  ShareStartResult,
  RecapEvent,
  SoundAsk,
  ShownToast,
  Style,
  SxcuPreview,
  Theme,
  TrackView,
  UploaderView,
  YoutubeDraft,
  YoutubePhase,
  YoutubeStatus,
} from './types'

/// Number of media of the fake library.
export const MOCK_MEDIA_COUNT = 5000

const GAMES = ['Star Citizen', 'Elden Ring', 'Cyberpunk 2077', 'Helldivers 2', 'Desktop']
const LIBRARY_DIR = 'C:\\Users\\Example\\Videos\\Captuwured'

const pad = (n: number) => String(n).padStart(2, '0')

/// `[taken_at, name stamp]` of a local date: `YYYY-MM-DD HH:MM:SS`,
/// `YYYY-MM-DD HH-MM-SS`.
function stamps(date: Date): [string, string] {
  const day = `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`
  const hms = [date.getHours(), date.getMinutes(), date.getSeconds()].map(pad)
  return [`${day} ${hms.join(':')}`, `${day} ${hms.join('-')}`]
}

/// `count` media, most recent first, one every 37 minutes back from the
/// fixture's date; one in four is a screenshot, one in fifty is shared.
export function generateMedia(count: number): MediaItem[] {
  const base = mediaItemFixture as MediaItem
  const start = new Date(2026, 11, 12, 21, 4, 33).getTime()
  const items: MediaItem[] = []
  for (let i = 0; i < count; i++) {
    const game = GAMES[i % GAMES.length]
    const date = new Date(start - i * 37 * 60_000)
    const [taken_at, stamp] = stamps(date)
    const clip = i % 4 !== 3
    const name = `${game} ${stamp}.${clip ? 'mp4' : 'png'}`
    const shared = i % 50 === 7
    items.push({
      ...base,
      id: count - i,
      path: `${LIBRARY_DIR}\\${game}\\${name}`,
      name,
      game,
      kind: clip ? 'clip' : 'screenshot',
      taken_at,
      duration_ms: clip ? 30_000 + (i % 10) * 9_000 : null,
      bytes: clip ? 180_000_000 + (i % 7) * 90_000_000 : 3_000_000 + (i % 5) * 400_000,
      width: i % 3 === 0 ? 2560 : 3440,
      height: 1440,
      upload_status: shared ? 'done' : 'none',
      share_url: shared ? `https://clips.example.com/s/${count - i}` : null,
      mtime_ms: date.getTime(),
      favourite: i % 9 === 2,
    })
  }
  return items
}

/// Same rules as `Library::list` (see `matchesQuery` of the library page).
function matches(item: MediaItem, query: LibraryQuery): boolean {
  const day = item.taken_at.slice(0, 10)
  const search = query.search?.toLowerCase()
  return (
    (!query.game || item.game.toLowerCase() === query.game.toLowerCase()) &&
    (!query.kind || item.kind === query.kind) &&
    (!query.from || day >= query.from) &&
    (!query.to || day <= query.to) &&
    (!search || item.name.toLowerCase().includes(search)) &&
    (!query.favourites || item.favourite)
  )
}

/// Same message as `Config::hotkeys` for a combination used twice.
function checkHotkeys(hotkeys: HotkeyConfig): void {
  const named: [string, string][] = [
    ['clip', hotkeys.clip],
    ['screenshot', hotkeys.screenshot],
    ['toggle_buffer', hotkeys.toggle_buffer],
    ['hotsample_x2', hotkeys.hotsample_x2],
    ['hotsample_x3', hotkeys.hotsample_x3],
    ['hotsample_x4', hotkeys.hotsample_x4],
  ]
  named.forEach(([key, text], i) => {
    // Left empty, an enlarged screenshot has no hotkey (those three only).
    if (!text.trim() && key.startsWith('hotsample_')) return
    if (!text.trim()) throw `config.toml: [hotkeys] ${key}: empty hotkey`
    const other = named.slice(0, i).find(([, t]) => t.trim() && t.toLowerCase() === text.toLowerCase())
    if (other) throw `config.toml: [hotkeys] ${key}: "${text}" is already the ${other[0]} hotkey`
  })
}

const clone = <T>(value: T): T => structuredClone(value)

/// An evening of play of the fake library: `count` of its media from the
/// index `from`, taken again from `start` on, `step` minutes apart. The
/// first `split` (0 to 1) of them are of the first game.
interface Evening {
  from: number
  count: number
  start: Date
  step: number
  games: string[]
  split: number
  played: boolean
}

const EVENINGS: Evening[] = [
  { from: 40, count: 15, start: new Date(2026, 11, 11, 14, 40, 12), step: 13, games: ['Star Citizen', 'Elden Ring'], split: 0.6, played: true },
  { from: 63, count: 12, start: new Date(2026, 11, 10, 22, 32, 5), step: 14, games: ['Helldivers 2'], split: 1, played: true },
  { from: 120, count: 9, start: new Date(2026, 11, 9, 13, 5, 41), step: 21, games: ['Cyberpunk 2077'], split: 1, played: false },
]

/// Gives the media of `items` in `evening` its times and games (`items` stays
/// most recent first). The second one becomes the edited copy of the first.
function placeEvening(items: MediaItem[], evening: Evening): void {
  const { from, count, start, step, games, split } = evening
  for (let n = 0; n < count; n++) {
    const item = items[from + count - 1 - n]
    if (!item) return
    const copy = n === 1
    // Not evenly: some of them are close together.
    const minutes = copy ? 0 : n * step - (n % 4 === 2 ? step * 0.9 : 0)
    const [taken_at, stamp] = stamps(new Date(start.getTime() + minutes * 60_000))
    const game = n < count * split ? games[0] : games[1]
    const name = `${game} ${stamp}${copy ? ' (edited)' : ''}.${item.kind === 'clip' ? 'mp4' : 'png'}`
    Object.assign(item, { game, name, taken_at, path: `${LIBRARY_DIR}\\${game}\\${name}` })
  }
}

/// The sessions of the fake library, most recent first, from what is left of
/// the media of each evening.
function sessionDetails(): SessionDetail[] {
  return EVENINGS.flatMap((evening) => {
    const ids = new Set(Array.from({ length: evening.count }, (_, n) => mediaCount - evening.from - n))
    const items = media.filter((m) => ids.has(m.id)).reverse()
    const isCopy = (m: MediaItem) => m.name.includes(' (edited)')
    const shown = items.filter((m) => !isCopy(m))
    if (shown.length < 2) return []
    const around = (text: string, minutes: number) =>
      stamps(new Date(new Date(text.replace(' ', 'T')).getTime() + minutes * 60_000))[0]
    const games = [...new Set(shown.map((m) => m.game))]
    const stretches = games.map((game) => {
      const own = shown.filter((m) => m.game === game)
      const margin = evening.played ? 4 : 0
      return { game, start: around(own[0].taken_at, -margin), end: around(own[own.length - 1].taken_at, margin), recorded: evening.played }
    })
    const start = stretches[0].start
    const end = stretches[stretches.length - 1].end
    const ms = (text: string) => new Date(text.replace(' ', 'T')).getTime()
    const n = Math.min(4, shown.length)
    return {
      id: start,
      start,
      end,
      seconds: evening.played ? stretches.reduce((sum, s) => sum + (ms(s.end) - ms(s.start)) / 1000, 0) : null,
      games: games.map((game) => {
        const exe = profileOfGame(game)?.exe
        return { game, icon: exe ? exeIconOf(exe) : null }
      }),
      clips: shown.filter((m) => m.kind === 'clip').length,
      screenshots: shown.filter((m) => m.kind === 'screenshot').length,
      covers: Array.from({ length: n }, (_, i) => clone(shown[Math.floor((i * (shown.length - 1)) / Math.max(1, n - 1))])),
      stretches,
      media: clone(shown),
      copies: items.filter(isCopy).map((m) => m.id),
    }
  })
}
/// The recap of the period of `day`, as the app computes it, near enough: the
/// time played is that of the evenings.
function periodRecapOf(kind: PeriodKind, day: string | null): PeriodRecap | null {
  const text = (when: Date) => stamps(when)[0].slice(0, 10)
  const bounds = (of: string): [string, string] => {
    const [y, m, d] = of.split('-').map(Number)
    if (kind === 'year') return [`${y}-01-01`, `${y}-12-31`]
    if (kind === 'month') return [text(new Date(y, m - 1, 1)), text(new Date(y, m, 0))]
    const monday = d - ((new Date(y, m - 1, d).getDay() + 6) % 7)
    return [text(new Date(y, m - 1, monday)), text(new Date(y, m - 1, monday + 6))]
  }
  const all = media.filter((m) => m.game !== 'Bureau' && !m.name.includes(' (edited)')).reverse()
  const known = [...new Set(all.map((m) => m.taken_at.slice(0, 10)))].sort()
  if (!known.length) return null
  const until = day ? bounds(day)[1] : known[known.length - 1]
  const [from, to] = bounds(known.filter((d) => d <= until).pop() ?? known[0])
  const within = (at: string) => at.slice(0, 10) >= from && at.slice(0, 10) <= to
  const items = all.filter((m) => within(m.taken_at))
  const evenings = sessionDetails()
  const plays = evenings.flatMap((s) => s.stretches).filter((s) => s.recorded)
  const length = (s: { start: string; end: string }) => (Date.parse(s.end.replace(' ', 'T')) - Date.parse(s.start.replace(' ', 'T'))) / 1000
  const sum = (list: typeof plays) => (list.length ? list.reduce((total, s) => total + length(s), 0) : null)
  const played = plays.filter((s) => within(s.start))
  const seen = new Set(all.filter((m) => m.taken_at.slice(0, 10) < from).map((m) => m.game))
  const games = [...new Set(items.map((m) => m.game))].map((game): PeriodGame => {
    const exe = profileOfGame(game)?.exe
    const own = items.filter((m) => m.game === game)
    const clips = own.filter((m) => m.kind === 'clip').length
    return {
      game,
      seconds: sum(played.filter((s) => s.game === game)),
      clips,
      screenshots: own.length - clips,
      new: seen.size > 0 && !seen.has(game),
      icon: exe ? exeIconOf(exe) : null,
    }
  })
  games.sort((a, b) => (b.seconds ?? 0) - (a.seconds ?? 0) || b.clips + b.screenshots - a.clips - a.screenshots)
  const [y, m, d] = from.split('-').map(Number)
  const count = kind === 'year' ? 12 : kind === 'week' ? 7 : Number(to.slice(8))
  const chart = Array.from({ length: count }, (_, i): PeriodBucket => {
    const start = text(kind === 'year' ? new Date(y, i, 1) : new Date(y, m - 1, d + i))
    const end = kind === 'year' ? text(new Date(y, i + 1, 0)) : start
    const inside = (at: string) => at.slice(0, 10) >= start && at.slice(0, 10) <= end
    const own = items.filter((item) => inside(item.taken_at))
    const time = played.filter((s) => inside(s.start))
    const top = games.find((g) => time.some((s) => s.game === g.game) || own.some((item) => item.game === g.game))
    return { start, end, seconds: sum(time) ?? 0, captures: own.length, game: top?.game ?? null }
  })
  const since = plays.map((s) => s.start.slice(0, 10)).sort()[0]
  const biggest = evenings.filter((s) => within(s.start)).sort((a, b) => (b.seconds ?? 0) - (a.seconds ?? 0))[0]
  const starred = items.filter((item) => item.favourite)
  const clips = items.filter((item) => item.kind === 'clip').length
  const { stretches: _stretches, media: _media, copies: _copies, ...summary } = biggest ?? {}
  return {
    kind,
    from,
    to,
    previous: known.filter((k) => k < from).pop() ?? null,
    next: known.find((k) => k > to) ?? null,
    seconds: sum(played),
    played_since: since && since > from ? since : null,
    days: new Set(items.map((item) => item.taken_at.slice(0, 10))).size,
    games,
    clips,
    screenshots: items.length - clips,
    favourites: starred.length,
    hour: 21,
    chart,
    biggest: biggest ? (summary as SessionSummary) : null,
    media: clone((starred.length ? starred : items).slice(-60)),
  }
}

// For the visual review, from the address of the page:
// `?theme=system-light|system-dark|captuwured-light|captuwured-dark|auto`
// the theme of `config.toml`, `?lang=en|fr`
// its language (default: that of the browser), `?media=N` the
// size of the library (`0`: empty), `?rescan=skipped|missing` a library
// that is moving or whose folder is missing.
// The settings page: `?config=broken` an unreadable `config.toml` (fixed by
// « Recharger » or « Réinitialiser »), `?config=stale` a `config.toml`
// changed outside the app (saving is refused until « Recharger »),
// `?game=none` no game is running,
// `?save=refused` a save the engine refuses (hotkey taken by another
// program), `?delete=refused` a profile the recycle bin does not take.
// The editor page: `?id=N` the clip it was opened for (the URLs of its
// video and tracks are those of the app: nothing plays in a browser, the
// preview falls back to the fake preview copy, which fails too),
// `?edit=mockup` the edit of the mockup, `?tracks=mix|separate|none` a clip
// with the Mix only, without Mix, without sound, `?export=wait|fail` an
// export that waits for the buffer, or fails, `?video=/x.mp4` a video
// served by Vite in place of the clip's (to see the frames over a picture).
// YouTube: `?youtube=absent|signed_out|again` the account (connected by
// default), `?youtubeclip=missing|long|copy|unread` the clip to send,
// `?youtubesend=refused` a refusal.
const params = new URLSearchParams(typeof location === 'undefined' ? '' : location.search)
const theme = params.get('theme')
const languageParam = params.get('lang')
const mediaCount = Number(params.get('media') ?? MOCK_MEDIA_COUNT)
const rescanCase = params.get('rescan')
const brokenConfig = params.get('config') === 'broken'
const staleConfig = params.get('config') === 'stale'
const refuseSave = params.get('save') === 'refused'
const refuseDelete = params.get('delete') === 'refused'
const editorId = Number(params.get('id'))
const pageParam = params.get('page')
const PAGES: readonly Page[] = ['library', 'games', 'sessions', 'editor', 'settings', 'addons']
const editorEdit = params.get('edit')
const editorTracks = params.get('tracks')
const exportCase = params.get('export')
const editorVideo = params.get('video')
/// How long the editors take to open (`?slow=4000`), ms.
const editorSlow = Number(params.get('slow') ?? 300)

const media = generateMedia(Number.isInteger(mediaCount) && mediaCount >= 0 ? mediaCount : MOCK_MEDIA_COUNT)
for (const evening of EVENINGS) placeEvening(media, evening)
let settings = clone(settingsViewFixture as SettingsView)
const THEMES: readonly Theme[] = ['auto', 'system-light', 'system-dark', 'captuwured-light', 'captuwured-dark']
if (settings.config && THEMES.includes(theme as Theme)) settings.config.ui.theme = theme as Theme
if (settings.config && languageParam) settings.config.ui.language = languageParam
// `?style=addon:style-sample`: the sample style chosen (its CSS: `localStorage['mock.style.css']`).
const styleParam = params.get('style')
if (settings.config && styleParam?.startsWith('addon:')) settings.config.ui.style = styleParam as Style
if (brokenConfig) {
  settings = {
    ...settings,
    config: null,
    error: 'TOML parse error at line 14, column 7\n   |\n14 | fps = soixante\n   |       ^\ninvalid string\nexpected `"`, `\'`',
  }
}
if (staleConfig) settings = { ...settings, stale: true }
const profiles = clone(profilesViewFixture as ProfilesView)
// A game detected once, never clipped: its profile, created empty, alone.
profiles.profiles.push({
  exe: 'Hades.exe',
  name: null,
  overrides: {},
  file: 'C:\\Users\\Example\\AppData\\Roaming\\Captuwured\\profiles\\Hades.toml',
})
const status = clone(engineStatusFixture as EngineStatus)
if (params.get('game') === 'none') status.game = status.game_exe = null

/// The executables whose icon was extracted (lower case); the others show
/// their initials.
const exeIcons = new Set(['starcitizen.exe', 'hades.exe', 'helldivers2.exe', 'discord.exe'])

function exeIconOf(exe: string): ExeIcon | null {
  return exeIcons.has(exe.toLowerCase()) ? { key: exe.toLowerCase(), mtime_ms: 1 } : null
}

/// Names of the built-in games, as `GameLists::display_name` gives them.
const BUILTIN_NAMES: Record<string, string> = {
  'starcitizen.exe': 'Star Citizen',
  'helldivers2.exe': 'Helldivers 2',
  'pioneergame.exe': 'ARC Raiders',
}

/// The folder of a profile's game: its name, else the built-in one, else
/// the executable without `.exe`.
function profileGame(profile: GameProfile): string {
  return profile.name || BUILTIN_NAMES[profile.exe.toLowerCase()] || profile.exe.replace(/\.exe$/i, '')
}

/// The profile of the game folder `game` (as `find_profile_by_game`, simplified).
function profileOfGame(game: string): GameProfile | undefined {
  const wanted = game.toLowerCase()
  return (
    profiles.profiles.find((p) => profileGame(p).toLowerCase() === wanted) ??
    profiles.profiles.find((p) => p.exe.replace(/\.exe$/i, '').toLowerCase() === wanted)
  )
}
const listeners = new Map<string, Set<(payload: unknown) => void>>()
const appUpdateFixture = appUpdateJson as AppUpdate
const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

function emit(event: string, payload: unknown): void {
  listeners.get(event)?.forEach((callback) => callback(clone(payload)))
}

/// The catalogs built in the app (no packs here).
const CATALOGS: Record<string, Record<string, string>> = { en: enCatalog, fr: frCatalog }

/// The texts of `catalog`, with the name of the app « Anti-UwU » asks for.
const textsOf = (catalog: Record<string, string>, antiUwu: boolean) =>
  Object.fromEntries(
    Object.entries(catalog)
      .filter(([key]) => !key.startsWith('_'))
      .map(([key, text]) => [key, antiUwu ? text.replaceAll('Captuwured', 'CaptuuuRed') : text]),
  )

/// What `language_get` answers: `system` is the language of the browser
/// when the app has it, as the app follows Windows.
function languageView(): LanguageView {
  const browser = (typeof navigator === 'undefined' ? 'en' : navigator.language).split('-')[0].toLowerCase()
  const system = browser in CATALOGS ? browser : 'en'
  const setting = settings.config?.ui.language ?? 'system'
  const code = setting === 'system' ? system : setting in CATALOGS ? setting : 'en'
  const antiUwu = settings.config?.ui.anti_uwu ?? false
  return {
    code,
    system,
    languages: Object.entries(CATALOGS).map(([code, catalog]) => ({ code, name: catalog._language })),
    catalog: textsOf(CATALOGS[code], antiUwu),
    fallback: textsOf(enCatalog, antiUwu),
    anti_uwu: antiUwu,
  }
}

/// The language (and the name of the app) the windows were last given.
let shownLanguage: string | null = null
const spoken = (view: LanguageView) => `${view.code} ${view.anti_uwu}`

/// As the app: `language-changed` when the settings change the language.
function followLanguage(): void {
  const view = languageView()
  if (spoken(view) === shownLanguage) return
  shownLanguage = spoken(view)
  emit('language-changed', view)
}

function findProfile(exe: string): GameProfile {
  const found = profiles.profiles.find((p) => p.exe.toLowerCase() === exe.toLowerCase())
  if (!found) throw `No profile for ${exe}`
  return found
}

/// A move of the library is going on (another change of folder is refused).
let moving = false

/// The media of the library, moved one every 0,5 s from `from` to `to`; the
/// fifth stays (« disque plein »), as a real move may.
function fakeMove(from: string, to: string): void {
  moving = true
  const files = media.slice(0, 40)
  const report: MoveReport = { moved: [], failed: [], source_kept: [] }
  files.forEach((item, i) => {
    setTimeout(() => {
      const moved: Move | null =
        i === 4 ? null : { id: item.id, from: item.path, to: to + item.path.slice(from.length) }
      if (moved) {
        report.moved.push(moved)
        item.path = moved.to
      } else {
        report.failed.push([item.path, 'There is not enough space on the disk. (os error 112)'])
      }
      const progress: MoveProgress = { done: i + 1, total: files.length, current: moved?.from ?? item.path, moved }
      emit('library-move-progress', progress)
      if (i === files.length - 1) {
        moving = false
        emit('library-move-done', report)
        emit('library-changed', { added: [], updated: [], removed: [], reset: true, root_missing: false })
      }
    }, 500 * (i + 1))
  })
}

/// The covers of the games, by name in lower case; Star Citizen has one.
const covers = new Map<string, Cover>([['star citizen', { key: 'star citizen', mtime_ms: 1 }]])

/// The page asked before the window listened (`?page=`), as
/// `app_pending_page` gives it once.
let pendingPage: Page | null = PAGES.find((page) => page === pageParam) ?? null

/// The window shows `page`, as the core asks it.
function navigate(page: Page): void {
  pendingPage = page
  emit('app-navigate', { page })
}

/// The clip the editor page is to show, and the edit settings saved.
let editorPending: number | null = Number.isInteger(editorId) && editorId > 0 ? editorId : null
const edits = new Map<number, EditState>()

/// The presets: the built-in ones; « Importer… » adds the example of the
/// README (once: then its name is taken).
const presets: Preset[] = clone(editorViewFixture.presets as Preset[])
/// The media of each deletion, for « Undo ».
const deletions: MediaItem[][] = []
const IMPORTED: Preset = {
  name: 'TikTok 60 s',
  format: 'vertical_crop',
  width: 1080,
  height: 1920,
  codec: 'h264',
  video_bitrate_bps: 12_000_000,
  max_duration_s: 60,
  max_size_mb: null,
  audio: 'mix_only',
  own: true,
}

/// The looks: those of the fixture (the built-in ones, then « Moody »);
/// « Importer… » adds « Night » (once: then its name is taken).
const looks: LookView[] = clone(looksViewFixture.looks as LookView[])
const looksLeftOut: LookLeftOut[] = clone(looksViewFixture.left_out)
const IMPORTED_LOOK: LookView = {
  name: 'Night',
  label: 'Night',
  builtin: false,
  values: { ...looks[0].values, exposure: -0.5, temperature: 8000 },
}
/// The labels of the built-in looks in French, refused as names too.
const FRENCH_LOOKS = ['neutral', 'vivid', 'cinema', 'cold', 'warm', 'black_and_white'].map((key) =>
  String((frCatalog as Record<string, string>)[`look.${key}`]).toLowerCase(),
)

/// Whether `name` is a built-in look's, in any language.
function isBuiltinLook(name: string): boolean {
  const lower = name.toLowerCase()
  return (
    FRENCH_LOOKS.includes(lower) ||
    looks.some((l) => l.builtin && (l.name.toLowerCase() === lower || l.label.toLowerCase() === lower))
  )
}

/// The overlay images added, by file name: all the same transparent pixel.
const overlayImages = new Map<string, string>()
const TINY_PNG =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=='

/// The size of the overlay layer sent (`editor_overlay_put`); `null`: none.
let overlayLayer: { width: number; height: number } | null = null

/// `(width, height)` of a PNG, read in its header; `null`: not a PNG.
function pngSize(png: Uint8Array): { width: number; height: number } | null {
  const signature = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]
  if (png.length < 24 || signature.some((byte, i) => png[i] !== byte)) return null
  const view = new DataView(png.buffer, png.byteOffset, png.byteLength)
  return { width: view.getUint32(16), height: view.getUint32(20) }
}

/// The clip `id`, as `editor_open` and `editor_load` find it.
function editedClip(id: unknown): MediaItem {
  const item = media.find((m) => m.id === id)
  if (!item) throw "This media is no longer in the library"
  if (item.kind !== 'clip') throw "Only clips can be edited"
  return item
}

/// The screenshot `id`, as `image_editor_*` find it.
function editedShot(id: unknown): MediaItem {
  const item = media.find((m) => m.id === id)
  if (!item) throw "This media is no longer in the library"
  if (item.kind !== 'screenshot') throw 'Only screenshots open in the screenshot editor'
  return item
}

/// The edit settings saved per screenshot.
const imageEdits = new Map<number, ImageEditState>()

function shotStamp(item: MediaItem): ImageStamp {
  return { bytes: item.bytes, mtime_ms: item.mtime_ms, width: item.width ?? 0, height: item.height ?? 0 }
}

/// The raw screenshot `item`: the look neutral, nothing else.
function rawImageEdit(item: MediaItem): ImageEditState {
  return {
    version: 1,
    source: shotStamp(item),
    crop: null,
    blurs: [],
    look: clone(looks[0].values),
    look_name: null,
    overlays: [],
    scale: 'original',
    output: 'png',
  }
}

/// `image_output_size`: the crop, then the scale (at least 1 px a side).
function imageOutputSize(state: ImageEditState): { width: number; height: number } | null {
  const crop = state.crop ?? { x: 0, y: 0, w: state.source.width, h: state.source.height }
  if (crop.w <= 0 || crop.h <= 0) return null
  const factor = { original: 1, half: 1 / 2, third: 1 / 3, quarter: 1 / 4, double: 2 }[state.scale]
  return { width: Math.max(1, Math.round(crop.w * factor)), height: Math.max(1, Math.round(crop.h * factor)) }
}

/// A fake screenshot `width`×`height` (a sky, hills, a HUD); with `state`,
/// its preview: cropped (`viewBox`), the zones blurred, the look roughly
/// (CSS filter), at most 1 600 px wide.
function fakeShot(width: number, height: number, state?: ImageEditState): string {
  const crop = state?.crop ?? { x: 0, y: 0, w: width, h: height }
  const size = state ? (imageOutputSize(state) ?? { width, height }) : { width, height }
  const shrink = Math.min(1, 1600 / size.width)
  const [w, h] = [Math.round(size.width * shrink), Math.round(size.height * shrink)]
  const u = width / 100
  const blurs = (state?.blurs ?? [])
    .map((r, i) => `<clipPath id="z${i}"><rect x="${r.x}" y="${r.y}" width="${r.w}" height="${r.h}"/></clipPath>` +
      `<g clip-path="url(#z${i})" filter="url(#b)"><use href="#scene"/></g>`)
    .join('')
  const look = state?.look
  const filter = look
    ? `filter:brightness(${2 ** look.exposure}) contrast(${1 + look.contrast}) saturate(${Math.max(0, 1 + look.saturation)})`
    : ''
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${w}" height="${h}" ` +
    `viewBox="${crop.x} ${crop.y} ${crop.w} ${crop.h}" preserveAspectRatio="none" style="${filter}">` +
    `<defs><linearGradient id="sky" y2="1" x2="0"><stop stop-color="#1b2a5a"/><stop offset=".6" stop-color="#c06a3e"/>` +
    `<stop offset="1" stop-color="#f2b36b"/></linearGradient><filter id="b"><feGaussianBlur stdDeviation="${u * 1.5}"/></filter></defs>` +
    `<g id="scene"><rect width="${width}" height="${height}" fill="url(#sky)"/>` +
    `<circle cx="${70 * u}" cy="${height * 0.55}" r="${9 * u}" fill="#ffd9a0"/>` +
    `<path d="M0 ${height * 0.75} Q ${25 * u} ${height * 0.55} ${50 * u} ${height * 0.72} T ${width} ${height * 0.68} V ${height} H 0 Z" fill="#2b1d2e"/>` +
    `<rect x="${3 * u}" y="${3 * u}" width="${22 * u}" height="${5 * u}" rx="${u}" fill="#0008"/>` +
    `<text x="${4.5 * u}" y="${6.6 * u}" font-family="Consolas" font-size="${2.6 * u}" fill="#fff">Player_42  HP 87</text>` +
    `<rect x="${78 * u}" y="${88 * height / 100}" width="${19 * u}" height="${4 * u}" rx="${u}" fill="#0008"/></g>` +
    blurs +
    `</svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

/// The raw clip `item`: the state of the fixture, on its length. With
/// `?edit=mockup`, the edit of the mockup instead (start at 12 s, 48 s to
/// 65 s removed, Voix at 55 %, Micro muted).
function rawEdit(item: MediaItem, mockup = editorEdit === 'mockup'): EditState {
  const duration_ms = item.duration_ms ?? 0
  const raw: EditState = {
    ...clone(editorViewFixture.state as EditState),
    source: { bytes: item.bytes, mtime_ms: item.mtime_ms, duration_ms },
    end_ms: duration_ms,
  }
  if (!mockup || duration_ms < 70_000) return raw
  return {
    ...raw,
    start_ms: 12_000,
    splits_ms: [48_000, 65_000],
    removed_ms: [48_000],
    audio: {
      ...raw.audio,
      mode: 'separate',
      voice: { gain: 0.55, muted: false },
      mic: { gain: 1, muted: true },
    },
  }
}

/// 1 000 levels of a fake waveform: bursts of sound, different per track.
function fakeWaveform(seed: number): number[] {
  const levels: number[] = []
  for (let i = 0; i < 1000; i++) {
    const burst = Math.max(0, Math.sin(i / (23 + seed * 7) + seed)) ** 2
    const grain = (Math.sin(i * 12.9898 + seed * 78.233) * 43758.5453) % 1
    levels.push(Math.round(Math.min(255, 30 + burst * 180 + Math.abs(grain) * 45)))
  }
  return levels
}

/// The filmstrip of a fake clip: 12 plain-colored pictures side by side.
function fakeFilmstrip(): string {
  const colors = ['#0b1630', '#13234a', '#1a2b4d', '#3b2a3a', '#7a4129', '#a5683f', '#c98552', '#7a4129', '#1a2b4d', '#0b1630', '#13234a', '#3b2a3a']
  const tiles = colors.map((c, i) => `<rect x="${i * 128}" width="128" height="72" fill="${c}"/>`).join('')
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1536" height="72">${tiles}</svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

/// The tracks of the fixture, as `?tracks=` asks: `mix` (Mix only),
/// `separate` (no Mix), `none` (no sound); all three otherwise.
function fakeTracks(): TrackView[] {
  const all = (editorViewFixture.tracks as TrackView[]).map((t, i) => ({ ...t, waveform: fakeWaveform(i + 1) }))
  if (editorTracks === 'none') return []
  if (editorTracks === 'mix') return all.filter((t) => t.track === 'mix')
  if (editorTracks === 'separate') return all.filter((t) => t.track !== 'mix')
  return all
}

/// The plan of a fake export of `item`: in fast mode (MP4, MKV), each kept
/// part starts on the whole second before it (one keyframe per second, as
/// the clips have); a vertical copy is H.264 1080×1920 with the Mix alone; a
/// crop gives its size. A WebM is AV1 + Opus at an AMF-aligned size; a GIF at most 480 px high,
/// without sound; an M4A without image, refused without sound. The tracks
/// are those `?tracks=` leaves. Same names, refusals and warnings as
/// `plan_export`; the video filter and bitrates are the fixture's.
function fakePlan(item: MediaItem, state: EditState, presetName: string): ExportPlan {
  const preset = presets.find((p) => p.name === presetName)
  if (!preset) throw `Unknown preset: ${presetName}`
  if (preset.format !== state.format.kind) {
    throw `invalid edit: preset "${preset.name}" is for ${preset.format}, not ${state.format.kind}`
  }
  if (keptMs(state) < 100) throw 'invalid edit: less than 100 ms kept'
  const container = state.container
  const fastAllowed =
    (container === 'mp4' || container === 'mkv') &&
    state.format.kind === 'original' &&
    state.format.crop === null &&
    // As the core: a look, a fade, a speed (of a kept piece) or overlays
    // change the pictures, which are encoded again. Normalisation does not.
    isNeutral(state.look) &&
    state.fade_in_ms === 0 &&
    state.fade_out_ms === 0 &&
    !pieces(state).some((p) => !p.removed && speedOf(state, p.from) !== 1) &&
    state.overlays.length === 0 &&
    preset.codec === 'same' &&
    preset.video_bitrate_bps === null &&
    preset.max_size_mb === null
  const fast = fastAllowed && state.quality === 'fast'
  const exact = keptRanges(state)
  const kept = exact.map(([from, to]): [number, number] => [fast ? Math.floor(from / 1000) * 1000 : from, to])
  const merged: [number, number][] = []
  for (const [from, to] of kept) {
    const last = merged[merged.length - 1]
    if (last && from <= last[1]) last[1] = Math.max(last[1], to)
    else merged.push([from, to])
  }
  const dropped = kept.length - merged.length
  const warnings: string[] =
    dropped === 1
      ? ["1 removed part is too short for the fast export: it will be kept. Choose Precise to remove it."]
      : dropped > 1
        ? [`${dropped} removed parts are too short for the fast export: they will be kept. Choose Precise to remove them.`]
        : []
  const start_extra_ms = merged.length > 0 ? state.start_ms - merged[0][0] : 0
  const base = clone(exportPlanFixture as unknown as ExportPlan)
  const vertical = state.format.kind !== 'original'
  const crop = state.format.kind === 'original' ? state.format.crop : null
  const stem = item.name.replace(/\.[^.]*$/, '')
  const duration_ms = fast ? merged.reduce((sum, [from, to]) => sum + to - from, 0) : keptMs(state)
  if (preset.max_duration_s !== null && duration_ms > preset.max_duration_s * 1000) {
    warnings.push(`Longer than ${preset.max_duration_s} s: the platform may refuse the copy.`)
  }
  if (container === 'gif' && duration_ms > 30_000) {
    warnings.push('A GIF longer than 30 s is very heavy: prefer a shorter clip.')
  }
  let width = vertical ? (preset.width ?? 1080) : (crop?.w ?? item.width ?? base.width)
  let height = vertical ? (preset.height ?? 1920) : (crop?.h ?? item.height ?? base.height)
  // The sound of the clip as `?tracks=` has it: the Mix alone for a vertical
  // copy, or with a preset that asks for it.
  const present = fakeTracks().map((t) => t.track)
  const tracks = base.audio.filter((t) => present.includes(t.track))
  const mixOnly = vertical || preset.audio === 'mix_only'
  const audio = container === 'gif' ? [] : mixOnly ? tracks.slice(0, 1) : tracks
  // A size limit, as the core: the video gets what the sound leaves it of
  // 95 % of the limit; pictures too large for that bitrate are made smaller
  // (1080 then 720 on their short side).
  let video_bitrate_bps = base.video_bitrate_bps
  if (preset.max_size_mb !== null && container !== 'gif' && container !== 'm4a') {
    const total = Math.floor((preset.max_size_mb * 1024 * 1024 * 8 * 0.95 * 1000) / Math.max(1, duration_ms))
    const room = Math.max(0, total - 128_000 * audio.length)
    if (room < 1_000_000) {
      warnings.push(
        `Too long for ${preset.max_size_mb} MB: the copy will look rough, and may be larger. Shorten the clip.`,
      )
    }
    const ample = (width * height * 12_000_000) / (1920 * 1080)
    const short = Math.min(width, height)
    const max = room >= ample ? short : room >= 2_500_000 ? 1080 : 720
    if (short > max) {
      const scaled = (side: number) => Math.max(2, Math.floor(Math.round((side * max) / short) / 2) * 2)
      ;[width, height] = [scaled(width), scaled(height)]
    }
    video_bitrate_bps = Math.max(300_000, Math.min(video_bitrate_bps, room))
  }
  // A GIF is at most 480 px high (the width follows, even; never enlarged);
  // its rate, the clip's up to 15 i/s, is not in the plan the front gets.
  if (container === 'gif' && height > 480) {
    width = Math.max(2, Math.floor((width * 480) / height / 2) * 2)
    height = 480
  }
  // A WebM takes the nearest size AMF's AV1 encoder codes without black
  // edges: width a multiple of 64, height of 16 (a tie goes down).
  if (container === 'webm') {
    const nearest = (value: number, step: number) => Math.max(step, Math.floor((value + step / 2 - 1) / step) * step)
    ;[width, height] = [nearest(width, 64), nearest(height, 16)]
  }
  if (container === 'm4a') [width, height] = [0, 0]
  if (container === 'm4a' && audio.length === 0) throw "This clip has no sound."
  return {
    ...base,
    quality: fast ? 'fast' : 'precise',
    fast_allowed: fastAllowed,
    segments_us: merged.map(([from, to]) => [from * 1000, to * 1000]),
    start_extra_ms: Math.max(0, start_extra_ms),
    removals_dropped: dropped,
    duration_ms,
    width,
    height,
    codec: container === 'webm' ? 'av1' : vertical || preset.codec === 'h264' ? 'h264' : base.codec,
    video_bitrate_bps: container === 'm4a' ? 0 : video_bitrate_bps,
    audio,
    audio_codec: container === 'webm' ? 'opus' : 'aac',
    has_video: container !== 'm4a',
    container,
    faststart: container === 'm4a' || (vertical && container === 'mp4'),
    file_stem: `${stem} (${vertical ? 'vertical' : 'edited'})`,
    warnings,
  }
}

type Args = Record<string, unknown>

const commands: Record<string, (args: Args) => unknown> = {
  library_list: (args) => media.filter((item) => matches(item, (args.query ?? {}) as LibraryQuery)),
  library_games: (): GameCount[] =>
    [...new Set(media.map((item) => item.game))]
      .sort((a, b) => a.localeCompare(b))
      .map((game) => ({ game, count: media.filter((item) => item.game === game).length })),
  library_game_tiles: (): GameTile[] => {
    const games = [...new Set(media.map((item) => item.game))]
    const excluded = (settings.config?.detection.exclude ?? []).map((exe) => exe.toLowerCase())
    for (const profile of profiles.profiles) {
      if (excluded.includes(profile.exe.toLowerCase())) continue
      const game = profileGame(profile)
      if (!games.some((g) => profileOfGame(g) === profile || g.toLowerCase() === game.toLowerCase())) games.push(game)
    }
    return games
      .sort((a, b) => a.localeCompare(b))
      .map((game) => {
        const items = media.filter((item) => item.game === game)
        const rank = (m: MediaItem) => `${m.kind === 'clip' ? 1 : 0} ${m.taken_at}`
        const latest = items.reduce<MediaItem | null>((best, m) => (!best || rank(m) > rank(best) ? m : best), null)
        const exe = profileOfGame(game)?.exe ?? null
        return {
          game,
          count: items.length,
          bytes: items.reduce((sum, m) => sum + m.bytes, 0),
          latest: latest && clone(latest),
          cover: covers.get(game.toLowerCase()) ?? null,
          exe,
          icon: exe ? exeIconOf(exe) : null,
        }
      })
  },
  sessions_list: (): SessionSummary[] =>
    sessionDetails().map(({ stretches: _stretches, media: _media, copies: _copies, ...summary }) => summary),
  session_get: (args): SessionDetail | null => {
    const list = sessionDetails()
    const id = String(args.id)
    const ms = (text: string) => Date.parse(text.replace(' ', 'T'))
    const until = ms(args.end ? String(args.end) : id)
    const left = (s: SessionDetail) => ms(s.start) - 90 * 60_000 <= until && ms(id) <= ms(s.end) + 90 * 60_000
    return list.find((s) => s.id === id) ?? list.find(left) ?? null
  },
  period_recap: (args): PeriodRecap | null => periodRecapOf(args.kind as PeriodKind, args.day ? String(args.day) : null),
  session_show: () => undefined,
  session_pending: () => null,
  session_recap_set: (args) => {
    if (!settings.config) return
    settings.config.sessions = { ...settings.config.sessions, look: args.look as SessionLook, recap_sound: args.sound === true }
    emit('config-changed', settings.config)
  },
  recap_extract: async (args): Promise<ArrayBuffer> => {
    const clip = media.find((item) => item.id === args.id)
    if (!clip) throw 'This media is no longer in the library'
    const [num, den] = args.fps as [number, number]
    const count = Math.ceil((Number(args.lengthMs) * num) / den / 1000)
    return packed(await Promise.all(Array.from({ length: count }, (_, i) => mockFrame(clip, i / count, Number(args.width)))))
  },
  recap_sound: (args): ArrayBuffer => mockSound(args.parts as SoundAsk[], Number(args.totalMs)),
  recap_start: (args): string => {
    if (status.game) throw 'A game is running: come back after your game'
    mockRecap = { token: `recap-${++mockRecaps}`, kind: String(args.kind), frames: Number(args.frames), received: 0, bytes: 0 }
    return mockRecap.token
  },
  recap_frame: (args) => {
    if (!mockRecap) throw "This session can't be shared this way"
    mockRecap.received++
    mockRecap.bytes += (args as unknown as Uint8Array).length
  },
  recap_finish: () => {
    const recap = mockRecap
    if (!recap || recap.received !== recap.frames) throw "This session can't be shared this way"
    const tell = (event: Partial<RecapEvent>) =>
      emit('session-recap', { token: recap.token, phase: 'running', progress: 0, bytes: null, fits: null, error: null, ...event })
    let step = 0
    const timer = setInterval(() => {
      if (mockRecap !== recap) return clearInterval(timer)
      step++
      if (step < 10) return tell({ progress: step / 10 })
      clearInterval(timer)
      tell({ phase: 'done', progress: 1, bytes: recap.bytes, fits: recap.bytes < 20 * 1024 * 1024 })
    }, 120)
  },
  recap_cancel: (args) => {
    if (mockRecap?.token !== args.token) return
    mockRecap = null
    emit('session-recap', { token: args.token, phase: 'cancelled', progress: 0, bytes: null, fits: null, error: null })
  },
  recap_copy: () => undefined,
  recap_save: () => `C:\\Users\\Example\\Videos\\Session 2026-12-11.${mockRecap?.kind === 'gif' ? 'gif' : 'mp4'}`,
  recap_voices: (args): number[] => (args.ids as number[]).filter((id) => id % 3 === 0),
  session_picture_copy: () => undefined,
  session_picture_save: () => 'C:\\Users\\Example\\Pictures\\Session 2026-12-11.png',
  plays_erase: () => {
    for (const evening of EVENINGS) evening.played = false
    emit('library-changed', { added: [], updated: [], removed: [], reset: true, root_missing: null })
  },
  library_set_cover: (args): Cover => {
    const game = String(args.game)
    if (!/\.(png|jpe?g|webp)$/i.test(String(args.path))) throw 'Choose a PNG, JPEG or WebP image.'
    const cover = { key: game.toLowerCase(), mtime_ms: Date.now() }
    covers.set(game.toLowerCase(), cover)
    return cover
  },
  library_clear_cover: (args) => {
    covers.delete(String(args.game).toLowerCase())
  },
  library_rename: (args): MediaItem => {
    const item = media.find((m) => m.id === args.id)
    if (!item) throw "This media is no longer in the library"
    const name = String(args.name).trim()
    if (!name) throw "This name isn't valid"
    const ext = item.name.slice(item.name.lastIndexOf('.'))
    item.name = name + ext
    item.path = item.path.slice(0, item.path.lastIndexOf('\\') + 1) + item.name
    return item
  },
  library_set_favourite: (args): MediaItem[] => {
    const updated: MediaItem[] = []
    for (const id of args.ids as number[]) {
      const at = media.findIndex((m) => m.id === id)
      if (at < 0) continue
      media[at] = { ...media[at], favourite: args.on as boolean }
      updated.push(media[at])
    }
    if (updated.length) emit('library-changed', { added: [], updated, removed: [], reset: false, root_missing: null })
    return updated
  },
  cleaning_find: async (args): Promise<CleaningSuggestion[]> => {
    await new Promise((resolve) => setTimeout(resolve, 600))
    const rules = args.rules as CleaningRules
    const before = stamps(new Date(new Date(media[0]?.taken_at.replace(' ', 'T')).setMonth(new Date().getMonth() - rules.old_months)))[0]
    return media
      .flatMap((item, i): CleaningSuggestion[] => {
        if (item.favourite) return []
        const clip = item.kind === 'clip'
        const twin = rules.duplicates && i % 40 === 5 ? (media[i + 1] ?? null) : null
        const reasons: CleaningReason[] = twin ? [clip ? 'same_moment' : i % 80 === 5 ? 'same_file' : 'alike'] : []
        if (rules.old_months && item.taken_at < before) reasons.push('old')
        if (rules.poor && i % 70 === 3) reasons.push(clip ? 'short' : i % 140 === 3 ? 'tiny' : 'blank')
        if (rules.large_mb && item.bytes >= rules.large_mb * 1e6) reasons.push('large')
        return reasons.length ? [{ item: clone(item), reasons, same_as: twin && clone(twin) }] : []
      })
      .sort((a, b) => b.item.bytes - a.item.bytes)
  },
  cleaning_stop: () => undefined,
  cleaning_remove: (args): DeleteResult => {
    // The first one is open in a player.
    const [held, ...ids] = args.ids as number[]
    const deleted = ids.length ? ids : [held]
    for (const id of deleted) media.splice(media.findIndex((m) => m.id === id), 1)
    emit('library-changed', { added: [], updated: [], removed: deleted, reset: false, root_missing: null })
    return { deleted, kept: ids.length ? [{ id: held, reason: 'the file is open in another program' }] : [], undo: null }
  },
  library_delete: (args): DeleteResult => {
    const ids = args.ids as number[]
    const deleted = ids.filter((id) => media.some((m) => m.id === id))
    const gone = media.filter((m) => deleted.includes(m.id))
    for (const id of deleted) media.splice(media.findIndex((m) => m.id === id), 1)
    if (!gone.length) return { deleted, kept: [], undo: null }
    deletions.push(gone)
    return { deleted, kept: [], undo: deletions.length }
  },
  library_undelete: (args): MediaItem[] => {
    const back = deletions[Number(args.undo) - 1] ?? []
    if (!back.length) throw "Some files couldn't be put back: restore them from the Windows Recycle Bin"
    deletions[Number(args.undo) - 1] = []
    media.push(...back)
    media.sort((a, b) => b.taken_at.localeCompare(a.taken_at) || b.id - a.id)
    emit('library-changed', { added: clone(back), updated: [], removed: [], reset: false, root_missing: null })
    return clone(back)
  },
  library_copy_files: (args): number => (args.ids as number[]).filter((id) => media.some((m) => m.id === id)).length,
  library_assign_game: (args): AssignResult => {
    const game = String(args.game).trim()
    if (!game) throw "This game name isn't valid"
    const folder = media.find((m) => m.game.toLowerCase() === game.toLowerCase())?.game ?? game
    const moved: MediaItem[] = []
    const kept: AssignResult['kept'] = []
    for (const id of args.ids as number[]) {
      const item = media.find((m) => m.id === id)
      if (!item) {
        kept.push({ id, reason: "this media is no longer in the library" })
        continue
      }
      const prefix = `${item.game} `
      if (item.name.toLowerCase().startsWith(prefix.toLowerCase()) && /^\d{4}-\d{2}-\d{2} /.test(item.name.slice(prefix.length)))
        item.name = `${folder} ${item.name.slice(prefix.length)}`
      item.game = folder
      item.path = `${LIBRARY_DIR}\\${folder}\\${item.name}`
      moved.push(item)
    }
    if (moved.length) emit('library-changed', { added: [], updated: moved, removed: [], reset: false, root_missing: null })
    return { moved, kept }
  },
  library_reveal: () => undefined,
  library_reveal_path: () => undefined,
  library_export_image: (args): string => {
    const item = media.find((m) => m.id === args.id)
    if (!item) throw "This media is no longer in the library"
    if (item.kind !== 'screenshot') throw "Only screenshots can be exported as images."
    const ext = args.format === 'webp' ? 'webp' : 'jpg'
    return `${item.path.slice(0, item.path.lastIndexOf('.'))}.${ext}`
  },
  library_open: () => undefined,
  library_rescan: (): LibraryRescan => ({
    added: [],
    updated: [],
    removed: [],
    parts_deleted: 0,
    root_missing: rescanCase === 'missing',
    kept_offline: 0,
    incomplete: [],
    skipped: rescanCase === 'skipped',
  }),
  settings_get: () => settings,
  language_get: (): LanguageView => {
    const view = languageView()
    shownLanguage = spoken(view)
    return view
  },
  settings_save: async (args): Promise<SettingsView> => {
    // As long as the engine takes to answer.
    await new Promise((resolve) => setTimeout(resolve, 600))
    if (!settings.config) throw "config.toml can't be read: reset it or open the file"
    if (settings.stale) throw "config.toml was changed outside the app: click Reload"
    const config = args.config as Config
    const from = settings.library_dir
    const to = config.library_dir ?? LIBRARY_DIR
    const relocating = to.toLowerCase() !== from.toLowerCase()
    if (relocating && moving) throw 'The library is being moved'
    if (refuseSave) {
      throw `The settings weren't applied: hotkey ${config.hotkeys.clip} is already registered by another program`
    }
    if (status.buffer && JSON.stringify(config.profile) !== JSON.stringify(settings.config.profile)) {
      status.pending_settings = true
      emit('engine-status', status)
    }
    // `[share]` changed in the window: `share_settings` reads it from then on.
    if (JSON.stringify(config.share) !== JSON.stringify(settings.config.share)) shareSettings.config = clone(config.share)
    settings = { ...settings, config, autostart: Boolean(args.autostart), library_dir: to }
    followLanguage()
    emit('config-changed', config)
    if (relocating && args.moveFiles) fakeMove(from, to)
    return settings
  },
  settings_reset: (): SettingsView => {
    settings = clone(settingsViewFixture as SettingsView)
    followLanguage()
    emit('config-changed', settings.config)
    return settings
  },
  settings_reload: (): SettingsView => {
    // As if the user had fixed the file meanwhile; a file changed by hand
    // (`?config=stale`) is read with another clip hotkey.
    const changedByHand = settings.stale
    settings = clone(settingsViewFixture as SettingsView)
    if (changedByHand && settings.config) settings.config.hotkeys.clip = 'Ctrl+Shift+F10'
    followLanguage()
    emit('config-changed', settings.config)
    return settings
  },
  buffer_estimate: (args): number => {
    const merged: ProfileOverrides = { ...(args.profile as ProfileOverrides), ...((args.game ?? {}) as ProfileOverrides) }
    const mbps = typeof merged.bitrate_mbps === 'number' ? merged.bitrate_mbps : 50
    return ((mbps * 1_000_000) / 8) * (merged.buffer_seconds ?? 30)
  },
  open_config_file: () => undefined,
  diagnostic_copy: () => undefined,
  profiles_list: () => profiles,
  profile_add: (args): GameProfile => {
    const exe = String(args.exe).split(/[\\/]/).pop()!.trim()
    if (profiles.profiles.some((p) => p.exe.toLowerCase() === exe.toLowerCase())) {
      throw `The profile wasn't created: ${exe} already has a profile`
    }
    const stem = exe.replace(/\.exe$/i, '')
    const profile: GameProfile = {
      exe,
      name: (args.name as string | null) || null,
      overrides: {},
      file: `C:\\Users\\Example\\AppData\\Roaming\\Captuwured\\profiles\\${stem}.toml`,
    }
    profiles.profiles.push(profile)
    return profile
  },
  profile_save: async (args): Promise<GameProfile> => {
    await new Promise((resolve) => setTimeout(resolve, 400))
    const sent = args.profile as GameProfile
    const found = findProfile(sent.exe)
    // The game being recorded: as the engine, once it reads the file again.
    const current = status.buffer && status.game_exe?.toLowerCase() === found.exe.toLowerCase()
    const RECORDING = ['buffer_seconds', 'resolution', 'fps', 'bitrate_mbps', 'codec', 'tracks', 'mic', 'voice'] as const
    const recording = (o: ProfileOverrides) => JSON.stringify(RECORDING.map((key) => o[key] ?? null))
    if (current && recording(found.overrides) !== recording(sent.overrides)) {
      status.pending_settings = true
      emit('engine-status', status)
    }
    found.name = sent.name
    found.overrides = sent.overrides
    return found
  },
  profile_delete: async (args) => {
    await new Promise((resolve) => setTimeout(resolve, 300))
    const found = findProfile(String(args.exe))
    if (refuseDelete) throw "The profile wasn't deleted: the file is open in another program"
    profiles.profiles.splice(profiles.profiles.indexOf(found), 1)
  },
  hotkeys_check: (args) => checkHotkeys(args.hotkeys as HotkeyConfig),
  hotkeys_suspend: () => undefined,
  engine_request: () => undefined,
  engine_status: () => status,
  // `?update=1`: a newer version is out (found at start).
  app_update_get: (): AppUpdate | null => (params.get('update') ? appUpdateFixture : null),
  app_update_check: async (): Promise<AppUpdate | null> => {
    await sleep(600)
    if (!params.get('update')) return null
    emit('app-update', appUpdateFixture)
    return appUpdateFixture
  },
  app_update_install: async (): Promise<void> => {
    const total = 18_000_000
    for (let downloaded = 0; downloaded <= total; downloaded += 1_500_000) {
      emit('app-update-progress', { downloaded, total })
      await sleep(120)
    }
  },
  audio_devices: (): AudioDevicesView => ({
    inputs: [...audioDevicesFixture.inputs, { id: '{webcam}', name: 'Microphone (HD Webcam)' }],
    outputs: [...audioDevicesFixture.outputs, { id: '{screen}', name: 'Speakers (Monitor)' }],
  }),
  audio_output_allow: () => {},
  running_programs: (): RunningProgram[] => {
    const programs = [
      { exe: 'StarCitizen.exe', title: 'Star Citizen' },
      { exe: 'Discord.exe', title: '#general - Discord' },
      { exe: 'ShareX.exe', title: 'ShareX 17.0' },
      { exe: 'Spotify.exe', title: 'Spotify Premium' },
    ]
    const current = status.game_exe?.toLowerCase()
    return programs
      .map((p) => ({ ...p, current: p.exe.toLowerCase() === current, icon: exeIconOf(p.exe) }))
      .sort((a, b) => Number(b.current) - Number(a.current))
  },
  open_window: (args) => navigate(args.page as Page),
  app_pending_page: () => {
    const page = pendingPage
    pendingPage = null
    return page
  },
  editor_open: (args) => {
    const item = media.find((m) => m.id === args.id)
    if (!item) throw "This media is no longer in the library"
    editorPending = item.id
    navigate('editor')
    emit('editor-load', { id: item.id })
  },
  editor_pending: () => editorPending,
  editor_leave: (args) => {
    if (editorPending === (args.id as number | null)) editorPending = null
  },
  editor_load: async (args): Promise<EditorView> => {
    // As the app: a `CommandError`, with no code for a plain error.
    let item: MediaItem
    if (media.find((m) => m.id === args.id)?.kind === 'screenshot') {
      throw { code: 'editor_image', message: 'This is a screenshot: it opens in the screenshot editor' }
    }
    try {
      item = editedClip(args.id)
    } catch (message) {
      throw { code: null, message: String(message) }
    }
    await new Promise((resolve) => setTimeout(resolve, editorSlow))
    return {
      ...clone(editorViewFixture as unknown as EditorView),
      item,
      duration_ms: item.duration_ms ?? 0,
      width: item.width ?? 0,
      height: item.height ?? 0,
      source_url: editorVideo?.startsWith('/') ? editorVideo : editorViewFixture.source_url,
      filmstrip_url: fakeFilmstrip(),
      tracks: fakeTracks(),
      state: edits.get(item.id) ?? rawEdit(item),
      presets: clone(presets),
    }
  },
  editor_save: (args) => {
    const state = args.state as EditState
    if (keptMs(state) < 100) throw 'Keep at least 100 ms of the clip'
    edits.set(editedClip(args.id).id, clone(state))
  },
  editor_reset: (args): EditState => {
    const item = editedClip(args.id)
    edits.delete(item.id)
    return rawEdit(item, false)
  },
  editor_plan: (args): ExportPlan => fakePlan(editedClip(args.id), args.state as EditState, String(args.preset)),
  editor_import_preset: (): Preset[] => {
    if (presets.some((p) => p.name.toLowerCase() === IMPORTED.name.toLowerCase())) {
      throw `The preset wasn't imported: the name “${IMPORTED.name}” is already taken`
    }
    presets.push(clone(IMPORTED))
    return clone(presets)
  },
  editor_save_preset: (args): Preset[] => {
    const file = args.file as PresetFile
    const name = file.name.trim()
    if (!name) throw "The preset wasn't saved: the name is empty"
    if (presets.some((p) => p.name.toLowerCase() === name.toLowerCase())) {
      throw `The preset wasn't saved: the name “${name}” is already taken`
    }
    presets.push({
      name,
      format: file.format,
      width: file.width ?? null,
      height: file.height ?? null,
      codec: file.codec ?? 'h264',
      video_bitrate_bps: file.video_bitrate_mbps ? file.video_bitrate_mbps * 1_000_000 : null,
      max_duration_s: file.max_duration_s ?? null,
      max_size_mb: file.max_size_mb ?? null,
      audio: file.audio === 'all' ? 'all_tracks' : 'mix_only',
      own: true,
    })
    return clone(presets)
  },
  editor_delete_preset: (args): Preset[] => {
    const at = presets.findIndex((p) => p.own && p.name === args.name)
    if (at < 0) throw `The preset wasn't deleted: no preset is named “${String(args.name)}”`
    presets.splice(at, 1)
    return clone(presets)
  },
  editor_proxy: async (args): Promise<string> => {
    editedClip(args.id)
    for (let step = 0; step <= 10; step++) {
      await new Promise((resolve) => setTimeout(resolve, 20))
      emit('editor-proxy-progress', { progress: step / 10 })
    }
    return editorViewFixture.source_url.replace(/source$/, 'proxy.mp4')
  },
  editor_export: (args) => {
    // As the app: a `CommandError`, with no code for a plain error.
    const refused = (message: unknown) => ({ code: null, message: String(message) })
    let item: MediaItem
    let plan: ExportPlan
    const state = args.state as EditState
    try {
      item = editedClip(args.id)
      plan = fakePlan(item, state, String(args.preset))
    } catch (message) {
      throw refused(message)
    }
    const replace = args.replace === true && state.container === 'mp4'
    const original = item.name.replace(/\.[^.]*$/, '')
    const name = replace ? original : String(args.name).replace(/[<>:"/\\|?*]/g, '').trim()
    if (!name || /^[. ]*$/.test(name)) throw refused("This name isn't valid")
    if (exporting) throw refused('An export is already running')
    // The layer drawn before the crop, the format or the preset changed.
    const layerFits = overlayLayer?.width === plan.width && overlayLayer?.height === plan.height
    if (plan.has_video && state.overlays.length > 0 && !layerFits) {
      throw { code: 'overlay_size', message: "The overlay layer doesn't fit the size of the copy any more" }
    }
    // As the app: ` (2)`… when the name is taken in the folder of the clip.
    const folder = item.path.slice(0, item.path.lastIndexOf('\\') + 1).toLowerCase()
    // The copies outside the library (MKV, WebM, GIF, M4A) are kept here.
    const ext = state.container
    const taken = (stem: string) =>
      [...media.map((m) => m.path), ...unindexed].some((p) => p.toLowerCase() === `${folder}${stem.toLowerCase()}.${ext}`)
    let free = name
    for (let n = 2; !replace && taken(free); n++) free = `${name} (${n})`
    fakeExport(item, free, ext, state.format.kind !== 'original' || state.quality === 'precise' || ext !== 'mp4', replace ? plan : null)
    return free
  },
  editor_export_cancel: () => {
    if (exporting) exporting.cancelled = true
  },
  editor_pause_buffer: () => {
    if (!status.buffer) return
    status.buffer = null
    emit('engine-status', status)
  },
  editor_overlay_put: (args) => {
    const png = args as unknown as Uint8Array
    if (png.length === 0) {
      overlayLayer = null
      return
    }
    const refused = (message: string) => ({ code: null, message })
    if (png.length > 64 * 1024 * 1024) throw refused('The overlay layer is too large (64 MiB at most)')
    const size = pngSize(png)
    if (!size) throw refused("The overlay layer isn't a valid PNG")
    overlayLayer = size
  },
  image_editor_load: async (args): Promise<ImageEditorView> => {
    let item: MediaItem
    try {
      item = editedShot(args.id)
    } catch (message) {
      throw { code: null, message: String(message) }
    }
    await new Promise((resolve) => setTimeout(resolve, editorSlow))
    const stamp = shotStamp(item)
    return {
      id: item.id,
      name: item.name,
      width: stamp.width,
      height: stamp.height,
      url: fakeShot(stamp.width, stamp.height),
      state: clone(imageEdits.get(item.id) ?? rawImageEdit(item)),
      looks: clone(looks),
      game: item.game,
      taken_at: item.taken_at,
      warning: null,
    }
  },
  image_editor_save: (args) => {
    const item = editedShot(args.id)
    const state = args.state as ImageEditState
    if (state.blurs.length > 16) throw `invalid edit: ${state.blurs.length} blur zones, at most 16`
    imageEdits.set(item.id, { ...clone(state), source: shotStamp(item) })
  },
  image_editor_reset: (args): ImageEditState => {
    const item = editedShot(args.id)
    imageEdits.delete(item.id)
    return rawImageEdit(item)
  },
  image_editor_preview: async (args): Promise<string> => {
    const item = editedShot(args.id)
    const state = args.state as ImageEditState
    const size = imageOutputSize(state)
    if (!size) throw { code: null, message: 'invalid edit' }
    await new Promise((resolve) => setTimeout(resolve, 120))
    return fakeShot(item.width ?? 0, item.height ?? 0, state)
  },
  image_editor_export: async (args): Promise<MediaItem | string> => {
    const refused = (message: string, code: string | null = null) => ({ code, message })
    const item = editedShot(args.id)
    const state = args.state as ImageEditState
    const size = imageOutputSize(state)
    if (!size) throw refused('invalid edit')
    if (Math.max(size.width, size.height) > 16384) {
      throw refused(`The copy would be ${size.width} × ${size.height} pixels: at most 16384 a side`, 'image_too_large')
    }
    const layerFits = overlayLayer?.width === size.width && overlayLayer?.height === size.height
    if (state.overlays.length > 0 && !layerFits) {
      throw refused("The overlay layer doesn't fit the size of the copy any more", 'overlay_size')
    }
    await new Promise((resolve) => setTimeout(resolve, 400))
    if (args.replace === true && state.output === 'png') {
      Object.assign(item, { width: size.width, height: size.height, mtime_ms: Date.now() })
      imageEdits.delete(item.id)
      emit('library-changed', { added: [], updated: [item], removed: [], reset: false, root_missing: null })
      return clone(item)
    }
    const folder = item.path.slice(0, item.path.lastIndexOf('\\') + 1)
    const stem = item.name.replace(/\.[^.]*$/, '')
    const ext = state.output === 'jpeg' ? 'jpg' : state.output
    const taken = (name: string) =>
      [...media.map((m) => m.path), ...unindexed].some((p) => p.toLowerCase() === `${folder}${name}`.toLowerCase())
    let name = `${stem} (edited).${ext}`
    for (let n = 2; taken(name); n++) name = `${stem} (edited) (${n}).${ext}`
    const path = folder + name
    if (state.output !== 'png') {
      unindexed.push(path)
      return path
    }
    const id = media.reduce((max, m) => Math.max(max, m.id), 0) + 1
    const copy: MediaItem = { ...item, id, name, path, width: size.width, height: size.height, upload_status: 'none', share_url: null }
    media.unshift(copy)
    emit('library-changed', { added: [copy], updated: [], removed: [], reset: false, root_missing: null })
    return clone(copy)
  },
  looks_list: (): LooksView => ({ looks: clone(looks), left_out: clone(looksLeftOut) }),
  look_save: (args): LookView => {
    const name = String(args.name).trim()
    const refused = (why: string) => ({ code: null, message: `The look wasn't saved: ${why}` })
    if (!name) throw refused('the name is empty')
    if (isBuiltinLook(name)) throw refused(`the name “${name}” is that of a built-in look`)
    if (looks.some((l) => l.name.toLowerCase() === name.toLowerCase())) throw refused(`the name “${name}” is already taken`)
    const look: LookView = { name, label: name, builtin: false, values: clone(args.values as LookValues) }
    looks.push(look)
    return look
  },
  look_import: (): LookView => {
    if (looks.some((l) => l.name.toLowerCase() === IMPORTED_LOOK.name.toLowerCase())) {
      throw { code: null, message: `The look wasn't imported: the name “${IMPORTED_LOOK.name}” is already taken` }
    }
    looks.push(clone(IMPORTED_LOOK))
    return clone(IMPORTED_LOOK)
  },
  look_delete: (args) => {
    const name = String(args.name).trim()
    const refused = (why: string) => ({ code: null, message: `The look wasn't deleted: ${why}` })
    if (isBuiltinLook(name)) throw refused(`the name “${name}” is that of a built-in look`)
    const at = looks.findIndex((l) => !l.builtin && l.name.toLowerCase() === name.toLowerCase())
    if (at < 0) throw refused(`no look is named “${name}”`)
    looks.splice(at, 1)
  },
  look_file_delete: (args) => {
    const file = String(args.file)
    const at = looksLeftOut.findIndex((f) => f.file === file)
    if (at < 0) throw { code: null, message: `The file wasn't deleted: the looks folder has no file “${file}”` }
    looksLeftOut.splice(at, 1)
  },
  overlay_image_add: (): OverlayImage => {
    let file = 'logo.png'
    for (let n = 2; overlayImages.has(file); n++) file = `logo (${n}).png`
    overlayImages.set(file, TINY_PNG)
    return { file, data_url: TINY_PNG }
  },
  overlay_image_read: (args): string => {
    const file = String(args.file)
    // As the app: a `CommandError`, with no code.
    const refused = (message: string) => ({ code: null, message })
    if (!file || /[/\\:]/.test(file) || file.includes('..')) throw refused(`“${file}” isn't the name of an overlay image`)
    const url = overlayImages.get(file)
    if (!url) throw refused("The image can't be read: file not found")
    return url
  },
  library_show: (args) => {
    const item = media.find((m) => m.id === args.id)
    if (!item) throw "This media is no longer in the library"
    navigate('library')
    emit('library-select', { id: item.id })
  },
  library_pending_select: () => null,
  // The notification window (`/toast.html` in a browser): a clip, a
  // screenshot, an error and a session.
  toast_list: (): ShownToast[] => {
    const clip = media.find((m) => m.kind === 'clip') ?? null
    const shot = media.find((m) => m.kind === 'screenshot') ?? null
    return [
      {
        id: 1,
        title: 'Captuwured: error',
        body: 'recorder: device lost',
        error: true,
        item: null,
        media: false,
        session: null,
        not_game: null,
        game: null,
        lifetime_ms: 10000,
      },
      {
        id: 2,
        title: 'Screenshot saved',
        body: shot?.name ?? '',
        error: false,
        item: shot,
        media: true,
        session: null,
        not_game: null,
        game: shot && { name: shot.game, icon: null },
        lifetime_ms: 7000,
      },
      {
        id: 3,
        title: 'Clip saved',
        body: `${clip?.name ?? ''} · 120 s`,
        error: false,
        item: clip,
        media: true,
        session: null,
        not_game: null,
        game: clip && { name: clip.game, icon: exeIconOf('StarCitizen.exe') },
        lifetime_ms: 7000,
      },
      {
        id: 4,
        title: 'Your session',
        body: '3 h 05 min · 9 clips · 5 screenshots',
        error: false,
        item: null,
        media: false,
        session: sessionDetails()[0]?.id ?? null,
        not_game: null,
        game: null,
        lifetime_ms: 7000,
      },
      {
        id: 5,
        title: 'Buffer started',
        body: 'The last 120 s are kept',
        error: false,
        item: null,
        media: false,
        session: null,
        not_game: 'krita.exe',
        game: { name: 'krita', icon: exeIconOf('krita.exe') },
        lifetime_ms: 7000,
      },
    ]
  },
  toast_dismiss: () => undefined,
  toast_layout: () => undefined,
  share_start: (args): ShareStartResult => {
    const item = mediaById(args.id)
    // As the app: a video is asked with its title, by `youtube_send`.
    if (args.destination === 'youtube' && !shares.some((s) => s.media_id === item.id && s.destination === 'youtube' && (s.stage === 'done' || OPEN_STAGES.includes(s.stage)))) {
      throw 'Choose YouTube in “Share to…” for this clip: its title and who can see it are asked first'
    }
    return startShare(item, (args.destination as string | null) ?? null, (args.public as boolean | null) ?? null)
  },
  youtube_status: (): YoutubeStatus => ({ ...youtube }),
  youtube_connect: (): YoutubeStatus => {
    const again = youtube.phase === 'waiting'
    setYoutube({ phase: 'waiting', message: null })
    if (!again) {
      setTimeout(() => youtube.phase === 'waiting' && setYoutube({ phase: 'connected' }), 3000)
    }
    return { ...youtube }
  },
  youtube_cancel: (): YoutubeStatus => setYoutube({ phase: 'signed_out' }),
  youtube_disconnect: (): YoutubeStatus => {
    for (const share of shares) {
      if (share.destination === 'youtube' && OPEN_STAGES.includes(share.stage)) {
        updateShare(share, { stage: 'cancelled', progress: 0, waits_for_account: false })
      }
    }
    return setYoutube({ phase: 'signed_out', channel: null, message: null })
  },
  youtube_draft: (args): YoutubeDraft => {
    const item = mediaById(args.id)
    if (item.kind !== 'clip') throw 'Only clips can be sent to YouTube'
    const clip = params.get('youtubeclip')
    if (clip === 'unread') throw "This clip can't be read"
    const day = new Intl.DateTimeFormat(settings.config?.ui.language === 'fr' ? 'fr' : 'en', { dateStyle: 'long' })
    const draft: YoutubeDraft = {
      ...clone(youtubeDraftFixture as YoutubeDraft),
      title: `${item.game} · ${day.format(new Date(item.taken_at.replace(' ', 'T')))}`,
      long: clip === 'long',
    }
    if (clip === 'missing') return { ...draft, sounds: ['everything'], sound: null, sound_missing: true }
    if (clip === 'copy') return { ...draft, sounds: [], sound: null }
    return draft
  },
  youtube_send: (args): ShareStartResult => {
    if (params.get('youtubesend') === 'refused') throw 'YouTube is not connected'
    return startShare(mediaById(args.id), 'youtube', null)
  },
  youtube_link: () => undefined,
  editor_share: (args): ShareStartResult => startShare(mediaById(args.copyId), null, null),
  share_start_many: (args): ShareManyResult => {
    const ids = [...new Set(args.ids as number[])]
    const destination = (args.destination as string | null) ?? null
    const publicVideo = (args.public as boolean | null) ?? null
    const items = ids.map(mediaById)
    const shareIds: number[] = []
    for (const item of items) {
      const started = startShare(item, destination, publicVideo)
      // As the app: checked before anything is asked (here the first one
      // tells, the others would say the same).
      if (started.kind === 'needs_public_ok' || started.kind === 'needs_setup') {
        return { kind: started.kind, batch: null, count: 0, name: started.name }
      }
      const id =
        started.share_id ??
        shares.find((s) => s.media_id === item.id && s.stage === 'done' && (destination === null || s.destination === destination))?.id
      if (id !== undefined) shareIds.push(id)
    }
    const batch = ++lastBatch
    watchBatch(batch, shareIds)
    return { kind: 'queued', batch, count: shareIds.length, name: null }
  },
  share_batch_copy_next: (args): ShareBatch => {
    const batch = batches.get(args.batch as number)
    if (!batch) throw 'This group of shares is no longer known: share it again'
    if (!batch.files) throw 'This group of shares has no files for Discord'
    const from = batch.files_copied >= batch.files ? 0 : batch.files_copied
    batch.files_copied = Math.min(from + 10, batch.files)
    return { ...batch }
  },
  share_batch_album: (args): string => {
    const batch = batches.get(args.batch as number)
    if (!batch) throw 'This group of shares is no longer known: share it again'
    if (!batch.album) throw "These links can't make a catbox.moe album"
    batch.album_url ??= `https://catbox.moe/c/mock${batch.batch}`
    return batch.album_url
  },
  share_cancel: (args) => {
    const share = shares.find((s) => s.id === args.shareId)
    if (!share || !OPEN_STAGES.includes(share.stage)) return
    updateShare(share, { stage: 'cancelled', progress: 0, error: null, next_try_ms: null })
  },
  share_retry: (args) => {
    const share = shares.find((s) => s.id === args.shareId)
    if (!share) throw "This share no longer exists"
    if (share.stage === 'failed' || share.stage === 'cancelled') runShare(share)
    else if (OPEN_STAGES.includes(share.stage)) updateShare(share, { next_try_ms: null })
  },
  shares_list: (args): ShareItem[] =>
    [...shares].sort((a, b) => b.updated_ms - a.updated_ms).slice(0, Math.min(Number(args.limit ?? 100), 500)),
  shares_clear: (args): number[] => {
    // As the app, the files gone left aside (the fake library has none on
    // disk): `history` every share over, `unavailable` the failed and
    // cancelled ones; an open share always stays.
    const which = args.which
    if (which !== 'history' && which !== 'unavailable') throw `Unknown clear: ${String(which)}`
    const gone = (s: ShareItem) =>
      which === 'history' ? !OPEN_STAGES.includes(s.stage) : s.stage === 'failed' || s.stage === 'cancelled'
    const ids = shares.filter(gone).map((s) => s.id)
    for (let i = shares.length - 1; i >= 0; i--) if (gone(shares[i])) shares.splice(i, 1)
    if (ids.length) emit('shares-cleared', { ids })
    return ids
  },
  share_copy_link: (args): string => {
    const item = mediaById(args.id)
    const done = shares.filter((s) => s.media_id === item.id && s.stage === 'done' && s.url)
    const url = done.at(-1)?.url ?? item.share_url
    if (!url) throw "This media has no link yet"
    return url
  },
  share_destinations: (args): ShareDestination[] => {
    const id = args.id as number | null
    const share = shareConfig()
    const done = (dest: string) =>
      id !== null && shares.some((s) => s.media_id === id && s.destination === dest && s.stage === 'done')
    const row = (dest: string, label: string, configured: boolean): ShareDestination => {
      const name = dest.startsWith('sxcu:') ? dest.slice(5) : null
      return { id: dest, label, configured, done: done(dest), needs_public_ok: name !== null && !share.public_ok.includes(name) }
    }
    return [
      row('fireshare', 'Fireshare', Boolean(share.fireshare_url) && shareSettings.fireshare_token_set),
      row('discord', 'Discord', true),
      ...(youtube.phase === 'absent' ? [] : [row('youtube', 'YouTube', youtube.phase === 'connected')]),
      row('sxcu:catbox.moe', 'catbox.moe', true),
      ...shareSettings.uploaders.map((u) =>
        row(`sxcu:${u.name}`, u.name, u.secrets.every((field) => uploaderSecrets.has(`uploader/${u.name}/${field}`))),
      ),
    ]
  },
  share_settings: (): ShareSettingsView => ({
    ...shareSettings,
    config: shareConfig(),
    uploaders: shareSettings.uploaders.map(withSaved),
  }),
  share_set_secret: (args) => {
    const key = String(args.key)
    const set = typeof args.value === 'string' && args.value !== ''
    if (key === 'fireshare/token') shareSettings.fireshare_token_set = set
    else if (key === 'fireshare/password') shareSettings.fireshare_password_set = set
    else {
      const [, name, field] = key.match(/^uploader\/([^/]+)\/(.+)$/) ?? []
      const uploader = shareSettings.uploaders.find((u) => u.name === name)
      if (!uploader?.secrets.includes(field)) throw `Unknown secret: ${key}`
      if (set) uploaderSecrets.add(key)
      else uploaderSecrets.delete(key)
    }
  },
  share_test_fireshare: async (): Promise<FireshareTest> => {
    await new Promise((resolve) => setTimeout(resolve, 500))
    const share = shareConfig()
    const token: FireshareTest['token'] = !share.fireshare_url
      ? { status: 'error', message: "Enter the address of the Fireshare server" }
      : !shareSettings.fireshare_token_set
        ? { status: 'error', message: 'No Fireshare token saved' }
        : { status: 'ok', username: share.fireshare_user ?? 'admin', images_enabled: true }
    const login = share.fireshare_url && share.fireshare_user && shareSettings.fireshare_password_set ? 'ok' : 'skipped'
    return { token, login, message: null }
  },
  share_preview_sxcu: (args): SxcuPreview => {
    const name = String(args.path).split(/[\\/]/).pop()!.replace(/\.sxcu$/i, '')
    const builtin = name.toLowerCase() === 'catbox.moe'
    return {
      name,
      host: `https://${name.toLowerCase()}.example.com`,
      method: 'POST',
      body: 'multipart',
      secrets: ['Authorization'],
      builtin,
      replaces: !builtin && shareSettings.uploaders.some((u) => u.name === name),
    }
  },
  share_import_sxcu: (args): UploaderView => {
    const name = String(args.path).split(/[\\/]/).pop()!.replace(/\.sxcu$/i, '')
    if (name.toLowerCase() === 'catbox.moe') {
      throw "The uploader wasn't imported: catbox.moe is already built into the app (change the Name field of the .sxcu file to import it under another name)"
    }
    const uploader: UploaderView = {
      name,
      url: `https://${name.toLowerCase()}.example.com/api/upload`,
      secrets: ['Authorization'],
      secrets_saved: [],
      addon: null,
    }
    // As the app: a host imported (again) is warned about again.
    forgetPublicOk(name)
    shareSettings.uploaders = [...shareSettings.uploaders.filter((u) => u.name !== name), uploader].sort((a, b) =>
      a.name.toLowerCase().localeCompare(b.name.toLowerCase()),
    )
    return uploader
  },
  share_remove_uploader: (args) => {
    const name = String(args.name)
    const found = shareSettings.uploaders.find((u) => u.name === name)
    if (!found) {
      throw `The uploader wasn't removed: ${name} isn't imported`
    }
    if (found.addon) {
      throw `The uploader wasn't removed: ${name} comes from an add-on: remove it from Add-ons`
    }
    forgetPublicOk(name)
    shareSettings.uploaders = shareSettings.uploaders.filter((u) => u.name !== name)
    for (const key of [...uploaderSecrets]) if (key.startsWith(`uploader/${name}/`)) uploaderSecrets.delete(key)
  },
  // Add-ons, as the app: the store is that of the fixture; `?store=offline`
  // and `?store=unsigned` show its errors.
  addons_installed: (): InstalledView => installedView(),
  addons_store: (): StoreView => {
    storeRead()
    for (const item of store.addons) {
      const installed = addons.find((a) => a.id === item.id)
      item.availability =
        item.availability === 'needs_app'
          ? 'needs_app'
          : !installed
            ? 'install'
            : installed.origin === 'store' && installed.version !== item.version
              ? 'update'
              : 'installed'
    }
    emit('addons-changed', installedView())
    return clone(store)
  },
  addon_install: (args): InstalledAddon => {
    storeRead()
    const item = store.addons.find((a) => a.id === args.id)
    if (!item) throw `The add-on wasn't installed: ${String(args.id)} isn't in the store`
    if (item.availability === 'needs_app') {
      throw `The add-on wasn't installed: it needs Captuwured ${item.needs} or later`
    }
    return installAddon({
      id: item.id,
      name: item.name,
      type: item.type,
      version: item.version,
      author: item.author,
      description: item.description,
      origin: 'store',
      update: null,
      in_use: false,
      note: null,
      preview: item.preview,
    })
  },
  addons_update_all: (): InstalledAddon[] => {
    storeRead()
    const done: InstalledAddon[] = []
    for (const addon of [...addons]) {
      if (addon.update) done.push(commands.addon_install({ id: addon.id }) as InstalledAddon)
    }
    return done
  },
  addon_remove: (args) => {
    const addon = addons.find((a) => a.id === args.id)
    if (!addon) throw `The add-on wasn't removed: ${String(args.id)} isn't installed`
    addons = addons.filter((a) => a !== addon)
    if (addon.type === 'theme' && settings.config?.ui.theme.startsWith(`addon:${addon.id}:`)) {
      const dark = settings.config.ui.theme.endsWith(':dark')
      settings = {
        ...settings,
        config: { ...settings.config, ui: { ...settings.config.ui, theme: dark ? 'captuwured-dark' : 'captuwured-light' } },
      }
      emit('config-changed', settings.config)
    }
    if (addon.type === 'sharing') {
      const name = addon.name
      shareSettings.uploaders = shareSettings.uploaders.filter((u) => u.addon !== name)
      for (const key of [...uploaderSecrets]) if (key.startsWith(`uploader/${name}/`)) uploaderSecrets.delete(key)
    }
    emit('addons-changed', installedView())
  },
  addon_inspect_file: (args): FileInstallPreview => {
    const path = String(args.path)
    if (!/\.cwaddon$/i.test(path)) throw "This file can't be installed: not an add-on"
    const preview = clone(addonFilePreviewFixture as FileInstallPreview)
    const old = addons.find((a) => a.id === preview.id)
    preview.replaces = old ? { name: old.name, version: old.version, origin: old.origin } : null
    return preview
  },
  addon_install_file: (args): InstalledAddon => {
    const preview = commands.addon_inspect_file(args) as FileInstallPreview
    return installAddon({
      id: preview.id,
      name: preview.name,
      type: preview.type,
      version: preview.version,
      author: preview.author,
      description: preview.description,
      origin: 'file',
      update: null,
      in_use: false,
      note: null,
      preview: null,
    })
  },
  addon_theme_tokens: (args): ThemeTokensView => {
    const theme = themeChoices.find((t) => t.id === args.id && addons.some((a) => a.id === t.id))
    const mode = theme && (args.dark ? theme.modes.dark : theme.modes.light)
    if (!mode) throw `The theme ${String(args.id)} isn't installed`
    return clone(mode)
  },
  addons_themes: (): ThemeChoice[] => clone(themeChoices.filter((t) => addons.some((a) => a.id === t.id))),
  addons_styles: (): StyleChoice[] => [clone(sampleStyle)],
  style_broken: (args) => {
    if (settings.config?.ui.style === `addon:${String(args.id)}`) {
      settings = { ...settings, config: { ...settings.config, ui: { ...settings.config.ui, style: 'windows11' } } }
      emit('config-changed', settings.config)
    }
    console.info('mock toast: style broken', args.id)
  },
  addon_style_css: (args): StyleCssView => {
    if (args.id !== sampleStyle.id) throw `The style ${String(args.id)} isn't installed`
    // A CSS to try in the browser: `localStorage['mock.style.css']` (wrapped as the core does).
    const tried = globalThis.localStorage?.getItem('mock.style.css')
    return { id: sampleStyle.id, version: sampleStyle.version, css: tried ? `@layer style {\n${tried}\n}` : '@layer style {}' }
  },
  share_accept_public: (args) => {
    const name = String(args.name)
    if (name !== 'catbox.moe' && !shareSettings.uploaders.some((u) => u.name === name)) {
      throw `The uploader ${name} isn't set up`
    }
    const share = shareConfig()
    if (share.public_ok.includes(name)) return
    setPublicOk([...share.public_ok, name])
  },
}

// Add-ons.

/// A fake add-on preview in place of the `thumb` address the app serves
/// (none in a browser): a diagonal of a colour per add-on.
function mockAddonPreview(url: string | null): string | null {
  if (!url) return null
  const id = url.split('/').pop()?.split('@')[0] ?? ''
  const hue = [...id].reduce((sum, c) => sum + c.charCodeAt(0), 0) % 360
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180">` +
    `<rect width="320" height="180" fill="hsl(${hue} 35% 88%)"/>` +
    `<path d="M0 180 L320 0 L320 180 Z" fill="hsl(${hue} 55% 45%)"/></svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

let addons: InstalledAddon[] = clone((addonsInstalledFixture as InstalledView).addons).map((a) => ({
  ...a,
  preview: mockAddonPreview(a.preview),
}))
const store = clone(addonsStoreFixture as StoreView)
for (const item of store.addons) item.preview = mockAddonPreview(item.preview)
const themeChoices = clone(addonsThemesFixture as ThemeChoice[])
/// The one style add-on of the mock: made for this app, no CSS of its own.
const sampleStyle: StyleChoice = {
  id: 'style-sample',
  name: 'Sample',
  version: '1.0.0',
  contract_ok: true,
  preview: null,
  has_theme: false,
  origin: 'store',
}
const storeCase = params.get('store')

/// The store read: its errors as the app sends them.
function storeRead(): void {
  if (storeCase === 'offline') {
    throw {
      code: 'addons.unreachable',
      message: "The add-on store can't be reached right now. Check your connection, then try again.",
    }
  }
  if (storeCase === 'unsigned') {
    throw {
      code: 'addons.signature',
      message: "The add-on store sent a list that isn't signed by Captuwured: nothing was installed.",
    }
  }
}

/// Installed, with the updates of the store and the theme in use.
function installedView(): InstalledView {
  const theme = settings.config?.ui.theme ?? ''
  const list = addons.map((addon) => {
    const item = store.addons.find((s) => s.id === addon.id)
    const update = addon.origin === 'store' && item && item.version !== addon.version ? item.version : null
    const in_use = addon.type === 'theme' ? theme.startsWith(`addon:${addon.id}:`) : addon.in_use
    return { ...addon, update, in_use }
  })
  return { addons: list, updates: list.filter((a) => a.update).length }
}

/// `addon` installed (in place of the one of its id), then told.
function installAddon(addon: InstalledAddon): InstalledAddon {
  addons = [...addons.filter((a) => a.id !== addon.id), addon]
  const view = installedView()
  emit('addons-changed', view)
  return view.addons.find((a) => a.id === addon.id)!
}

/// Saves `[share] public_ok` as the app does (`config-changed`).
function setPublicOk(public_ok: string[]): void {
  shareSettings.config = { ...shareConfig(), public_ok }
  if (!settings.config) return
  settings = { ...settings, config: { ...settings.config, share: { ...settings.config.share, public_ok } } }
  emit('config-changed', settings.config)
}

/// The « fichier public » warning of `name` forgotten (an uploader removed
/// or imported again), the case of its name ignored; nothing to forget:
/// nothing saved.
function forgetPublicOk(name: string): void {
  const same = (known: string) => known.toLowerCase() === name.toLowerCase()
  const public_ok = shareConfig().public_ok
  if (public_ok.some(same)) setPublicOk(public_ok.filter((known) => !same(known)))
}

/// `[share]` of the share fixture (a Fireshare set up) until the settings
/// are saved: then that of `config.toml`, as the app reads it.
const shareConfig = (): ShareConfig => shareSettings.config

/// `uploader` with the names of its secrets saved now.
const withSaved = (uploader: UploaderView): UploaderView => ({
  ...uploader,
  secrets_saved: uploader.secrets.filter((field) => uploaderSecrets.has(`uploader/${uploader.name}/${field}`)),
})

// The shares: those of the fixtures, then those asked, which go through
// their stages in a few seconds (`share-changed`) and end with a link
// (Discord: no link).

const OPEN_STAGES: ShareStage[] = ['pending', 'copying', 'uploading', 'linking', 'publishing']
const shares: ShareItem[] = [clone(shareItemFixture as ShareItem), clone(shareEventFixture as ShareItem)]
const shareSettings = clone(shareSettingsFixture as ShareSettingsView)
/// Secrets of the uploaders saved (`uploader/<name>/<field>`): an uploader
/// is configured once all of its are. Those the fixture says are saved;
/// one imported has none yet, as in the app.
const uploaderSecrets = new Set(
  shareSettings.uploaders.flatMap((u) => u.secrets_saved.map((field) => `uploader/${u.name}/${field}`)),
)
/// The last run of each share started.
const runs = new Map<number, number>()
/// The batches over (« Partager (n) »), by id.
const batches = new Map<number, ShareBatch>()
let lastBatch = 0

/// Tells the end of the batch `batch` (`share-batch-done`) once its shares
/// `ids` are all over, as the app does.
function watchBatch(batch: number, ids: number[]): void {
  const timer = setInterval(() => {
    const list = ids.flatMap((id) => shares.find((s) => s.id === id) ?? [])
    if (list.some((s) => OPEN_STAGES.includes(s.stage))) return
    clearInterval(timer)
    const done = list.filter((s) => s.stage === 'done')
    const links = done.flatMap((s) => (s.destination === 'discord' || !s.url ? [] : [s.url]))
    const files = links.length ? 0 : done.filter((s) => s.destination === 'discord').length
    const view: ShareBatch = {
      batch,
      done: done.length,
      failed: ids.length - done.length,
      links,
      files: done.filter((s) => s.destination === 'discord').length,
      files_copied: Math.min(files, 10),
      album: links.length >= 2 && links.every((l) => l.startsWith('https://files.catbox.moe/')),
      album_url: null,
    }
    batches.set(batch, view)
    emit('share-batch-done', view)
  }, 100)
}

function mediaById(id: unknown): MediaItem {
  const item = media.find((m) => m.id === id)
  if (!item) throw "This media is no longer in the library"
  return item
}

/// The YouTube account.
const youtube: YoutubeStatus = (() => {
  const asked = params.get('youtube')
  const phase: YoutubePhase | null =
    asked === 'again' ? 'sign_in_again' : asked === 'absent' || asked === 'signed_out' ? asked : null
  const connected = youtubeStatusFixture as YoutubeStatus
  return phase ? { phase, channel: phase === 'sign_in_again' ? connected.channel : null, message: null } : clone(connected)
})()

function setYoutube(change: Partial<YoutubeStatus>): YoutubeStatus {
  Object.assign(youtube, change)
  emit('youtube-changed', youtube)
  return { ...youtube }
}

function updateShare(share: ShareItem, change: Partial<ShareItem>): void {
  Object.assign(share, change, { updated_ms: Date.now() })
  // As the app: a video YouTube has whole can't be cancelled, unless it waits
  // for the account.
  share.can_cancel =
    OPEN_STAGES.includes(share.stage) &&
    (share.waits_for_account || !(share.destination === 'youtube' && share.stage === 'linking'))
  emit('share-changed', share)
}

function startShare(item: MediaItem, asked: string | null, publicVideo: boolean | null): ShareStartResult {
  const destination = asked ?? settings.config?.profile.share_destination ?? shareConfig().default_destination
  const label =
    { fireshare: 'Fireshare', discord: 'Discord', youtube: 'YouTube' }[destination] ?? destination.slice(5)
  // As the app: « Partager » to a Fireshare not configured opens the settings.
  const fireshareSet = Boolean(shareConfig().fireshare_url) && shareSettings.fireshare_token_set
  if (asked === null && destination === 'fireshare' && !fireshareSet) {
    return { kind: 'needs_setup', share_id: null, url: null, name: label }
  }
  // As the app: a ShareX host asks its « fichier public » warning first.
  if (destination.startsWith('sxcu:') && !shareConfig().public_ok.includes(label)) {
    return { kind: 'needs_public_ok', share_id: null, url: null, name: label }
  }
  const existing = shares.find((s) => s.media_id === item.id && s.destination === destination && s.stage !== 'failed' && s.stage !== 'cancelled')
  if (existing?.stage === 'done') return { kind: 'already_done', share_id: null, url: existing.url, name: null }
  if (existing) return { kind: 'in_progress', share_id: existing.id, url: null, name: null }
  const share: ShareItem = {
    id: shares.reduce((max, s) => Math.max(max, s.id), 0) + 1,
    media_id: item.id,
    media_name: item.name,
    destination,
    destination_label: label,
    stage: 'pending',
    progress: 0,
    error: null,
    note: null,
    url: null,
    attempts: 0,
    next_try_ms: null,
    updated_ms: Date.now(),
    public:
      destination === 'fireshare' &&
      item.kind === 'clip' &&
      (publicVideo ?? settings.config?.profile.fireshare_public ?? false),
    waits_for_game: false,
    waits_for_account: false,
    can_cancel: true,
  }
  shares.push(share)
  runShare(share)
  return { kind: 'queued', share_id: share.id, url: null, name: null }
}

/// Copy, upload, link: about 3 s.
function runShare(share: ShareItem): void {
  const run = (runs.get(share.id) ?? 0) + 1
  runs.set(share.id, run)
  updateShare(share, { stage: 'pending', progress: 0, error: null, url: null })
  void (async () => {
    const steps: [ShareStage, number][] = [
      ['copying', 5],
      ['uploading', 10],
      ['linking', 2],
    ]
    for (const [stage, count] of steps) {
      if (share.destination === 'discord' && stage !== 'copying') continue
      while (share.destination === 'youtube' && stage === 'uploading' && youtube.phase !== 'connected') {
        updateShare(share, { stage, progress: 0, waits_for_account: true })
        await new Promise((resolve) => setTimeout(resolve, 300))
        if (share.stage === 'cancelled' || runs.get(share.id) !== run) return
      }
      share.waits_for_account = false
      for (let step = 0; step < count; step++) {
        await new Promise((resolve) => setTimeout(resolve, 100))
        // Cancelled, or started again (another run goes on).
        if (share.stage === 'cancelled' || runs.get(share.id) !== run) return
        updateShare(share, { stage, progress: step / count })
      }
    }
    const url =
      share.destination === 'discord'
        ? null
        : share.destination === 'sxcu:catbox.moe'
          ? `https://files.catbox.moe/mock${share.media_id}.${share.media_name.split('.').pop()}`
          : share.destination === 'youtube'
            ? `https://youtu.be/mock${share.media_id}`
            : `https://clips.example.com/w/${share.media_id}`
    updateShare(share, { stage: 'done', progress: 1, url })
    const item = media.find((m) => m.id === share.media_id)
    if (item && url) {
      item.upload_status = 'done'
      item.share_url = url
      emit('library-changed', { added: [], updated: [item], removed: [], reset: false, root_missing: null })
    }
  })()
}

/// The fake export that runs, if any.
let exporting: { cancelled: boolean } | null = null

/// The copies written that the library does not index (`ext` not `mp4`),
/// so that a name stays taken (` (2)`…) once written.
const unindexed: string[] = []

/// An export of `item` as `<name>.<ext>` in 2 s, told as the app tells it;
/// an `mp4` copy joins the library at the end, another container is only
/// written (`unindexed`). `?export=wait`: a precise export waits for the
/// buffer (as when two AMF sessions cannot run together) until « Mettre le
/// buffer en pause »; `?export=fail`: it fails half-way.
/// `over`: the plan of a copy that takes the place of `item`.
function fakeExport(item: MediaItem, name: string, ext: Container, precise: boolean, over: ExportPlan | null): void {
  const job = { cancelled: false }
  exporting = job
  const tell = (event: Partial<ExportEvent>) =>
    emit('editor-export', {
      media_id: item.id,
      phase: 'running',
      progress: 0,
      path: null,
      copy_id: null,
      error: null,
      replaced: false,
      ...event,
    } satisfies ExportEvent)
  void (async () => {
    if (precise && exportCase === 'wait' && status.buffer) {
      tell({ phase: 'waiting' })
      while (status.buffer && !job.cancelled) await new Promise((resolve) => setTimeout(resolve, 200))
    }
    for (let step = 0; step < 20; step++) {
      if (job.cancelled) {
        exporting = null
        tell({ phase: 'cancelled' })
        return
      }
      if (exportCase === 'fail' && step === 10) {
        exporting = null
        tell({
          phase: 'failed',
          progress: 0.5,
          error: `The export of ${name}.${ext} failed: the source file is gone (os error 2)`,
        })
        return
      }
      tell({ progress: step / 20 })
      await new Promise((resolve) => setTimeout(resolve, 100))
    }
    const path = `${item.path.slice(0, item.path.lastIndexOf('\\') + 1)}${name}.${ext}`
    if (ext !== 'mp4') {
      unindexed.push(path)
      exporting = null
      tell({ phase: 'done', progress: 1, path, copy_id: null })
      return
    }
    if (over) {
      Object.assign(item, { duration_ms: over.duration_ms, width: over.width, height: over.height, mtime_ms: Date.now() })
      edits.delete(item.id)
      emit('library-changed', { added: [], updated: [item], removed: [], reset: false, root_missing: null })
      exporting = null
      tell({ phase: 'done', progress: 1, path: item.path, copy_id: item.id, replaced: true })
      return
    }
    const copy: MediaItem = { ...item, id: media.reduce((max, m) => Math.max(max, m.id), 0) + 1, name: `${name}.mp4`, path }
    media.unshift(copy)
    emit('library-changed', { added: [copy], updated: [], removed: [], reset: false, root_missing: null })
    exporting = null
    tell({ phase: 'done', progress: 1, path, copy_id: copy.id })
  })()
}

/// Thumbnail of a fake media: a plain color per game, lighter or darker
/// per media.
/// A fake cover: a diagonal of two colours, the key written on it.
function mockCoverUrl(cover: Cover): string {
  const hue = (cover.key.length * 47) % 360
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="480" height="270">` +
    `<defs><linearGradient id="g" x2="1" y2="1"><stop stop-color="hsl(${hue} 70% 45%)"/>` +
    `<stop offset="1" stop-color="hsl(${(hue + 140) % 360} 70% 25%)"/></linearGradient></defs>` +
    `<rect width="480" height="270" fill="url(#g)"/></svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

/// A fake .exe icon: a rounded square of a colour per executable.
function mockExeIconUrl(icon: ExeIcon): string {
  const hue = [...icon.key].reduce((sum, c) => sum + c.charCodeAt(0), 0) % 360
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64">` +
    `<rect x="4" y="4" width="56" height="56" rx="12" fill="hsl(${hue} 65% 50%)"/>` +
    `<circle cx="32" cy="32" r="12" fill="hsl(${hue} 65% 85%)"/></svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

function mockThumbUrl(item: MediaItem): string {
  const hue = (GAMES.indexOf(item.game) * 67 + 200) % 360
  const light = 30 + (item.id % 5) * 6
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="480" height="270">` +
    `<rect width="480" height="270" fill="hsl(${hue} 40% ${light}%)"/></svg>`
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

/// The evening being made into a file.
let mockRecap: { token: string; kind: string; frames: number; received: number; bytes: number } | null = null
let mockRecaps = 0

/// A frame of an extract, `done` of it gone (0 to 1): a light that crosses the
/// colour of the clip.
async function mockFrame(clip: MediaItem, done: number, width: number): Promise<Uint8Array> {
  const canvas = new OffscreenCanvas(width, Math.round((width * 9) / 32) * 2)
  const g = canvas.getContext('2d')!
  const hue = (GAMES.indexOf(clip.game) * 67 + 200) % 360
  g.fillStyle = `hsl(${hue} 40% ${30 + (clip.id % 5) * 6}%)`
  g.fillRect(0, 0, canvas.width, canvas.height)
  g.fillStyle = `hsl(${hue} 60% 75%)`
  g.beginPath()
  g.arc(canvas.width * done, canvas.height * (0.5 + 0.3 * Math.sin(done * 9)), canvas.height / 8, 0, 7)
  g.fill()
  const blob = await canvas.convertToBlob({ type: 'image/jpeg', quality: 0.9 })
  return new Uint8Array(await blob.arrayBuffer())
}

/// A quiet note per part, as a WAV (mono, 8 kHz).
function mockSound(parts: SoundAsk[], totalMs: number): ArrayBuffer {
  const rate = 8000
  const samples = Math.floor((totalMs * rate) / 1000)
  const view = new DataView(new ArrayBuffer(44 + samples * 2))
  const word = (at: number, text: string) => [...text].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)))
  word(0, 'RIFF')
  view.setUint32(4, 36 + samples * 2, true)
  word(8, 'WAVEfmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true)
  view.setUint16(22, 1, true)
  view.setUint32(24, rate, true)
  view.setUint32(28, rate * 2, true)
  view.setUint16(32, 2, true)
  view.setUint16(34, 16, true)
  word(36, 'data')
  view.setUint32(40, samples * 2, true)
  for (const [i, part] of parts.entries()) {
    for (let n = 0; n < (part.length_ms * rate) / 1000; n++) {
      const at = Math.floor((part.at_ms * rate) / 1000) + n
      if (at < samples) view.setInt16(44 + at * 2, 2000 * Math.sin((2 * Math.PI * (220 + 55 * i) * n) / rate), true)
    }
  }
  return view.buffer as ArrayBuffer
}

export const mockBackend: Backend = {
  async invoke<T>(command: string, args: InvokeArgs = {}): Promise<T> {
    const run = commands[command]
    if (!run) throw `Unknown command of the fake backend: ${command}`
    // A raw body (`editor_overlay_put`) comes as it is.
    return clone(await run(args as Args)) as T
  },
  async listen<T>(event: string, callback: (payload: T) => void): Promise<Unlisten> {
    const set = listeners.get(event) ?? new Set()
    listeners.set(event, set)
    const listener = callback as (payload: unknown) => void
    set.add(listener)
    return () => set.delete(listener)
  },
  thumbUrl: mockThumbUrl,
  pictureUrl: mockThumbUrl,
  coverUrl: mockCoverUrl,
  exeIconUrl: mockExeIconUrl,
  /// No dialog in a browser: always the same image.
  async pickImage(): Promise<string | null> {
    return 'D:\\Pictures\\cover.png'
  },
  /// No dialog in a browser: always the same folder.
  async pickFolder(): Promise<string | null> {
    return 'D:\\Videos\\Captuwured'
  },
  /// No dialog in a browser: always the same game.
  async pickExe(): Promise<string | null> {
    return 'D:\\Games\\Helldivers 2\\bin\\helldivers2.exe'
  },
  /// No dialog in a browser: always the same uploader.
  async pickSxcu(): Promise<string | null> {
    return 'D:\\Downloads\\Zipline.sxcu'
  },
  async pickAddon(): Promise<string | null> {
    return 'D:\\Downloads\\theme-sauge.cwaddon'
  },
}
