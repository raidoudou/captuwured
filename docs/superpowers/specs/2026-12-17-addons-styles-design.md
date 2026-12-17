# Add-ons, part 2: styles (skins)

Decided with the user on 2026-12-17. Basis for the next plan. Follows
`2026-12-17-addons-foundation-design.md` (part 1, merged).

## Intent

The Windows 11 look must not be forced on everyone. A **style** is a skin,
as in a game: it may change the whole interface, its look and where things
sit, and the app keeps working whatever the style does. Styles are store
add-ons like themes, free, installed and removed by the user. Windows 11
stays the built-in default style and never leaves the app.

### Goals

- A style may change **everything visual**: shapes, radii, borders, reliefs
  (bevels), shadows, fonts, sizes, spacing, backgrounds, icons drawn in CSS,
  animations, **and the placement of blocks** (navigation at the top, status
  bar at the bottom, cards shown as a list, window buttons on the left…).
  The user chose "move everything" over "redraw in place".
- A style carries **no colours of its own**: every colour comes from the
  theme. It may derive shades from the theme's tokens (`color-mix`, relative
  colours) for bevels and the like. So any theme works on any style.
- A style may ship a **matching theme** in the same package (e.g. « Rétro 95 »
  with its teal desktop and grey windows). Choosing the style offers
  "Apply the matching theme"; the user may still pick any other theme.
- **Never broken**: a style that hides the essentials is undone by the app,
  a style can always be left from outside the web page, and a new screen of
  the app never appears bare in an old style.
- This project delivers the **mechanism and three styles**, chosen to prove
  it: **Rétro 95** (reliefs), **Croquis** (own fonts, irregular shapes) and a
  **macOS-like** style (moves blocks: window buttons on the left, unified
  toolbar, source-list sidebar). The other 21 kept skins come later as plain
  add-ons, without touching the app.

### Non-goals

- The 21 other skins (`V02`–`V24` minus macOS, the S series) in this
  project.
- Styles containing code of any kind (scripts, Svelte components, WASM).
- Styles changing behaviour, texts, or what a screen contains: only how it
  looks and where things sit.
- Native windows and menus (tray menu, file pickers, Windows dialogs): out
  of reach of a style.

### Anti-goals (a failure even if it works)

- A style that can run script, reach the network, or read a file outside
  its own package.
- A style that leaves the user stuck in an unusable app.
- The Windows 11 style losing fidelity in the extraction (rules of the
  project: no white control outlines, no native `<select>` pop-ups,
  everything as the Windows 11 Settings app). The default look must be
  pixel-identical before and after the extraction.
- Anything built in moving out to an add-on.

## Constraints

- No hard-coded colours outside `theme.css` (project rule) — this now also
  covers style files: a style's CSS may use colours only through theme
  tokens (`var(--acc)`…), plus `transparent`, `currentColor` and colour
  functions applied to tokens.
- Never run prettier on `app/src`; edit by hand, keep CRLF.
- New dependencies need the user's approval (see the list below).
- The CSP of the app (`default-src 'self'`, `style-src 'self'
  'unsafe-inline'`) stays as strict as it is; it only gains the local origin
  that serves style files (fonts, images).
- Every new text goes through the i18n catalogues (English, French).

## Approaches considered

1. **The style applies on top of Windows 11 (chosen).** Windows 11 becomes
   a base stylesheet taken out of the components; components are marked
   with stable part names; shapes become variables. A style only writes what
   it changes, and anything it does not know (a screen added later) keeps
   the Windows 11 look instead of showing bare. Cost: a style sometimes has
   to undo a Windows 11 rule; shape variables make that rare.
2. Each style replaces everything: purest, but thousands of lines per style,
   and every new screen of the app is bare in every style until each is
   updated. Rejected: breaks "never broken".
3. Keep the CSS inside the components and override it from outside: less
   refactoring up front, but styles fight hidden scoped rules and moving
   blocks becomes fragile hacks. Rejected: works against "move
   everything".
4. Styles carrying their own Svelte components: that is code. Rejected.

## Decided

### 1. Taking the Windows 11 skin out of the components

Today about 6 500 lines of CSS sit in the `<style>` blocks of 66 Svelte
components (152 hard-coded radii, no shape variable); only colours are
tokens. This is the bulk of the project.

- Three **cascade layers**, declared once, in this order:
  `@layer base, windows11, style;`
  - `base`: the functional minimum that no style may break, written with
    `!important` where it must hold (important declarations of an earlier
    layer beat those of later layers): scroll areas, `visually-hidden`, the
    geometry computed by script (timeline positions, crop frame, video
    stage, drag handles), the safety pieces (section "Never broken").
  - `windows11`: the whole current look and layout, moved out of the
    components into global files (`app/src/styles/windows11/…`, split by
    area). Values identical to today's.
  - `style`: the chosen style add-on, injected as text in this layer. Empty
    with the built-in style.
