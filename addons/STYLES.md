# Styles: the contract

> **Paused at the first release.** No style is in the store and Settings ›
> Appearance hides the style grid; the contract below still holds and the
> app still reads a style installed by hand. The styles made so far are
> under the git tag `archive/themes-styles-2026-12-20`.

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
| `--dur` | `.2s` | what opens: dialogs, menus, notices |
| `--dur-slow` | `.32s` | pages and lists |
| `--ease-out` | `cubic-bezier(.22, 1, .36, 1)` | everything that moves |
| `--ease-pop` | `cubic-bezier(.3, 1.6, .5, 1)` | small things that spring back (star, badges) |

The motion of the app is in one sheet, `app/src/styles/windows11/motion.css`,
by part: a style stops or replaces one with `animation` or `transition` on
that part. Keep yours in `@media (prefers-reduced-motion: no-preference)`.

## Shared controls

The controls every page uses carry a class of their own, stable like the
parts (no hash) and part of the contract:

| Class | What | Variants |
|-------|------|----------|
| `.btn` | a button | `.pri` (the main action, on `--acc`), `.danger`, `.ghost` (flat, icon buttons) |
| `.fld` | a text field | `[aria-invalid="true"]`, `:disabled`, `[readonly]` |
| `.tg` | a toggle (a checkbox) | `:checked`, `:disabled` |
| `.kc` | a key cap (shortcuts) | — |

A button may also carry a part (`settings-save`…), to target that one alone.

## Parts

An element a style may target carries `data-part="<name>"`; its state is
an attribute (`aria-current`, `aria-pressed`, `aria-selected`,
`aria-expanded`, `data-state`). Layout containers are parts too, so a style
can rearrange them (grid areas, `order`, flex direction).

Options that hold a radio (`segmented-option`, `format-option`, `crop-ratio`,
`audio-mode-option`, `quality-option`) show their state through
`:has(input:checked)`. A dialog's backdrop is `[data-part="dialog"]::backdrop`. Each
page has its own header part (`library-header`, `settings-header`,
`addons-header`, `games-header`, `editor-header`).

