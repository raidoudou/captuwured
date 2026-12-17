# Plan 13: post-processing of clips and screenshots — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** looks and sliders, fades, loudness normalisation, speed and
overlays for clips; a new screenshot editor (looks, blur zones, crop,
resize/upscale, overlays) that writes copies.

**Architecture:** every picture change is an FFmpeg filter chain built as a
string in `clipper-edit` and run by the existing in-process graph
(`video.rs` `Filter::build`). Text and logo overlays are drawn by the editor
page in a canvas at the output size, sent once as a transparent PNG, and
composited with the `overlay` filter through the second `buffer` input that
the GIF palette already uses: no `drawtext`, no font library. Audio changes
(fades, normalisation, speed) happen in the Rust audio render, with FFmpeg
`ebur128` to measure and `atempo` to change speed. Screenshots get their own
edit state and export path, sharing the look and overlay code.

**Tech Stack:** Rust 2024 (`clipper-edit`, `clipper-library`), ffmpeg-next
9.1 against the slim LGPL FFmpeg build, Tauri 2 (`app/src-tauri`), Svelte 5
+ Vitest (`app/src`).

**Spec:** `docs/superpowers/specs/2026-12-16-post-processing-design.md`.
Two corrections found while planning, binding on this plan:
- `drawtext` needs libfreetype **and** libharfbuzz (C++, no g++ in the
  build image): overlays are rasterised by the page instead (Task 7).
- `eq`, `boxblur`, `smartblur` need `--enable-gpl`; the project stays LGPL:
  the sliders use `exposure`, `colorlevels`, `huesaturation`, `vibrance`,
  `colortemperature`, `cas`, `vignette`, `noise`; blur zones use `avgblur`
  twice, as `vertical_blur` does.

## Global Constraints

- No new Rust crate or npm package. Enabling extra features of a crate
  already in `Cargo.toml` needs the user's OK first.
- FFmpeg stays LGPL (`--enable-gpl` forbidden); DLL check `build.sh:143-152`
  stays green.
- Every Tauri command wraps a tested `*_impl`. Errors reach the page as
  `CommandError { code, message }` with translated text (`words.rs`).
- UI text in `app/locales/en.json` (source) and `fr.json`, same keys; no
  French literals in non-test Rust (`french_guard.rs`). Comments, logs,
  commits in English.
- Theme tokens only (`app/src/lib/theme.css`); `Select.svelte`, never a
  native `<select>`; no native colour picker (swatches instead).
- Files written as `.part`, then renamed (`reserve_path`).
- The original media is never changed; results are copies named with
  `edited_word()` like today's clip copies.
- `EditState.version` stays `1`; every new field is `#[serde(default)]`
  (precedent: `container`, `an_edit_without_container_is_mp4`).
- Never `cargo fmt` a crate; never rustfmt `lib.rs`/`mod.rs`/`main.rs`.
- Before cargo: `. .\scripts\dev-env.ps1 *> $null`.
- Checks before each commit that touches the code they cover:
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `npm --prefix app test`,
  `npm --prefix app run check`.

## Fixed values

- **Sliders** (`LookValues`, all `f64`, neutral first):
  exposure 0 (−2..2 stops) · contrast 0 (−1..1) · saturation 0 (−1..1) ·
  vibrance 0 (−1..1) · temperature 6500 (2000..12000 K) · sharpness 0
  (0..1) · vignette 0 (0..1) · grain 0 (0..1).
- **Slider → filter** (a neutral slider adds no filter):
  - exposure E → `exposure=exposure=E`
  - contrast c>0 → `colorlevels=rimin=k:gimin=k:bimin=k:rimax=1-k:gimax=1-k:bimax=1-k`,
    c<0 → `colorlevels=romin=k:gomin=k:bomin=k:romax=1-k:gomax=1-k:bomax=1-k`,
    with k = |c| × 0.25
  - saturation s → `huesaturation=saturation=s:strength=100:rw=0.2126:gw=0.7152:bw=0.0722` (linear to Rec. 709 grey at −1, as CSS `saturate(1+s)`)
  - vibrance v → `vibrance=intensity=v`
  - temperature T → `colortemperature=temperature=T`
  - sharpness h → `cas=strength=h`
  - vignette g → `vignette=angle=g*PI/2` (written as the computed number)
  - grain n → `noise=alls=round(n*30):allf=t+u`
  - order: exposure, colorlevels, huesaturation, vibrance,
    colortemperature, cas, vignette, noise.
