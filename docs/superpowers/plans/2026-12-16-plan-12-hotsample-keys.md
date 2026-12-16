# Plan 12: one hotkey per enlarged-screenshot factor (×2, ×3, ×4)

**Goal:** the single enlarged-screenshot hotkey and its factor setting are
replaced by three hotkeys, one per factor. Decided by the user on
2026-12-16 (« Remplacer par 3 touches »).

## Decisions

- `[hotkeys]` gets `hotsample_x2`, `hotsample_x3`, `hotsample_x4`. Defaults:
  `Alt+F2`, `Alt+F3`, `Alt+F5`. Alt+F4 is skipped: registered as a global
  hotkey it would stop Alt+F4 from closing windows everywhere. Each of the
  three may be left empty (no hotkey); clip, screenshot, toggle_buffer stay
  required.
- `hotsample_screenshot` (in `[hotkeys]`) and `hotsampling_factor` (in
  `[profile]` and in game profiles) are no longer settings.
- Migration of an older `config.toml`, at read time, never refusing the file:
  - an old `hotsample_screenshot` goes to the slot of the old global factor
    (`[profile] hotsampling_factor`, default 2): `hotsample_x{factor}`; an
    empty one leaves that slot empty;
  - every slot still unset gets its default only when no other hotkey already
    uses that combination, else empty, with a `tracing::warn!` that names the
    key (as `default_hotsample_hotkey` does today);
  - the old keys are dropped from what is written at the next save (same
    pattern as `hotsampling` in `PROFILE_KEYS` of `config/edit.rs`).
- A game profile's `hotsampling_factor` is read and ignored (no error, like
  `_hotsampling` in `config/profile.rs`), and dropped at its next save.
- The engine: `ShotKind::Enlarged` carries its factor (2, 3 or 4) from the
  hotkey pressed; on the desktop an enlarged key takes a normal screenshot,
  as today. `Config::hotkeys()` returns the six hotkeys in the order
  clip, screenshot, toggle_buffer, x2, x3, x4 (`[Option<Hotkey>; 6]`), with
  the same errors (invalid or used twice, naming the key).
  `hotkeys_alone()` covers all six.
- CLI (`clipper-cli`): follows the six keys where it reads the old one.
- App (`app/src-tauri`): settings commands, contract tests, tray, fixtures.
- Front (`app/src`): `types.ts` HotkeyConfig; Settings › Shortcuts shows three
  rows « Enlarged screenshot ×2 / ×3 / ×4 » (en) and « Screenshot agrandi
  ×2 / ×3 / ×4 » (fr — check the existing fr wording of the current row and
  keep its term); the factor control leaves Settings › Recording and the
  profile editor (`profileForm.ts`, `ProfileEditor.svelte`,
  `settingsForm.ts`); `StatusBanner.svelte` lists each enlarged key that is
  set, labelled ×2/×3/×4; `mock.ts` and the JSON fixtures follow.
- Catalogs `app/locales/en.json` and `fr.json`: add and remove keys in both
  (the i18n tests check they match). English is the source.
- Docs: `default.toml` comments, README(s) where they name Alt+F2 or the
  factor.

## Constraints

- Every Tauri command wraps a tested `*_impl`. No new dependency.
- Never run `cargo fmt` on a whole crate, never rustfmt `lib.rs`, `mod.rs`
  or `main.rs` (it follows `mod` declarations); rustfmt single leaf files.
- No hard-coded colours (tokens of `app/src/lib/theme.css`).
- Logs, comments, commits in English.
- Before cargo: `. .\scripts\dev-env.ps1 *> $null` (PowerShell).

## Done when

- Tests pin the migration (old key + factor 3 → `hotsample_x3`, others
  defaulted when free; an old key on Alt+F3 with factor 2 leaves ×3 empty
  with a warning; a config without any of them gets the three defaults; an
  empty old key keeps its slot empty), the engine factor per key, the six
  hotkeys' errors, the dropping of the old keys on save, and the UI rows.
- `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `npm --prefix app test`,
  `npm --prefix app run check` all pass.
