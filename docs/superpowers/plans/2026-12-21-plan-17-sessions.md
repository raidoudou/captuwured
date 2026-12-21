# Play Sessions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give every evening of play its page (timeline, media, time played) and a picture of it to paste in Discord.

**Architecture:** `clipper-library` stores the plays and groups plays and media into sessions, computed on demand by a pure module. The app records the plays from the engine events, tells the session after a game, and serves the pages. The page of a session is the library page with another head, so every media action comes with it; the picture is drawn by a canvas of the window.

**Tech Stack:** Rust (rusqlite, Tauri 2), Svelte 5, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-21-sessions-design.md`

## Global Constraints

- Branch `sessions`. `docs/video/` stays out of every commit. No merge into `main` without the user's OK.
- A session ends at a break of **90 minutes or more**; it is listed with **at least 2 media**; the notification comes **2 minutes** after the game; the picture is **1600 × 900** with **up to 4** pictures.
- Nothing is shown while a game runs. Play time never leaves the PC.
- The event thread of the host never takes the `config` lock nor the engine lock (see `state.rs`); it reads settings from the host's own copy.
- Code, comments and commits in English. Every shown text in `app/locales/en.json` and `fr.json`, keys in alphabetical order, French with a plain space before colons.
- Every `data-part` has its row in `addons/STYLES.md`, in alphabetical order. Colours only from theme tokens.
- `.ts` / `.svelte` edited by hand, no prettier. CRLF kept. Never rustfmt a `lib.rs` or `mod.rs`.
- New fixtures: `$env:UPDATE_FIXTURES='1'; cargo test -p captuwured contract`, then `git checkout -- app/src/lib/fixtures/share_batch.json app/src/lib/fixtures/share_start_many.json`.
- No new dependency.

## Review Focus

1. **The PC sleeps with the game open**: the night does not count as play, and the morning is another session (Task 3).
2. **The first media of a session is deleted while its page is open**: its id (its start) changes; the page stays on the same session, or goes back to the list under 2 media (Tasks 2 and 5).
3. **A copy whose original was deleted**: it still counts as a capture (Task 1).
4. **The play time is erased while a game runs**: the current play goes on from that moment instead of being lost silently (Task 3).
5. **A game crashes and is started again within two minutes**: one notification, at the real end (Task 4).

## Files

| File | Role |
|---|---|
| `crates/clipper-library/src/sessions.rs` (new) | Pure: plays + media → sessions |
| `crates/clipper-library/src/db.rs`, `scan.rs`, `thumbs.rs`, `lib.rs` | `plays` table, copies told by their name, larger picture, exports |
| `crates/clipper-core/src/config/{mod.rs,edit.rs,default.toml}` | `[sessions]` |
| `app/src-tauri/src/plays.rs` (new) | Records the play in progress; when to tell a session |
| `app/src-tauri/src/commands/sessions.rs` (new) | Commands and views |
| `app/src-tauri/src/{host,state,lib,status,toasts,windows,protocol}.rs` | Wiring |
| `app/src/sessions/{sessions.ts,SessionsPage.svelte,SessionHead.svelte,SessionTimeline.svelte,picture.ts,PictureDialog.svelte}` (new) | Pages and picture |
| `app/src/library/App.svelte`, `Filters.svelte`, `main/nav.ts`, `main/Shell.svelte`, `toast/ToastCard.svelte`, `settings/General.svelte`, `lib/{types,api,mock,settingsForm}.ts` | Integration |

---

### Task 1: Sessions computed in the library crate

**Files:** create `crates/clipper-library/src/sessions.rs`; modify `db.rs`, `scan.rs`, `lib.rs`; tests inside those modules.

**Interfaces — Produces:**

```rust
// sessions.rs, all Debug + Clone + PartialEq + Serialize
pub const BREAK_S: i64 = 90 * 60;
pub const MIN_MEDIA: usize = 2;
pub struct Play { pub id: i64, pub game: String, pub exe: String,
    pub started_at: String, pub ended_at: String, pub seconds: u64 }
