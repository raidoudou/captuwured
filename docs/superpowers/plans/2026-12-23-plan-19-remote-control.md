# Plan 19: Remote control (the link and the Edge) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Clip, screenshot and recording from the Xeneon, with the live state and the last captures.

**Architecture:** Captuwured serves a named pipe (one JSON object per line) from a new module `remote`. An Edge in the Raidtech Edge repository connects to it from its hub part and draws the view and the island. The Stream Deck plugin comes later, on the same pipe, with its own plan.

**Tech Stack:** Rust, `windows` 0.101 (overlapped named pipes), Tauri 2, Svelte 5; Node 24, Preact, `node:net`, `node --test`.

**Spec:** `docs/superpowers/specs/2026-12-23-remote-control-design.md`

## Global Constraints

- No new crate or npm package: only new features of `windows` (`Win32_System_Pipes`, `Win32_System_IO`, `Win32_Security_Authorization`).
- Pipe `\\.\pipe\captuwured`, replaced by `CAPTUWURED_REMOTE_PIPE` when set, on both sides.
- 8 clients, 64 KiB per line received, 256 lines queued per client.
- `protocol: 1`. Ids only: no path is ever sent or accepted.
- Nothing in `remote` may block the engine, its event thread, or the start and end of the app.
- `[remote] enabled = true` by default.
- English code and comments; every shown text in English and French (fr with `’`). CRLF in `app/`; no prettier; never rustfmt a `lib.rs` or `mod.rs`.
- Each new `data-part` gets its row in `addons/STYLES.md`.
- Captuwured: branch `remote-control`. Raidtech Edge: a new worktree and branch `captuwured`, from `origin/main` after a fetch; its main folder is never touched.
- Edge: hub 0.16+, touch targets of 64 px or more, sizes in container units, its `docs/DESIGN.md` followed.
- No merge, push, publication or install without the user's OK. No test build while a game runs, unless the user agrees.

## Review Focus

1. A client that connects and never reads: the engine's events go on, and it is dropped (Task 3).
2. A touch on the Xeneon that takes the focus, or minimizes the game: never a picture of the Xeneon (Task 1).
3. Twelve thumbnails asked, then a clip: the clip does not wait for them (Task 4).
4. Captuwured closed, updated or restarted while the Edge shows: it reconnects, with fresh state and no stale "saving" (Task 6).
5. A web page guessing `http://localhost:<port>/m/captuwured/thumb/<id>`: refused, since the hub lets any origin read its routes (Task 6).

---

### Task 1: What a remote order does in the engine

**Files:** modify `crates/clipper-core/src/engine/mod.rs`, `crates/clipper-core/src/engine/state.rs`.

**Interfaces — produces:**
- `EngineAction::GameScreenshot`: the game followed, wherever the focus is; else the main monitor.
- `EngineAction::SetBuffer(bool)`: nothing if already so; without a game, the main monitor.
- `Input::SetBuffer(bool)`; `RecordTarget::Desktop { main_monitor: bool }` (the hotkey gives `false`); `pub(crate) fn remote_subject(game_visible: bool) -> ShotSubject`.

- [ ] **Step 1: Failing tests** in `state.rs`:
  - `set_buffer_does_nothing_when_it_is_already_so`: `SetBuffer(false)` when idle and `SetBuffer(true)` while starting or running give no action.
  - `set_buffer_off_stops_like_the_toggle`: same actions as `Toggle`, retry pending included.
  - `a_remote_start_without_a_game_records_the_main_monitor`: gives `StartRecorder(Desktop { main_monitor: true })`; `Toggle` gives `main_monitor: false`.
  - `a_remote_screenshot_is_of_the_game_unless_it_is_minimized`: `remote_subject(true) == Game`, `remote_subject(false) == Desktop`.
- [ ] **Step 2:** `cargo test -p clipper-core --lib engine` — Expected: does not compile (unknown variants).
- [ ] **Step 3: Implement.** `toggle` and `SetBuffer` share one "is it on" test (`recording != Idle || retry_at.is_some()`). `plan_screenshot` takes who asked: a remote one passes `game.is_some() && !IsIconic(game.hwnd)` to `remote_subject`, and falls back to `monitor_or_primary(None)`, never to the cursor. The start of `Desktop { main_monitor: true }` uses `monitor_or_primary(None)`.
- [ ] **Step 4:** same command — Expected: PASS; then `cargo clippy -p clipper-core --all-targets -- -D warnings` — Expected: no warning.
- [ ] **Step 5: Commit** `engine: a screenshot of the game and a recording set on or off, for a remote`.

### Task 2: The messages

