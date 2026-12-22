# Evening to Share Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tell an evening of play in one of three animated looks, in its timeline and as an image, a video with sound or a GIF to share.

**Architecture:** Each look is a pure function `paint(g, scene, t)` run by a canvas of the page: it draws the preview, the image and every frame of the video and the GIF. The app gives the page the frames of the extracts as JPEG, takes the drawn frames back into a temporary folder, then encodes them with the sound of the clips in the queue of the exports. The timeline of the page is HTML, one component per look over the same points.

**Tech Stack:** Rust (ffmpeg-next, Tauri 2), Svelte 5, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-22-session-recap-design.md`

## Global Constraints

- Branch `session-recap`. `docs/video/` stays out of every commit. No merge into `main`, no push, without the user's OK.
- Looks: `film` (default), `skyline`, `polaroids`; French names Pellicule, Relief, Polaroids. Colours and fonts from the theme; the paper of the polaroids is the one fixed colour.
- Image: PNG 1600 × 900. Video: MP4 H.264 1280 × 720 at 30/s, with sound. GIF: 640 × 360 at 12.5/s, looping, no sound; over the Discord limit it is made again at 480 × 270, then at 10/s, then kept and said.
- 6 media at most. A turn lasts 1.5 s (GIF 0.8 s). The extract of a clip ends 2 s before the end of the clip by default.
- Sound: the Game track only, unless "With the voices" (Mix). The clips are brought to the same loudness.
- While a game runs, no video nor GIF is started. An export without a frame for 10 s fails. A failure or a cancel leaves no file.
- No file name, folder or user name in what is drawn. Results are not added to the library. The page never gives a path.
- No new dependency (FFmpeg here already decodes and encodes MJPEG). `render_audio` and `export` keep their behaviour.
- Code, comments and commits in English. Every shown text in `app/locales/en.json` and `fr.json`, keys in alphabetical order, French with a plain space before colons.
- Every `data-part` has its row in `addons/STYLES.md`, in alphabetical order.
- `.ts` / `.svelte` edited by hand, no prettier. CRLF kept. Never rustfmt a `lib.rs` or `mod.rs`.
- Before running a test build of the app: check that no game runs, use separate `APPDATA`, `LOCALAPPDATA`, `USERPROFILE`, and `auto_buffer = false`.

## Review Focus

1. **A clip shorter than its extract (or than 2 s)**: its extract starts at 0 and holds its last frame until the end of its turn; no error, no black (Tasks 3 and 5).
2. **The window is minimised or hidden while frames are drawn**: the export goes on, or fails after 10 s with a sentence; it never waits for ever (Tasks 1 and 7).
3. **A media chosen is deleted, or its file is missing, while the dialog is open**: it leaves the choice; an export under way fails cleanly (Tasks 5 and 7).
4. **Ultrawide (3440 × 1440), vertical and tiny media**: they fill their frame, cropped at the centre, never stretched (Task 2).
5. **Copy, then the app is closed before pasting**: the file stays until the next start of the app, so the paste works (Task 6).

## Files

| File | Role |
|---|---|
| `app/src/sessions/looks/story.ts` (new) | Pure: `Scene`, timings, which media at `t`, easings |
| `app/src/sessions/looks/{film,skyline,polaroids}.ts` (new) | `paint` of each look |
| `app/src/sessions/picture.ts` | What they share: theme, texts, cover fit, loading |
| `app/src/sessions/recap.ts` (new) | Draws and sends the frames; extracts and sound from the app |
| `app/src/sessions/ShareDialog.svelte` (replaces `PictureDialog.svelte`) | The dialog |
| `app/src/sessions/{TimelineFilm,TimelineSkyline,TimelinePolaroids}.svelte` (new), `SessionTimeline.svelte` | The timelines; the latter keeps the points, the keyboard and the tip |
| `crates/clipper-edit/src/recap.rs` (new) | Frames of an extract; frames + sound → MP4 or GIF |
| `crates/clipper-edit/src/recap_audio.rs` (new) | Sound of several clips one after the other |
| `app/src-tauri/src/recap.rs` (new), `commands/recap.rs` (new) | The export under way, its folder, its commands |
| `app/src-tauri/src/exports.rs` | The queue takes a recap too |
| `crates/clipper-core/src/config/{mod.rs,edit.rs,default.toml}` | `[sessions] look`, `recap_sound` |

---

### Task 1: Measure the travel of the frames

A throwaway. Nothing of it is kept but the numbers.

**Files:** create `docs/benchmarks/2026-12-recap-frames.md`; the code stays in the scratchpad or an uncommitted patch.

- [ ] **Step 1: Write the probe**: a debug command taking a raw body and writing it to a folder; a page script drawing 400 frames of 1280 × 720 (one 960 × 540 image, text, 20 rounded shapes) with `OffscreenCanvas`, `convertToBlob({ type: 'image/jpeg', quality: .92 })`, each sent with `invoke` before the next is drawn, 2 encodings at most in flight.
- [ ] **Step 2: Run it in the real app** (release build, isolated folders): window shown, then minimised, then covered. Note the time of the drawing, of the JPEG and of the sending.
- [ ] **Step 3: Decide**, with the numbers in the document: 400 frames in **15 s or less** → go on. Else, in order: quality .85, then 24/s. Still over, or the minimised window stops: stop and tell the user before Task 2.
- [ ] **Step 4: Remove the probe; commit** `docs: how fast frames travel from the page`.

---

### Task 2: The three looks, and the image

**Files:** create `looks/story.ts`, `looks/film.ts`, `looks/skyline.ts`, `looks/polaroids.ts`, `looks/looks.test.ts`; modify `picture.ts`, `picture.test.ts`.

**Interfaces — Produces:**

```ts
// story.ts
export type Look = 'film' | 'skyline' | 'polaroids'
export type Pace = 'video' | 'gif'
export const MAX_MEDIA = 6
/// Seconds: intro 1.2, turn 1.5, outro 3.0; GIF: 0.6, 0.8, max(1.4, 3.4 - 0.8 n).
export function timing(count: number, pace: Pace): { intro: number; turn: number; outro: number; length: number }
export type Shown = { item: MediaItem; image: (at: number) => Loaded | null } // at: seconds in its turn
export type Scene = { session: SessionDetail; shown: Shown[]; theme: PictureTheme; pace: Pace; width: number; height: number }
export function turnAt(scene: Scene, t: number): { index: number; at: number } | null // null in the intro and the outro
export function density(session: SessionDetail, steps: number): number[] // 0..1, for Skyline
// each look
export function paint(g: Context, scene: Scene, t: number): void
// looks/index.ts
export const LOOKS: Record<Look, typeof paint>
// picture.ts
export function drawImage(look: Look, scene: Scene): Promise<Uint8Array> // PNG 1600 × 900, t = length
```

`proposed` and `toggled` use `MAX_MEDIA`. `frames` and the old `paint` go away with their tests.

- [ ] **Step 1: Write the failing tests** (`FakeContext` moved from `picture.test.ts` to `looks/fakeCanvas.ts`):
  - `timing`: video with 1 → 5.7 s, with 6 → 13.2 s; GIF with 1 → 4 s, with 6 → 6.8 s.
  - `turnAt` at the limits: `intro - .01` → null, `intro` → 0, `intro + turn` → 1, `length` → null.
  - For each look: the same `t` painted twice records the same calls, also after other `t`; at `length` the day, games, counts and "CaptUwUred" are said and every shown media is drawn at least once; no file name at 10 values of `t`; without play time no "played"; with 0 media nothing throws; an image `null` leaves its frame in the surface colour.
  - For each look, every `drawImage` has source and destination of the same ratio (1 % off at most) for 3440 × 1440, 1080 × 1920 and 64 × 36 (Review Focus 4).
  - `density`: highest where the media are close; 0 in the gap between two games.
- [ ] **Step 2: Run** `npx vitest run src/sessions` in `app` — expected: FAIL.
- [ ] **Step 3: Implement** after the mockups shown to the user:
  - Film: media in full in the upper frame (448 of 720 high), strip of all the media below filling as they pass; outro: the last one shrinks to the left, day and counts on the right.
  - Skyline: day and times on top, curve below drawn up to the playhead, pictures popping at their peak, counts at the end.
  - Polaroids: photos falling at fixed places and angles for 1 to 6, their time on the paper, a band with the day and the counts below.
  - Sizes are written for 1600 × 900 and scaled by `width / 1600`. A screenshot zooms from 1 to 1.08 during its turn.
- [ ] **Step 4: Run** the tests — expected: PASS.
- [ ] **Step 5: Commit** `sessions: three looks to tell an evening`.

---

### Task 3: Extracts, in the edit crate

**Files:** create `crates/clipper-edit/src/recap.rs`; modify `lib.rs`, `video.rs` (visibility only), `crates/clipper-library/src/thumbs.rs` is not touched.

**Interfaces — Produces:**

```rust
pub struct Extract { pub start_ms: u64, pub length_ms: u64 }
/// JPEG frames of the clip at `fps`, `width` wide at most (never enlarged, even sides), exactly
/// round(length_ms × fps) of them: the last picture is repeated past the end of the clip.
pub fn extract_frames(clip: &Path, extract: Extract, fps: (i32, i32), width: u32, cancel: &AtomicBool)
    -> Result<Vec<Vec<u8>>, EditError>;
