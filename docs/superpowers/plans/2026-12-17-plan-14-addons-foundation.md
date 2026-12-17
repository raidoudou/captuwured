# Plan 14 — Add-ons foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An Add-ons page (Installed + Store) that installs signed theme, sharing and language add-ons from a catalogue, installs unsigned ones from a file with a warning, announces updates with a badge, and a thumbnail grid in Settings › Appearance.

**Architecture:** A new crate `clipper-addons` owns the `.cwaddon` format, its validation, the signed catalogue and the install folder (`%APPDATA%\Captuwured\addons`). The Tauri app adds `commands/addons.rs` (download, install, remove, update check) and wires add-on themes into `[ui] theme`, add-on languages into `i18n`, and add-on uploaders into `commands/share.rs`. `clipper-cli addon …` validates, packs and signs for the add-on repository, which lives in `addons/` of this repo until publishing.

**Tech Stack:** Rust 2024 (workspace), Tauri 2, Svelte 5 + Vitest, `ureq` (exists), new: `zip` (deflate only), `sha2`, `minisign-verify` (app), `minisign` (CLI only).

**Spec:** `docs/superpowers/specs/2026-12-17-addons-foundation-design.md` (approved 2026-12-17). Read it before any task.

## Global Constraints

- New dependencies need the user's approval before Task 1 starts: `zip` (`default-features = false, features = ["deflate"]`), `sha2`, `minisign-verify` (app + addons crate), `minisign` (`clipper-cli` only). Ask once, list all four.
- Nothing is pushed to GitHub. The online catalogue address is a constant `CATALOGUE_URL` (placeholder `https://github.com/raidtech/captuwured-addons/releases/latest/download/catalogue.json`), overridden by `[addons] catalogue = "<folder>"` in `config.toml` (folder read from disk, same rule in debug and release).
- Nothing built in changes: the four built-in themes, French, Fireshare, ShareX import, catbox, the "Discord" (copy) destination stay as they are.
- UI English by default, French option: every new text in `en.json` and the French catalogue; `french_guard.rs` stays green. Commit messages in English.
- Win 11 style fidelity: no white control outlines, no native `<select>` pop-ups (use the app's `Select`/`Segmented`).
- Never `rustfmt` `lib.rs` / `mod.rs` files of the app (it reformats child modules); format only the files you touch with `rustfmt --edition 2024 <file>`.
- Type ids: `theme`, `sharing`, `language`; `style`, `tool` are reserved and refused with "This add-on needs a newer Captuwured" (`error.addons.type_reserved`).
- Hand install: always a warning dialog; tag "Not verified"; never updated from the catalogue.
- Limits: `.cwaddon` ≤ 5 MB packed and ≤ 5 MB unpacked, ≤ 64 entries, `preview.png` ≤ 512×320, `addon.json` ≤ 64 KiB, catalogue ≤ 1 MiB.
- Updates: announced only (badge), never installed by themselves; checked at most once a day at start when `[addons] check_updates = true` (default).

## Review Focus

1. A hand-installed add-on with the same `id` as a store add-on already installed: must ask "Replace <name> (from the store) with this file?" and, if yes, mark it `file` (no catalogue updates afterwards). Test in Task 3 (`install_over_store_addon_becomes_file`).
2. The chosen theme's add-on removed (or its folder deleted by hand) while it is in use: the app falls back to the first-launch theme, writes it to `config.toml`, says so once. Tests in Task 5 (`removed_addon_theme_falls_back`) and Task 8 (`remove_in_use_theme_resets_config`).
3. The catalogue cannot be read (offline, 404, bad signature, local folder missing): Store shows a plain message + Retry, the Installed page still works, the badge is untouched. Test in Task 8 (`store_unreachable_keeps_installed`) and Task 10 (`Store shows the retry message`).
4. Download interrupted or the archive's SHA-256 does not match the signed catalogue: nothing installed, previous version intact. Test in Task 3 (`failed_install_keeps_previous_version`) and Task 8 (`hash_mismatch_installs_nothing`).
5. An add-on whose `min_app` is newer than the app: Store shows "Needs Captuwured x.y", Install disabled; a hand install is refused with the same text. Tests in Task 2 (`min_app_newer_is_incompatible`) and Task 10.

---

## File structure

- `crates/clipper-addons/` (new crate, workspace member)
  - `src/lib.rs` — re-exports, `AddonError`.
  - `src/manifest.rs` — `Manifest`, `AddonType`, `ThemeTokens`, `Version`, validation of `addon.json`.
  - `src/archive.rs` — reading a `.cwaddon` (zip) into a checked `Package`; writing one (CLI).
  - `src/catalogue.rs` — `Catalogue`, `CatalogueEntry`, signature check, updates, `min_app`.
  - `src/store.rs` — the install folder: `AddonStore`, `installed.json`, install / remove / list.
  - `src/theme_tokens.rs` — the allowed token names, required core, colour value check.
  - `tests/fixtures/` — dev minisign key pair (public + secret, password empty), sample add-ons.
- `crates/clipper-upload/src/sxcu.rs` — `{secret:<field>}` allowed as the whole `RequestURL`.
- `crates/clipper-core/src/config/mod.rs` — `Theme::Addon`, `AddonsConfig`.
- `crates/clipper-cli/src/main.rs` + `src/addon.rs` (new) — `addon check | pack | publish | keygen-dev`.
- `app/src-tauri/src/addons.rs` (new) — paths, update check scheduling, catalogue fetch.
- `app/src-tauri/src/commands/addons.rs` (+ `addons/tests.rs`) — Tauri commands.
- `app/src-tauri/src/i18n.rs` — reloadable catalogues, add-on language packs.
- `app/src-tauri/src/commands/share.rs` — add-on uploaders.
- `app/src-tauri/src/icons.rs`, `shortcuts.rs` — add-on theme → built-in system icons of its mode.
- `app/src/addons/` (new) — `Installed.svelte`, `Store.svelte`, `InstallFileDialog.svelte`, `addons.ts` (+ tests).
- `app/src/settings/Appearance.svelte`, `ThemeGrid.svelte`, `MiniApp.svelte` (new); `General.svelte` loses the theme row.
- `app/src/lib/theme.ts`, `app/public/theme-boot.js` — add-on tokens applied inline.
- `app/src/main/nav.ts`, `Shell.svelte` — Add-ons entry, badge, routes.
- `addons/` (new, repo root) — `README.md` (developer doc), `themes/…`, `sharing/discord-webhook/`, `languages/…` sources, `catalogue-dev/` output (git-ignored).
- `docs/benchmarks/2026-12-plan-14.md` — the user's test sheet.

---

### Task 1: Crate `clipper-addons` — manifest and theme tokens

**Files:**
- Create: `crates/clipper-addons/Cargo.toml`, `src/lib.rs`, `src/manifest.rs`, `src/theme_tokens.rs`
- Modify: `Cargo.toml` (workspace members + `[workspace.dependencies]` `zip`, `sha2`, `minisign-verify`, `minisign`)

**Interfaces:**
- Produces:
  - `pub enum AddonType { Theme, Sharing, Language, Style, Tool }` (serde `lowercase`); `fn is_supported(self) -> bool` (first three).
  - `pub struct Version { major: u32, minor: u32, patch: u32 }` with `FromStr`, `Display`, `Ord`, serde as string `"1.2.0"`.
  - `pub struct Manifest { id: String, name: String, name_fr: Option<String>, r#type: AddonType, version: Version, min_app: Version, author: String, description: String, description_fr: Option<String>, theme: Option<ThemeSpec>, sharing: Option<SharingSpec>, language: Option<LanguageSpec> }`
  - `pub struct ThemeSpec { modes: BTreeMap<Mode, BTreeMap<String, String>> }`, `pub enum Mode { Light, Dark }`.
  - `pub struct SharingSpec { file: String }` (the `.sxcu` file name), `pub struct LanguageSpec { code: String, file: String }`.
  - `pub fn parse_manifest(text: &str) -> Result<Manifest, AddonError>` — parses and validates everything that does not need the archive's files.
  - `pub const REQUIRED_TOKENS: [&str; 13]` (spec list), `pub fn allowed_token(name: &str) -> bool`, `pub fn colour_ok(value: &str) -> bool`.
  - `pub enum AddonError` (thiserror), variants used by every later task: `BadId(String)`, `BadVersion(String)`, `TypeReserved(AddonType)`, `MissingToken { mode: Mode, token: String }`, `TokenNotAllowed(String)`, `BadColour { token: String, value: String }`, `LanguageNotAllowed(String)`, `Json(String)`, `TooLarge { what: String, max: u64 }`, `BadPath(String)`, `UnexpectedFile(String)`, `MissingFile(String)`, `Preview(String)`, `Signature(String)`, `Hash { id: String }`, `NeedsApp(Version)`, `Io(String)`, `Sxcu(String)`.

- [ ] **Step 1: Write failing tests in `manifest.rs` / `theme_tokens.rs`**

```rust
#[test] fn id_rules() { // lower-case letters, digits, '-'; 3..=48 chars; no leading/trailing '-'
    assert!(parse_manifest(&sample_theme().replace("theme-sauge", "Theme_Sauge")).is_err());
    assert!(parse_manifest(&sample_theme()).is_ok());
}
#[test] fn reserved_types_are_refused() {
    assert!(matches!(parse_manifest(&sample_with_type("style")), Err(AddonError::TypeReserved(AddonType::Style))));
}
#[test] fn theme_needs_the_core_tokens() { /* drop "--acc" from dark → MissingToken{Dark,"--acc"} */ }
#[test] fn theme_refuses_shadows_icons_and_unknown() {
    for t in ["--shadow", "--shadow-menu", "--ic-blue-a", "--trk-mix", "--stage", "--on-stage", "--font"] {
        assert!(matches!(parse_manifest(&with_token(t, "#000000")), Err(AddonError::TokenNotAllowed(_))), "{t}");
    }
}
#[test] fn colour_values() {
    for ok in ["#fff", "#FFFFFF", "#FFFFFF80", "rgba(251,241,241,.0698)", "rgba(0, 0, 0, 0.5)"] { assert!(colour_ok(ok), "{ok}"); }
    for bad in ["red", "url(x)", "#GGG", "rgba(0,0,0)", "var(--acc)", "#fff;}body{", "rgb(1,2,3)"] { assert!(!colour_ok(bad), "{bad}"); }
}
#[test] fn language_add_on_cannot_be_en_or_fr() {
    for code in ["en", "fr", "FR", "en"] { assert!(matches!(parse_manifest(&language_with(code)), Err(AddonError::LanguageNotAllowed(_)))); }
    assert!(parse_manifest(&language_with("de")).is_ok());
}
#[test] fn version_order() { assert!("1.10.0".parse::<Version>().unwrap() > "1.9.3".parse().unwrap()); }
```

- [ ] **Step 2: Run** `cargo test -p clipper-addons` — Expected: FAIL (crate/items missing).
- [ ] **Step 3: Implement** the types above. Allowed tokens = every colour custom property of `:root[data-theme="system-light"]` in `app/src/lib/theme.css` except `--shadow*`, `--ic-*`, `--trk-*`, `--stage`, `--on-stage`; keep the list as a `const` in `theme_tokens.rs` with a test that reads `theme.css` (`include_str!("../../../app/src/lib/theme.css")`) and checks every name of the list is declared there and every colour property declared there is either in the list or in the excluded families (keeps them in step). Unknown JSON keys in `addon.json` → `Json` error (`deny_unknown_fields`). Exactly one of `theme`/`sharing`/`language` present, matching `type`.
- [ ] **Step 4: Run** `cargo test -p clipper-addons` — Expected: PASS.
- [ ] **Step 5: Commit** `addons: manifest and theme token rules`.

### Task 2: Archive and signed catalogue

**Files:**
- Create: `crates/clipper-addons/src/archive.rs`, `src/catalogue.rs`, `tests/fixtures/dev.pub`, `tests/fixtures/dev.key`, `tests/fixtures/*.cwaddon` (made by a test helper, not committed binaries: build them in tests with `write_package`)

**Interfaces:**
- Consumes: Task 1 `Manifest`, `parse_manifest`, `AddonError`.
- Produces:
  - `pub struct Package { manifest: Manifest, files: BTreeMap<String, Vec<u8>>, preview: Option<Vec<u8>> }`
  - `pub fn read_package(bytes: &[u8]) -> Result<Package, AddonError>` — limits from Global Constraints; refuses `..`, absolute paths, backslashes, directories-as-files, symlinks, duplicate names (case-insensitive), any file not `addon.json`, `preview.png`, or the one file the type names (`sharing.file` must end `.sxcu` and pass `clipper_upload::sxcu::parse_sxcu`; `language.file` must parse as JSON object of strings ≤ 512 KiB). `preview.png`: PNG signature + IHDR size ≤ 512×320 (use the `png` crate already in the workspace).
  - `pub fn write_package(manifest_json: &str, files: &[(&str, &[u8])]) -> Result<Vec<u8>, AddonError>` (deflate; used by CLI and tests).
  - `pub fn sha256_hex(bytes: &[u8]) -> String`.
  - `pub struct Catalogue { version: u32 /* = 1 */, addons: Vec<CatalogueEntry> }`, `pub struct CatalogueEntry { id, name, name_fr, r#type, version: Version, min_app: Version, size: u64, sha256: String, file: String /* relative to the catalogue */, preview: Option<String>, description, description_fr, author }`.
  - `pub fn verify_catalogue(json: &[u8], minisig: &str, public_key: &str) -> Result<Catalogue, AddonError>` (`minisign-verify`).
  - `pub enum Availability { Install, Installed, Update { from: Version }, NeedsApp(Version) }`; `pub fn availability(entry: &CatalogueEntry, installed: Option<&InstalledAddon>, app: &Version) -> Availability` (an installed `file` add-on → `Installed`, never `Update`).
  - `pub const DEV_PUBLIC_KEY: &str` (contents of `tests/fixtures/dev.pub`, compiled in only with `cfg(any(test, debug_assertions))`); `pub const RELEASE_PUBLIC_KEY: &str` = the dev key too until the user creates theirs (comment `// TODO(user): replace with the real key when publishing`).

- [ ] **Step 1: Failing tests**: `round_trip_package`, `refuses_dot_dot_and_absolute`, `refuses_extra_file`, `refuses_too_many_entries` (65), `refuses_unpacked_over_5mb` (zip bomb: one 6 MB file of zeros), `preview_too_big` (513×320), `sharing_needs_valid_sxcu`, `signed_catalogue_verifies`, `tampered_catalogue_fails` (flip one byte → `Signature`), `min_app_newer_is_incompatible` (entry `min_app` 9.0.0, app 0.1.0 → `NeedsApp`), `file_addon_never_updates`.
- [ ] **Step 2: Run** `cargo test -p clipper-addons` — FAIL.
- [ ] **Step 3: Implement.** Make the dev key pair once with the `minisign` crate in a `#[test] #[ignore] fn make_dev_key()` that writes the two fixture files (empty password); commit the outputs.
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** `addons: package format and signed catalogue`.

### Task 3: The install folder

**Files:** Create `crates/clipper-addons/src/store.rs`.

**Interfaces:**
- Consumes: `Package`, `Manifest`, `Version`.
- Produces:
  - `pub enum Origin { Store, File }` (serde lowercase).
  - `pub struct InstalledAddon { manifest: Manifest, origin: Origin, dir: PathBuf, installed_at: String }`
  - `pub struct AddonStore { root: PathBuf }` with:
    - `pub fn new(root: PathBuf) -> Self` (root = `%APPDATA%\Captuwured\addons`)
    - `pub fn list(&self) -> Vec<InstalledAddon>` (sorted by type then name; a folder whose `addon.json` no longer parses is listed nowhere and logged)
    - `pub fn get(&self, id: &str) -> Option<InstalledAddon>`
    - `pub fn install(&self, package: &Package, origin: Origin) -> Result<InstalledAddon, AddonError>` — unpack into `<id>.part-<random>`, then replace `<id>` (rename old to `<id>.old-<random>`, rename new, delete old); `installed.json` written via a `.part` file then rename. Any failure leaves the previous version in place.
    - `pub fn remove(&self, id: &str) -> Result<(), AddonError>`
    - `pub fn clean_leftovers(&self)` — deletes `*.part-*` / `*.old-*` folders (called at start).
- [ ] **Step 1: Failing tests**: `install_then_list`, `install_new_version_replaces`, `failed_install_keeps_previous_version` (make the target read-only / inject failure through a test hook `fail_after_unpack`), `install_over_store_addon_becomes_file` (origin overwritten to `File`), `remove_deletes_folder_and_entry`, `broken_folder_is_skipped`, `leftovers_are_cleaned`.
- [ ] **Step 2–4:** run (FAIL) / implement / run (PASS) with `cargo test -p clipper-addons`.
- [ ] **Step 5: Commit** `addons: install folder`.

### Task 4: ShareX secret address + Discord webhook add-on source

**Files:**
- Modify: `crates/clipper-upload/src/sxcu.rs` (+ its tests)
- Create: `addons/sharing/discord-webhook/addon.json`, `addons/sharing/discord-webhook/Discord webhook.sxcu`, `addons/sharing/discord-webhook/preview.png`

**Interfaces:**
- Produces: `parse_sxcu` accepts `"RequestURL": "{secret:<field>}"` (the whole value, nothing else around it); `secret_fields`/`fill_secrets` treat it like any secret; after filling, the URL must be `http(s)://` with a host (else `UrlScheme`, message without the value). `split_secrets` of an uploader whose URL is a Discord webhook (`https://discord.com/api/webhooks/…` or `discordapp.com`) replaces the URL by `{secret:webhook_url}` (an imported `.sxcu` with a literal webhook URL is then also protected).
- The `.sxcu`: `Name` "Discord webhook", `DestinationType` "FileUploader", `RequestMethod` POST, `RequestURL` `{secret:webhook_url}`, `Body` MultipartFormData, `FileFormName` `file`, `URL` `{json:attachments[0].url}`, `ErrorMessage` `{json:message}`.

- [ ] **Step 1: Failing tests** in `sxcu.rs`: `secret_request_url_round_trips`, `secret_request_url_must_be_whole` (`https://x/{secret:a}` refused), `filled_url_must_be_http`, `literal_discord_webhook_is_split` (URL replaced, value returned in secrets), `discord_addon_sxcu_parses` (`include_str!` of the add-on file).
- [ ] **Step 2–4:** `cargo test -p clipper-upload` FAIL → implement → PASS.
- [ ] **Step 5: Commit** `upload: secret request address; Discord webhook add-on source`.

### Task 5: Config — add-on themes and `[addons]`

**Files:** Modify `crates/clipper-core/src/config/mod.rs` (+ `edit.rs` tests if writing changes), `app/src-tauri/src/icons.rs`, `app/src-tauri/src/shortcuts.rs`, `app/src-tauri/src/commands/settings.rs`, `app/src/lib/types.ts`, fixtures via `UPDATE_FIXTURES=1`.

**Interfaces:**
- Produces:
  - `Theme` loses `Copy`, gains `Addon { id: String, dark: bool }`; serde as string: built-in names (aliases kept), `addon:<id>:light|dark`; anything else stays an error as now.
  - `impl Theme { pub fn is_dark(&self, windows_dark: bool) -> bool; pub fn icon_theme(&self, windows_dark: bool) -> Theme /* Addon → SystemLight|SystemDark */ }`.
  - `pub struct AddonsConfig { pub check_updates: bool /* true */, pub catalogue: Option<PathBuf>, pub last_check: Option<String> /* local date YYYY-MM-DD */ }`, `Config.addons` (`[addons]`, `serde(default, deny_unknown_fields)`).
  - `pub fn settle_addon_theme(paths: &ConfigPaths, config: Config, installed: &dyn Fn(&str) -> bool, windows_dark: bool) -> Result<(Config, bool /* fell back */), CoreError>`.
  - TS: `export type Theme = 'auto' | 'system-light' | 'system-dark' | 'captuwured-light' | 'captuwured-dark' | `addon:${string}:${'light' | 'dark'}``.
- [ ] **Step 1: Failing tests**: `addon_theme_round_trips` (`theme = "addon:theme-sauge:dark"`), `bad_addon_theme_is_an_error` (`addon:Bad Id:dark`, `addon:x:dim`), `removed_addon_theme_falls_back` (installed → false: config becomes `Theme::first_launch(windows_dark)`, written, `true` returned), `addons_section_defaults`, `icons_of_addon_theme_are_system_icons` in `icons.rs` (`slot(Theme::Addon{dark:true,..}) == 1`).
- [ ] **Step 2–4:** `cargo test -p clipper-core config` and `cargo test -p captuwured icons` FAIL → implement (callers take `&Theme`/clone) → PASS; `UPDATE_FIXTURES=1 cargo test -p captuwured contract` then `npm --prefix app test` PASS.
- [ ] **Step 5: Commit** `config: add-on themes and the [addons] section`.

### Task 6: i18n — reloadable catalogues and add-on languages

**Files:** Modify `app/src-tauri/src/i18n.rs`, `app/src-tauri/src/lib.rs` (init call only, `&[]` for now; Task 7 passes the real list).

**Interfaces:**
- Produces:
  - `Catalogs::load(packs_dir: &Path, addon_packs: &[(String /* code */, PathBuf)]) -> Self` — hand packs first; an add-on pack whose code a hand pack already has is skipped (logged "hidden by languages\<code>.json"); add-on packs never amend `fr`/`en` (refused, logged).
  - `pub fn init(packs_dir: &Path, addon_packs: &[(String, PathBuf)])`, `pub fn reload(packs_dir: &Path, addon_packs: &[(String, PathBuf)])` — `CATALOGS` becomes `RwLock<Arc<Catalogs>>`; `reload` keeps the language in use if it still exists, else falls back to English, and emits nothing itself (the command emits `language-changed` as the settings do today).
  - `pub fn hidden_addon_languages() -> Vec<String>` (codes of add-on packs hidden by a hand pack: shown on the Installed page).
- [ ] **Step 1: Failing tests**: `addon_language_is_added`, `hand_pack_wins_over_addon`, `addon_cannot_amend_french`, `reload_keeps_current_language`, `reload_drops_removed_language_to_english`.
- [ ] **Step 2–4:** `cargo test -p captuwured i18n` FAIL → implement → PASS (also `french_guard`).
- [ ] **Step 5: Commit** `i18n: add-on language packs, reload without restart`.

### Task 7: Add-on uploaders in sharing

**Files:** Modify `app/src-tauri/src/state.rs` (field `addons: AddonStore`, root `<settings dir>\addons`), `app/src-tauri/src/lib.rs` (create it; pass the installed language add-ons to `i18n::init`), `app/src-tauri/src/commands/share.rs` (+ `share/tests.rs`), `app/src/settings/Sharing.svelte`, `app/src/lib/types.ts` (`UploaderView.addon: string | null`).

**Interfaces:**
- Consumes: `AddonStore::list` (Task 3); `i18n::init(packs_dir, addon_packs)` (Task 6, which passed `&[]` until now).
- Produces: `AppState.addons: AddonStore`; `fn addon_uploaders(state: &AppState) -> Vec<(String, Uploader, String /* addon id */)>` reading `<addons>\<id>\<sharing.file>` for every installed `sharing` add-on; `pub(crate) fn addon_language_packs(store: &AddonStore) -> Vec<(String, PathBuf)>` in `app/src-tauri/src/addons.rs` (created here, extended in Task 8).
- Produces: `saved_uploaders` returns hand uploaders + add-on uploaders; a hand uploader with the same name wins (the add-on one is left out, logged). `UploaderView` gains `addon: Option<String>` (the add-on's name). Sharing settings show "Add-on" on such a row and no Remove button (text "Remove it from Add-ons"). Secrets keys stay `uploader/<name>/<field>`.
- [ ] **Step 1: Failing tests**: `addon_uploader_is_listed`, `hand_uploader_wins_over_addon`, `addon_uploader_cannot_be_removed_here` (`share_remove_uploader_impl` → error `error.share.addon_uploader`), contract fixture updated.
- [ ] **Step 2–4:** `cargo test -p captuwured share` FAIL → implement → PASS; `npm --prefix app test` PASS.
- [ ] **Step 5: Commit** `share: uploaders from add-ons`.

### Task 8: Tauri commands — Installed, Store, install, update check

**Files:** Create `app/src-tauri/src/commands/addons.rs`, `app/src-tauri/src/commands/addons/tests.rs`; modify `app/src-tauri/src/addons.rs` (from Task 7), `lib.rs` (register, start-up), `commands/contract.rs` + fixtures, `app/src/lib/api.ts`, `app/src/lib/types.ts`, `app/src/lib/mock.ts`, `app/src/lib/i18n/…` texts, `crates/clipper-core` `Page` gains `Addons`.

**Interfaces:**
- Consumes: Tasks 1–7.
- Produces (all `pub(crate) fn …_impl` testable without Tauri, wrapped by `#[tauri::command]`):
  - `addons_installed() -> InstalledView { addons: Vec<InstalledItem>, updates: u32 }`, `InstalledItem { id, name, r#type, version, origin: "store"|"file", update: Option<String>, in_use: bool, note: Option<String> /* e.g. hidden language */ }`.
  - `addons_store() -> Result<StoreView, String>`, `StoreView { addons: Vec<StoreItem> }`, `StoreItem { id, name, r#type, version, author, description, size, preview: Option<String> /* addon-preview:// URL */, availability: "install"|"installed"|"update"|"needs_app", needs: Option<String> }`; errors carry code `addons.unreachable` (offline/404/missing folder) or `addons.signature`.
  - `addon_install(id: String) -> Result<InstalledItem, String>` (download via `ureq` or read the local folder; check size ≤ 5 MB while reading, SHA-256 against the catalogue, `read_package`, `min_app`, then `AddonStore::install(.., Store)`; reloads i18n for a language).
  - `addons_update_all() -> Result<Vec<InstalledItem>, String>`.
  - `addon_remove(id: String) -> Result<(), String>` — if it is the theme in use: config theme → first launch theme (saved, `config-changed` emitted); a language in use → English.
  - `addon_inspect_file(path: String) -> Result<FileInstallPreview, String>`, `FileInstallPreview { id, name, r#type, version, author, replaces: Option<String> /* name + origin of the installed one */ }` — validates fully, installs nothing.
  - `addon_install_file(path: String) -> Result<InstalledItem, String>` — validates again then installs with `Origin::File`.
  - `addon_theme_tokens(id: String, dark: bool) -> Result<ThemeTokensView, String>`, `ThemeTokensView { base: "system-light"|"system-dark", tokens: BTreeMap<String,String> }`.
  - `addons_themes() -> Vec<ThemeChoice>` for the Appearance grid: built-ins first (`system`, `captuwured` families) then add-on themes, each `{ family_id, name, modes: { light?: ThemeTokensView, dark?: ThemeTokensView } }` (built-ins: tokens read from a Rust const table generated from `theme.css` core tokens — keep it in `addons.rs` with a test comparing to `theme.css`).
  - Event `addons-changed` (payload `InstalledView`) after install/remove/update/check.
  - Start-up: `AddonStore::clean_leftovers()`, `settle_addon_theme` (when it fell back: one toast through the app's existing capture-toast window, text `addons.theme_fallback` "The theme <name> is no longer installed: Captuwured is back to its default theme."), then in a background thread, if `check_updates` and `last_check != today`: fetch catalogue, compute updates, set `last_check`, emit `addons-changed`. No network request otherwise.
  - Protocol `addon-preview://<id>` serving `<root>\<id>\preview.png` for installed ones and the catalogue preview cache (`%LOCALAPPDATA%\Captuwured\addons-cache\<sha>.png`) for store ones.
- [ ] **Step 1: Failing tests** (local catalogue folder made in a tempdir with the dev key, `write_package`): `store_lists_with_availability`, `install_from_local_catalogue`, `hash_mismatch_installs_nothing`, `store_unreachable_keeps_installed` (missing folder → `addons.unreachable`, `addons_installed` still OK), `update_all_installs_newer`, `remove_in_use_theme_resets_config`, `inspect_file_reports_replacement`, `file_install_of_reserved_type_is_refused`, `update_check_runs_once_a_day` (clock injected), `no_request_when_check_updates_off`, contract fixtures for every view.
- [ ] **Step 2–4:** `cargo test -p captuwured addons` FAIL → implement → PASS; `UPDATE_FIXTURES=1 cargo test -p captuwured contract`; `npm --prefix app test` PASS.
- [ ] **Step 5: Commit** `app: add-on commands, catalogue and update check`.

### Task 9: Front — Add-ons pages and navigation

**Files:** Create `app/src/addons/Installed.svelte`, `Store.svelte`, `InstallFileDialog.svelte`, `addons.ts`, `addons.test.ts`; modify `app/src/main/nav.ts`, `nav.test.ts`, `Shell.svelte`, `app/src/lib/AppFrame.svelte` (badge on an entry: `NavEntry.badge?: number`), i18n catalogues.

**Interfaces:**
- Consumes: Task 8 commands/types (`api.ts`: `addonsInstalled`, `addonsStore`, `addonInstall`, `addonsUpdateAll`, `addonRemove`, `addonInspectFile`, `addonInstallFile`, `pickAddonFile` (filter `*.cwaddon`)).
- Produces: `Route.page` accepts `'addons'` with `addons?: 'installed' | 'store'`; nav: entry `t('addons.title')` (icon `puzzle`, add to `Icon.svelte`), `bottom: true`, placed before Settings, children Installed / Store always shown, `badge` = updates count when > 0.
- Behaviour (mockup `.superpowers/brainstorm/boutique-1797517463/content/addons-v2.html`):
  - Installed: header buttons "Update all (n)" (hidden when 0) and "Install from a file…"; one row per add-on (swatch or preview, name, tag Store / Not verified, type · version · state, Update, Remove). Empty state: "No add-ons yet" + button "Open the store".
  - Store: tabs Themes / Styles / Sharing / Tools / Languages; Styles and Tools show "Coming later" when empty; grid of tiles (preview, name, type, Install / Installed ✓ / Update / "Needs Captuwured x.y" disabled); loading state; error state with Retry: `addons.unreachable` → "The store is not available right now. Check your connection, or try again later."; `addons.signature` → "The store's list could not be verified. Nothing was installed."
  - InstallFileDialog: title "Install an add-on that is not verified?", body names the add-on, author and version and says: "This add-on does not come from the Captuwured store. It has not been checked by Raidtech. Install it only if you trust its author." With `replaces`: extra line "It replaces <name> (<origin>)." Buttons "Install" (danger style) / "Cancel". `Escape` cancels; focus starts on Cancel.
- [ ] **Step 1: Failing tests** (`addons.test.ts`, `nav.test.ts`): `nav shows Add-ons with its badge`, `badge hidden at 0`, `Store shows the retry message` (mock rejects `addons.unreachable`), `needs-app tile is disabled`, `file dialog focuses Cancel and Escape cancels`, `Update all hidden without updates`.
- [ ] **Step 2–4:** `npm --prefix app test` FAIL → implement → PASS; `npm --prefix app run check` clean.
- [ ] **Step 5: Commit** `front: Add-ons pages and navigation`.

### Task 10: Front — Appearance grid and add-on themes on screen

**Files:** Create `app/src/settings/Appearance.svelte`, `ThemeGrid.svelte`, `MiniApp.svelte`; modify `app/src/settings/App.svelte` (section `appearance`, icon `brush`, after General), `General.svelte` (theme row removed), `app/src/lib/theme.ts` (+ `theme.test.ts`), `app/public/theme-boot.js`, i18n catalogues.

**Interfaces:**
- Consumes: `addons_themes`, `addon_theme_tokens` (Task 8), `Theme` (Task 5).
- Produces:
  - `theme.ts`: `startTheme(initial, tokens?: ThemeTokensView)`; for an `addon:` theme it sets `data-theme` to `tokens.base` and each token with `document.documentElement.style.setProperty`; switching back to a built-in clears them. `rememberTheme` also stores `captuwured.theme.tokens` (JSON `ThemeTokensView`) for add-on themes and removes it otherwise.
  - `theme-boot.js`: accepts `addon:` settings when `captuwured.theme.tokens` parses, applying base + tokens before first paint; otherwise as today.
  - `ThemeGrid`: four tiles per row (mockup `apparence-picker.html` variant A): a family tile = `MiniApp` light and dark side by side + `Segmented` Light / Dark; one-mode family shows "Dark only"/"Light only"; selected tile outlined with `--acc` and ✓; keyboard: tiles are a radio group (arrow keys move, Space/Enter choose). Style grid: one tile "Windows 11" selected (no store link anywhere on this page).
  - `MiniApp`: pure CSS drawing from a `tokens` prop (`--mica`, `--card`, `--acc`, `--tx`), no images.
  - `General.svelte` gains a toggle row "Check for add-on updates" (`form.addons.check_updates`, description "Once a day at most, when Captuwured starts. Off: Captuwured only goes online when you open the store.").
- [ ] **Step 1: Failing tests**: `theme.test.ts` — `addon theme sets base and tokens`, `built-in clears addon tokens`, `remembered addon theme restores tokens`; `ThemeGrid` — `choosing dark of a family sets addon:<id>:dark`, `one-mode family has no switch`, `arrow keys move between tiles`.
- [ ] **Step 2–4:** `npm --prefix app test` FAIL → implement → PASS; `npm --prefix app run check`.
- [ ] **Step 5: Commit** `front: Appearance grid and add-on themes`.

### Task 11: CLI and the add-on repository (themes, Discord, docs, dev catalogue)

**Files:** Create `crates/clipper-cli/src/addon.rs`; modify `crates/clipper-cli/src/main.rs`, `Cargo.toml` of the CLI; create `addons/README.md`, `addons/themes/<id>/addon.json` + `preview.png` for each kept palette, `addons/languages/` (none shipped yet: the README explains; one test pack `addons/languages/test-xx` is a fixture only, not in the catalogue), `.gitignore` (`addons/catalogue-dev/`).

**Interfaces:**
- Consumes: `clipper-addons` (all), `minisign`.
- Produces:
  - `clipper-cli addon check <folder|file.cwaddon>` — runs `parse_manifest` + `read_package` (packing a folder in memory first); prints `OK <id> <version>` or each problem, exit 1.
  - `clipper-cli addon pack <folder> [--out <dir>]` → `<id>-<version>.cwaddon`.
  - `clipper-cli addon publish <addons-root> --out <dir> --key <secret-key-file>` — checks every add-on, packs, writes `catalogue.json` (entries sorted by type then id) and `catalogue.json.minisig`; prompts for the key password on the console (empty allowed for the dev key).
  - `clipper-cli addon theme-from-palette <palettes.json> <palette-id>… --out <addons/themes>` — writes theme add-on folders. Derivation: `ground`→`--mica`/`--main`, card/sub/dialog from `ground` lightened (light) or lifted (dark) by fixed steps, `main`→`--tx`, `--mut`/`--dim` = `main` mixed toward ground at 25 % / 45 %, `accent`→`--acc`, `--on-acc` = `ground` if contrast(acc, ground) ≥ 4.5 else `main`, `--logo` = `main`, `--logo-arc` = `support`, `--logo-acc` = `accent`. A palette whose accent-on-ground contrast is < 3.0 is skipped with a message. Families: palettes sharing a `name` stem with a light and a dark scheme become one two-mode theme; others are one-mode. `preview.png` drawn as a 512×320 mini app (the `png` crate).
  - Generated now: every palette of `docs/design/palettes.json` and `palettes-64.json` that passes, ids `theme-<palette-id>`, version `1.0.0`, `min_app` = workspace version.
  - `addons/README.md` (English, with a French summary at the top): format, types, token list (required/optional/never), limits, `clipper-cli addon check`, hand install and its warning, how to propose (pull request), how the user publishes.
- [ ] **Step 1: Failing tests** in `addon.rs`: `pack_then_check`, `publish_writes_signed_catalogue` (verify with `verify_catalogue` + dev public key), `theme_from_palette_tokens` (rec → `--acc` `#E5322D`, required tokens present, all colours valid), `low_contrast_palette_is_skipped`.
- [ ] **Step 2–4:** `cargo test -p clipper-cli addon` FAIL → implement → PASS.
- [ ] **Step 5:** Generate: `cargo run -p clipper-cli -- addon theme-from-palette docs/design/palettes.json --all --out addons/themes` (and `palettes-64.json`), then `cargo run -p clipper-cli -- addon publish addons --out addons/catalogue-dev --key crates/clipper-addons/tests/fixtures/dev.key`. Expected: `catalogue.json` with the themes + Discord webhook, signature verifies.
- [ ] **Step 6: Commit** `addons: CLI, theme add-ons from the palettes, developer doc`.

### Task 12: End to end in the real app + test sheet

**Files:** Create `docs/benchmarks/2026-12-plan-14.md`, `docs/superpowers/plans/2026-12-17-plan-14-suivi.md`.

- [ ] **Step 1:** Set `[addons] catalogue = "X:\\Dev\\Raidtech Clipper\\addons\\catalogue-dev"` in a dev config, run the app (`run` skill / launch config), and check: Store lists themes and Discord webhook; install a two-mode theme, pick it in Appearance (light and dark), restart (no flash of another theme); install Discord webhook, paste a webhook address in Sharing; badge after bumping a theme to 1.0.1 and re-publishing, Update all; hand install a `.cwaddon` (warning, "Not verified"); remove the theme in use (falls back, says so); catalogue folder renamed → Store shows the retry message.
- [ ] **Step 2:** Full suites: `cargo test --workspace`, `npm --prefix app test`, `npm --prefix app run check`. Expected: all green.
- [ ] **Step 3:** Write the test sheet for the user (French, like the earlier sheets): the Step 1 checks in the installed build, plus a real Discord webhook share.
- [ ] **Step 4: Commit** `docs: plan 14 test sheet and follow-up`.