pub struct Stretch { pub game: String, pub start: String, pub end: String, pub recorded: bool }
pub struct Session { pub id: String, pub start: String, pub end: String,
    /// `None`: no play recorded.
    pub seconds: Option<u64>,
    pub stretches: Vec<Stretch>,
    /// Oldest first, copies left out.
    pub media: Vec<MediaItem>,
    pub copies: Vec<MediaItem> }
pub fn sessions(plays: &[Play], media: &[MediaItem]) -> Vec<Session>; // most recent first, MIN_MEDIA applied
pub fn find<'a>(sessions: &'a [Session], id: &str) -> Option<&'a Session>;
pub fn local_seconds(text: &str) -> Option<i64>; // "YYYY-MM-DD HH:MM:SS" → comparable seconds

// impl Library (db.rs)
pub fn start_play(&mut self, game: &str, exe: &str, at: &str) -> Result<i64, LibraryError>;
pub fn extend_play(&mut self, id: i64, ended_at: &str, seconds: u64) -> Result<bool, LibraryError>; // false: no such row
pub fn plays(&self) -> Result<Vec<Play>, LibraryError>; // oldest first
pub fn erase_plays(&mut self) -> Result<u64, LibraryError>;

// scan.rs
pub(crate) fn is_copy_name(stem: &str) -> bool;
```

- [ ] **Step 1: Write the failing tests of `sessions.rs`.** Helpers `play(game, start, end)` and `shot(id, game, at)` / `clip(id, game, at)` build the inputs with full dates.

| Test | Input → expected |
|---|---|
| `a_break_of_90_minutes_makes_two_sessions` | media at 20:00, 20:10, then 21:40, 21:50 → 2 sessions; with 21:39:59 → 1 |
| `a_session_crosses_midnight` | play 23:00 → 01:00 next day, media 23:30 and 00:30 → 1 session, `id == start == "… 23:00:00"` |
| `an_evening_holds_several_games` | plays A 21:00–22:00 and B 22:10–23:00, one media in each → 1 session, 2 stretches `recorded: true`, `seconds == Some(sum)` |
| `one_media_makes_no_session` | play with 1 media → empty |
| `the_desktop_alone_makes_no_session` | 3 media of `Desktop` → empty; with a play of a game between them → 1 session holding them |
| `old_media_give_a_session_without_play_time` | 3 media, no play → `seconds == None`, 1 stretch `recorded: false` from first to last |
| `a_copy_is_not_a_capture` | `X 2026-12-20 21-40-12` and `… (edited)` same `taken_at` and game, plus another media → `media.len() == 2`, `copies.len() == 1` |
| `a_copy_left_alone_counts` | the `(edited)` file without its original, plus another media → `media.len() == 2` |
| `a_session_is_found_after_its_start_moved` | `find` with the old start, first media deleted → the same session; an id from another day → `None` |
| `a_media_right_after_the_game_belongs_to_it` | clip 40 s after the end of the play → no extra stretch; the session ends at the clip |

- [ ] **Step 2: Run** `cargo test -p clipper-library sessions` — expected: does not compile (module missing).

- [ ] **Step 3: Implement.** The rules the tests leave open:
  - Events sorted by time: a play is `[started_at, ended_at]`, a media is the instant `taken_at`. A new session starts when an event begins `BREAK_S` or more after the latest end seen so far. Unreadable times are skipped.
  - A media whose stem `is_copy_name` is a copy when a media of the same game and the same `taken_at` has a name that is not; otherwise the first one counts and the others are its copies.
  - Stretches: one per play, consecutive plays of the same game less than 5 minutes apart joined; media more than 5 minutes from any play form unrecorded stretches, one per run of the same game. None for desktop media (`clipper_core::library::is_desktop`).
  - `find`: same id; else the session whose `[start − BREAK_S, end + BREAK_S]` holds the id, the closest start winning.
  - `local_seconds` uses days from the civil date (no time zone: both sides are local).

- [ ] **Step 4: Write the failing tests of `db.rs` and `scan.rs`.**
  - `plays_are_kept_and_erased`: start, extend to `seconds = 120` → `true` and read back; `erase_plays() == 1`; `extend_play` then → `false`.
  - `deleting_media_keeps_the_plays`.
  - `schema_3_gains_the_plays`: a version 3 file opens as version 4 with its media, edits and shares (follow the existing migration tests; update their final version to 4).
  - `the_names_of_copies`: true for ` (edited)`, ` (édité)`, ` (vertical)`, ` (Discord)`, ` (edited) (2)`; false for no suffix, ` (2)`, ` (my cut)`.

- [ ] **Step 5: Implement.** `SCHEMA_VERSION = 4`, `MIGRATE_V4`:

```sql
CREATE TABLE plays (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    game       TEXT NOT NULL,
    exe        TEXT NOT NULL,
    started_at TEXT NOT NULL,
    ended_at   TEXT NOT NULL,
    seconds    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX plays_started_at ON plays (started_at);
PRAGMA user_version = 4;
```

`AUTOINCREMENT`: the id of an erased play is never given to another while the recorder still holds it.

- [ ] **Step 6: Run** `cargo test -p clipper-library` and `cargo clippy -p clipper-library --all-targets -- -D warnings` — expected: all pass, clean.
- [ ] **Step 7: Commit** `library: plays, and the sessions they make with the media`.

---

### Task 2: Settings and commands to read sessions

**Files:** modify `config/mod.rs`, `edit.rs`, `default.toml`; create `app/src-tauri/src/commands/sessions.rs`; modify `commands/mod.rs`, `lib.rs`, `commands/contract.rs`, `app/src/lib/{types,api,mock,contract.test,settingsForm}.ts`, `docs/guide.md`, `docs/guide.fr.md` (configuration table).

**Interfaces — Consumes:** Task 1. **Produces:**

```rust
// clipper-core: Config.sessions
#[serde(default, deny_unknown_fields)]
pub struct SessionsConfig { pub play_time: bool, pub notify: bool } // both true by default

// commands/sessions.rs
#[derive(Serialize)] pub struct SessionGame { game: String, icon: Option<ExeIcon> }
#[derive(Serialize)] pub struct SessionSummary { id, start, end: String, seconds: Option<u64>,
    games: Vec<SessionGame>, clips: u32, screenshots: u32, covers: Vec<MediaItem> }