**Files:** create `app/src-tauri/src/remote/mod.rs`, `app/src-tauri/src/remote/protocol.rs`, `app/src-tauri/src/remote/messages.json`; modify `app/src-tauri/src/lib.rs` (`pub mod remote;`).

**Interfaces — produces:**
- `struct Request { id: u64, order: Order }`; `enum Order { Clip, Screenshot, Recording { on: bool }, Recent { count: u32 }, Thumb { media: i64, large: bool }, Open { media: i64 } }`, tagged by `do`.
- `fn parse(line: &str) -> Result<Request, (Option<u64>, ParseError)>`; `enum ParseError { Malformed, Unknown }`.
- `enum Answer { Done, Recent(Vec<Capture>), Thumb(String) }`; `fn answer(id: Option<u64>, result: Result<Answer, String>) -> String`.
- `enum Event { Hello { protocol, version }, Status(RemoteStatus), Saved(Capture), Failed { message }, Library }`, tagged by `event`; `fn line(&Event) -> String`, without a line break inside.
- `struct Capture { media, kind ("clip" | "screenshot"), game, taken_at, duration_ms: Option, favourite }`, from `&MediaItem`.
- `struct RemoteStatus { running, error, game, recording, seconds }`, from `&EngineStatus`; `seconds` is `null` when nothing records.

- [ ] **Step 1: Failing tests:** each request of the spec's table parses; `count` is capped at 24 and defaults to 12; `large` defaults to false; unknown fields are ignored; an unknown `do` keeps its `id`; a non-JSON line has none; no line of any message contains `\n` or a path (a `MediaItem` whose path and name are `SECRET` gives a line without it); `the_messages_are_those_of_the_fixture` compares one of each message with `messages.json`, written again by `UPDATE_FIXTURES=1`.
- [ ] **Step 2:** `cargo test -p captuwured --lib remote` — Expected: does not compile.
- [ ] **Step 3: Implement** with serde; write the fixture with `UPDATE_FIXTURES=1`, then read it.
- [ ] **Step 4:** same command without the variable — Expected: PASS.
- [ ] **Step 5: Commit** `remote: the messages of the link`.

### Task 3: The pipe

**Files:** create `app/src-tauri/src/remote/pipe.rs`, `app/src-tauri/src/remote/server.rs`; modify `Cargo.toml` (the three features).

**Interfaces — consumes:** `Event`, `line`, `RemoteStatus`. **Produces:**
- `Server::start(name: &str, version: &str, handler: Arc<dyn Handler>) -> std::io::Result<Server>`; `trait Handler: Send + Sync { fn line(&self, text: &str, reply: Reply); }`; `Reply::send(&self, String)`, cloneable, does nothing once the client is gone.
- `Server::status(&self, RemoteStatus)` (kept for the next clients) and `Server::tell(&self, &Event)`; neither ever waits.
- `Server::stop(self)`: returns within 1 s, whatever the clients do; also on drop.

**Decisions:** a handle opened without `FILE_FLAG_OVERLAPPED` makes a write wait for the read in progress, so the pipe is overlapped, and each client has a reading and a writing thread. Every wait also waits on the stop event. The first instance carries `FILE_FLAG_FIRST_PIPE_INSTANCE`; all carry `PIPE_REJECT_REMOTE_CLIENTS` and the descriptor `D:P(A;;GA;;;<SID of the user>)`. A new client is greeted (`hello`, the last `status`) and registered under the lock that `status` and `tell` take, so it never gets an older state after a newer one.

- [ ] **Step 1: Failing tests**, on real pipes with a unique name each, the client being `OpenOptions` on the name:
  - `a_client_is_greeted_then_told`: first line `hello`, second `status`, then an event told later.
  - `a_line_reaches_the_handler_and_its_answer_comes_back`, also when the line arrives in two writes, and while an event is being written.
  - `two_clients_each_get_the_events_and_only_their_answers`.
  - `a_client_that_never_reads_is_dropped_and_the_others_go_on`: 5,000 events told in less than 1 s; the other client gets its own.
  - `a_line_over_64_kib_closes_the_client`; `a_ninth_client_waits_for_a_place`.
  - `a_name_already_taken_is_an_error`; `stop_returns_with_clients_connected`, then the same name starts again.
- [ ] **Step 2:** `cargo test -p captuwured --lib remote::server` — Expected: does not compile.
- [ ] **Step 3: Implement.** `pipe.rs` holds all the `unsafe`, each with its `SAFETY` comment: create, connect, read, write, SID and descriptor.
- [ ] **Step 4:** same command, 5 times in a row — Expected: PASS each time.
- [ ] **Step 5: Commit** `remote: a pipe for the programs of the user`.

### Task 4: The link in the app

