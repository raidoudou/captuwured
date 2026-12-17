# Styles: the contract

A **style** changes how Captuwured looks, not what it shows: shapes,
borders, reliefs, shadows, fonts, sizes, spacing, backgrounds, animations,
and where the blocks sit (navigation on top, window buttons on the left…).
It carries **no colours of its own**: every colour comes from the theme in
use, so any theme works with any style. A style may ship a **matching
theme** in the same add-on; choosing the style offers it.

This file is the contract between Captuwured and the styles: the layers,
the shape tokens, and the **parts**, the names a style may target. Its
version is `STYLE_CONTRACT` (today **1**): renaming or removing a part
raises it, and a style made for another version is not offered (the app
falls back to Windows 11). Adding parts does not raise it.

## The add-on

```json
{
  "id": "style-retro95",
  "type": "style",
  "…": "…",
  "style": {
    "contract": 1,
    "css": "style.css",
    "files": ["w95.woff2", "LICENSE-font.txt"],
    "theme": { "modes": { "light": { "--mica": "#C0C0C0", "…": "…" } } }
  }
}
```

- `css`: the style sheet, at most 512 KiB, UTF-8.
- `files`: what the CSS uses, `.woff2`, `.png`, `.webp`, or `.txt` (a
  licence). Never SVG, never scripts.
- `theme`: optional, the matching theme, with the rules of a theme add-on
  (see `README.md`). It is listed with the themes under the style's id.

## What the CSS may hold

Captuwured reads the sheet with a CSS parser before installing it and
refuses it whole if anything is outside these rules:

- Rules, and the at-rules `@font-face`, `@keyframes`, `@media`,
  `@supports`, `@container`. No `@import`, no `@layer` of its own, no
  `@namespace`.
- Properties in plain form (lower case, `-`), custom properties
  (`--name`), `-webkit-` as the only prefix. Never `behavior`,
  `-moz-binding` or `expression()`.
- **Colours only from the theme**: `var(--token)`, and what is derived
  from it (`color-mix()`, relative colours). The literal colours allowed
  are `black` and `white`, `rgb()` / `rgba()` of pure black or white with
  an alpha (`rgba(0, 0, 0, .3)`), `transparent` and `currentColor`. Any
  other colour is refused, `#` colours included.
- `url()` (and `image-set()`) only to a file the add-on lists in `files`,
  by its plain name: `url("w95.woff2")`. Nothing from the network.

Captuwured rewrites the URLs to its own (`http://thumb.localhost/style/…`)
and puts the whole sheet in `@layer style`.

## The layers

Every page declares, first: `@layer base, windows11, style;`

| Layer | Holds | A style |
|-------|-------|---------|
| `base` | What makes the app work: scroll areas, hidden labels, the geometry set by script (timeline, crop frame, video stage), the safety pieces. Written `!important` where it must hold. | cannot override it |
| `windows11` | The look of Windows 11, built in: every component's CSS. | beats it, whatever the specificity |
| `style` | The style add-on in use. Empty with Windows 11. | is this |

A selector of the style beats the Windows 11 rule it targets even when it
is less specific: target parts, never the hashed classes of the components
(`svelte-1abc`), which change with every build.

## Shape tokens

Set on `:root` by Windows 11 (`@layer windows11`); a style sets its own on
`:root` in its sheet. The cheap way to restyle; the parts are the full way.

| Token | Windows 11 | What |
|-------|-----------|------|
| `--radius-ctl` | `4px` | buttons, fields, menus' items |
| `--radius-card` | `8px` | cards, panels, menus |
| `--radius-dialog` | `8px` | dialogs |
| `--radius-window` | `8px` | the window |
| `--radius-key` | `3px` | key caps |
| `--radius-pill` | `999px` | badges, toggles |
| `--font-text` | `"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif` | text |
| `--font-display` | `"Segoe UI Variable Display", "Segoe UI", sans-serif` | titles |
| `--font-size` | `14px` | body text |
| `--line-height` | `20px` | body text |
| `--ctl-height` | `32px` | buttons and fields |
| `--border-width` | `1px` | control borders |
| `--focus-width` | `2px` | focus ring |
| `--dur-fast` | `.12s` | small transitions |

## Parts

An element a style may target carries `data-part="<name>"`; its state is
an attribute (`aria-current`, `aria-pressed`, `aria-selected`,
`aria-expanded`, `data-state`). Layout containers are parts too, so a style
can rearrange them (grid areas, `order`, flex direction).

| Part | Where | States |
|------|-------|--------|