- **Built-in looks** (names frozen in English in the crate like presets;
  labels translated in the catalogs; unspecified sliders neutral):
  - `Neutral`
  - `Vivid`: contrast 0.15, saturation 0.2, vibrance 0.3, sharpness 0.3
  - `Cinema`: contrast 0.2, saturation −0.1, vignette 0.35, grain 0.15
  - `Cold`: temperature 8500, saturation −0.05
  - `Warm`: temperature 4800, vibrance 0.15
  - `Black and white`: saturation −1, contrast 0.2, grain 0.1
- **Fades**: `fade_in_ms`, `fade_out_ms` ∈ {0, 250, 500, 1000, 2000};
  picture and sound together; picture fades to/from black.
- **Normalisation**: target −14 LUFS integrated, true peak ≤ −1 dBTP;
  measured on the first output track (the Mix), the same gain applied to
  every track; gain limited to [−20, +20] dB; a clip quieter than −70 LUFS
  (silence) is left unchanged.
- **Speed** per piece: {0.25, 0.5, 0.75, 1, 1.5, 2, 3, 4}. Audio keeps its
  pitch (`atempo`, chained in 0.5..2 steps: 0.25 → `atempo=0.5,atempo=0.5`,
  3 → `atempo=2,atempo=1.5`, 4 → `atempo=2,atempo=2`).
- **Screenshot sizes** (`ImageScale`): `original`, `half`, `third`,
  `quarter` (×1 of ×2/×3/×4 enlarged captures), `double` (Lanczos ×2 then
  `cas=strength=0.4`). Output side ≤ 16384 px: `double` beyond it is
  refused (`image_too_large`).
- **Blur zone**: `crop` of the zone, `avgblur=sizeX=r` twice with
  r = clamp(round(min(w,h)/8), 8 × shrink, 1024) (shrink 1/2/3/4 for original or double/half/third/quarter: never under 8 px of the copy), overlaid back at its place; at most 16
  zones; zones are in source pixels, clipped to the crop.
- **Overlay layer**: one RGBA PNG exactly the output size; ≤ 64 MiB; any
  other size is refused (`overlay_size`).
- **Overlay fonts** (all shipped with Windows): Segoe UI, Segoe UI Black,
  Bahnschrift, Consolas, Georgia, Impact. Colours: white, black, the
  theme accent, yellow `#FFD400`, red `#E81123`, green `#16C60C`, cyan
  `#00B7C3`, magenta `#E3008C` (data colours of the overlay, not UI
  colours).
- **User looks**: `%APPDATA%\Captuwured\looks\*.toml`, ≤ 64 KiB each, same
  rules as presets (built-ins first, bad or duplicate names skipped and
  logged once, a name equal to a built-in in any language refused).