#[derive(Serialize)] pub struct SessionDetail { #[serde(flatten)] summary: SessionSummary,
    stretches: Vec<Stretch>, media: Vec<MediaItem>, copies: Vec<i64> }
pub(crate) fn all_sessions(state: &AppState) -> Result<Vec<Session>, String>;
pub(crate) fn summary_of(state: &AppState, session: &Session) -> SessionSummary;
#[tauri::command] sessions_list() -> Vec<SessionSummary>
#[tauri::command] session_get(id: String) -> Option<SessionDetail>
#[tauri::command] plays_erase() -> ()
```

TypeScript: the same names in `types.ts`; `sessionsList()`, `sessionGet(id)`, `playsErase()` in `api.ts`; `SettingsForm.playTime`, `SettingsForm.sessionNotify`.

- [ ] **Step 1: Write the failing tests.**
  - Config: `the_sessions_settings_are_on_by_default`; `[sessions]\nplay_time = false` is read, saved and read back; a file without the table loads.
  - Commands: `a_renamed_game_renames_its_plays` — a play stored as `helldivers2` with exe `helldivers2.exe`, a profile naming it `Helldivers 2` → the stretch says `Helldivers 2`. Without a profile of that exe the stored name stays.
  - `the_covers_are_spread_over_the_session`: 10 media → 4 covers: indexes 0, 3, 6, 9; 3 media → all 3.
  - `an_unknown_session_is_none`; `erasing_the_plays_keeps_the_sessions_of_the_media`.
  - Front: contract tests for the two fixtures `sessions.json`, `session.json`; `settingsForm` round trip of both settings.
- [ ] **Step 2: Run** `cargo test --workspace sessions` — expected: FAIL.
- [ ] **Step 3: Implement.** Names are resolved when read (`find_profile`, then `GameLists::display_name` through `sanitize_name`), before grouping, so a play and the media of its folder agree; no write is needed on a rename. Commands run through `blocking`. `plays_erase` ends with `library-changed` (`reset`). `mock.ts` serves three sessions: one with two games, one without play time, one crossing midnight, built from the mock library.
- [ ] **Step 4: Regenerate the fixtures, run** `cargo test --workspace`, `npm --prefix app run check`, `npm --prefix app test -- --run` — expected: all pass.
- [ ] **Step 5: Commit** `sessions: settings, and commands to read them`.

---

### Task 3: Recording the plays

**Files:** create `app/src-tauri/src/plays.rs`; modify `host.rs`, `state.rs`, `lib.rs`.

**Interfaces — Consumes:** `Library::{start_play, extend_play}`, `SessionsConfig`. **Produces:**

```rust
pub struct PlayRecorder { /* Mutex<Option<Open>> */ }          // AppState.plays
pub(crate) struct Moment { pub local: String, pub unix_ms: i64 } // Moment::now()
impl PlayRecorder {
    pub(crate) fn started(&self, state: &AppState, game: &str, exe: &str, now: &Moment);
    pub(crate) fn tick(&self, state: &AppState, now: &Moment);
    pub(crate) fn stopped(&self, state: &AppState, now: &Moment);
}
// EventSink gains, with empty defaults:
fn play_started(&self, _game: &str, _exe: &str) {}
fn play_stopped(&self) {}
// EngineHost gains:
pub fn sessions_config(&self) -> SessionsConfig; // from its own copy, never waits
```

- [ ] **Step 1: Write the failing tests**, with hand-made `Moment`s:
  - `a_play_is_written_every_minute`: start, ticks at 60 s and 120 s, stop at 150 s → one play, 150 s, `ended_at` of the stop.
  - `the_night_asleep_is_not_played` (Review Focus 1): tick at 60 s, next tick 9 h later, stop 60 s after → two plays, of 60 s and 60 s; the first ends at its last tick.
  - `a_clock_set_back_counts_nothing`: a tick 1 h in the past → `seconds` unchanged, no panic.
  - `erased_while_playing_goes_on` (Review Focus 4): `erase_plays` after the first tick, next tick → one play that starts at that tick.
  - `turned_off_nothing_is_written`; turned off during a play → the play ends at the next tick.
  - `a_second_start_closes_the_first`.
  - Host: a recorder sink receives `play_started("Name", "exe")` and `play_stopped` in the order of the events.
- [ ] **Step 2: Run** `cargo test -p captuwured plays` — expected: FAIL.
- [ ] **Step 3: Implement.** Each tick adds the wall time since the last one; more than 5 minutes means the PC slept: the play is closed where it was and another one starts. `AppSink` calls the recorder on the event thread, to keep the order (library lock for an instant, as `media` does). A thread `clipper-app-plays`, started in `setup`, ticks every 60 s and closes a play whose game the host no longer reports. `stop_work` calls `stopped` after `host.shutdown()`. A failure of the index goes to the log only.
- [ ] **Step 4: Run** `cargo test -p captuwured` and clippy — expected: pass, clean.
- [ ] **Step 5: Commit** `sessions: the time played is recorded`.

---

### Task 4: The notification, and opening a session from it

**Files:** modify `plays.rs`, `status.rs`, `toasts.rs`, `windows.rs`, `state.rs`, `commands/sessions.rs`, `lib.rs`, `app/src/toast/ToastCard.svelte`, `types.ts`, `api.ts`, `mock.ts`, locales, `STYLES.md`.

**Interfaces — Produces:**

```rust
pub(crate) const TELL_AFTER: Duration = Duration::from_secs(120);
pub(crate) struct Teller { /* generation, last (id, media count) told */ } // AppState.teller
impl Teller {
    pub(crate) fn game_started(&self);                 // what waits is dropped
    pub(crate) fn game_stopped(&self) -> u64;          // ticket
    pub(crate) fn due(&self, ticket: u64) -> bool;
    pub(crate) fn tell(&self, session: &Session) -> bool; // false: already told with as many media
}
pub(crate) fn session_toast(summary: &SessionSummary) -> Toast; // Toast.session = Some(id)
// Page::Sessions ("sessions")
pub const SESSION_SELECT: &str = "session-select"; // payload { id: String }
#[tauri::command] session_show(id: String); session_pending() -> Option<String>
```

`Toast` and `ShownToast` gain `session: Option<String>`; such a card lasts `LIFETIME_MEDIA`.

- [ ] **Step 1: Write the failing tests.**
  - `a_game_started_again_drops_the_notification` (Review Focus 5): stop → ticket 1, start, stop → ticket 2: `due(1)` false, `due(2)` true.
  - `a_session_is_told_again_only_with_new_media`.
  - `the_text_of_a_session`: en "2 h 43 min · 4 clips · 7 screenshots"; without play time the duration is left out; a count of 0 is left out; singular forms.
  - `session_show` stores the id for a page not listening yet, taken once (as `library_show` does), forgotten when the window closes.
- [ ] **Step 2: Run** the tests — expected: FAIL.
- [ ] **Step 3: Implement.** `play_stopped` of the sink spawns a thread that sleeps `TELL_AFTER`, then: ticket still due, no game reported by the host, `notify` on, the latest session of `all_sessions` ended less than 10 minutes ago, `tell` true → `notify(app, session_toast)`. This works with play time turned off too. The card shows one button, "See the session" (`data-part="toast-session"`), calling `sessionShow`. Titles: "Your session" / « Votre session » (the app says *vous*).
- [ ] **Step 4: Run** Rust tests, clippy, `npm run check`, Vitest — expected: pass.
- [ ] **Step 5: Commit** `sessions: told two minutes after the game`.

---

### Task 5: The pages

**Files:** create `app/src/sessions/sessions.ts` (+ `.test.ts`), `SessionsPage.svelte`, `SessionHead.svelte`, `SessionTimeline.svelte`; modify `nav.ts` (+ test), `Shell.svelte`, `library/App.svelte`, `Filters.svelte`, `General.svelte`, `Icon`/`icons/fluent.ts` (icon `sessions`, a clock), locales, `STYLES.md`, both guides.

**Interfaces — Consumes:** Task 2 and 4 API. **Produces:**

```ts
// sessions.ts
export function localMs(text: string): number            // same local base for both ends
export function byMonth(list: SessionSummary[]): { month: string; sessions: SessionSummary[] }[]
export function playedText(seconds: number | null): string | null  // "2 h 43 min", "12 min"
export type Point = { left: number; items: MediaItem[] } // left in %
export function points(detail: SessionDetail, widthPx: number): Point[] // merged under 14 px
export function bars(detail: SessionDetail): { game: string; left: number; width: number; tone: 0|1|2|3; recorded: boolean }[]
// library/App.svelte: props `lockedIds: ReadonlySet<number> | null`; export function showItem(id: number)
// nav.ts: Route.page also 'session', Route.session?: string
```

- [ ] **Step 1: Write the failing tests** of `sessions.ts`: positions of a session crossing midnight (start 0, end 100, monotonic); two media 5 px apart make one `Point` of 2, 20 px apart make two; a session of zero length puts its points at 50; the same game keeps its `tone` in all its bars; months in order. In `nav.test.ts`: "Sessions" follows "Games" under Library and is active on `sessions` and `session`.
- [ ] **Step 2: Run** Vitest — expected: FAIL.
- [ ] **Step 3: Implement `sessions.ts` and the navigation**; run again — expected: PASS.
- [ ] **Step 4: Implement the pages.**
  - The list: month headings, one wide card per session (one button each): date, times, games with `GameIcon`, counts, covers with `Thumb`. Empty state: what a session is and when the first will show.
  - The page of a session: `LibraryPage` with `header` = `SessionHead` and `lockedIds` = media and copies. With `lockedIds`, the library ignores its own filters and search (kept for its return), sorts oldest first, and shows no filter nor search field; the actions on the selection stay.
  - The timeline: bars coloured from theme tokens (`--acc` and three `color-mix` of it), unrecorded ones lighter, legend of games when there are several. A point is a button named "Clip, 21:40" or "3 captures, 21:40"; hover or focus shows the thumbnail and time; a click calls `showItem` on its first media.
  - `Shell` reads the session again 500 ms after `library-changed`, keeping the id answered (Review Focus 2); `null` → back to the list. It listens to `session-select` and asks `session_pending` when it mounts.
  - General: two rows with toggles, and "Erase the play time…" with a confirmation dialog ("The time played so far will be erased. Your clips and screenshots stay.").
- [ ] **Step 5: Check** `npm run check`, Vitest (`parts.test.ts` included), then in the Browser pane (`front`, port 1420): list, page with two games, page without play time, keyboard through the points, rename and delete from the page, back to the library with its filters intact, settings rows, light and dark, 960 × 600.
- [ ] **Step 6: Commit** `sessions: the list, and the page of an evening`.

---

### Task 6: The picture to share

**Files:** modify `thumbs.rs`, `protocol.rs`, `commands/sessions.rs`, `lib.rs`; create `app/src/sessions/picture.ts` (+ `.test.ts`), `PictureDialog.svelte`; modify `SessionHead.svelte`, `api.ts`, `mock.ts`, locales, `STYLES.md`, both guides.

**Interfaces — Produces:**

```rust
impl Thumbnailer { pub fn picture(&self, item: &MediaItem, width: u32) -> Result<Vec<u8>, LibraryError>; } // JPEG, not cached
// protocol: /picture/<id>-<mtime_ms>, 960 px wide, Access-Control-Allow-Origin: *
#[tauri::command] session_picture_copy(request: Request<'_>) -> ()               // body: PNG
#[tauri::command] session_picture_save(request: Request<'_>) -> Option<String>   // header `session-day: YYYY-MM-DD`; None: cancelled
```

```ts
export const PICTURE = { width: 1600, height: 900 } as const
export function frames(count: 0 | 1 | 2 | 3 | 4): Rect[]
export function proposed(media: MediaItem[]): number[]   // up to 4 ids spread over the evening
export async function drawPicture(detail, ids, theme, load): Promise<Uint8Array>
export const pictureUrl = (item: MediaItem) => string     // api.ts
```

The thumbnails are 480 px wide, too small for a picture shown alone: hence `/picture/`. Its URL is new, so no answer cached without the header is in the way.

- [ ] **Step 1: Write the failing tests.**
  - Rust: `picture` of a 1920-wide screenshot is a JPEG 960 wide, one narrower than 960 keeps its width; the protocol answers with the header, `404` for a stale `mtime_ms`, and takes `/picture%2F`; `a_picture_of_another_size_is_refused` (only a PNG of 1600 × 900 is taken).
  - Front, with the `FakeCanvas` of `overlays.test.ts`: `frames(n)` has n frames inside the picture that do not overlap; `proposed` of 10 media → indexes 0, 3, 6, 9; `drawPicture` writes the date, the games, the counts and no file name; without play time no duration is written; one image that fails to load leaves its frame in the surface colour and the rest is drawn.
- [ ] **Step 2: Run** both — expected: FAIL.
- [ ] **Step 3: Implement.** Theme tokens are read with `getComputedStyle`. Long lists of games are cut with "+2". The images load with `crossOrigin = 'anonymous'`. The save dialog opens from Rust (`tauri_plugin_dialog`, folder Pictures, name `<Session> <day>.png`), so the page never gives a path. Copy goes through `decode_png` and `clipper_core::clipboard::copy_image`.
- [ ] **Step 4: Implement the dialog:** live preview; the media of the session below, those chosen marked, 4 at most (a fifth is refused with a line of text); **Copy**, **Save…**, and what was done ("Copied: paste it in Discord").
- [ ] **Step 5: Check** all tests, clippy, `npm run check`, `npm run build`, and the dialog in the Browser pane.
- [ ] **Step 6: Commit** `sessions: a picture of the evening to share`.

---

### Task 7: Whole check in the real app

**Files:** create `docs/benchmarks/2026-12-plan-17.md` (test sheet for the user); fix what is found.

- [ ] **Step 1: Run** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm --prefix app run check`, Vitest, `npm --prefix app run build` — expected: all pass.
- [ ] **Step 2: Run the real app on a copy of the settings folder and a small library** (never the user's index: it would migrate to schema 4, which the installed 0.1.2 refuses to open). Check what the browser preview cannot show: the canvas is readable with real thumbnails, copy pastes as an image, the save dialog, the notification and its button with the window closed.
- [ ] **Step 3: Write the test sheet** in French: a real evening, two games in a row, a crash and restart, the PC put to sleep, the picture pasted in Discord.
- [ ] **Step 4: Final review of the branch, fixes, commit.** Then ask the user for the merge.