**Files:** create `app/src-tauri/src/remote/orders.rs`; modify `app/src-tauri/src/host.rs`, `lib.rs`, `state.rs`, `commands/editor.rs` (`base64` becomes `pub(crate)`), `protocol.rs` (`PICTURE_WIDTH` too), `app/locales/en.json`, `fr.json`.

**Interfaces — consumes:** all of the above. **Produces:**
- `AppState.remote: remote::Remote`, with `apply(&self, app: &AppHandle, enabled: bool)` (starts or stops; a failure is only logged), `status(&self, &EngineStatus)`, `tell(&self, &Event)`, `stop(&self)`.
- `trait OrderEnv` (request an action, list, get, thumbnail, show) so that the orders are tested without Tauri.
- `EventSink::failed(&self, _message: &str) {}` and `status::refusal(event: &EngineEvent) -> Option<String>`: the text of the toast for `Error(_)`, `NO_BUFFER` and `SHOT_BUSY`, else `None`.

- [ ] **Step 1: Failing tests:**
  - `each_order_asks_what_it_says`: `Clip` → `SaveClip`, `Screenshot` → `GameScreenshot`, `Recording` → `SetBuffer`.
  - `an_order_without_an_engine_says_why` (the app's own text).
  - `recent_gives_the_latest_first_and_no_more_than_asked`; `a_media_gone_is_an_error`.
  - `a_clip_does_not_wait_for_the_thumbnails`: a thumbnail blocked in the fake, then `clip`: answered at once.
  - in `status.rs`, `only_a_refusal_or_an_error_is_told_as_failed`; in `host.rs`, a `NO_BUFFER` warning reaches `failed`, a `SETTINGS_PENDING` one does not.
- [ ] **Step 2:** `cargo test -p captuwured --lib -- remote host status` — Expected: does not compile.
- [ ] **Step 3: Implement.**
  - Thumbnails are made on one thread of their own (`clipper-remote-thumbs`), answered by `id`, thus in any order; 24 waiting at most per client, then an error. The library lock is released before one is made.
  - `Open` is `windows::open(Page::Library)` then `library_show_impl`, off the pipe's thread.
  - `AppSink::status` and `AppSink::failed` pass on to `remote`; `AppSink::media` tells `Saved` once the file is indexed. `Library` follows `app.listen_any(LIBRARY_CHANGED)`.
  - `setup` applies the setting before the engine starts; `stop_work` stops the link first.
- [ ] **Step 4:** same command — Expected: PASS.
- [ ] **Step 5: Commit** `remote: orders and state of the app over the link`.

### Task 5: The setting

**Files:** modify `crates/clipper-core/src/config/{mod.rs,edit.rs,default.toml}`, `app/src-tauri/src/commands/settings.rs`, `app/src/lib/{types.ts,settingsForm.ts,settingsForm.test.ts,mock.ts}`, `app/src/settings/General.svelte`, both locales, fixtures `config.json` and `settings_view.json`.

**Interfaces — produces:** `Config.remote: RemoteConfig { enabled: bool }`, section `[remote]`; `SettingsForm.remote: boolean`.

- [ ] **Step 1: Failing tests:** settings without `[remote]` have it on; `enabled = false` survives a save; the form carries it both ways; `saving_the_settings_applies_the_link` (save, reset and reload) through the trait the settings tests already fake.
- [ ] **Step 2:** `cargo test -p clipper-core --lib config`, then Vitest on `settingsForm.test.ts` — Expected: FAIL.
- [ ] **Step 3: Implement.** A `Row` with a `Toggle` in General, after "Clipboard", icon `puzzle`: "Control from other devices" / « Contrôle depuis d’autres appareils », and "Lets the Captuwured Edge on a Xeneon, on this PC, save clips and show your latest captures." / « Permet à l’Edge Captuwured d’un Xeneon, sur ce PC, d’enregistrer des clips et d’afficher vos dernières captures. » Regenerate the fixtures.
- [ ] **Step 4: Everything, at the same time:** `cargo test --workspace`, Vitest and `npm run check`; then `cargo clippy --workspace --all-targets -- -D warnings` — Expected: PASS, 0 warning. The setting is looked at in the Browser pane, in both languages.
- [ ] **Step 5: Commit** `settings: the link can be turned off`.

### Task 6: The Edge, PC side

**Files** (Raidtech Edge worktree): create `modules/captuwured/{module.json,types.ts,link.ts,hub.ts,icon.svg,messages.json}`, `apps/hub/test/captuwured.test.ts`.

**Interfaces — consumes:** `messages.json`, copied as it is from Task 2. **Produces:**
- `CAPTUWURED_ID = "captuwured"`; `type LinkState = "closed" | "open" | "unsupported"`.
- `interface CaptuwuredState { link: LinkState; status: Status | null; recent: Capture[]; pictures: string }`; `pictures` is the base of the picture URLs, token included.
- `createLink({ pipe, onState, onEvent, log })`: `start()`, `stop()`, `request(order): Promise<answer>`.
- Hub module: actions `state`, `clip`, `screenshot`, `recording {on}`, `open {media}`; events `changed` (state), `saved` (capture), `failed` (message); HTTP `/<token>/thumb/<id>` and `/<token>/large/<id>`.

- [ ] **Step 1: Failing tests**, with a `net.createServer` on a unique pipe as Captuwured:
  - every message of `messages.json` is understood; a line cut in two, and two in one chunk; an unknown event is ignored.
  - `protocol: 2` gives `unsupported`, and orders are refused with a reason.
  - the server goes away: `closed`, the requests waiting fail at once, then reconnected after 5 s (mocked timers) with a new state; `stop()` leaves no timer.
  - an answer that never comes fails after 15 s.
  - a wrong token, or an id that is not a number: 404, and nothing is asked on the pipe; a good one: `image/jpeg`; 48 pictures kept, the oldest forgotten.
  - `library` and `saved` read the last 12 captures again, once for a burst.
- [ ] **Step 2:** `node --test apps/hub/test/captuwured.test.ts` — Expected: FAIL (no module).
- [ ] **Step 3: Implement.** The token is 16 random bytes in hexadecimal, new at each start. Version 1.0.0, `minHub` 0.16.0; texts through `tr()`.
- [ ] **Step 4:** same command, then `pnpm typecheck` — Expected: PASS.
- [ ] **Step 5: Commit** `Captuwured Edge: the PC side`.

### Task 7: The Edge on the Xeneon

**Files** (same worktree): create `modules/captuwured/{view.ts,CaptuwuredView.tsx,Capture.tsx,island.tsx,store.ts,viewlogic.ts,captuwured.css}`, `apps/hub/test/captuwured-viewlogic.test.ts`; modify `tools/island-lab/{screen.tsx,scenario.ts,lab.tsx,README.md}`, `docs/ROADMAP.md`, `README.md`.

**Interfaces — produces:** `buttonState(now, pressedAt, outcome)` → `"idle" | "working" | "saved" | "failed" | "silent"` (silent 15 s after the press; saved and failed last 2 s); `islandFor(outcome, now)` → `IslandSpec | null` (5 s, `priority: "info"`, `notify: true`; `tone: "danger"` for a failure).

- [ ] **Step 1: Failing tests** of `viewlogic.ts`: each transition; a new press during "saved" works again; a lost link ends "working"; the island goes after 5 s, and a second capture gives a new `key`.
- [ ] **Step 2:** `node --test apps/hub/test/captuwured-viewlogic.test.ts` — Expected: FAIL.
- [ ] **Step 3: Implement** the view as the spec draws it. Stop is held 700 ms with a visible fill, and also works from the keyboard as the island's hold buttons do. The clip button is never off while the link is open. A capture opens over the view with `large`, "Open on the PC" and Close. States: closed ("Captuwured is not running", and how to turn the link on), unsupported (update), engine error (its text), no game, no capture.
- [ ] **Step 4: Look at every state** with `hub-dev` on port 47822, its own data folder and a fake pipe (`CAPTUWURED_REMOTE_PIPE`): 2560 × 720 and 720 × 2560, English and French, animations off. Then `pnpm modules:build captuwured`, `pnpm typecheck`, `pnpm test`, `node tools/island-lab/check.mjs` — Expected: PASS. `check-pages.mjs` asks for a presentation page only published Edges have: if it refuses this one, report it, create no public repository.
- [ ] **Step 5: Commit** `Captuwured Edge: view and island`.

### Task 8: For real

- [ ] **Step 1: One review** of both branches by a fresh Opus reviewer, given the spec and the Review Focus; one fix pass, each fix with a test that failed first.
- [ ] **Step 2: With no game running, or the user's OK:** a test build of Captuwured with its own folders, `auto_buffer = false` and its own pipe name, and the Edge in the second hub: clip, screenshot, start, stop, open, Captuwured closed then started again.
- [ ] **Step 3: Write** `docs/benchmarks/2026-12-plan-19.md`, the user's sheet: during a game, touch Screenshot and Clip (the game is in the picture and stays in front, borderless then exclusive full screen), hold Stop, close Captuwured; and `docs/superpowers/plans/2026-12-23-plan-19-suivi.md`, what is deferred.
- [ ] **Step 4: Commit**, report, then ask before merging or installing anything.