- **Logo images**: copied to `%APPDATA%\Captuwured\overlays\` on choice
  (PNG only, ≤ 16 MiB, ` (2)` if taken), referenced by file name.

## Review Focus

1. The crop, format or preset changes after the overlay layer was drawn →
   the export refuses the stale layer (`overlay_size`) and the page redraws
   it at the new size before retrying; never a stretched overlay. Test in
   Task 5 and Task 7.
2. Splits move or pieces are removed after speeds were set → speeds whose
   piece start no longer exists are dropped by `EditState::fit` /
   normalisation, never applied to the wrong piece. Test in Task 3.
3. A silent or near-silent clip with normalisation on → no gain, no NaN,
   export succeeds. Test in Task 4.
4. A look or fade on a GIF (palette passes) or on an M4A (no picture) →
   GIF gets the look before the palette; M4A ignores picture settings and
   keeps sound ones. Test in Task 3.
5. An enlarged ×4 capture (e.g. 13760×5760) with `double` → refused with
   `image_too_large`; with `quarter` → exact source/4 size, even sizes not
   required for PNG. Test in Task 8.

---

### Task 1: Rebuild the slim FFmpeg with the post-processing filters

**Files:**
- Modify: `scripts/ffmpeg/build.sh` (filter list, lines ~109-128)
- Modify: `scripts/ffmpeg-pins.txt`, `third_party/ffmpeg` (via
  `scripts/setup-ffmpeg.ps1 -Archive … -Force`)
- Modify: `crates/clipper-edit/src/lib.rs` (test
  `the_ffmpeg_build_has_the_editor_filters`, line ~80)
- Modify: `crates/clipper-core/tests/ffmpeg_smoke.rs`
- Modify: `app/src-tauri/licenses/FFMPEG.md`, `scripts/third-party-licenses.ps1`
  if they list filters
- Modify: `README.md` / `README.fr.md` build section only if a step changed

**Interfaces:**
- Produces: filters `exposure`, `colorlevels`, `huesaturation`, `vibrance`,
  `colortemperature`, `cas`, `vignette`, `noise`, `fade`, `ebur128`,
  `atempo` in `third_party/ffmpeg`.

- [ ] **Step 1:** add the eleven names to
  `the_ffmpeg_build_has_the_editor_filters`; run
  `cargo test -p clipper-edit the_ffmpeg_build_has_the_editor_filters`;
  expected FAIL (filters missing).
- [ ] **Step 2:** add them to `--enable-filter=` in `build.sh`. Check in the
  pinned FFmpeg `configure` that none needs GPL or a new external library
  (`ebur128` may select `swresample`: already enabled). Stop and report if
  one does.
- [ ] **Step 3:** run `scripts/build-ffmpeg.ps1` (Docker Desktop), install
  the archive with `setup-ffmpeg.ps1 -Force`, update the pin. Note the
  build time in the commit message body.
- [ ] **Step 4:** the test of Step 1 passes; `ffmpeg_smoke.rs` runs one
  graph through each new video filter and `ebur128`/`atempo` on a tone.
- [ ] **Step 5:** licence files, full checks, commit
  `ffmpeg: add the post-processing filters (LGPL)`.

### Task 2: Looks (model, filters, built-ins, user looks)

**Files:**
- Create: `crates/clipper-edit/src/look.rs` (values, validation, filter
  string, built-ins), `crates/clipper-edit/src/looks.rs` (user files: load,
  save, import, delete), tests inside both
- Modify: `crates/clipper-edit/src/lib.rs` (exports)

**Interfaces:**
- Produces:
  - `pub struct LookValues { exposure, contrast, saturation, vibrance, temperature, sharpness, vignette, grain: f64 }`
    with `Default` = neutral, serde field names as written, each field
    `#[serde(default)]`.
  - `impl LookValues { pub fn validate(&self) -> Result<(), LookError>; pub fn is_neutral(&self) -> bool }`
  - `pub fn look_filter(values: &LookValues) -> Option<String>` (comma-joined
    chain, `None` when neutral).
  - `pub struct Look { pub name: String, pub values: LookValues, pub builtin: bool }`
  - `pub fn builtin_looks() -> Vec<Look>`
  - `pub fn load_looks(dir: &Path) -> (Vec<Look>, Vec<(PathBuf, LookError)>)`
  - `pub fn save_look(dir: &Path, name: &str, values: &LookValues) -> Result<Look, LookError>`
    (refuses a built-in name and an existing user name)
  - `pub fn import_look(dir: &Path, file: &Path) -> Result<Look, LookError>`
  - `pub fn delete_look(dir: &Path, name: &str) -> Result<(), LookError>`
    (sends to the recycle bin like media deletion does, if that helper
    exists in reach; else plain delete of the user file only)
  - `pub enum LookError` (typed, like `PresetError`: `TooLarge`, `Toml`,
    `OutOfRange { field, min, max }`, `NameTaken`, `NameBuiltin`, `Io`).
  - TOML file: `name = "…"` plus the eight fields, `deny_unknown_fields`.

- [ ] **Step 1: tests** (`look.rs`):
  `a_neutral_look_adds_no_filter` (`look_filter(&LookValues::default()) == None`);
  `each_slider_gives_its_filter` (one assertion per slider with the strings
  of "Fixed values", e.g. contrast 0.4 →
  `colorlevels=rimin=0.1:gimin=0.1:bimin=0.1:rimax=0.9:gimax=0.9:bimax=0.9`,
  contrast −0.4 → the `romin…` form, grain 0.5 → `noise=alls=15:allf=t+u`);
  `the_filters_come_in_order`;
  `out_of_range_values_are_refused` (temperature 1999, vignette 1.01, NaN);
  `the_builtin_looks_are_the_six_of_the_plan` (names and values).
  `looks.rs`: `user_looks_follow_the_builtins_sorted`,
  `a_bad_or_duplicate_file_is_skipped_and_listed`,
  `a_builtin_name_cannot_be_saved_or_imported`,
  `a_saved_look_reads_back_equal`.