pub fn default_start_ms(duration_ms: u64, length_ms: u64) -> u64; // duration - 2000 - length, 0 at least
```

- [ ] **Step 1: Write the failing tests** with the generated clips of the existing tests of `video.rs`: 1.5 s at 30/s → 45 JPEG of the width asked; the picture at 0.5 s is the one of the clip at `start + 0.5 s` (clip whose brightness follows time); clip of 1 s, extract of 1.5 s → 45 frames, the last 15 equal (Review Focus 1); narrower clip keeps its width; start past the end → the last picture, no error; `cancel` set → `EditError::Cancelled`; `default_start_ms`: (30000, 1500) → 26500, (3000, 1500) → 0, (0, 1500) → 0.
- [ ] **Step 2: Run** `cargo test -p clipper-edit recap` — expected: FAIL.
- [ ] **Step 3: Implement** with `Reader` (seek to the keyframe before, decode, keep the last picture at or before each slot) and the JPEG encoder of `image.rs`.
- [ ] **Step 4: Run** the tests and clippy — expected: PASS, clean.
- [ ] **Step 5: Commit** `edit: the frames of an extract`.

---

### Task 4: Frames and sound into a video or a GIF

**Files:** create `recap_audio.rs`; modify `recap.rs`, `lib.rs`, `audio.rs` (visibility, and splitting out what both use, without changing it).

**Interfaces — Produces:**

```rust
/// One clip in the sound: `length_us` of it from `start_us`, placed at `at_us`.
pub struct SoundPart { pub clip: PathBuf, pub start_us: i64, pub length_us: i64, pub at_us: i64 }
#[derive(Clone, Copy)] pub enum Voices { Without, With }
/// Interleaved stereo at 48 kHz, `total_us` long, silent where nothing plays.
/// Without: the Game track; a clip that has none is silent. With: Mix, else Game + Voice + Mic, else Game, else its first track.
pub fn recap_sound(parts: &[SoundPart], voices: Voices, total_us: i64, cancel: &AtomicBool) -> Result<Vec<f32>, EditError>;
pub fn sound_file(samples: &[f32]) -> Result<Vec<u8>, EditError>; // M4A, for the preview
pub enum RecapKind { Video { bitrate_bps: u64 }, Gif }
pub struct RecapJob { pub frames: Vec<PathBuf>, pub fps: (i32, i32), pub kind: RecapKind,
    pub sound: Option<Vec<f32>>, pub max_bytes: u64, pub out: PathBuf }
