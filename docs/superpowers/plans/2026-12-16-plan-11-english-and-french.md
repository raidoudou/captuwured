# Plan 11 — English by default, French as an option

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task.

**Goal:** Captuwured speaks English by default and French on request (interface, notifications, tray, dialogs, errors), with language packs possible later.

**Architecture:** One catalog per language, as JSON files with flat keys, shared by the front and the Rust app. English is the source and the fallback. The Rust app holds the current language and translates what it shows itself (tray, toasts, native dialogs, errors it sends). The front translates its own text and follows the app's language live, with no restart. Engine crates stop producing UI text: they return typed errors, and the app turns them into sentences.

**Tech Stack:** Rust 2024 (serde_json, the `windows` crate already in the workspace), Tauri 2, Svelte 5 runes, Vitest. No new dependency (no i18n library: a small helper of our own).

**Spec:** the user's decisions of 2026-12-16 —
- everything in English by default, « comme dans tous les projets »;
- an option for French in the app (interface, notifications, etc.);
- at first launch the language follows Windows (French if Windows is in French, English otherwise), changeable in Settings;
- language packs must be possible later (e.g. from the add-on store).

## Global Constraints

- Catalogs: `app/locales/en.json` (source, complete) and `app/locales/fr.json`. Flat dotted keys (`settings.general.autostart.title`). Parameters as `{name}`. Plurals as sibling keys `<key>.one` / `<key>.other` (choice by `Intl.PluralRules` in the front, the same rule in Rust: English one = 1, French one = 0 or 1). A key missing in a language falls back to English; a key missing in English is a test failure.
- Every catalog carries `"_language": "<native name>"` (e.g. `"English"`, `"Français"`) and `"_code": "<BCP 47>"`.
- Setting `language = "system" | "<code>"` in `config.toml`, table `[ui]` next to `theme` (`config.ui.language`; there is no `[general]` table: the general settings are top-level keys); default `"system"`. « system » resolves to `fr` when Windows' user UI language is French (any `fr-*`), else `en`. Unknown code → `en`.
- Packs: a `<code>.json` in `%APPDATA%\Captuwured\languages\` adds a language or overrides keys of French (same format). The file name is a BCP 47 tag (kept in canonical case, `pt-BR`); `en.json` is refused (English is the source: a regional English is `en-GB.json`); at most 4 MiB. Loaded at start-up; a broken file is logged and ignored, never stops the app. The Settings language list shows English, Français, then the packs. Known gap: Rust-side plurals and number format are English-style for packs other than `fr` (the front uses `Intl` for every language).
- French text: the current French wording is the French catalog (keep it, don't rewrite it). English text: natural, short, Windows 11 tone (sentence case, « Settings », « Library », « Editor »).
- No French literal left in UI code: a test fails if a non-test source file in `app/src`, `app/src-tauri/src` or `crates/*/src` contains a string literal with French accented characters, outside the catalogs and an explicit allow-list (e.g. the migration message that names « Raidtech Clipper », French test data).
- Logs, comments and CLI stay in English.
- From this plan on, README and user docs in English (README.fr.md for French); code comments English as before.
- Every Tauri command wraps a tested `*_impl`. Contract fixtures regenerated with `UPDATE_FIXTURES=1` when a serialized type changes.
- Default style looks like Windows 11 Settings: theme tokens only, `Select.svelte`, no native select.
- `rustfmt --edition 2024` only on leaf files you touched, never `lib.rs`/`mod.rs`/`main.rs`.
- Before cargo: `. .\scripts\dev-env.ps1 *> $null`. Checks: `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `npm --prefix app test`, `npm --prefix app run check`.

## Review Focus

- Switching language in Settings updates the open windows, the tray menu and later toasts at once, without restart.
- A French Windows with `language = "system"` starts in French; an English, German or Japanese Windows starts in English.
- A pack with missing keys, a wrong `{param}` or invalid JSON never breaks the app: English text is shown for what is missing, and the log says why.
- Plurals and numbers read right in both languages (« 1 clip », « 2 clips », « 1 clip », « 0 clip » in French; decimal comma in French, point in English).
- Error messages coming from the engine (export, screenshot, share, profiles) are translated, not shown in raw English or in French when English is chosen.

---

### Task 1: Translation core and the language setting

**Files:** `app/locales/en.json`, `app/locales/fr.json` (start with the keys this task needs), `app/src-tauri/src/i18n.rs` (new), `app/src/lib/i18n.svelte.ts` (new), config (`crates/clipper-core/src/config/`), the settings command and `app/src/settings/General.svelte`, tests.

- Rust `i18n.rs`: `Catalogs` (embedded en/fr via `include_str!` + packs folder), `resolve(setting, windows_ui_language) -> code`, `tr(key, &[(name, value)]) -> String` and `tr_count(key, n, params)`, current language in a global `RwLock`, `set_language(code)`. Windows UI language via `GetUserDefaultUILanguage` + `LCIDToLocaleName` (or the `windows` crate equivalent).
- Front `i18n.svelte.ts`: `$state` current code and catalog, `t(key, params?)`, `tn(key, n, params?)`, number formatting helper using `Intl.NumberFormat(code)`. Loaded from the app at start (a command returns the resolved code and the merged catalog, so packs work in the front too); `mock.ts` serves the same.
- Setting row « Language / Langue » in General with `Select.svelte`: « System (English) » / « Système (Français) », then each language by its `_language`. Saving applies live: the app emits `language-changed`; the front swaps catalog; the tray menu is rebuilt.
- Tests: resolve (fr-FR, fr-CA → fr; en-US, de-DE, ja-JP → en; explicit code; unknown → en), fallback to English for a missing key, plural rules, parameter substitution, a broken pack ignored, catalog consistency (every fr key exists in en; same `{params}` in both).

### Task 2: Front — Library, Games, Shares

Move every user-visible string of the Library, game pages, profile form, shares panel, dialogs they open, and their helpers (`app/src/library/**`, `app/src/lib/share*.ts`, `profileForm`, etc.) to catalog keys. English written fresh, French taken from today's text. Update their Vitest tests to the English text (or to keys). `mock.ts` texts in English.

### Task 3: Front — Settings, Editor, app frame, everything left in `app/src`

Same for `app/src/settings/**`, `app/src/editor/**`, `AppFrame.svelte`, `api.ts` (`OUTSIDE_THE_APP`), and any remaining `.svelte`/`.ts`. Dates and sizes formatted with the current language.

### Task 4: Rust app — tray, toasts, dialogs, command errors

Every string the Tauri app shows (tray menu, toasts, the fatal dialog, error titles and details returned by commands, share and export messages, profile and cover errors) goes through `tr`. Toast and tray text follow a language change. Update the app's tests to assert English (and one French case per area to prove the switch).

### Task 5: Engine crates — typed errors, no UI text

`crates/*` must not produce French (or any UI) text: errors that reach the user become typed variants (or carry structured data), and the app translates them in Task 4's style. `default.toml` comments in English. Profile parsing errors keep their technical English detail (line, column) inside a translated sentence.

### Task 6: Project in English, guard test

- `README.md` in English, `README.fr.md` in French (today's content), linked to each other.
- Installer `shortDescription` in English; NSIS languages stay `["English", "French"]` (English first). Licence notice script (`scripts/third-party-licenses.ps1`) and its generated `THIRD-PARTY.txt` header in English.
- The guard test against French literals (Global Constraints), with the allow-list kept short and commented.
- Update memory/docs pointers: the « Restes » list of `2026-12-15-plan-9-suivi.md` drops « English messages » items.

## Known gaps after the plan

- Texts stored when they happen (share errors and notes in the database, the engine status error, editor warnings) keep the language they were made in.
- A few engine errors the front should never cause (`EditError::Invalid`, `LibraryError` texts) pass their technical English detail inside a translated sentence.
- The edited-copy word of a language pack is only recognised while that pack is in use; the Discord copy of such a copy keeps both suffixes.
- Captures of a game whose name has nothing left once cleaned went to « Jeu »; new ones go to « Game » (two tiles for that rare case, nothing lost).
- In Rust, plurals and number format follow English rules for packs other than French; the front uses `Intl` for every language.