| Part | Where | States |
|------|-------|--------|
| `addon-list` | addons/Installed (`ul`) | — |
| `addon-preview` | addons/AddonPreview (`div`) | — |
| `addon-row` | addons/Installed (`li`) | — |
| `addon-row-actions` | addons/Installed (`div`) | — |
| `addon-row-meta` | addons/Installed (`span`) | — |
| `addon-row-name` | addons/Installed (`span`) | — |
| `addon-row-tag` | addons/Installed (`span`) | — |
| `addon-row-text` | addons/Installed (`div`) | — |
| `addons-empty` | addons/Installed (`div`) | — |
| `addons-error` | addons/Installed, addons/Store (`p`) | — |
| `addons-header` | addons/Installed, addons/Store (`div`) | — |
| `addons-scroll` | addons/Installed, addons/Store (`div`) | — |
| `addons-state` | addons/Store (`div`, `p`) | — |
| `addons-title` | addons/Installed, addons/Store (`h1`) | — |
| `app-frame` | lib/AppFrame (`div`) | — |
| `audio-mode-option` | editor/Lanes (`label`) | `:has(input:checked)` |
| `audio-mode-picker` | editor/Lanes (`div`) | — |
| `blur-crop` | image-editor/BlurZones (`div`) | — |
| `blur-surface` | image-editor/BlurZones (`div`) | — |
| `blur-toggle` | image-editor/ImageToolbar (`button`) | — |
| `blur-zone` | image-editor/BlurZones (`div`) | — |
| `blur-zone-delete` | image-editor/BlurZones (`button`) | — |
| `blur-zone-draft` | image-editor/BlurZones (`div`) | — |
| `blur-zones` | image-editor/BlurZones (`div`) | — |
| `cleaning-bar` | settings/CleaningAssistant (`div`) | — |
| `cleaning-check` | settings/CleaningAssistant (`input`) | — |
| `cleaning-check-all` | settings/CleaningAssistant (`button`) | — |
| `cleaning-item` | settings/CleaningAssistant (`li`) | — |
| `cleaning-kept` | settings/CleaningAssistant (`span`) | — |
| `cleaning-list` | settings/CleaningAssistant (`ul`) | — |
| `cleaning-name` | settings/CleaningAssistant (`span`) | — |
| `cleaning-open` | settings/CleaningAssistant (`button`) | — |
| `cleaning-remove` | settings/CleaningAssistant (`button`) | — |
| `cleaning-size` | settings/CleaningAssistant (`span`) | — |
| `cleaning-state` | settings/CleaningAssistant (`div`) | — |
| `cleaning-state-text` | settings/CleaningAssistant (`p`) | — |
| `cleaning-state-title` | settings/CleaningAssistant (`h3`) | — |
| `cleaning-status` | settings/CleaningAssistant (`div`) | — |
| `cleaning-status-line` | settings/CleaningAssistant (`p`) | — |
| `cleaning-text` | settings/CleaningAssistant (`label`) | — |
| `cleaning-why` | settings/CleaningAssistant (`span`) | — |
| `config-error` | settings/ConfigError (`section`) | `aria-busy` |
| `config-error-actions` | settings/ConfigError (`div`) | — |
| `config-error-detail` | settings/ConfigError (`pre`) | — |
| `config-error-file` | settings/ConfigError (`span`) | — |
| `config-error-title` | settings/ConfigError (`h2`) | — |
| `context-menu` | library/ContextMenu (`div`) | — |
| `context-menu-check` | library/ContextMenu (`span`) | — |
| `context-menu-hint` | library/ContextMenu (`span`) | — |
| `context-menu-item` | library/ContextMenu (`button`) | `aria-expanded`, `disabled` |
| `context-menu-separator` | library/ContextMenu (`hr`) | — |
| `context-submenu` | library/ContextMenu (`div`) | — |
| `crop-frame` | editor/FrameOverlay (`div`) | — |
| `crop-grip` | editor/FrameOverlay (`button`, `div`) | — |
| `crop-move` | editor/FrameOverlay (`button`) | — |
| `crop-ratio` | editor/Toolbar, image-editor/ImageToolbar (`label`) | `:has(input:checked)` |
| `crop-ratios` | editor/Toolbar, image-editor/ImageToolbar (`div`) | — |
| `crop-size` | editor/FrameOverlay (`span`) | — |
| `crop-third` | editor/FrameOverlay (`span`) | — |
| `default-profile` | settings/Profiles (`div`) | — |
| `default-profile-badge` | settings/Profiles (`span`) | — |
| `dialog` | addons/InstallFileDialog, addons/RemoveDialog, games/GameProfile, library/AssignGameDialog, library/ConfirmDelete, library/ConfirmPublic, library/RenameDialog, library/YoutubeDialog, main/LeaveSettings, sessions/ShareDialog, settings/CleaningAssistant, settings/ErasePlayTime, settings/RunningPrograms, settings/Sharing, settings/YoutubeAccount (`dialog`) | — |
| `dialog-actions` | addons/InstallFileDialog, addons/RemoveDialog, games/GameProfile, library/AssignGameDialog, library/ConfirmDelete, library/ConfirmPublic, library/RenameDialog, library/YoutubeDialog, main/LeaveSettings, sessions/ShareDialog, settings/CleaningAssistant, settings/ErasePlayTime, settings/RunningPrograms, settings/Sharing, settings/YoutubeAccount (`div`) | — |
| `dialog-error` | library/AssignGameDialog, library/RenameDialog, library/YoutubeDialog (`p`) | — |
| `dialog-field` | library/AssignGameDialog, library/RenameDialog (`div`) | — |
| `dialog-form` | library/AssignGameDialog, library/RenameDialog, library/YoutubeDialog (`form`) | — |
| `dialog-hint` | library/AssignGameDialog, library/RenameDialog, library/YoutubeDialog (`p`) | — |
| `dialog-input` | library/AssignGameDialog, library/RenameDialog, library/YoutubeDialog (`input`) | `aria-invalid` |
| `dialog-input-suffix` | library/RenameDialog (`span`) | — |
| `dialog-text` | addons/InstallFileDialog, addons/RemoveDialog, games/GameProfile, library/AssignGameDialog, library/ConfirmDelete, library/ConfirmPublic, library/YoutubeDialog, main/LeaveSettings, settings/CleaningAssistant, settings/ErasePlayTime, settings/RunningPrograms, settings/Sharing, settings/YoutubeAccount (`div`, `p`) | — |
| `dialog-title` | addons/InstallFileDialog, addons/RemoveDialog, games/GameProfile, library/AssignGameDialog, library/ConfirmDelete, library/ConfirmPublic, library/RenameDialog, library/YoutubeDialog, main/LeaveSettings, sessions/ShareDialog, settings/CleaningAssistant, settings/ErasePlayTime, settings/RunningPrograms, settings/Sharing, settings/YoutubeAccount (`h2`) | — |
| `editor` | editor/App (`div`) | — |
| `editor-body` | editor/App (`div`) | — |
| `editor-empty` | editor/App (`div`) | — |
| `editor-file` | editor/App (`span`) | — |
| `editor-header` | editor/App (`header`) | — |
| `editor-notices` | editor/App, image-editor/ImageEditor (`div`) | — |
| `editor-picture` | editor/App (`div`) | — |
| `editor-title` | editor/App (`h1`) | — |
| `editor-toolbar` | editor/Toolbar (`div`) | — |
| `editor-view` | editor/App, image-editor/ImageEditor (`div`) | — |
| `end-here` | editor/App (`button`) | — |
| `exclusions` | settings/Detection (`div`) | — |
| `exclusions-add` | settings/Detection (`form`) | — |
| `exclusions-empty` | settings/Detection (`p`) | — |
| `exclusions-header` | settings/Detection (`div`) | — |
| `exclusions-item` | settings/Detection (`li`) | — |
| `exclusions-list` | settings/Detection (`ul`) | — |
| `exclusions-more` | settings/Detection (`div`) | — |
| `export-button` | editor/Toolbar (`button`) | `aria-expanded` |
| `export-fields` | editor/ExportPanel (`dl`) | — |
| `export-panel` | editor/ExportPanel (`dialog`) | — |
| `export-panel-close` | editor/ExportPanel (`button`) | — |
| `export-panel-header` | editor/ExportPanel (`header`) | — |
| `export-panel-title` | editor/ExportPanel (`h2`) | — |
| `export-popover` | editor/App (`div`) | — |
| `export-problem` | editor/ExportStatus (`p`) | — |
| `export-progress` | editor/ExportStatus (`progress`) | — |
| `export-share-progress` | editor/ExportStatus (`progress`) | — |
| `export-share-status` | editor/ExportStatus (`div`) | — |
| `export-max-size` | editor/ExportPanel (`p`) | — |
| `export-start` | editor/ExportPanel (`button`) | `disabled` |
| `export-status` | editor/ExportStatus (`div`) | — |
| `export-warnings` | editor/ExportPanel (`ul`) | — |
| `fade-label` | editor/FadeSelect (`span`) | — |
| `filter-bar` | library/Filters (`div`) | — |
| `filter-bar-end` | library/Filters (`span`) | — |
| `filter-bar-selection` | library/Filters (`span`) | — |
| `frame-hold` | editor/Toolbar (`button`) | — |
| `frame-key` | editor/Toolbar (`button`) | — |
| `game-error` | games/GamePage (`p`) | — |
| `game-excluded` | games/GamePage (`span`) | — |
| `game-exclusion` | games/GamePage (`button`) | `:disabled` |
| `filter-date-input` | library/Filters (`input`) | — |
| `filter-date-separator` | library/Filters (`span`) | — |
| `filter-favourites` | library/Filters (`button`) | `aria-pressed` |
| `filter-label` | library/Filters (`span`) | — |
| `format-option` | editor/Toolbar (`label`) | `:has(input:checked)` |
| `format-picker` | editor/Toolbar (`div`) | — |
| `frame-blur` | editor/FrameOverlay (`canvas`) | — |
| `frame-body` | lib/AppFrame (`div`) | — |
| `frame-overlay` | editor/FrameOverlay (`div`) | — |
| `game-back` | games/GamePage (`button`) | — |
| `game-exe` | games/GamePage (`span`) | — |
| `game-heading` | games/GamePage (`div`) | — |
| `game-icon` | games/GameIcon (`img`, `span`) | — |
| `game-identity` | games/GamePage (`div`) | — |
| `game-meta` | games/GamePage (`p`) | — |
| `game-page` | games/GamePage, main/Shell (`div`) | — |
| `game-profile` | games/GameProfile (`div`) | — |
| `game-profile-body` | games/GameProfile (`div`) | — |
| `game-profile-create` | games/GameProfile (`button`) | `aria-busy`, `disabled` |
| `game-profile-create-error` | games/GameProfile (`p`) | — |
| `game-profile-empty` | games/GameProfile (`div`) | — |
| `game-profile-empty-text` | games/GameProfile (`p`) | — |
| `game-profile-empty-title` | games/GameProfile (`h2`) | — |
| `game-profile-error` | games/GameProfile (`div`) | — |
| `game-profile-lead` | games/GameProfile (`p`) | — |
| `game-profile-message` | games/GameProfile (`p`) | — |
| `game-tab` | games/GamePage (`button`) | `aria-selected` |
| `game-tabs` | games/GamePage (`div`) | — |
| `game-tile` | games/GamesPage (`button`) | — |
| `game-tile-icon` | games/GamesPage (`span`) | — |
| `game-tile-image` | games/GamesPage (`img`) | — |
| `game-tile-label` | games/GamesPage (`span`) | — |
| `game-tile-meta` | games/GamesPage (`span`) | — |
| `game-tile-name` | games/GamesPage (`span`) | — |
| `game-tile-placeholder` | games/GamesPage (`span`) | — |
| `game-tile-shade` | games/GamesPage (`span`) | — |
| `game-tile-text` | games/GamesPage (`span`) | — |
| `game-title` | games/GamePage (`h1`) | — |
| `games-add` | games/GamesPage (`button`) | `aria-busy`, `disabled` |
| `games-empty` | games/GamesPage (`div`) | — |
| `games-grid` | games/GamesPage (`ul`) | — |
| `games-grid-item` | games/GamesPage (`li`) | — |
| `games-header` | games/GamesPage (`div`) | — |
| `games-link` | settings/Profiles (`div`) | — |
| `games-message` | games/GamesPage (`p`) | — |
| `games-page` | games/GamesPage (`div`) | — |
| `games-scroll` | games/GamesPage (`div`) | — |
| `games-search` | games/GamesPage (`label`) | — |
| `games-search-input` | games/GamesPage (`input`) | — |
| `games-title` | games/GamesPage (`h1`) | — |
| `hotkey-capture` | settings/HotkeyPicker (`div`) | — |
| `hotkey-capture-field` | settings/HotkeyPicker (`input`) | `aria-invalid` |
| `hotkey-capture-hint` | settings/HotkeyPicker (`span`) | — |
| `hotkey-conflict-actions` | settings/HotkeyPicker (`div`) | — |
| `hotkey-edit` | settings/HotkeyPicker (`button`) | — |
| `hotkey-icon` | settings/HotkeyPicker (`span`) | — |
| `hotkey-keys` | settings/HotkeyPicker (`span`) | — |
| `hotkey-message` | settings/HotkeyPicker (`div`) | — |
| `hotkey-picker` | settings/HotkeyPicker (`div`) | — |
| `hotkey-picker-hint` | settings/HotkeyPicker (`div`) | — |
| `hotkey-picker-text` | settings/HotkeyPicker (`div`) | — |
| `hotkey-row` | settings/HotkeyPicker (`div`) | — |
| `hotkey-title` | settings/HotkeyPicker (`label`, `span`) | — |
| `icon` | lib/Icon (`svg`) | — |
| `image-editor` | image-editor/ImageEditor (`div`) | — |
| `image-editor-empty` | image-editor/ImageEditor (`div`) | — |
| `image-export-bar` | image-editor/ImageEditor (`div`) | — |
| `image-export-button` | image-editor/ImageEditor (`button`) | `disabled` |
| `image-export-done` | image-editor/ImageEditor (`span`) | — |
| `image-export-label` | image-editor/ImageEditor (`span`) | — |
| `image-frame` | image-editor/ImageEditor (`div`) | — |
| `image-layer` | image-editor/ImageEditor (`div`) | — |
| `image-output-size` | image-editor/ImageEditor (`span`) | — |
| `image-picture` | image-editor/ImageEditor (`img`) | — |
| `image-stage` | image-editor/ImageEditor (`div`) | — |
| `image-tag` | image-editor/ImageEditor (`span`) | — |
| `image-toolbar` | image-editor/ImageToolbar (`div`) | — |
| `installed` | addons/Installed (`div`) | — |
| `lane` | editor/Lanes (`div`) | — |
| `lane-controls` | editor/Lanes (`div`) | — |
| `lane-dot` | editor/Lanes (`span`) | — |
| `lane-mute` | editor/Lanes (`button`) | `aria-pressed` |
| `lane-name` | editor/Lanes (`span`) | — |
| `lane-volume` | editor/Lanes (`input`) | — |
| `lane-volume-value` | editor/Lanes (`span`) | — |
| `lane-wave` | editor/Lanes (`canvas`) | — |
| `lanes` | editor/Lanes (`section`) | — |
| `lanes-header` | editor/Lanes (`div`) | — |
| `lanes-label` | editor/Lanes (`span`) | — |
| `lanes-options` | editor/Lanes (`div`) | — |
| `library` | library/App (`div`) | — |
| `library-header` | library/App (`div`) | — |
| `library-move` | settings/MoveLibrary (`section`) | — |
| `library-move-actions` | settings/MoveLibrary (`div`) | — |
| `library-move-header` | settings/MoveLibrary (`div`) | — |
| `library-move-list` | settings/MoveLibrary (`ul`) | — |
| `library-move-option` | settings/General (`div`) | — |
| `library-move-progress` | settings/MoveLibrary (`div`) | — |
| `library-open-folder` | library/App (`button`) | — |
| `library-refresh` | library/App (`button`) | `aria-busy`, `disabled` |
| `library-selection-action` | library/App (`button`) | `disabled` |
| `library-selection-count` | library/App (`span`) | — |
| `library-shares-button` | library/App (`button`) | `aria-expanded` |
| `library-shares-count` | library/App (`span`) | — |
| `library-state` | library/App (`div`) | — |
| `library-state-text` | library/App (`p`) | — |
| `library-state-title` | library/App (`h2`) | — |
| `library-title` | library/App (`h1`) | — |
| `logo` | lib/Logo (`svg`) | — |
| `logo-name` | lib/Logo (`span`) | — |
| `logo-title` | lib/Logo (`span`) | — |
| `look-chip` | editor/LookPanel (`button`) | `aria-pressed` |
| `look-chips` | editor/LookPanel (`div`) | — |
| `look-delete-confirm` | editor/LookPanel (`div`) | — |
| `look-left-out` | editor/LookPanel (`div`) | — |
| `look-left-out-file` | editor/LookPanel (`li`) | — |
| `look-note` | editor/App (`p`) | — |
| `look-panel` | editor/LookPanel (`aside`) | — |
| `look-panel-title` | editor/LookPanel (`h2`) | — |
| `look-save` | editor/LookPanel (`form`) | — |
| `look-slider` | editor/LookPanel (`div`) | — |
| `look-slider-name` | editor/LookPanel (`label`) | — |
| `look-slider-range` | editor/LookPanel (`input`) | — |
| `look-slider-reset` | editor/LookPanel (`button`) | `disabled` |
| `look-slider-value` | editor/LookPanel (`span`) | — |
| `look-sliders` | editor/LookPanel (`div`) | — |
| `look-toggle` | editor/Toolbar, image-editor/ImageToolbar (`button`) | `aria-pressed` |
| `media-card` | library/MediaCard (`div`) | — |
| `media-check` | library/MediaCard, library/MediaRow (`button`) | — |
| `media-check-cell` | library/MediaRow (`span`) | — |
| `media-column` | library/Grid (`button`, `span`) | — |
| `media-columns` | library/Grid (`div`) | — |
| `media-date` | library/MediaCard, library/MediaRow (`span`) | — |
| `media-duration` | library/MediaCard, library/MediaRow (`span`) | — |
| `media-favourite` | library/MediaCard, library/MediaRow (`button`) | `aria-pressed` |
| `media-favourite-cell` | library/MediaRow (`span`) | — |
| `media-grid` | library/Grid (`div`) | — |
| `media-group` | library/Grid (`section`) | — |
| `media-group-header` | library/Grid (`h2`) | — |
| `media-group-meta` | library/Grid (`span`) | — |
| `media-group-profile` | library/Grid (`button`) | — |
| `media-group-title` | library/Grid (`span`) | — |
| `media-group-toggle` | library/Grid (`button`) | `aria-expanded` |
| `media-hit` | library/MediaCard, library/MediaRow (`button`) | `aria-pressed` |
| `media-list` | library/Grid (`div`) | — |
| `media-game` | library/MediaCard, library/MediaRow (`div`, `span`) | — |
| `media-meta` | library/MediaCard, library/MediaRow (`div`, `span`) | — |
| `media-more` | library/MediaCard, library/MediaRow (`button`) | — |
| `media-more-cell` | library/MediaRow (`span`) | — |
| `media-name` | library/MediaCard, library/MediaRow (`div`, `span`) | — |
| `media-resolution` | library/MediaRow (`span`) | — |
| `media-row` | library/MediaRow (`div`) | — |
| `media-scroll` | library/Grid (`div`) | — |
| `media-share-cell` | library/MediaRow (`span`) | — |
| `media-size` | library/MediaCard, library/MediaRow (`span`) | — |
| `media-text` | library/MediaCard, library/MediaRow (`div`, `span`) | — |
| `mini-app` | settings/MiniApp (`div`) | — |
| `nav` | lib/AppFrame (`nav`) | — |
| `nav-badge` | lib/AppFrame (`span`) | — |
| `nav-column` | lib/AppFrame (`div`) | — |
| `nav-group` | lib/AppFrame (`div`) | — |
| `nav-item` | lib/AppFrame (`button`) | `aria-current` |
| `nav-note` | lib/AppFrame (`div`) | — |
| `nav-progress` | lib/AppFrame (`span`) | — |
| `nav-settings` | lib/AppFrame (`button`) | `aria-current` |
| `nav-spacer` | lib/AppFrame (`span`) | — |
| `normalize` | editor/Lanes (`label`) | — |
| `notice` | lib/Notices (`div`) | — |
| `notice-body` | lib/Notices (`div`) | — |
| `notice-close` | lib/Notices (`button`) | — |
| `notice-detail` | lib/Notices (`span`) | — |
| `notice-lines` | lib/Notices (`ul`) | — |
| `notice-title` | lib/Notices (`b`) | — |
| `onboarding` | main/Onboarding (`dialog`) | — |
| `onboarding-bar` | main/Onboarding (`header`) | — |
| `onboarding-engine` | main/Onboarding (`p`) | — |
| `onboarding-finish` | main/Onboarding (`button`) | `:disabled` |
| `onboarding-footer` | main/Onboarding (`footer`) | — |
| `onboarding-language` | main/Onboarding (`div`) | — |
| `onboarding-skip` | main/Onboarding (`button`) | `:disabled` |
| `onboarding-step` | main/Onboarding (`section`) | — |
| `opening` | editor/Opening (`div`) | — |
| `opening-cell` | editor/Opening (`span`) | — |
| `opening-film` | editor/Opening (`div`) | — |
| `opening-head` | editor/Opening (`span`) | — |
| `opening-light` | editor/Opening (`span`) | — |
| `opening-picture` | editor/Opening (`img`) | — |
| `opening-stage` | editor/Opening (`div`) | — |
| `opening-text` | editor/Opening (`p`) | — |
| `overlay-adds` | editor/OverlayPanel (`div`) | — |
| `overlay-box` | editor/OverlayLayer (`div`) | `aria-pressed` |
| `overlay-box-file` | editor/OverlayLayer (`span`) | — |
| `overlay-canvas` | editor/OverlayLayer (`canvas`) | — |
| `overlay-delete` | editor/OverlayPanel (`button`) | — |
| `overlay-grip` | editor/OverlayLayer (`button`) | — |
| `overlay-item` | editor/OverlayPanel (`button`) | `aria-pressed` |
| `overlay-layer` | editor/OverlayLayer (`div`) | — |
| `overlay-list` | editor/OverlayPanel (`div`) | — |
| `overlay-opacity` | editor/OverlayPanel (`div`) | — |
| `overlay-panel` | editor/OverlayPanel (`aside`) | — |
| `overlay-panel-title` | editor/OverlayPanel (`h2`) | — |
| `overlay-settings` | editor/OverlayPanel (`div`) | — |
| `overlay-swatch` | editor/OverlayPanel (`button`) | `aria-checked` |
| `overlay-swatches` | editor/OverlayPanel (`div`) | — |
| `overlay-toggle` | editor/Toolbar, image-editor/ImageToolbar (`button`) | `aria-pressed` |
| `page` | lib/AppFrame (`main`) | — |
| `page-error` | main/Shell (`p`) | — |
| `period-bar` | sessions/PeriodView (`span`) | — |
| `period-bar-room` | sessions/PeriodView (`span`) | — |
| `period-biggest` | sessions/PeriodView (`button`) | — |
| `period-biggest-day` | sessions/PeriodView (`span`) | — |
| `period-biggest-meta` | sessions/PeriodView (`span`) | — |
| `period-bucket` | sessions/PeriodView (`li`) | — |
| `period-chart` | sessions/PeriodView (`ol`) | — |
| `period-columns` | sessions/PeriodView (`div`) | — |
| `period-error` | sessions/PeriodView (`p`) | — |
| `period-fact` | sessions/PeriodView (`div`) | — |
| `period-fact-name` | sessions/PeriodView (`dt`) | — |
| `period-fact-value` | sessions/PeriodView (`dd`) | — |
| `period-facts` | sessions/PeriodView (`dl`) | — |
| `period-game` | sessions/PeriodView (`li`) | — |
| `period-game-gauge` | sessions/PeriodView (`span`) | — |
| `period-game-label` | sessions/PeriodView (`span`) | — |
| `period-game-name` | sessions/PeriodView (`span`) | — |
| `period-game-new` | sessions/PeriodView (`span`) | — |
| `period-game-share` | sessions/PeriodView (`span`) | — |
| `period-game-text` | sessions/PeriodView (`span`) | — |
| `period-game-time` | sessions/PeriodView (`span`) | — |
| `period-games` | sessions/PeriodView (`section`) | — |
| `period-games-list` | sessions/PeriodView (`ol`) | — |
| `period-heading` | sessions/PeriodView (`div`) | — |
| `period-meta` | sessions/PeriodView (`p`) | — |
| `period-moment` | sessions/PeriodView (`li`) | — |
| `period-moment-day` | sessions/PeriodView (`span`) | — |
| `period-moment-open` | sessions/PeriodView (`button`) | — |
| `period-moments` | sessions/PeriodView (`section`) | — |
| `period-moments-list` | sessions/PeriodView (`ul`) | — |
| `period-previous` | sessions/PeriodView (`span`) | — |
| `period-section` | sessions/PeriodView (`h3`) | — |
| `period-since` | sessions/PeriodView (`p`) | — |
| `period-tick` | sessions/PeriodView (`span`) | — |
| `period-title` | sessions/PeriodView (`h2`) | — |
| `period-top` | sessions/PeriodView (`div`) | — |
| `piece-action` | editor/App (`button`) | — |
| `play-bar` | editor/App (`div`) | — |
| `play-button` | editor/App (`button`) | — |
| `playhead` | editor/Timeline (`div`) | — |
| `preset-delete` | editor/ExportPanel (`button`) | — |
| `preset-delete-confirm` | editor/ExportPanel (`div`) | — |
| `preset-form` | editor/PresetForm (`form`) | — |
| `preset-new` | editor/ExportPanel (`button`) | — |
| `preview` | editor/Preview (`div`) | — |
| `preview-layer` | editor/Preview (`div`) | — |
| `preview-message` | editor/Preview (`div`) | — |
| `preview-progress` | editor/Preview (`progress`) | — |
| `preview-tag` | editor/Preview (`span`) | — |
| `preview-video` | editor/Preview (`video`) | — |
| `preview-vignette` | editor/Preview (`div`) | — |
| `profile-actions` | settings/ProfileEditor (`div`) | — |
| `profile-editor` | settings/ProfileEditor (`div`) | — |
| `profile-error` | settings/ProfileEditor (`div`) | — |
| `profile-group-title` | settings/ProfileEditor (`h4`) | — |
| `profile-note` | settings/ProfileEditor (`p`) | — |
| `profile-row` | settings/ProfileEditor (`div`) | — |
| `profile-row-control` | settings/ProfileEditor (`div`) | — |
| `profile-row-error` | settings/ProfileEditor (`span`) | — |
| `profile-row-inherited` | settings/ProfileEditor (`span`) | — |
| `profile-row-text` | settings/ProfileEditor (`div`) | — |
| `profile-row-toggle` | settings/ProfileEditor (`button`) | — |
| `profile-status` | settings/ProfileEditor (`span`) | — |
| `profile-tracks` | settings/ProfileEditor (`div`) | — |
| `program-badge` | settings/RunningPrograms (`span`) | — |
| `program-item` | settings/RunningPrograms (`button`) | `disabled` |
| `program-list` | settings/RunningPrograms (`ul`) | — |
| `quality-option` | editor/ExportPanel (`label`) | `:has(input:checked)` |
| `quality-picker` | editor/ExportPanel (`div`) | — |
| `reset-dialog` | editor/Toolbar, image-editor/ImageToolbar (`dialog`) | — |
| `reset-dialog-actions` | editor/Toolbar, image-editor/ImageToolbar (`div`) | — |
| `reset-dialog-text` | editor/Toolbar, image-editor/ImageToolbar (`p`) | — |
| `reset-dialog-title` | editor/Toolbar, image-editor/ImageToolbar (`h2`) | — |
| `search` | main/Shell (`label`) | — |
| `secret-field` | settings/SecretField (`input`) | `disabled` |
| `secret-saved` | settings/SecretField (`span`) | — |
| `secret-unset` | settings/SecretField (`span`) | — |
| `segmented` | settings/Segmented (`div`) | — |
| `segmented-option` | settings/Segmented (`label`) | `:has(input:checked)`, `:has(input:disabled)` |
| `select` | lib/Select (`button`) | `aria-expanded`, `disabled` |
| `select-menu` | lib/Select (`div`) | — |
| `select-option` | lib/Select (`div`) | `aria-selected` |
| `select-text` | lib/Select (`span`) | — |
| `session-back` | sessions/SessionHead (`button`) | — |
| `session-bar` | sessions/SessionTimeline (`span`) | — |
| `session-card` | sessions/SessionsPage (`button`) | — |
| `session-card-cover` | sessions/SessionsPage (`span`) | — |
| `session-card-covers` | sessions/SessionsPage (`span`) | — |
| `session-card-day` | sessions/SessionsPage (`span`) | — |
| `session-card-game` | sessions/SessionsPage (`span`) | — |
| `session-card-games` | sessions/SessionsPage (`span`) | — |
| `session-card-meta` | sessions/SessionsPage (`span`) | — |
| `session-card-text` | sessions/SessionsPage (`span`) | — |
| `session-count` | sessions/SessionTimeline (`span`) | — |
| `session-curve` | sessions/SessionTimeline (`svg`) | — |
| `session-ends` | sessions/SessionTimeline (`div`) | — |
| `session-frame` | sessions/SessionTimeline (`span`) | — |
| `session-heading` | sessions/SessionHead (`div`) | — |
| `session-identity` | sessions/SessionHead (`div`) | — |
| `session-legend` | sessions/SessionTimeline (`ul`) | — |
| `session-legend-colour` | sessions/SessionTimeline (`span`) | — |
| `session-legend-item` | sessions/SessionTimeline (`li`) | — |
| `session-look` | sessions/SessionTimeline (`span`) | — |
| `session-look-error` | sessions/SessionHead (`p`) | — |
| `session-meta` | sessions/SessionHead (`p`) | — |
| `session-page` | sessions/SessionHead (`div`) | — |
| `session-picture` | sessions/ShareDialog (`canvas`) | — |
| `session-picture-choice` | sessions/ShareDialog (`button`) | `aria-pressed` |
| `session-picture-frame` | sessions/ShareDialog (`div`) | — |
| `session-picture-hint` | sessions/ShareDialog (`p`) | — |
| `session-picture-item` | sessions/ShareDialog (`li`) | — |
| `session-picture-mark` | sessions/ShareDialog (`span`) | — |
| `session-picture-media` | sessions/ShareDialog (`ul`) | — |
| `session-picture-status` | sessions/ShareDialog (`p`) | — |
| `session-point` | sessions/SessionTimeline (`button`) | — |
| `session-share-body` | sessions/ShareDialog (`div`) | — |
| `session-share-button` | sessions/PeriodView, sessions/SessionHead (`button`) | — |
| `session-share-extract` | sessions/ShareDialog (`div`) | — |
| `session-share-field` | sessions/ShareDialog (`div`) | — |
| `session-share-look` | sessions/ShareDialog (`label`) | `:has(input:checked)` |
| `session-share-look-picture` | sessions/ShareDialog (`canvas`) | — |
| `session-share-looks` | sessions/ShareDialog (`div`) | — |
| `session-share-note` | sessions/ShareDialog (`p`, `span`) | — |
| `session-share-options` | sessions/ShareDialog (`div`) | `inert` |
| `session-share-preview` | sessions/ShareDialog (`div`) | — |
| `session-share-progress` | sessions/ShareDialog (`progress`) | — |
| `session-share-slider` | sessions/ShareDialog (`input`) | — |
| `session-share-switch` | sessions/ShareDialog (`label`, `div`) | — |
| `session-share-tools` | sessions/ShareDialog (`div`) | — |
| `session-strip` | sessions/SessionTimeline (`span`) | — |
| `session-ties` | sessions/SessionTimeline (`svg`) | — |
| `session-timeline` | sessions/SessionTimeline (`div`) | — |
| `session-timeline-top` | sessions/SessionTimeline (`div`) | — |
| `session-tip` | sessions/SessionTimeline (`div`) | — |
| `session-tip-picture` | sessions/SessionTimeline (`span`) | — |
| `session-title` | sessions/SessionHead (`h1`) | — |
| `session-track` | sessions/SessionTimeline (`div`) | — |
| `session-whole` | sessions/SessionTimeline (`button`) | — |
| `sessions-head` | sessions/SessionsPage (`div`) | — |
| `sessions-list` | sessions/SessionsPage (`ul`) | — |
| `sessions-list-item` | sessions/SessionsPage (`li`) | — |
| `sessions-message` | sessions/PeriodView, sessions/SessionsPage (`p`) | — |
| `sessions-month` | sessions/SessionsPage (`h2`) | — |
| `sessions-page` | sessions/SessionsPage (`div`) | — |
| `sessions-scroll` | sessions/SessionsPage (`div`) | — |
| `sessions-state` | sessions/PeriodView, sessions/SessionsPage (`div`) | — |
| `sessions-state-text` | sessions/PeriodView, sessions/SessionsPage (`p`) | — |
| `sessions-state-title` | sessions/PeriodView, sessions/SessionsPage (`h2`) | — |
| `sessions-title` | sessions/SessionsPage (`h1`) | — |
| `setting-below` | settings/Row (`div`) | — |
| `setting-control` | settings/Row (`div`) | — |
| `setting-description` | settings/Row (`div`) | — |
| `setting-error` | settings/Row (`div`) | — |
| `setting-icon` | settings/Row (`span`) | — |
| `setting-row` | settings/Row (`div`) | — |
| `setting-text` | settings/Row (`div`) | — |
| `setting-title` | settings/Row (`label`) | — |
| `settings` | settings/App (`div`) | — |
| `settings-cleaning-open` | settings/Cleaning (`button`) | — |
| `settings-crumb` | settings/App (`span`) | — |
| `settings-crumb-sep` | settings/App (`span`) | — |
| `settings-discard` | settings/App (`button`) | `disabled` |
| `settings-form` | settings/App (`fieldset`) | `aria-busy`, `disabled` |
| `settings-group-title` | settings/Appearance, settings/Sharing, settings/YoutubeAccount (`h2`, `h3`) | — |
| `settings-header` | settings/App (`div`) | — |
| `settings-message` | settings/Profiles, settings/Sharing (`div`) | — |
| `settings-play-time-erase` | settings/General (`button`) | — |
| `settings-save` | settings/App (`button`) | `aria-busy`, `disabled` |
| `settings-scroll` | settings/App (`div`) | — |
| `settings-section` | settings/App (`section`) | — |
| `settings-section-note` | settings/App (`p`) | — |
| `settings-section-title` | settings/App (`span`) | — |
| `settings-status` | settings/App (`button`, `span`) | — |
| `settings-success` | settings/Sharing (`div`) | — |
| `settings-title` | settings/App (`h1`) | — |
| `settings-update-check` | settings/General (`button`) | `aria-busy`, `disabled` |
| `settings-update-install` | settings/General (`button`) | — |
| `settings-warning` | settings/Recording, settings/Sharing (`div`) | — |
| `share-action` | library/SharesPanel (`button`) | — |
| `share-actions` | library/SharesPanel (`span`) | — |
| `share-badge` | library/MediaCard, library/MediaRow (`span`) | — |
| `share-badge-progress` | library/MediaCard (`i`) | — |
| `share-destination` | library/SharesPanel (`span`) | — |
| `share-item` | library/SharesPanel (`div`) | — |
| `share-name` | library/SharesPanel (`div`) | — |
| `share-progress` | library/SharesPanel (`div`) | — |
| `share-status` | library/SharesPanel (`div`) | — |
| `share-status-text` | library/SharesPanel (`span`) | — |
| `share-test-result` | settings/Sharing (`div`) | — |
| `share-thumb` | library/SharesPanel (`span`) | — |
| `shares-actions` | library/SharesPanel (`div`) | — |
| `shares-clear-history` | library/SharesPanel (`button`) | `disabled` |
| `shares-close` | library/SharesPanel (`button`) | — |
| `shares-confirm` | library/SharesPanel (`div`) | — |
| `shares-empty` | library/SharesPanel (`div`) | — |
| `shares-error` | library/SharesPanel (`p`) | — |
| `shares-footer` | library/SharesPanel (`footer`) | — |
| `shares-group-title` | library/SharesPanel (`h3`) | — |
| `shares-header` | library/SharesPanel (`header`) | — |
| `shares-list` | library/SharesPanel (`div`) | — |
| `shares-message` | library/SharesPanel (`p`) | — |
| `shares-note` | library/SharesPanel (`p`) | — |
| `shares-panel` | library/SharesPanel (`aside`) | — |
| `shares-remove-unavailable` | library/SharesPanel (`button`) | `disabled` |
| `shares-title` | library/SharesPanel (`h2`) | — |
| `speed-label` | editor/App (`span`) | — |
| `split-here` | editor/App (`button`) | — |
| `start-here` | editor/App (`button`) | — |
| `status-banner` | lib/StatusBanner (`div`) | — |
| `status-detail` | lib/StatusBanner (`span`) | — |
| `status-dot` | lib/StatusBanner (`span`) | — |
| `status-key` | lib/StatusBanner (`span`) | — |
| `status-keys` | lib/StatusBanner (`span`) | — |
| `status-text` | lib/StatusBanner (`span`) | — |
| `store` | addons/Store (`div`) | — |
| `store-grid` | addons/Store (`ul`) | — |
| `store-tab` | addons/Store (`button`) | `aria-selected` |
| `store-tabs` | addons/Store (`div`) | — |
| `store-tile` | addons/Store (`li`) | — |
| `store-tile-action` | addons/Store (`button`) | `aria-busy`, `disabled` |
| `store-tile-description` | addons/Store (`span`) | — |
| `store-tile-meta` | addons/Store (`span`) | — |
| `store-tile-name` | addons/Store (`span`) | — |
| `style-grid` | settings/StyleGrid (`div`) | — |
| `style-theme` | settings/Appearance (`button`) | — |
| `style-tile` | settings/StyleGrid (`div`) | — |
| `style-tile-check` | settings/StyleGrid (`span`) | — |
| `style-tile-name` | settings/StyleGrid (`span`) | — |
| `style-tile-needs-update` | settings/StyleGrid (`span`) | — |
| `style-tile-pick` | settings/StyleGrid (`button`) | `aria-checked`, `disabled` |
| `style-tile-preview` | settings/StyleGrid (`img`, `span`) | — |
| `style-tile-tag` | settings/StyleGrid (`span`) | — |
| `style-trial` | settings/StyleTrial (`div`) | — |
| `theme-grid` | settings/ThemeGrid (`div`) | — |
| `theme-tile` | settings/ThemeGrid (`div`) | — |
| `theme-tile-check` | settings/ThemeGrid (`span`) | — |
| `theme-tile-mode` | settings/ThemeGrid (`button`) | `aria-pressed` |
| `theme-tile-mode-only` | settings/ThemeGrid (`span`) | — |
| `theme-tile-modes` | settings/ThemeGrid (`div`) | — |
| `theme-tile-name` | settings/ThemeGrid (`span`) | — |
| `theme-tile-pick` | settings/ThemeGrid (`button`) | `aria-checked` |
| `theme-tile-previews` | settings/ThemeGrid (`span`) | — |
| `theme-tile-tag` | settings/ThemeGrid (`span`) | — |
| `thumb` | library/MediaCard, library/MediaRow (`div`, `span`) | — |
| `thumb-fallback` | library/Thumb (`span`) | — |
| `thumb-image` | library/Thumb (`img`) | — |
| `timecode` | editor/App (`span`) | — |
| `timeline` | editor/Timeline (`div`) | — |
| `timeline-end-handle` | editor/Timeline (`div`) | — |
| `timeline-filmstrip` | editor/Timeline (`img`) | — |
| `timeline-key` | editor/Timeline (`button`) | — |
| `timeline-piece` | editor/Timeline (`button`) | `aria-pressed` |
| `timeline-piece-speed` | editor/Timeline (`span`) | — |
| `timeline-row` | editor/App (`div`) | — |
| `timeline-scroll` | editor/Timeline (`div`) | — |
| `timeline-scroll-thumb` | editor/Timeline (`div`) | — |
| `timeline-zoom` | editor/App (`div`) | — |
| `timeline-zoom-all` | editor/App (`button`) | `disabled` |
| `timeline-zoom-in` | editor/App (`button`) | `disabled` |
| `timeline-zoom-out` | editor/App (`button`) | `disabled` |
| `timeline-ruler` | editor/Timeline (`div`) | — |
| `timeline-start-handle` | editor/Timeline (`div`) | — |
| `timeline-strip` | editor/Timeline (`div`) | — |
| `timeline-tick` | editor/Timeline (`span`) | — |
| `timeline-zone` | editor/Timeline (`div`) | — |
| `title-bar` | lib/AppFrame (`header`) | — |
| `title-brand` | lib/AppFrame (`div`) | — |
| `title-center` | lib/AppFrame (`div`) | — |
| `title-end` | lib/AppFrame (`div`) | — |
| `toast` | toast/ToastCard (`article`) | — |
| `toast-actions` | toast/ToastCard (`div`) | — |
| `toast-body` | toast/ToastCard (`span`) | — |
| `toast-close` | toast/ToastCard (`button`) | — |
| `toast-game` | toast/ToastCard (`span`) | — |
| `toast-header` | toast/ToastCard (`header`) | — |
| `toast-icon` | toast/ToastCard (`span`) | — |
| `toast-media` | toast/ToastCard (`div`) | — |
| `toast-session` | toast/ToastCard (`button`) | — |
| `toast-not-game` | toast/ToastCard (`button`) | — |
| `toast-slot` | toast/Toasts (`div`) | — |
| `toast-stack` | toast/Toasts (`div`) | — |
| `toast-text` | toast/ToastCard (`div`) | — |
| `toast-thumb` | toast/ToastCard (`button`) | — |
| `toast-thumb-pending` | toast/ToastCard (`div`) | — |
| `toast-timer` | toast/ToastCard (`div`) | — |
| `toast-timer-bar` | toast/ToastCard (`div`) | — |
| `toast-title` | toast/ToastCard (`strong`) | — |
| `toggle` | sessions/ShareDialog, settings/Toggle (`input`) | `:checked`, `disabled` |
| `toggle-state` | settings/Toggle (`span`) | — |
| `toolbar-hint` | editor/Toolbar, image-editor/ImageToolbar (`span`) | — |
| `toolbar-label` | editor/Toolbar, image-editor/ImageToolbar (`span`) | — |
| `tracks` | settings/Recording (`div`) | — |
| `tracks-header` | settings/Recording (`div`) | — |
| `tracks-item` | settings/Recording (`div`) | — |
| `update-bar` | main/UpdateBar (`div`) | — |
| `update-close` | main/UpdateBar (`button`) | — |
| `update-error` | main/UpdateBar (`p`) | — |
| `update-install` | main/UpdateBar (`button`) | — |
| `update-notes` | main/UpdateBar (`pre`) | — |
| `update-notes-toggle` | main/UpdateBar (`button`) | `aria-expanded` |
| `update-progress` | main/UpdateBar (`div`) | — |
| `update-text` | main/UpdateBar (`p`) | — |
| `uploader` | settings/Sharing (`div`) | — |
| `uploader-secret` | settings/Sharing (`div`) | — |
| `uploader-secrets` | settings/Sharing (`div`) | — |
| `uploader-tag` | settings/Sharing (`span`) | — |
| `uploader-text` | settings/Sharing (`div`) | — |
| `vertical-frame` | editor/FrameOverlay (`div`) | — |
| `view-menu` | library/ViewMenu (`div`) | — |
| `view-menu-button` | library/ViewMenu (`button`) | `aria-expanded` |
| `view-menu-panel` | library/ViewMenu (`div`) | — |
| `view-menu-group` | library/ViewMenu (`label`) | — |
| `view-menu-slider` | library/ViewMenu (`input`) | — |
| `view-menu-stop` | library/ViewMenu (`button`) | — |
| `view-menu-stops` | library/ViewMenu (`div`) | — |
| `waiting-bars` | lib/WaitingBars (`span`) | — |
| `window-button` | lib/WindowControls (`button`) | `data-state="close"`, `data-state="max"`, `data-state="min"` |
| `window-controls` | lib/WindowControls (`div`) | — |
| `youtube-channel` | library/YoutubeDialog (`span`) | — |
| `youtube-count` | library/YoutubeDialog (`span`) | — |
| `youtube-description` | library/YoutubeDialog (`textarea`) | `aria-invalid` |
| `youtube-duration` | library/YoutubeDialog (`span`) | — |
| `youtube-field` | library/YoutubeDialog (`div`) | — |
| `youtube-field-head` | library/YoutubeDialog (`div`) | — |
| `youtube-header` | library/YoutubeDialog (`header`) | — |
| `youtube-kids` | library/YoutubeDialog (`label`) | `:has(input:checked)` |
| `youtube-link` | library/YoutubeDialog, settings/YoutubeAccount (`button`) | — |
| `youtube-links` | library/YoutubeDialog, settings/YoutubeAccount (`p`) | — |
| `youtube-thumb` | library/YoutubeDialog (`div`) | — |
| `youtube-top` | library/YoutubeDialog (`div`) | — |