pub struct RecapDone { pub path: PathBuf, pub bytes: u64, pub fits: bool }
pub fn encode_recap(job: &RecapJob, cancel: &AtomicBool, progress: &mut dyn FnMut(f32)) -> Result<RecapDone, EditError>;
```

- [ ] **Step 1: Write the failing tests:**
  - Sound: two clips with tones of 440 and 880 Hz in Game, 200 Hz in Voice → each tone in its turn, no 200 Hz `Without`, present `With`; a clip without a Game track → silence `Without`; silence outside the parts; 50 ms fades at both ends of each part; two clips 12 dB apart come out within 1.5 dB; length exact to the sample; a clip without sound → silence.
  - `render_audio` tests unchanged and green.
  - GIF: 20 frames of 64 × 36 at 25/2 → a GIF of 20 pictures, 1.6 s, looping; `max_bytes` tiny → tried at 480 × 270 then at 10/s, `fits: false`, the file kept; frames of another size than the first → `Invalid`; cancelled → no file, no `.part`.
  - Video (AMF; ignored as the other AMF tests are when there is none): 60 frames → H.264 1280 × 720, 60 pictures, one AAC track, sound and picture of the same length to 25 ms.
- [ ] **Step 2: Run** `cargo test -p clipper-edit recap` — expected: FAIL.
- [ ] **Step 3: Implement.** Gain of each part from `Meter` and `loudness_gain_db` on that part alone. Video at 8 Mbit/s, made again lower as `export_under` does if it is over `max_bytes`. GIF by `gif_palette_filter_at` and `gif_filter_at` over the frames read twice. Frames decoded one at a time.
- [ ] **Step 4: Run** `cargo test -p clipper-edit` and clippy — expected: PASS, clean.
- [ ] **Step 5: Commit** `edit: drawn frames and the sound of clips into a video or a GIF`.

---

### Task 5: Commands for the preview, and the setting

**Files:** create `app/src-tauri/src/commands/recap.rs`; modify `commands/mod.rs`, `lib.rs`, `protocol.rs` (`PICTURE_WIDTH` 1600), config files, `commands/sessions.rs`, `types.ts`, `api.ts`, `mock.ts`, `settingsForm.ts`, fixtures.

**Interfaces — Produces:**

```rust
#[serde(rename_all = "snake_case")] pub enum SessionLook { #[default] Film, Skyline, Polaroids } // config.sessions.look
// config.sessions.recap_sound: bool, true by default. "With the voices" is not remembered: off each time.
#[tauri::command] session_recap_set(look: SessionLook, sound: bool) -> ()
#[tauri::command] recap_extract(id: i64, start_ms: Option<u64>, length_ms: u64, fps: (i32, i32), width: u32) -> ipc::Response
//   body: u32 LE count, then for each frame u32 LE length + JPEG
#[tauri::command] recap_sound(parts: Vec<SoundAsk>, voices: bool, total_ms: u64) -> ipc::Response // M4A
pub struct SoundAsk { id: i64, start_ms: u64, length_ms: u64, at_ms: u64 }
#[tauri::command] recap_voices(ids: Vec<i64>) -> Vec<i64> // the clips without a Game track
```

```ts
export const recapExtract = (id, startMs: number | null, lengthMs, fps, width) => Promise<Blob[]>
export const recapSound = (parts, voices, totalMs) => Promise<ArrayBuffer>
export const recapVoices = (ids: number[]) => Promise<number[]>
export const sessionRecapSet = (look: Look, sound: boolean) => Promise<void>
```

- [ ] **Step 1: Write the failing tests:** `look` read, written by `edit.rs` with its comments kept, unknown value refused with its line, missing → `film`; `recap_sound` the same way, missing → true; `recap_extract` refuses `length_ms` over 5000, `fps` over 30/1, `width` over 1280, and an unknown id; a missing file is an error with a title, not a panic (Review Focus 3); `recap_voices`; the parser of the front reads 0, 1 and 45 frames, and throws on a truncated body.
- [ ] **Step 2: Run** `cargo test -p captuwured recap`, `cargo test -p clipper-core config`, Vitest — expected: FAIL.
- [ ] **Step 3: Implement.** Below normal priority, one extract at a time, no library lock held while decoding.
- [ ] **Step 4: Run** all Rust tests, clippy, `npm run check`, Vitest; update the fixtures (then `git checkout -- app/src/lib/fixtures/share_batch.json app/src/lib/fixtures/share_start_many.json`) — expected: pass.
- [ ] **Step 5: Commit** `sessions: extracts, sound and the look of the evening`.

---

### Task 6: The export under way

**Files:** create `app/src-tauri/src/recap.rs`; modify `commands/recap.rs`, `exports.rs`, `state.rs`, `lib.rs`, `types.ts`, `api.ts`, `mock.ts`.

**Interfaces — Produces:**

```rust
// exports.rs: ExportJob { work: Work, priority, on_end, … }
pub(crate) enum Work { Copy { media_id, source, info, plan, out_dir, created, index },
    Recap { name: String, encodes: bool, run: Box<dyn FnOnce(&AtomicBool, &mut dyn FnMut(f32)) -> Result<PathBuf, EditError> + Send> } }