- [ ] **Step 2:** run `cargo test -p clipper-edit look`; expected FAIL.
- [ ] **Step 3:** implement; reuse the structure of `presets.rs`
  (`MAX_PRESET_BYTES`-style cap of 64 KiB, `reserve_path` for writes).
- [ ] **Step 4:** `the_look_graph_runs` in `video.rs` tests: a graph with
  every slider non-neutral built by `Filter::build` gives the input size and
  bt709 limited pictures (extend `every_graph_gives_bt709_limited_pictures`
  if simpler). Also `colder_and_warmer_move_red_and_blue`: on a grey frame,
  temperature 8500 gives B > R and 4800 gives R > B (pins the direction).
- [ ] **Step 5:** checks, commit `edit: looks (sliders, built-ins, user files)`.

### Task 3: Clip edit state and picture graph (look, fades, speed in the plan)

**Files:**
- Modify: `crates/clipper-edit/src/model.rs` (new fields, `validate`, `fit`)
- Modify: `crates/clipper-edit/src/plan.rs` (`ExportPlan`, `plan_export`,
  fast-mode condition, durations)
- Modify: `crates/clipper-edit/src/filters.rs` (`video_filter_to` gets the
  look and fades), `crates/clipper-edit/src/video.rs` (Pacer: speed per
  piece; overlay input)
- Modify: `app/src/lib/types.ts` (`EditState`), fixtures
  `app/src/lib/fixtures/edit-state.json` (`UPDATE_FIXTURES=1`)