## Making a style

`addons/styles/style-retro95` is the worked example: a classic desktop of
the nineties, square corners and bevels, a navy title bar on a teal desktop.

1. **The folder.** `addon.json` with `"type": "style"` and
   `"style": { "contract": 1, "css": "style.css", "files": [] }`. Rétro 95
   has no font file (it asks for `"MS Sans Serif", Tahoma`, on every
   Windows); a style with a font lists the `.woff2` and its licence in
   `files`.
2. **The cheap part: shape tokens.** Its sheet opens on `:root` with every
   `--radius-*` at `0` and its fonts. That alone squares the whole app.
3. **Its own tokens, from neutral black and white.** The reliefs are
   `box-shadow` insets of `black`, `white` and `rgb(0 0 0 / .4)`, kept in
   `--r95-raised`, `--r95-sunken`, `--r95-groove`: they show on any theme.
4. **The parts and the shared controls.** `title-bar` on `--title-bar`, the
   `window-button`s and `.btn` raised, `nav`, `page` and `.fld` sunken,
   cards and menus raised, `dialog-title` as a title bar. Every colour is a
   theme token, with a fallback for themes that do not give it:
   `var(--title-bar, var(--acc))`, `var(--desktop, var(--mica))`.
5. **The matching theme.** `style.theme` gives the teal `--desktop`, the
   grey surfaces, the navy `--title-bar` and a white logo for it. Choosing
   the style offers it with one button.
6. **Check it.** `cargo run -p clipper-cli -- addon check addons/styles/<id>`
   says `OK <id> <version>` or why the sheet is refused. Then try it: in
   Settings › Appearance a style is tried for 15 s before it is kept, and a
   style that hides the navigation or the window buttons is undone at once.
7. **The preview.** `preview.png`, 512 × 320 at most: the library in the
   style, with its matching theme.
8. **Publish.** `cargo run -p clipper-cli -- addon publish addons --out
   <catalogue> --key <key>` signs it into the catalogue with the others.