- **Shape tokens** next to the colour tokens (in their own block, not per
  theme): radii (control, card, dialog, window), font families (text,
  display, mono), base font size and line height, control height, border
  widths, focus ring, shadow shapes, spacing steps, motion durations. Windows
  11 sets them; components and the `windows11` layer use them; a style
  overrides them in its layer. These are the cheap way to restyle; the
  parts below are the full way.
- **Parts**: every element a style may target carries a stable name,
  `data-part="<name>"` (e.g. `title-bar`, `window-controls`, `nav`,
  `nav-item`, `page-header`, `status-banner`, `filter-bar`, `media-grid`,
  `media-card`, `button`, `field`, `toggle`, `select`, `dialog`, `toast`…),
  with states as attributes (`aria-current`, `aria-pressed`, `data-state`).
  Layout containers are parts too (`app-frame`, `nav-column`, `page`), so a
  style can rearrange them (grid areas, `order`, flex direction).
- The list of parts is the **style contract**, written in one document
  (`addons/STYLES.md`, the developer doc) and checked by a test: every
  `data-part` in the components is listed, every listed part exists. The
  contract has a version number; renaming or removing a part raises its
  major version. Adding parts does not.
- Svelte scoped `<style>` blocks keep only what is not look (or are
  removed). Hashed scoped classes are never part of the contract.

### 2. The style add-on

- Type `style` in `addon.json` (today reserved and refused). The spec block:
  `"style": { "contract": <major>, "css": "style.css", "files": [...],
  "theme": { optional, same as a theme add-on's "modes" } }`.
- **Files allowed**: one `style.css` (at most 512 KiB), fonts `.woff2`,
  images `.png` / `.webp`, licence files `.txt` (fonts under OFL need
  theirs), and `preview.png`. No SVG (it can hold script), no other type.
  The archive limits of the foundation stay (5 MiB, 64 files).
- **The CSS check** (Rust, shared by the app, `clipper-cli addon check` and
  the publish script, like the theme validator): the stylesheet is parsed
  (not matched with patterns) and refused if it holds:
  - `@import`, `@namespace`, `@layer` (the app chooses the layer),
    `@charset` anything but UTF-8;
  - `url(…)` / `src` / `image-set` naming anything but a file listed in the
    package (no scheme, no `//`, no `..`, no folders); the app rewrites
    those to the local origin that serves the add-on's files;
  - colour literals (`#…`, `rgb()`/`hsl()`/… with literal numbers, named
    colours) — colours come from theme tokens only; `transparent`,
    `currentColor`, `inherit` and colour functions over `var(--…)` are fine;
  - `behavior`, `-moz-binding`, `expression(…)` and any other legacy
    script hook;
  - selectors reaching outside the app's document (none exist in CSS today,
    but the allow-list is on properties and at-rules, so a new one is
    refused until reviewed).
  - Allowed at-rules: `@font-face` (sources from the package only),
    `@keyframes`, `@media`, `@supports`, `@container`.
- **Contract version**: a style declares the contract major it was made
  for. The app supports its current major; a style of another major is
  shown "Needs an update" and not applied.
- **Where it lives**: like other add-ons, `%APPDATA%\Captuwured\addons\<id>\`.
  Its fonts and images are served to the page by a local origin of the app
  (in the manner of `thumb.localhost` / `edit.localhost`, e.g.
  `http://style.localhost/<id>/<file>`), allowed in the CSP for fonts and
  images only, serving only the files of installed style add-ons.

### 3. The setting and applying a style

- `[ui] style` in `config.toml`: `windows11` (default) or `addon:<id>`.
- A style applies to **every window of the app**: the main window (library,
  editors, settings, add-ons) and the toast window.
- **From the first frame**: `theme-boot.js` keeps the chosen style's CSS
  (already rewritten) in `localStorage` next to the theme it keeps today and
  injects it before the first paint. The fonts load from the local origin
  (a short font swap at start is accepted).
- The matching theme of a style is installed with it and appears in the
  theme grid as a theme family of the same id (`addon:<id>:light|dark`).
  Removing the style removes it; if it was the current theme, the theme
  fallback of the foundation applies.

### 4. Never broken

- **Way out from outside the page**: the tray menu (native, untouched by
  any style) gains "Back to the Windows 11 style". It sets `[ui] style =
  windows11` and applies it at once.
- **Try before keeping**: choosing a style in Settings › Appearance applies
  it to the whole app at once, with a banner "Keep this style? Going back
  in 15 s" and Keep / Go back. Without an answer it goes back. The banner is
  a `base` part a style cannot hide or move.
- **Health check**: after a style is applied (tried, at start, after an
  update of it), the app checks that the essentials are visible and
  reachable: the navigation, the Settings entry, the window buttons, the
  banner while trying. Visible means a size, inside the window, not
  transparent, and the element itself is what a click at its centre hits.
  A failure: back to Windows 11 and a message once, naming the style.