**Interfaces:**
- Consumes: `LookValues`, `look_filter` (Task 2).
- Produces (in `EditState`, all `#[serde(default)]`):
  - `look: LookValues`, `look_name: Option<String>` (the look chosen, for
    the page; the values are what count)
  - `fade_in_ms: u32`, `fade_out_ms: u32`
  - `normalize: bool`
  - `speeds: Vec<PieceSpeed>` with `pub struct PieceSpeed { pub start_ms: u64, pub speed: f64 }`
    (keyed like `removed_ms`: the start of a piece; speed 1 never stored)
  - `overlays: Vec<Overlay>` (type defined in Task 7; here only carried
    and validated through `Overlay::validate`, so Task 7 may be done after:
    until then define `Overlay` in `model.rs` as in Task 7's Interfaces)
- Produces (in `ExportPlan`): `look: Option<String>` (filter chain),
  `fade_in_ms`, `fade_out_ms`, `normalize: bool`,
  `speeds: Vec<f64>` (one per entry of `segments_us`), `overlay: Option<PathBuf>`,
  `duration_us` = Σ piece length / speed.

- [ ] **Step 1: tests** (`model.rs`, `plan.rs`, `filters.rs`):
  `an_edit_without_the_new_fields_reads_as_before` (old fixture JSON);
  `a_speed_outside_the_list_or_on_no_piece_is_refused`;
  `fit_drops_speeds_whose_piece_is_gone` (split moved → speed dropped)
  [Review Focus 2];
  `fast_is_not_allowed_with_a_look_a_speed_a_fade_or_overlays`
  (normalisation alone keeps Fast: audio is always re-encoded);
  `the_look_and_fades_come_after_the_size_and_before_the_tail`
  (string: `…scale…,exposure=…,fade=t=in:st=0:d=0.5,fade=t=out:st=<D-1>:d=1,setsar=1,format=nv12`
  with D the output duration in seconds);
  `a_gif_gets_the_look_before_its_palette` and
  `an_m4a_ignores_picture_settings` [Review Focus 4];
  `speed_changes_the_output_duration` (pieces 10 s at ×2 and 4 s at ×0.5
  → 13 s).
- [ ] **Step 2:** run them; expected FAIL.
- [ ] **Step 3:** implement. Speed in the Pacer: a picture of a piece at
  speed s lands at output time (t − piece start)/s + piece output start;
  each output slot shows the latest picture not after it (drops at s > 1,
  repeats at s < 1). Fades use copy time (graph pts are output slots).
- [ ] **Step 4:** `precise_speed_is_frame_accurate` in
  `tests/export_precise.rs` (`#[ignore = "needs AMD GPU"]`, like its
  neighbours): a 4 s piece at ×2 gives 2 s ± 1 frame; run it here (the
  machine has the GPU).
- [ ] **Step 5:** checks, commit `edit: looks, fades and speed in clip exports`.

### Task 4: Clip audio (fades, normalisation, speed)

**Files:**
- Modify: `crates/clipper-edit/src/audio.rs` (`Render`, ~243-375),
  `crates/clipper-edit/src/video.rs` (progress shares, ~57-67)
- Test: `crates/clipper-edit/tests/export_fast.rs` (no GPU needed)

**Interfaces:**
- Consumes: `ExportPlan.fade_in_ms/fade_out_ms/normalize/speeds` (Task 3).
- Produces: `fn loudness_gain_db(integrated_lufs: f64, true_peak_dbtp: f64) -> f64`
  (pure, in `audio.rs`); `fn atempo_chain(speed: f64) -> String`.

- [ ] **Step 1: tests:** `loudness_gain_db` cases: (−20, −10) → 6;
  (−8, −0.5) → −6; (−14, 0.5) → −1.5 (peak bound);
  (−80, −60) → 0 (silence) [Review Focus 3]; (−40, −35) → 20 (cap).
  `atempo_chain` for 0.25, 0.75, 3, 4 (strings of "Fixed values").
  `export_fast.rs`: `fades_start_and_end_silent` (first and last 5 ms of
  every output track below −60 dBFS with fades of 500 ms);
  `normalisation_reaches_minus_14_lufs` (a −30 LUFS tone exported, then
  measured with `ffmpeg -af ebur128` from PATH as the tests already do:
  −14 ± 1); `a_silent_clip_normalised_exports_silence`;
  `speed_keeps_the_pitch` (1 kHz tone at ×2: duration halves, the peak
  frequency stays 1 kHz ± 20 Hz, using an FFT-free zero-crossing count).
- [ ] **Step 2:** run; expected FAIL.
- [ ] **Step 3:** implement. Speed: an `abuffer → atempo… → abuffersink`
  graph per piece before mixing. Normalisation: a first render pass of the
  Mix through `ebur128=peak=true:metadata=1`, read `lavfi.r128.I` and
  `lavfi.r128.true_peaks_*` from the last frames, then the real render with
  the gain applied in `mix_into`'s gain. Fades: a linear gain ramp on every
  output track. Progress: the measuring pass takes half of the audio share
  when on; the bar still never goes back.
- [ ] **Step 4:** tests pass; checks; commit
  `edit: fades, loudness normalisation and speed for clip sound`.

### Task 5: App commands for looks, overlays and the new clip settings

**Files:**
- Modify: `app/src-tauri/src/commands/editor.rs` (looks commands, overlay
  put, plan/export carry the new fields), `app/src-tauri/src/editor.rs`
  (session dir holds the overlay layer), `app/src-tauri/src/words.rs`
  (`LookError`, overlay errors), `app/src-tauri/src/lib.rs` (register),
  `app/src-tauri/src/commands/contract.rs` (JSON contract)
- Modify: `app/src/lib/api.ts`, `app/src/lib/types.ts`, `app/src/lib/mock.ts`
- Modify: `app/locales/en.json`, `fr.json` (error texts, look labels)

**Interfaces:**
- Produces (Tauri commands, each with `*_impl`):
  - `looks_list() -> LooksView { looks: Vec<LookView{ name, label, builtin, values }> }`
    (`label` = translated name for built-ins)
  - `look_save(name: String, values: LookValues) -> LookView`
  - `look_import() -> Option<LookView>` (Tauri `.toml` dialog, like
    `editor_import_preset`)
  - `look_delete(name: String) -> ()`
  - `overlay_image_add() -> Option<OverlayImage { file: String, data_url: String }>`
    (PNG dialog; copied to `overlays\`)
  - `overlay_image_read(file: String) -> String` (data URL;
    refuses names with separators or `..`)
  - `editor_overlay_put(request: tauri::ipc::Request) -> ()`: raw PNG body
    (`InvokeBody::Raw`), checked ≤ 64 MiB and decodable with
    `clipper_core::screenshot::decode_png`; stored as `overlay.png` in the
    editor session dir; an empty body removes it.
  - `editor_plan` reply gains `width`, `height` of the output (if not
    already there) so the page can draw the layer at that size.
  - `editor_export` uses the stored layer when `state.overlays` is not
    empty; a layer of another size → `CommandError { code: "overlay_size" }`
    [Review Focus 1].
- Front: `looksList`, `lookSave`, `lookImport`, `lookDelete`,
  `overlayImageAdd`, `overlayImageRead`, `editorOverlayPut(png: Uint8Array | null)`
  in `api.ts`; matching fakes in `mock.ts`.

- [ ] **Step 1: tests** (`*_impl` with a temp dir):
  `looks_list_has_the_builtins_translated_then_user_looks`;
  `a_look_named_like_a_builtin_in_french_is_refused`;
  `an_overlay_layer_of_the_wrong_size_is_refused_at_export`;
  `an_overlay_image_name_with_a_path_is_refused`;
  contract test: `EditState` JSON with every new field round-trips and the
  fixture matches.
- [ ] **Step 2:** run; expected FAIL. **Step 3:** implement.
- [ ] **Step 4:** checks; commit `app: looks, overlay layer and new clip settings`.

### Task 6: Clip editor page — look panel, fades, normalisation, speed

**Files:**
- Create: `app/src/editor/LookPanel.svelte` (shared with Task 9),
  `app/src/editor/look.ts` (`cssPreview`, slider metadata), `look.test.ts`
- Modify: `app/src/editor/App.svelte`, `Toolbar.svelte` (a « Look »
  toggle), `Lanes.svelte` (Normalise switch; fades select), `Timeline.svelte`
  (speed of the selected piece; piece widths in output time),
  `player.ts` (`playbackRate` per piece), `edit.ts` (+ tests)
- Modify: catalogs

**Interfaces:**
- Consumes: commands of Task 5; `EditState` fields of Task 3.
- Produces: `export function cssPreview(values: LookValues): { filter: string; vignette: number }`
  (CSS `brightness(2^E) contrast(1+c) saturate(1+s+v/2)` plus a warm/cold
  `sepia`+`hue-rotate` approximation for temperature; sharpness and grain
  are not previewed); `LookPanel` props
  `{ values, lookName, looks, onchange(values, lookName), onsave(name), onimport, ondelete(name) }`.
- UI: Look panel on the side of the preview (like Windows 11 Photos):
  look chips first (built-ins, then the user's), then eight sliders with
  their value and a reset per slider; « Save as look… » (name field;
  errors inline). A note under the preview: « Approximate preview; the
  export is exact. » Speed: on the timeline, the piece under the playhead
  shows a speed menu (Select with the eight values). Fades: one Select
  « Fade in/out » with the five values. Normalise: a toggle in the audio
  lanes.

- [ ] **Step 1: tests** (`look.test.ts`, `edit.test.ts`):
  `cssPreview of neutral is the identity`; `each slider moves its CSS part`;
  `setSpeed stores a piece start and drops speed 1`;
  `the timeline length follows speeds`; `choosing a look copies its values and name`;
  `moving a slider keeps the look name only if values still equal the look`.
- [ ] **Step 2:** run; FAIL. **Step 3:** implement.
- [ ] **Step 4:** run the front (`preview_start front`), check in the
  mock: chips, sliders, CSS preview, speed menu, fades, toggle; no console
  error; screenshot.
- [ ] **Step 5:** checks; commit `editor: look panel, fades, normalisation and speed`.

### Task 7: Overlays (model, placement, rasterised layer)

**Files:**
- Modify: `crates/clipper-edit/src/model.rs` (`Overlay`, validation; if
  Task 3 already defined it, only complete it)
- Create: `app/src/editor/overlays.ts` (`drawLayer`, hit-testing, tests in
  `overlays.test.ts`), `app/src/editor/OverlayPanel.svelte`,
  `app/src/editor/OverlayLayer.svelte` (drag/resize on the preview)
- Modify: `app/src/editor/App.svelte`, `Preview.svelte` or
  `FrameOverlay.svelte` (host the layer), catalogs

**Interfaces:**
- Produces (Rust, serde `kind` tag, mirrored in `types.ts`):
  ```
  pub enum OverlayContent {
      Text { text: String, font: String, bold: bool, color: String, shadow: bool },
      Image { file: String },
      GameDate,          // game name and the capture's local date, drawn by the page
  }
  pub struct Overlay { pub content: OverlayContent, pub x: f64, pub y: f64, pub width: f64, pub opacity: f64 }
  ```
  `x`, `y`: centre in 0..1 of the output frame; `width`: 0.02..1 of the
  output width (height follows the content); `opacity` 0..1; text ≤ 200
  characters; `font` one of the six of "Fixed values"; `color` one of the
  eight (`#RRGGBB`, the accent stored as its resolved hex); at most 8
  overlays.
- Front: `export async function drawLayer(overlays: Overlay[], width: number, height: number, ctx: { game: string; date: Date; images: Map<string, HTMLImageElement> }): Promise<Uint8Array | null>`
  (PNG via `OffscreenCanvas.convertToBlob`, `null` when no overlay); the
  editor calls it then `editorOverlayPut` before `editorExport`, and again
  on `overlay_size`.
- UI: « Overlays » panel: add Text / Logo / Game and date; per overlay:
  text field, font Select, Bold, colour swatches, Shadow, opacity slider,
  delete. On the preview: drag to move, a corner grip to resize, arrow keys
  move by 1 % (Shift 10 %), like the crop frame.

- [ ] **Step 1: tests:** Rust `an_overlay_outside_its_ranges_is_refused`
  (x 1.2, width 0, opacity 2, 9 overlays, unknown font, text of 201 chars);
  front `drawLayer gives a PNG of the asked size` (decode the header bytes
  for width/height), `drawLayer of no overlay is null`,
  `game and date use the capture date in the app language`,
  `a stale layer is redrawn after overlay_size` (editor flow with the mock
  answering `overlay_size` once) [Review Focus 1].
- [ ] **Step 2:** run; FAIL. **Step 3:** implement (the graph side:
  `video.rs` feeds `overlay.png` as the second `buffer` input, reusing the
  palette input code, `overlay=0:0:format=auto` after the look and before
  the tail).
- [ ] **Step 4:** precise export test `an_overlay_lands_where_placed`
  (`#[ignore = "needs AMD GPU"]`): an opaque red square layer at the
  top-left quarter → the exported first frame is red there and not
  elsewhere; run it here.
- [ ] **Step 5:** preview check in the mock (add, drag, resize, export);
  checks; commit `editor: text, logo and game/date overlays`.

### Task 8: Screenshot edit state and export

**Files:**
- Create: `crates/clipper-edit/src/image_edit.rs` (state, plan, graph,
  export), tests inside
- Modify: `crates/clipper-edit/src/image.rs` (share the encoders),
  `crates/clipper-edit/src/lib.rs`
- Modify: `crates/clipper-library` only if a helper is needed to index the
  PNG copy (`Library::add_file` exists)

**Interfaces:**
- Consumes: `LookValues`, `look_filter`, `Overlay`, `Rect`, `reserve_path`.
- Produces:
  ```
  pub struct ImageEditState {
      pub version: u32,                 // 1
      pub source: ImageStamp,           // { bytes, mtime_ms, width, height }
      pub crop: Option<Rect>,
      pub blurs: Vec<Rect>,
      pub look: LookValues, pub look_name: Option<String>,
      pub overlays: Vec<Overlay>,
      pub scale: ImageScale,            // original | half | third | quarter | double
      pub output: ImageOutput,          // png (default) | jpeg | webp
  }
  pub fn image_output_size(state: &ImageEditState) -> Result<(u32, u32), EditError>
  pub fn image_filter(state: &ImageEditState) -> String
  pub fn export_edited_image(source: &Path, state: &ImageEditState, overlay: Option<&Path>, edited: &str) -> Result<PathBuf, EditError>
  pub fn preview_edited_image(source: &Path, state: &ImageEditState, max_width: u32, out: &Path) -> Result<(), EditError>   // JPEG, no overlays
  ```
  Graph order: crop → blur zones → scale (Lanczos; `double` adds
  `cas=strength=0.4`) → look → overlay → `format=rgb24` (PNG) or the
  encoder's format. The PNG copy is written by the `png` crate as today and
  named `<stem> (<edited word>).png` beside the source (` (2)` if taken);
  JPEG/WebP copies as today's `export_image`.
- Errors: `image_too_large` (> 16384 px side), `overlay_size`.

- [ ] **Step 1: tests:** `a_neutral_state_exports_the_same_pixels`
  (PNG → PNG identical RGB); `quarter_of_a_x4_capture_is_its_screen_size`
  and `double_beyond_16384_is_refused` [Review Focus 5];
  `a_blur_zone_changes_only_its_pixels`; `blur_zones_are_clipped_to_the_crop`;
  `seventeen_blur_zones_are_refused`; `the_copy_is_named_edited_and_never_overwrites`;
  `jpeg_and_webp_outputs_decode`; `the_preview_is_at_most_max_width`.
- [ ] **Step 2:** run; FAIL. **Step 3:** implement (one picture through
  `Filter::build` with a single-frame source; reuse the second input for
  the overlay).
- [ ] **Step 4:** checks; commit `edit: screenshot edits (crop, blur, look, size, overlays)`.

### Task 9: Screenshot editor in the app

**Files:**
- Modify: `app/src-tauri/src/commands/editor.rs` (`editor_open` accepts a
  screenshot; new image commands), `app/src-tauri/src/exports.rs` (index
  the PNG copy like MP4 copies), `words.rs`, `lib.rs`, contract tests
- Create: `app/src/image-editor/ImageEditor.svelte`, `ImageToolbar.svelte`,
  `BlurZones.svelte`, `imageEdit.ts` (+ `imageEdit.test.ts`)
- Modify: `app/src/editor/App.svelte` or `app/src/main/Shell.svelte` (show
  `ImageEditor` when the loaded media is a screenshot),
  `app/src/library/actions.ts` (« Edit » / `E` for screenshots too),
  `api.ts`, `types.ts`, `mock.ts`, catalogs

**Interfaces:**
- Consumes: Task 8 functions; `LookPanel`, `OverlayPanel`,
  `OverlayLayer`, `drawLayer` (Tasks 6-7).
- Produces (commands, each with `*_impl`):
  `image_editor_load(id) -> ImageEditorView { id, name, width, height, url, state: ImageEditState, looks }`,
  `image_editor_save(id, state)`, `image_editor_reset(id)`,
  `image_editor_preview(id, state) -> String` (edit-protocol URL of a JPEG
  ≤ 1600 px wide in the session dir), `image_editor_export(id, state) -> MediaItem | String`
  (the indexed PNG copy, or the path of a JPEG/WebP copy). Saved in the
  same `edits` table (keyed by media id).
- UI: same frame as the clip editor: toolbar (Crop… with ratios, Blur a
  zone, Undo/Redo, Reset, Close, Export), the exact preview image (debounced
  200 ms after the last change), DOM overlays for crop frame, blur zones
  (draw by dragging, delete with a button on each) and text/logo layers,
  Look and Overlays panels on the side, export bar: Size Select (the five
  `ImageScale` values, labels « Original », « ½ », « ⅓ », « ¼ », « ×2
  (upscale) »), Format Select (PNG/JPEG/WebP), Export. After export: « Show
  in library » for a PNG, « Open folder » otherwise.

- [ ] **Step 1: tests:** Rust `editor_open_accepts_a_screenshot_now`,
  `an_image_state_saved_reads_back`, `an_image_export_is_indexed_when_png`;
  front `imageEdit.test.ts`: crop and blur updaters, undo/redo history,
  `the preview is asked once per burst of changes`.
- [ ] **Step 2:** run; FAIL. **Step 3:** implement.
- [ ] **Step 4:** preview check in the mock: open a screenshot, crop, blur
  a zone, choose Cinema, add a text, size ½, export; screenshot.
- [ ] **Step 5:** checks; commit `app: the screenshot editor`.

### Task 10: Docs and final pass

**Files:**
- Modify: `README.md`, `README.fr.md` (editor features, looks folder and
  TOML format, overlays folder, LGPL filter note),
  `docs/superpowers/specs/2026-12-16-post-processing-design.md` (the two
  corrections)
- Create: `docs/superpowers/plans/2026-12-16-plan-13-suivi.md` (« Restes »)

- [ ] **Step 1:** write the docs; run the four checks; release build
  `npm run tauri build -- --no-bundle` from `app/` (stop only an instance
  you started).
- [ ] **Step 2:** commit `docs: post-processing`.
