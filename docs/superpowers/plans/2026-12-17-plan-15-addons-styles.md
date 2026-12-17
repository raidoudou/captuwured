# Plan 15 — Add-ons part 2: styles Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Style add-ons (skins) that may restyle and rearrange the whole app with CSS only, on top of a Windows 11 base taken out of the components, with a safety net so the app is never left unusable, and three first styles: Rétro 95, Croquis, Aluminium.

**Architecture:** The front gets three cascade layers, `base, windows11, style`. All look of the 66 Svelte components moves from scoped `<style>` blocks into global files of the `windows11` layer, targeting stable `data-part` names (the style contract, `addons/STYLES.md`). `clipper-addons` learns the `style` type and checks its CSS with `cssparser` (allow-list, no colour literals but neutral black/white, files of the package only). The app serves style files on `thumb.localhost/style/…`, keeps `[ui] style`, injects the chosen CSS in `@layer style` from the first frame, and guards it: a 15 s trial, a health check, a tray way out, the style switched off under the hand-install warning.

**Tech Stack:** Rust 2024, Tauri 2, Svelte 5 + Vitest, new: `cssparser` (approved 2026-12-17).

**Spec:** `docs/superpowers/specs/2026-12-17-addons-styles-design.md` (approved 2026-12-17). Read it, and the foundation spec `2026-12-17-addons-foundation-design.md`, before any task.

## Global Constraints