// Priority: Editor < ManualShare < Recap < AutoShare. A Recap sends no EDITOR_EXPORT and no toast.

#[tauri::command] recap_start(kind: "video" | "gif", frames: u32, width: u32, height: u32, fps: (i32, i32),
    sound: Vec<SoundAsk>, voices: bool, day: String) -> String        // token
#[tauri::command] recap_frame(request) -> ()                          // raw JPEG, headers recap-token, recap-index
#[tauri::command] recap_finish(token: String) -> ()                   // queues the encoding
#[tauri::command] recap_cancel(token: String) -> ()
#[tauri::command] recap_copy(token: String) -> ()                     // the file on the clipboard
#[tauri::command] recap_save(token: String) -> Option<String>         // dialog, in Videos
pub const SESSION_RECAP: &str = "session-recap"; // { token, phase: waiting|running|done|failed|cancelled, progress, bytes, fits, error }
```

- [ ] **Step 1: Write the failing tests** (folder in a temp dir, fake encoder):
  - `recap_start` with a game running → refused with "come back after the game"; a game that starts during the export does not stop it; a second start cancels the first and empties its folder.
  - Video when the H.264 AMF encoder cannot be opened → refused by `recap_start`, before any frame is drawn, with a sentence that says the video needs an AMD card and that the image and the GIF work; a GIF is accepted.
  - A frame of another size, out of order, too many, over 4 MiB, not a JPEG, or of another token → refused, nothing written; `recap_finish` with a frame missing → refused.
  - No frame for 10 s (clock injected) → `failed`, folder emptied (Review Focus 2).
  - Queue: a recap waiting lets an `Editor` and a `ManualShare` pass; it passes before an `AutoShare`; all existing queue tests green.
  - Done: the frames are deleted, the file kept; `recap_copy` puts it on the clipboard (fake); the file is still there when the app stops, and gone at the next start (Review Focus 5); `day` checked as in `picture_name`; cancel while encoding → no file.
- [ ] **Step 2: Run** `cargo test -p captuwured recap exports` — expected: FAIL.
- [ ] **Step 3: Implement.** Folder `%LOCALAPPDATA%\Captuwured\recap\<token>\`, emptied at start as `editor::clean_leftovers` does. File `Session <day>.mp4|gif`. No game: `host.status().game`. The size of a JPEG is read from its header before it is written. `max_bytes` is the size limit of Discord in the settings. The encoder is tried once per run of the app, and the answer kept.
- [ ] **Step 4: Run** all Rust tests, clippy, `npm run check` — expected: pass.
- [ ] **Step 5: Commit** `sessions: the video or the GIF of an evening is made in the queue of the exports`.

---

### Task 7: The dialog

**Files:** create `recap.ts` (+ `.test.ts`), `ShareDialog.svelte`; delete `PictureDialog.svelte`; modify `SessionHead.svelte`, locales, `STYLES.md`, both guides.

**Interfaces — Produces:**

```ts
// recap.ts
export async function sendFrames(o: { look: Look; scene: Scene; fps: [number, number];
  send: (index: number, jpeg: Uint8Array) => Promise<void>; cancelled: () => boolean; progress: (done: number) => void }): Promise<void>