- **Warnings stay plain**: while the hand-install warning (« Not
  verified ») is open, the style layer is switched off, so no style can hide
  or disguise it.
- **Removed, broken, or wrong contract**: back to Windows 11 with a message
  once, as the theme fallback does.

### 5. Store and Settings › Appearance

- The Store's **Styles** tab (already there, empty) shows style add-ons with
  their `preview.png` (drawn with their matching theme, if any).
- Settings › Appearance: the **style grid** shows Windows 11 and every
  installed style, each tile with its preview image. Clicking a tile tries
  it (section 4). A style with a matching theme shows "Apply the matching
  theme" once kept.
- Updates, removal, "Not verified" for hand installs: exactly as for other
  add-ons (foundation).

### 6. The three first styles

In `addons/styles/<id>/`, made from the design canvas « Clipper — 24
styles » (https://claude.ai/artifact/W4coT2nLCQZBWbLd43pzs7, files
`project/S10-Retro95.dc.html`, `project/S20-Croquis.dc.html`,
`project/V04-macOS.dc.html`, readable with the artifact tools), on the real
layout of the app. Like the theme add-ons, they are packed and listed in the
local development catalogue (`clipper-cli addon publish`), which is how the
Styles tab is tested; going online waits for the user's publishing, as for
everything else.

- **Rétro 95** (`style-retro95`): bevelled controls and windows, square
  corners, a pixel-like system font, the classic title bar; matching theme
  « Rétro 95 » (teal desktop, grey surfaces, navy title bar), light only.
- **Croquis** (`style-croquis`): hand-drawn shapes (irregular radii, 2 px
  ink borders, slight tilts), dot-paper background in CSS, fonts Patrick
  Hand and Caveat Brush (OFL, bundled with their licence); matching theme
  « Croquis » (white paper, black ink), light and dark.
- **Aluminium** (`style-aluminium`), the macOS-like style: window buttons as three dots on the left of the
  title bar, unified toolbar with the search centred, source-list sidebar,
  soft 10 px cards, Inter (OFL, bundled) as the font. No matching theme
  (works with the user's). Named by the user to evoke the Mac without
  using a name that is not ours (no « macOS », « Cupertino », « Pomme » or
  Apple version names).

Each must pass the CSS check, the health check, and look right on every
screen (library, games, editor, image editor, settings, add-ons, toasts).

## Dependencies

- `cssparser` (Servo's tokenizer/parser, used by Firefox), in
  `clipper-addons`, for the CSS check: **approved by the user on
  2026-12-17**. The allow-list on top of it is ours.

## Calls I made (the user may overrule)

- Cascade layers with an `important` base for what no style may break:
  CSS's own mechanism, no script needed to protect anything.
- Colour literals refused in style CSS, rather than allowed: it is what
  keeps "any theme on any style" true, and matches the project rule.
- No SVG in style packages (script risk); PNG / WebP / WOFF2 only.
- 15 s to keep a tried style, like Windows' display settings.
- The developer doc for styles in `addons/STYLES.md` (the contract),
  linked from `addons/README.md`.
- **Unlayered CSS beats every layer**: after the extraction, no look may
  stay in Svelte scoped blocks or unlayered rules. The colour token blocks
  of `theme.css` may stay unlayered (a style never sets colours); the shape
  tokens and the base rules of `theme.css` (`.btn`, `.tg`, `.fld`, body
  font, scroll bars, focus) move into the `windows11` layer so a style can
  override them.
- **Neutral black and white allowed**: besides theme tokens, a style may
  use pure black and white with any alpha (`rgb(0 0 0 / a)`,
  `rgb(255 255 255 / a)`, `black`, `white`) for bevel highlights and
  shadows; every other colour literal is refused. Highlights and shadows
  that are not hues keep "any theme on any style" true.
- **Three optional theme tokens for window chrome**: `--title-bar`,
  `--on-title-bar` and `--desktop`, accepted by the theme validator for
  every theme (not private to a style), falling back to `--mica`, `--tx`
  and `--mica` when a theme does not set them. Rétro 95's navy title bar
  and teal desktop use them; any style may.
- **Pixel identity** of the extraction is proven in the four built-in
  themes (Système and Captuwured, light and dark).
- Croquis and Rétro 95 take the app's real layout (as a style must), not
  the reorganised layout of their S-series mock-ups; moving blocks is
  shown by the macOS-like style.

## Left to the builder

- The exact list of parts and shape tokens (driven by the extraction), the
  split of `app/src/styles/windows11/`, and how to prove pixel identity
  (screenshot comparison of every screen before/after in both built-in
  themes is the expected way).
- The order of the extraction (screen by screen is natural), and whether
  scoped blocks are emptied or deleted.
- Command names, the local origin's name, the Rust module layout.
- How the health check measures "reachable" precisely, and when it runs
  again (window resize?).