- Only new dependency: `cssparser` in `crates/clipper-addons` (approved). Anything else: ask the user first.
- Nothing is pushed to GitHub. Never merge into `main` without asking.
- Never run prettier on `app/src`; edit `.ts`/`.svelte`/`.css` by hand, keep CRLF. Never `rustfmt` `lib.rs` or any `mod.rs`; format only touched files with `rustfmt --edition 2024 <file>`.
- No hard-coded colour outside `app/src/lib/theme.css`: the new `app/src/styles/**/*.css` files use colour tokens only (`var(--…)`, `transparent`, `currentColor`, `color-mix` over tokens).
- Windows 11 must stay identical: every extraction task ends with an empty computed-style diff against the baseline in the four built-in themes (`system-light`, `system-dark`, `captuwured-light`, `captuwured-dark`). Fidelity rules hold: no white control outlines, no native `<select>` pop-ups.
- Every new text in `app/locales/en.json` and `app/locales/fr.json`; `french_guard.rs` stays green. UI English by default.
- Layer order, declared first and once: `@layer base, windows11, style;`. Unlayered CSS beats every layer: after Task 10 no `.svelte` file keeps a `<style>` block, and `theme.css` keeps only the colour token blocks.
- Style package: `style.css` ≤ 512 KiB; other files only `.woff2`, `.png`, `.webp`, `.txt`, plus `preview.png`; no SVG; foundation limits stand (5 MiB, 64 files). Style contract major: `1`.
- Setting: `[ui] style = "windows11"` (default) or `"addon:<id>"`.
- Style files URL: `http://thumb.localhost/style/<id>@<version>/<file>`. CSP gains `font-src 'self' http://thumb.localhost` and nothing else.
- Trial: 15 s, then back to the previous style. Tray: "Back to the Windows 11 style" / « Revenir au style Windows 11 ».
- Neutral colours allowed in a style besides tokens: `black`, `white`, `rgb(0 0 0 / a)`, `rgb(255 255 255 / a)`, `rgba(0,0,0,a)`, `rgba(255,255,255,a)`. Every other colour literal is refused.
- Downloading font files (Patrick Hand, Caveat Brush, Inter, all OFL, from Google Fonts' GitHub) needs the user's yes in chat first: name each file, source and size.
- Commit messages in English, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. A style whose CSS hides or moves the navigation, the Settings entry or the window buttons off-screen: applying it (trial, start, after update) goes back to Windows 11 with one notice naming the style. Tests in Task 11 (`healthFailures lists a hidden nav`, `a failing style is undone at start`).
2. A style made for another contract major (or installed from a file for a newer app): shown "Needs an update", never applied; if it was the chosen one, the setting falls back to `windows11` at start with one notice. Tests in Task 3 (`settle_style_wrong_contract_falls_back`) and Task 4 (`styles_list_marks_wrong_contract`).
3. The chosen style removed while in use, and its matching theme in use too: both fall back (style → `windows11`, theme → first-launch theme), two notices at most, `config.toml` written once. Test in Task 4 (`remove_style_in_use_resets_style_and_theme`).
4. The hand-install warning opened while a style (kept or on trial) is active: the dialog shows with no style CSS applied, and the style comes back when it closes. Test in Task 11 (`suspendStyle disables the sheet and resume restores it`) and a check in Task 12.
5. A style updated to a new version while chosen: the next start shows the old CSS for at most one frame (kept in `localStorage`), then the new one; the kept CSS is keyed by id and version. Test in Task 5 (`set replaces kept css when the version changed`).

---

## File structure

- `crates/clipper-addons/Cargo.toml` — `cssparser`.
- `crates/clipper-addons/src/manifest.rs` — `AddonType::Style` supported, `StyleSpec`, `STYLE_CONTRACT`.
- `crates/clipper-addons/src/style_css.rs` (new) — `check_style_css`, `rewrite_style_css`, `StyleCssError`.
- `crates/clipper-addons/src/archive.rs` — file kinds of a style package.
- `crates/clipper-addons/src/theme_tokens.rs` — optional chrome tokens.
- `crates/clipper-core/src/config/mod.rs` — `UiConfig::style`, `Style`, `settle_addon_style`.
- `app/src-tauri/src/commands/addons.rs` — `addons_styles`, `addon_style_css`, matching themes, removal in use.
- `app/src-tauri/src/protocol.rs` — `/style/<id>@<version>/<file>`.
- `app/src-tauri/src/tray.rs` — "Back to the Windows 11 style".
- `app/src-tauri/src/lib.rs` — settle the style at start (call site only; do not rustfmt).
- `app/src-tauri/tauri.conf.json` — CSP `font-src`.
- `app/src/styles/layers.css` (new) — the layer order.
- `app/src/styles/base.css` (new) — `@layer base`: functional rules and safety parts.
- `app/src/styles/windows11/tokens.css` (new) — shape tokens.
- `app/src/styles/windows11/controls.css`, `frame.css`, `library.css`, `games.css`, `settings.css`, `addons.css`, `editor.css`, `image-editor.css`, `toast.css` (new) — the Windows 11 look, by area.
- `app/src/lib/style.ts` (+ `style.test.ts`) — apply / remember / suspend the style.
- `app/src/lib/styleHealth.ts` (+ test) — the health check.
- `app/src/lib/styleTrial.ts` (+ test) — the 15 s trial.
- `app/src/lib/parts.test.ts` — the contract test (parts ↔ `addons/STYLES.md`, no `<style>` left).
- `app/src/dev/styleSnapshot.ts` (new, dev only) — computed-style snapshot for the identity proof.
- `app/public/theme-boot.js` — the kept style CSS before the first paint.
- `app/src/main/main.ts`, `app/src/toast/main.ts` — start the style.
- `app/src/settings/Appearance.svelte`, `StyleGrid.svelte` (new), `StyleTrial.svelte` (new).
- `app/src/addons/InstallFileDialog.svelte` — suspend the style while open.
- `addons/STYLES.md` (new) — developer doc and the contract (parts, shape tokens, rules); linked from `addons/README.md`.
- `addons/styles/style-retro95/`, `style-croquis/`, `style-aluminium/` (new).
- `docs/benchmarks/2026-12-plan-15.md`, `docs/superpowers/plans/2026-12-17-plan-15-suivi.md`.

---

### Task 1: The `style` type in the add-on format

**Files:**
- Modify: `crates/clipper-addons/src/manifest.rs`, `src/archive.rs`, `src/theme_tokens.rs`, `src/lib.rs`
- Modify: `app/src/lib/theme.css` (three chrome tokens in each of the four blocks)
- Test: in-file `#[cfg(test)]` modules

**Interfaces:**
- Produces:
  - `pub const STYLE_CONTRACT: u32 = 1;`
  - `pub struct StyleSpec { pub contract: u32, pub css: String, #[serde(default)] pub files: Vec<String>, #[serde(default)] pub theme: Option<ThemeSpec> }` (`deny_unknown_fields`); `Manifest.style: Option<StyleSpec>`.
  - `AddonType::Style.is_supported() == true`; `Tool` stays reserved.
  - `Manifest::named_files()` includes `css` and `files`.
  - `pub const MAX_STYLE_CSS_BYTES: usize = 512 * 1024;`
  - `AddonError::BadStyleFile(String)` for a file kind not allowed.
  - Theme tokens: `--title-bar`, `--on-title-bar`, `--desktop` in `ALLOWED_TOKENS` (not required).

- [ ] **Step 1: Write the failing tests** — in `manifest.rs`: `style_manifest_parses` (a `style` with `contract: 1`, `css: "style.css"`, two files, no theme), `style_with_matching_theme_parses` (theme `modes.light` with the 13 required tokens), `style_needs_css` (missing `css` → `AddonError::Json`), `style_and_theme_blocks_are_exclusive` (both `style` and top-level `theme` → error), `tool_stays_reserved`. Replace the old `parse_manifest(&sample_with_type("style"))` reserved assertion. In `archive.rs`: `style_package_accepts_fonts_and_images` (`.woff2`, `.png`, `.webp`, `.txt`), `style_package_refuses_svg` (`BadStyleFile("a.svg")`), `style_css_over_limit_is_refused` (`TooLarge`). In `theme_tokens.rs`: extend `colour_values`-style test `chrome_tokens_are_optional` (`allowed_token("--title-bar")`, not in `REQUIRED_TOKENS`).
- [ ] **Step 2: Run** `cargo test -p clipper-addons` — Expected: the new tests FAIL.
- [ ] **Step 3: Implement.** In `theme.css` add to each of the four blocks: `--title-bar: var(--mica); --on-title-bar: var(--tx); --desktop: var(--mica);` (so `allowed_tokens_follow_theme_css` keeps passing and add-on themes that omit them inherit their own `--mica`/`--tx`). The style's matching theme is checked with the same `check_theme` as a theme add-on.
- [ ] **Step 4: Run** `cargo test -p clipper-addons` — Expected: PASS.
- [ ] **Step 5: Commit** `addons: style type in the add-on format`.

### Task 2: The CSS check

**Files:**
- Modify: `crates/clipper-addons/Cargo.toml` (`cssparser`, latest 0.x)
- Create: `crates/clipper-addons/src/style_css.rs`
- Modify: `crates/clipper-addons/src/archive.rs` (call the check when reading a style package), `src/lib.rs`

**Interfaces:**
- Consumes: `StyleSpec` (Task 1).
- Produces:
  - `pub fn check_style_css(css: &str, files: &[&str]) -> Result<(), StyleCssError>`
  - `pub fn rewrite_style_css(css: &str, base_url: &str) -> String` — every `url(<file>)` becomes `url("<base_url>/<file>")`, then the whole text is wrapped as `@layer style {\n…\n}`.
  - `pub enum StyleCssError { Parse { line: u32 }, AtRule(String), Url(String), Colour { line: u32, value: String }, Property(String), TooDeep }` with `Display` in plain English; `AddonError::StyleCss(StyleCssError)`.

Rules (the allow-list; the tokenizer of `cssparser` drives them, no regex on raw text):
- At-rules allowed: `@font-face`, `@keyframes`, `@media`, `@supports`, `@container`. Everything else (`@import`, `@namespace`, `@layer`, `@charset`, `@page`, unknown) → `AtRule`.
- Properties: custom (`--x`), lower-case standard names, `-webkit-` prefixed. Refused: other vendor prefixes, `behavior`, `-moz-binding` → `Property`.
- In declaration values: `url()` / `src` / `image-set()` naming anything but an entry of `files` (no scheme, no `/`, `\`, `..`, `:`) → `Url`; `local()` allowed in `@font-face`; any function named `expression` → `Property`.
- Colours in declaration values: hash tokens; named colours (the CSS named-colour list) except `black`, `white`, `transparent`, `currentcolor`; `rgb/rgba/hsl/hsla/hwb/lab/lch/oklab/oklch/color()` with no `var(` inside, except pure black/white with any alpha → `Colour`. Selectors (`#id`) are not values.
- Nesting deeper than 32 → `TooDeep`.

- [ ] **Step 1: Write the failing tests** in `style_css.rs`: `accepts_tokens_and_layout` (grid areas, `order`, `color-mix(in srgb, var(--acc) 40%, transparent)`, `rgb(from var(--tx) r g b / .3)`), `accepts_neutral_black_white` (`rgb(0 0 0 / .4)`, `rgba(255,255,255,.6)`, `white`), `refuses_hex` (`#ff0000` → `Colour`), `refuses_named` (`teal` → `Colour`), `refuses_literal_rgb` (`rgb(12,34,56)`), `id_selector_is_fine` (`#app [data-part="nav"]{…}`), `refuses_import`, `refuses_layer`, `refuses_remote_url` (`url(https://x/y.png)`, `url(//x)`, `url(../a.png)`, `url(a/b.png)`), `refuses_unlisted_file`, `accepts_listed_font` (`@font-face{src:url(patrick-hand.woff2) format("woff2")}`), `refuses_behavior`, `refuses_moz_binding`, `refuses_expression`, `refuses_moz_prefix`, `rewrite_points_to_base_and_wraps_layer` (`url(a.png)` → `url("http://thumb.localhost/style/x@1.0.0/a.png")`, output starts with `@layer style {`), `refuses_too_deep`.
- [ ] **Step 2: Run** `cargo test -p clipper-addons style_css` — Expected: FAIL (module missing).
- [ ] **Step 3: Implement** with `cssparser::{Parser, ParserInput, Token}`; walk rules, preludes and blocks recursively (depth counter), checking only declaration values for colours and URLs.
- [ ] **Step 4: Run** `cargo test -p clipper-addons` and `cargo clippy -p clipper-addons --all-targets -- -D warnings` — Expected: PASS, no warning.
- [ ] **Step 5: Commit** `addons: CSS check for style add-ons (cssparser)`.

### Task 3: `[ui] style` in the config

**Files:**
- Modify: `crates/clipper-core/src/config/mod.rs` (+ its tests file if split)

**Interfaces:**
- Produces:
  - `pub enum Style { #[default] Windows11, Addon { id: String } }`, serialised as `"windows11"` / `"addon:<id>"`; unknown text reads as `Windows11`. `UiConfig.style: Style`.
  - `pub struct InstalledStyle { pub id: String, pub contract: u32 }`

- [ ] **Step 1: Write the failing tests**: `style_defaults_to_windows11`, `style_round_trips` (`addon:style-retro95`), `bad_style_reads_as_windows11` (`"addon:Bad Id"`), `settle_style_missing_falls_back`, `settle_style_wrong_contract_falls_back`, `settle_style_installed_keeps`.
- [ ] **Step 2: Run** `cargo test -p clipper-core config` — Expected: FAIL.
- [ ] **Step 3: Implement**, mirroring `Theme` / `settle_addon_theme` (same id check `addon_id_ok`).
- [ ] **Step 4: Run** `cargo test -p clipper-core` — Expected: PASS.
- [ ] **Step 5: Commit** `core: [ui] style setting`.

### Task 4: The app side: list, CSS, files, removal, tray, start

**Files:**
- Modify: `app/src-tauri/src/commands/addons.rs` (+ tests), `app/src-tauri/src/protocol.rs`, `app/src-tauri/src/tray.rs`, `app/src-tauri/src/lib.rs` (call sites only), `app/src-tauri/tauri.conf.json`, the command registration list, `app/src/lib/api.ts`, `app/src/lib/types.ts`, `app/src/lib/mock.ts`, `app/locales/en.json`, `app/locales/fr.json`

**Interfaces:**
- Consumes: Tasks 1–3.
- Produces (Tauri commands, front wrappers in `api.ts` of the same camelCase name):
  - `addons_styles() -> Vec<StyleChoice>`; `StyleChoice { id, name, version, contract_ok: bool, preview: Option<String>, has_theme: bool, origin }` (front: `addonsStyles(): Promise<StyleChoice[]>`).
  - `addon_style_css(id: String) -> StyleCssView { id, version, css }` — `css` already rewritten and wrapped by `rewrite_style_css` with base `http://thumb.localhost/style/<id>@<version>`; error when not installed or contract wrong (front: `addonStyleCss(id)`).
  - `addons_themes` also lists the matching theme of each style add-on (same id, same family rules); `addon_theme_tokens` reads it.
  - Protocol: `/style/<id>@<version>/<file>` on `thumb` serves a file of an installed style whose version matches and whose manifest names it; `Content-Type` by extension (`font/woff2`, `image/png`, `image/webp`); else `404`.
  - Removing a style in use sets `[ui] style = windows11`, writes `config.toml` once (with the theme fallback if its matching theme is in use), sends `config-changed` and the notice `addons.style_fallback` ("The style {name} is no longer available: back to Windows 11." / « Le style {name} n'est plus disponible : retour à Windows 11. »).
  - Start (`lib.rs`, beside `settle_addon_theme`): `settle_addon_style`; a dropped id → same notice.
  - Tray item id `style-reset`, text `tray.style_reset` ("Back to the Windows 11 style" / « Revenir au style Windows 11 »), enabled only when the style is not `windows11`; sets it and saves like a settings change (so every window gets `config-changed`).
  - CSP: add `font-src 'self' http://thumb.localhost`.

- [ ] **Step 1: Write the failing tests** in the commands' tests module and `tray.rs`: `styles_list_marks_wrong_contract`, `style_css_is_rewritten` (contains `@layer style {` and `http://thumb.localhost/style/style-x@1.0.0/a.png`), `style_file_served_only_if_named` (named `.woff2` → 200 `font/woff2`; unnamed or other version → 404), `matching_theme_listed_with_style`, `remove_style_in_use_resets_style_and_theme`, `the_menu_offers_style_reset_only_with_an_addon_style`. Contract test in `commands/contract.rs` for `StyleChoice` / `StyleCssView` like the existing ones.
- [ ] **Step 2: Run** `cargo test -p captuwured` — Expected: FAIL.
- [ ] **Step 3: Implement**; mock the two commands in `mock.ts` (one sample style `style-sample`, contract ok, css `@layer style {}`).
- [ ] **Step 4: Run** `cargo test --workspace`, `npm --prefix app run check`, `npm --prefix app test` — Expected: PASS, 0 errors.
- [ ] **Step 5: Commit** `app: style add-ons listed, served, removed, tray way out`.

### Task 5: Applying a style in the page, from the first frame

**Files:**
- Create: `app/src/styles/layers.css`, `app/src/lib/style.ts`, `app/src/lib/style.test.ts`
- Modify: `app/public/theme-boot.js`, `app/src/main/main.ts`, `app/src/toast/main.ts`, `app/src/settings/App.svelte` (style tried / restored like the theme, lines ~188 and ~246)

**Interfaces:**
- Consumes: `addonStyleCss`, `UiConfig.style` (front type `StyleSetting = 'windows11' | \`addon:${string}\``).
- Produces (`style.ts`):
  - `export const STYLE_STORAGE_KEY = 'captuwured.style'` and `STYLE_CSS_KEY = 'captuwured.style.css'` (JSON `{ id, version, css }`).
  - `export function addonStyle(setting: string): string | null` (the id, same id regex as `addonTheme`).
  - `export function rememberedStyle(storage?): { setting: StyleSetting; css: StyleCssView | null }` — css dropped when its id differs from the setting.
  - `export function startStyle(initial, initialCss?, read = addonStyleCss): { set(setting: StyleSetting, options?: { remember?: boolean }): Promise<void>; suspend(): void; resume(): void; current(): StyleSetting }` — owns one `<style id="captuwured-style">` at the end of `<head>`; `set` reads the CSS, replaces the text, remembers when asked; a read failure leaves Windows 11 and resolves; `suspend`/`resume` toggle `sheet.disabled`.
  - `layers.css` is the very first import of every entry (`main.ts`, `toast/main.ts`) and holds only `@layer base, windows11, style;`.
  - `main.ts` and `toast/main.ts` call `style.set(current, { remember: true })` again on `onAddonsChanged` (a style updated or removed shows at once, and is checked again). into `<style id="captuwured-style">` before the first paint (same storage keys; kept in step with `rememberedStyle`).

- [ ] **Step 1: Write the failing tests** in `style.test.ts` (fake storage, a minimal fake `document` object injected through a parameter): `addonStyle reads ids`, `rememberedStyle drops css of another id`, `set replaces kept css when the version changed` (kept `{id:'x',version:'1.0.0'}`, the core answers `1.1.0` → sheet text and storage hold the new css), `set writes the css and remembers`, `set windows11 empties the sheet`, `a read failure leaves windows11`, `suspend and resume toggle the sheet`.
- [ ] **Step 2: Run** `npm --prefix app test -- style` — Expected: FAIL.
- [ ] **Step 3: Implement**; wire `main.ts` (`settingsGet` → `style.set(config.ui.style, { remember: true })`, `onConfigChanged` likewise), the toast entry, and Settings' try / restore beside `theme.set`.
- [ ] **Step 4: Run** `npm --prefix app test` and `npm --prefix app run check` — Expected: PASS.
- [ ] **Step 5: Commit** `front: apply a style add-on from the first frame`.

### Task 6: Layers, shape tokens, the identity baseline

Record the baseline before changing any CSS.

**Files:**
- Create: `app/src/dev/styleSnapshot.ts`, `app/src/styles/base.css`, `app/src/styles/windows11/tokens.css`, `app/src/styles/windows11/controls.css`, `app/src/lib/parts.test.ts`, `addons/STYLES.md`
- Modify: `app/src/lib/theme.css` (keep only the four token blocks), `app/src/main/main.ts`, `app/src/toast/main.ts` (imports), `addons/README.md` (link)

**Interfaces:**
- Produces:
  - `styleSnapshot.ts` (imported only when `import.meta.env.DEV`): `window.__styleSnapshot(): Record<string, Record<string, string>>` — key: a stable path of each element (tag + `data-part` or index chain from `#app`), value: every computed property (`getComputedStyle`), pseudo-elements `::before`/`::after` included.
  - Shape tokens in `tokens.css` (`@layer windows11 { :root { … } }`), at least: `--radius-ctl: 4px; --radius-card: 8px; --radius-dialog: 8px; --radius-window: 8px; --font-text: "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; --font-display: "Segoe UI Variable Display", "Segoe UI", sans-serif; --font-size: 14px; --line-height: 20px; --ctl-height: 32px; --border-width: 1px; --focus-width: 2px; --space-1..6; --dur-fast: .12s`. Values are whatever the current CSS uses; add tokens as extraction finds repeated values.
  - `base.css` (`@layer base`): `.visually-hidden`, `label:has(> .visually-hidden)`, `#app` sizing/overflow, `html, body` height/margin/overflow, `box-sizing` — with `!important` where a style must not change them.
  - `controls.css` (`@layer windows11`): everything else from `theme.css` today (`body` font and colours, buttons `.btn*`, `.kc`, `.tg`, `.fld`, `.display`, focus, scroll bars), using the shape tokens.
  - `addons/STYLES.md`: purpose, rules (what is allowed / refused, from Task 2), the layers, the shape tokens table, and the parts table `| part | where | states |` (filled by Tasks 7–10).
  - `parts.test.ts` (Vitest, node `fs`): `every data-part is documented`, `every documented part exists`, `no svelte file keeps a <style> block` with an allow-list `NOT_YET_EXTRACTED` of file paths that Tasks 7–10 empty (empty after Task 10), `no colour literal in app/src/styles` (hex, `rgb(` with digits only, named colours).

- [ ] **Step 1: Record the baseline.** Start the front (`preview_start` name `front`, mock data). For each of the four themes (set `data-theme` on `<html>`) and each screen reachable in the mock (library grid and list, games, game page, settings pages, add-ons Installed / Store, editor, image editor, a dialog of each kind, the context menu, the toast page `/toast.html`), run `__styleSnapshot()` and save the JSON as `C:\…\scratchpad\style-baseline\<theme>-<screen>.json` (scratchpad, not committed). Write the list of screens and how to reach each into the suivi file, so Tasks 7–10 replay the same list.
- [ ] **Step 2: Write the failing test** `parts.test.ts` with `NOT_YET_EXTRACTED` = every `.svelte` file that has a `<style>` block today. Run `npm --prefix app test -- parts` — Expected: FAIL (`addons/STYLES.md` and `app/src/styles` do not exist yet).
- [ ] **Step 3: Implement** the layers, tokens, `base.css`, `controls.css`, `STYLES.md`; `theme.css` keeps only the four token blocks.
- [ ] **Step 4: Prove identity.** Re-run every snapshot of Step 1; diff each against its baseline (`JSON` deep-equal; a script in the scratchpad). Expected: no difference. Run `npm --prefix app test` and `run check`.
- [ ] **Step 5: Commit** `front: cascade layers, shape tokens, Windows 11 controls out of theme.css`.

### Tasks 7–10: Extracting the Windows 11 look, area by area

Same five steps for each task; only the files change.

**Per task:**
- [ ] **Step 1:** Add `data-part` names to the area's components (one per element a style may target; layout containers included; states through `aria-*` or `data-state`), and add them to the parts table of `addons/STYLES.md`. Remove the area's files from `NOT_YET_EXTRACTED`. Run `npm --prefix app test -- parts` — Expected: FAIL (`<style>` blocks still there).
- [ ] **Step 2:** Move each `<style>` block into the area's `app/src/styles/windows11/<area>.css` inside `@layer windows11 { … }`, selectors rewritten on `[data-part="…"]` (never hashed classes), literal shape values replaced by the shape tokens. Rules the page needs to work (script-computed geometry, scroll containers, `position` of overlays, pointer handling) go to `base.css` instead, with `!important` on what a style must not change. Import the new file in the entry that renders the area. Delete the `<style>` block.
- [ ] **Step 3:** Run `npm --prefix app test` and `run check` — Expected: PASS.
- [ ] **Step 4:** Replay the area's snapshots in the four themes; diff against the baseline — Expected: no difference. Fix until none.
- [ ] **Step 5:** Commit `front: Windows 11 look of <area> out of the components`.

**Task 7 — frame and shared pieces:** `lib/AppFrame.svelte`, `WindowControls.svelte`, `Select.svelte`, `StatusBanner.svelte`, `Notices.svelte`, `Icon.svelte`, `Logo.svelte`, `main/Shell.svelte`, `main/LeaveSettings.svelte`, `settings/Row.svelte`, `Segmented.svelte`, `Toggle.svelte`, `SecretField.svelte` → `frame.css`, `controls.css`. Parts must include at least `app-frame`, `title-bar`, `window-controls`, `window-button` (`data-state="min|max|close"`), `nav-column`, `nav`, `nav-item`, `nav-settings` (the Settings entry), `nav-badge`, `page`, `page-header`, `status-banner`, `select`, `select-menu`, `segmented`, `toggle`, `notice`.
**Task 8 — library and games:** `library/*.svelte`, `games/*.svelte` → `library.css`, `games.css` (`media-grid`, `media-card`, `media-row`, `thumb`, `filter-bar`, `view-menu`, `context-menu`, `shares-panel`, `game-tile`, `game-profile`, dialogs `dialog`, `dialog-actions`).
**Task 9 — settings and add-ons:** `settings/*.svelte` (left after Task 7), `addons/*.svelte` → `settings.css`, `addons.css` (`settings-nav`, `settings-section`, `theme-grid`, `theme-tile`, `style-grid`, `style-tile`, `store-tabs`, `store-tile`, `addon-row`).
**Task 10 — editors and toasts:** `editor/*.svelte`, `image-editor/*.svelte`, `toast/*.svelte` → `editor.css`, `image-editor.css`, `toast.css`. Timeline, lanes, frame overlay, blur zones: their geometry is `base`. After this task `NOT_YET_EXTRACTED` is empty and the test `no svelte file keeps a <style> block` runs with no allow-list.

### Task 11: Safety: health check, suspend under the warning

**Files:**
- Create: `app/src/lib/styleHealth.ts`, `app/src/lib/styleHealth.test.ts`
- Modify: `app/src/lib/style.ts`, `app/src/main/main.ts`, `app/src/addons/InstallFileDialog.svelte`, `app/src/styles/base.css`, locales

**Interfaces:**
- Consumes: `startStyle` (Task 5), parts `nav`, `nav-settings`, `window-controls` (Task 7).
- Produces:
  - `export const ESSENTIAL_PARTS = ['nav', 'nav-settings', 'window-controls'] as const`
  - `export type PartProbe = { part: string; found: boolean; width: number; height: number; inView: boolean; visible: boolean; hitsItself: boolean }`
  - `export function healthFailures(probes: PartProbe[]): string[]` — the parts failing (not found, zero size, out of the window, `visible` false, or the centre hit lands elsewhere).
  - `export function probeParts(doc: Document, parts: readonly string[]): PartProbe[]` — `getBoundingClientRect`, `checkVisibility({ opacityProperty: true, visibilityProperty: true })`, `elementFromPoint` at the centre (`hitsItself`: the hit is the part or inside it).
  - `startStyle(...).set` runs the check two animation frames after applying an add-on style (and on the kept style at start); failures → back to `windows11`, setting written through the normal save (`settingsSave`/equivalent used by Settings), notice `addons.style_broken` ("The style {name} hid part of the app: back to Windows 11." / « Le style {name} cachait une partie de l'app : retour à Windows 11. »).
  - `InstallFileDialog.svelte`: `style.suspend()` on open, `style.resume()` on close (the style controller reaches it through the same prop / context `theme` uses).

- [ ] **Step 1: Write the failing tests**: `healthFailures lists a hidden nav` (`visible:false`), `healthFailures lists an off-screen settings entry` (`inView:false`), `healthFailures lists a covered window-controls` (`hitsItself:false`), `healthFailures passes a sound frame`, in `style.test.ts`: `a failing style is undone at start` (injected probe returning a failure → setting back to `windows11`, notice raised once), `suspendStyle disables the sheet and resume restores it` (if not already covered in Task 5).
- [ ] **Step 2: Run** `npm --prefix app test -- style` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `npm --prefix app test`, `run check` — Expected: PASS. In the browser pane (front, mock): inject a style `@layer style{[data-part="nav"]{display:none}}` through the mock's `addonStyleCss` and confirm the fall back and the notice.
- [ ] **Step 5: Commit** `front: style health check, style off under the hand-install warning`.

### Task 12: Settings › Appearance: style grid and the 15 s trial

**Files:**
- Create: `app/src/settings/StyleGrid.svelte`, `app/src/settings/StyleTrial.svelte`, `app/src/lib/styleTrial.ts`, `app/src/lib/styleTrial.test.ts`
- Modify: `app/src/settings/Appearance.svelte`, `app/src/lib/settingsForm.ts` (the `style` field), `app/src/styles/base.css` (`style-trial` part), `app/src/styles/windows11/settings.css`, locales

**Interfaces:**
- Consumes: `addonsStyles`, `startStyle`, `onAddonsChanged`.
- Produces:
  - `export const TRIAL_SECONDS = 15`
  - `export function startTrial(opts: { previous: StyleSetting; next: StyleSetting; apply: (s: StyleSetting) => void; onEnd: (kept: boolean) => void; now?: () => number }): { secondsLeft(): number; keep(): void; goBack(): void; dispose(): void }` — applies `next` at once, goes back to `previous` after 15 s without an answer.
  - Grid: Windows 11 tile first (its `MiniApp`, as today), then each installed style with its `preview` image; a wrong-contract style shows "Needs an update" (`settings.appearance.style_needs_update`) and cannot be picked; four per row like the theme grid.
  - Trial banner (`data-part="style-trial"`, styled in `base` with `!important`, fixed at the bottom of the window, above everything): "Keep this style? Going back in {n} s" + **Keep** / **Go back** (`settings.appearance.style_trial`, `…style_keep`, `…style_go_back`; French « Garder ce style ? Retour dans {n} s », « Garder », « Revenir »). Keep sets `form.style` (saved with the page like the theme); leaving Settings unsaved restores the saved style (Task 5's restore).
  - After Keep, a style with `has_theme` shows a button "Apply the matching theme" (`settings.appearance.style_theme` / « Appliquer le thème assorti ») that sets `form.theme` to `addon:<id>:light|dark` (the mode of the current theme if the style's theme has it, else its only mode).
  - The banner part is added to `ESSENTIAL_PARTS` while a trial runs.

- [ ] **Step 1: Write the failing tests** (`styleTrial.test.ts`, fake timers): `applies next at once`, `goes back after 15 s`, `keep stops the countdown`, `go back restores previous`, `dispose clears the timer`.
- [ ] **Step 2: Run** `npm --prefix app test -- styleTrial` — Expected: FAIL.
- [ ] **Step 3: Implement** the module and the components.
- [ ] **Step 4: Run** `npm --prefix app test`, `run check`; in the browser pane: pick the mock style, see the banner count down and go back; pick again and Keep; open the hand-install dialog and see the style off.
- [ ] **Step 5: Commit** `front: style grid and 15 s trial in Appearance`.

### Tasks 13–15: The three styles

Each style is an add-on folder `addons/styles/<id>/` with `addon.json` (`type: "style"`, `contract: 1`, `min_app` the app's version of this branch, `author: "Raidtech"`, English and French name and description), `style.css`, its files, `preview.png` (≤ 512×320, a screenshot of the library in the style, with its matching theme if any, taken in the browser pane on the mock front). Same steps for each:

- [ ] **Step 1:** Read the source mock-up in the canvas (`https://claude.ai/artifact/W4coT2nLCQZBWbLd43pzs7`, file named below) with the artifact tools. Note its shapes, fonts, reliefs and placements.
- [ ] **Step 2:** Write `style.css` against the parts and shape tokens only (no hashed class, no colour literal but neutral black/white); write the matching theme in `addon.json` if any. Run `cargo run -p clipper-cli -- addon check addons/styles/<id>` — Expected: `OK <id> 1.0.0`.
- [ ] **Step 3:** Install it in the mock front (or the real app via `addon pack` + Install from a file) and walk every screen of the Task 6 list, light and dark where the theme allows: nothing cut, nothing hidden, the health check passes, the trial banner and the hand-install warning stay plain. Fix and re-check.
- [ ] **Step 4:** `preview.png`; `cargo run -p clipper-cli -- addon publish addons --out addons/catalogue-dev --key crates/clipper-addons/tests/fixtures/dev.key` — Expected: the style is in the catalogue; the Store's Styles tab shows it.
- [ ] **Step 5:** Commit `addons: style <name>`.

**Task 13 — Rétro 95** (`style-retro95`, from `project/S10-Retro95.dc.html`): bevels from neutral black/white over `--card`, square corners (`--radius-*: 0`), a classic title bar on `--title-bar` / `--on-title-bar`, desktop around the window on `--desktop`, a pixel-like system font available on Windows (`"MS Sans Serif", "Microsoft Sans Serif", Tahoma`) — no font file. Matching theme « Rétro 95 », light only: teal `--desktop`, grey surfaces, navy `--title-bar`, white `--on-title-bar`. Also finish `addons/STYLES.md` with a short "Making a style" walkthrough using this one.
**Task 14 — Croquis** (`style-croquis`, from `project/S20-Croquis.dc.html`): irregular radii (`255px 15px 225px 15px / 15px 225px 15px 255px` family), 2 px ink borders on `--tx`, slight tilts on banners only (never on clickable targets), dot paper as a `radial-gradient` on `--line-strong`; fonts Patrick Hand (text) and Caveat Brush (titles) as `.woff2` with `OFL.txt` — download only after the user's yes (Global Constraints). Matching theme « Croquis », light (white paper, black ink) and dark (black paper, white ink).
**Task 15 — Aluminium** (`style-aluminium`, from `project/V04-macOS.dc.html`): window buttons as three 12 px dots on the left of the title bar (grid / `order` on `title-bar`, `window-controls`; minimise, maximise, close keep their hit areas ≥ 24 px and their labels), unified toolbar with the search centred, source-list sidebar (`nav-column` on `--sub`, items 28 px, 6 px radius), cards with 10 px radius and soft shadow from neutral black, font Inter (`.woff2` + `OFL.txt`, download after the user's yes). No matching theme. Names never say « macOS », « Mac », « Apple », « Cupertino ».

### Task 16: Test sheet, follow-up, full checks

**Files:**
- Create: `docs/benchmarks/2026-12-plan-15.md` (the user's checks in the real app, in French like the previous sheets), `docs/superpowers/plans/2026-12-17-plan-15-suivi.md`

- [ ] **Step 1:** Write the test sheet: install each style from the dev catalogue; trial and Keep / Go back / wait 15 s; matching theme; tray "Back to the Windows 11 style"; restart with a style (first frame); remove a style in use; hand-install warning with a style on; Windows 11 unchanged on every screen in the four themes; editor and image editor usable in each style; toasts in each style.
- [ ] **Step 2:** Run `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm --prefix app test`, `npm --prefix app run check` — Expected: all green; record the counts in the suivi.
- [ ] **Step 3:** Write the suivi (state, what was done, decisions taken during execution with their cost if wrong, what is left: the 21 other skins).
- [ ] **Step 4:** Commit `docs: plan 15 test sheet and follow-up`.