export function soundParts(shown: { item: MediaItem; startMs: number }[], pace: Pace): SoundAsk[]
```

- [ ] **Step 1: Write the failing tests:** `sendFrames` sends `round(length × fps)` frames in order, 2 in flight at most, stops at once when cancelled, never uses `requestAnimationFrame` nor a timer; `soundParts` places clips at `intro + i × turn` and leaves out screenshots; media gone from the session leave the choice (Review Focus 3).
- [ ] **Step 2: Run** Vitest — expected: FAIL.
- [ ] **Step 3: Implement** the dialog of the spec: three looks with a small still preview each (radio group), Image / Video / GIF (radio group), looping preview with Replay (stopped on its last scene with reduced motion), sound button (Web Audio, `decodeAudioData`), media 6 at most, slider of the extract of the clip selected (read again on release), "Sound of the game" and "With the voices", the lines about voice chat in games, about clips without separate tracks, and that a video is sharper than a GIF; Video and GIF off with their reason while a game runs, progress with Cancel, result text. Copy and Save share one export: made again only if something changed. Closing cancels. Stills first, extracts only once Video or GIF is chosen. "Share the evening" / « Partager la soirée » on the page.
- [ ] **Step 4: Check** all tests, `npm run check`, `npm run build`; in the Browser pane: three looks × three kinds, light and dark, en and fr, 960 × 600, keyboard only, cancel, a failure, a game running.
- [ ] **Step 5: Commit** `sessions: share the evening as an image, a video or a GIF`.

---

### Task 8: The timeline in three looks

**Files:** create the three timelines; modify `SessionTimeline.svelte`, `sessions.ts` (+ test), `SessionHead.svelte`, locales, `STYLES.md`, both guides.

**Interfaces — Consumes:** `points(session, widthPx)`, `bars`, `density`. **Produces:** `points(session, widthPx, mergePx = MERGE_PX)` (Film 96, Polaroids 84, Skyline 14); `place` exported.

- [ ] **Step 1: Write the failing tests:** `mergePx` respected; the frames of Film and Polaroids never overlap nor leave the track at 600 and 1200 px with 1, 2, 9 and 60 media; the sum of the items of the points is the number of media.
- [ ] **Step 2: Run** Vitest — expected: FAIL.
- [ ] **Step 3: Implement.** `SessionTimeline` keeps the points (buttons), one tab stop and arrows, the tip and the names read aloud; each look draws them and what is behind. Film: frames in a row, tied to their time by a line. Skyline: SVG curve, a mark per point. Polaroids: hung on a string. The menu of the look sits at the right of the legend. Plays once (2.2 s) when a session opens, not when read again; at once with reduced motion.
- [ ] **Step 4: Check** tests, `npm run check`, then the Browser pane: three looks, two games, session without play time, 60 media, 960 × 600, keyboard, hover, click, light and dark; deleting a media does not play it again.
- [ ] **Step 5: Commit** `sessions: the timeline in three looks`.

---

### Task 9: Whole check in the real app

- [ ] **Step 1: Run** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm --prefix app run check`, Vitest, `npm --prefix app run build` — expected: all pass.
- [ ] **Step 2: In the real app**, isolated, no game running: a video, a GIF and an image of each look from real clips; duration of a 12 s video (goal: under 20 s) with the window shown and minimised; voices absent then present; sizes; Copy pasted in the Explorer; Save; Cancel leaves nothing.
- [ ] **Step 3: Write** `docs/benchmarks/2026-12-plan-18.md` in French: the test sheet of the user (Discord paste of the video and the GIF, sound without voices, an evening with an ultrawide game, a clip that is too short).
- [ ] **Step 4: Final review of the branch by a fresh reviewer, one fix pass, commit.** Then ask the user for the merge.
