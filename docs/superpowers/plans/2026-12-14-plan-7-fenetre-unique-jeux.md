# Plan 7 : fenêtre unique, jeux — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:**
- tout s'ouvre dans **une seule fenêtre** : Bibliothèque, Jeux, Éditeur, Réglages ;
- sous « Bibliothèque », des sous-entrées **Tout**, **Clips**, **Screenshots** et **Jeux** ;
- une page **Jeux** en tuiles, façon Fireshare ;
- **« Attribuer à un jeu… »** pour ranger un média (ou plusieurs) sous un autre jeu.

**Architecture:**
- **Rust (app)** : la fenêtre `main` (page `index.html`) remplace les trois fenêtres. Tout ce qui ouvrait une fenêtre la
  montre et lui envoie `app-navigate` vers une page. Les nettoyages faits à la destruction de la fenêtre de l'éditeur ou
  des réglages se font en quittant la page, et tous à la destruction de `main`.
- **Front** : une seule page, `src/main/`. `Shell.svelte` porte le cadre (`AppFrame`) et la navigation (`nav.ts`, pur et
  testé). Les trois `App.svelte` deviennent des pages sans cadre. La bibliothèque reste montée (cachée) quand on la
  quitte, pour garder défilement et sélection.
- **`clipper-library`** gagne `assign_game` : déplacement dans le dossier du jeu, avec la règle de renommage ci-dessous.
- **Jaquettes** : copiées dans `%APPDATA%\Raidtech Clipper\covers\` et servies par le protocole `thumb` existant (pas de
  changement de CSP).

**Tech Stack:** Rust 2024, Tauri 2, `rusqlite` ; front Svelte 5, TypeScript, Vitest.

**Spec:** les décisions de l'utilisateur du 2026-12-14, reprises dans « Décisions » ci-dessous (pas de document de spec à
part). Pour l'apparence : `app/src/lib/theme.css` et les pages existantes ; la page Jeux s'inspire de la page « Games »
de Fireshare (tuiles larges en 3 colonnes, image plein cadre, nom du jeu dessus).

**Exécution :**
- Sous-agents, **Opus** partout ; **(Fable)** sur la T4 (cycle de vie des fenêtres, threads, `PICKER`).
- Branche `plan-7-fenetre-unique` créée depuis `main`.
- Le dossier de travail contient des changements de logo non commités de l'utilisateur
  (`app/src-tauri/icons/*`, `icons.rs`, `Logo.svelte`, `theme.css`…) : **ne jamais les ajouter à un commit**, ne les
  modifier que si une tâche l'exige (`git add` fichier par fichier).

**Hors périmètre :** jaquettes téléchargées (SteamGridDB…), retenir l'exécutable pour les prochains clips, plusieurs
fenêtres de l'éditeur, glisser-déposer vers un jeu.

## Décisions

1. **Fenêtre unique, éditeur compris.** Quitter la page Éditeur ferme sa session (comme fermer sa fenêtre aujourd'hui) ;
   un export en cours continue. « Fermer » de l'éditeur ramène à la Bibliothèque.
2. **Attribuer à un jeu.** Le fichier part dans le dossier du jeu choisi (existant ou nouveau). Son nom prend le nom du
   nouveau jeu **seulement s'il porte encore le nom d'origine** `<ancien jeu> AAAA-MM-JJ HH-MM-SS` (suivi ou non de
   suffixes ` (édité)`, ` (vertical)`, ` (Discord)`, ` (n)`). Un nom changé par l'utilisateur est gardé tel quel.
3. **Tuiles de la page Jeux** : la miniature du média le plus récent du jeu (un clip de préférence, sinon une capture),
   ou une image choisie sur le disque (clic droit « Changer l'image… », « Image par défaut »). Rien en ligne.
4. **Sous-menus de la Bibliothèque** : Tout, Clips, Screenshots (le filtre Type, gardé en phase dans les deux sens), et
   Jeux (la page des tuiles). Un clic sur une tuile ouvre la Bibliothèque filtrée sur ce jeu.

## Global Constraints

- **Textes en français** dans l'UI ; journaux et détails techniques en anglais (comme avant).
- **Un fichier n'est jamais écrasé** : déplacements par `rename_no_replace`, nom libre ` (2)`, ` (3)`… si pris.
- **Lien de partage et état d'envoi** d'un média gardés quand il change de jeu (on met à jour la ligne, on ne la
  supprime pas).
- **Fenêtre** `main` : titre `Raidtech Clipper`, taille 1280×820, minimum 960×600 (le minimum de l'éditeur).
- **Pas de nouvelle dépendance** (front ou Rust).
- **Commandes Tauri** : chaque `#[tauri::command]` enveloppe un `*_impl` testé sans runtime (`commands::testing`), et
  `commands/contract.rs` + `lib/fixtures/*.json` + `mock.ts` + `types.ts` suivent chaque nouveau type
  (`UPDATE_FIXTURES=1`).
- **Raccourcis existants** gardés : Ctrl+S des réglages et les touches de l'éditeur ne valent que sur leur page ; ceux
  de la bibliothèque (E, P, F2, Suppr, Ctrl+A, Échap, Ctrl +/−/0) seulement quand la Bibliothèque est affichée.

## Review Focus

1. **Quitter les Réglages avec des modifications non enregistrées** : demander « Quitter sans enregistrer ? »
   (Annuler / Quitter) au lieu de les perdre en silence — T5.
2. **Une capture de touche en cours** dans les Réglages quand on change de page : les raccourcis globaux sont rétablis
   (`hotkeysSuspend(false)`) — T4 (Rust) et T5 (front).
3. **Attribuer au même jeu** (ou à un nom qui ne diffère que par la casse d'un dossier existant) : aucun déplacement
   pour le même dossier ; le dossier existant est réutilisé (`Arc raiders` → `ARC Raiders` existant) — T1.
4. **Fichier verrouillé** (ouvert par l'éditeur, un lecteur, un partage en cours) : ce média reste où il est, les autres
   partent, et l'utilisateur voit lesquels sont restés et pourquoi — T1, T2, T3.
5. **« Afficher dans la bibliothèque »** depuis l'éditeur ou une notification alors que la page affichée est autre : la
   fenêtre passe sur la Bibliothèque et sélectionne le média (comme `library-select` aujourd'hui) — T4, T5.

---

### Task 1: `assign_game` dans `clipper-library`

**Files:**
- Modify: `crates/clipper-library/src/db.rs`, `crates/clipper-library/src/relocate.rs` (rendre
  `rename_to_free_name` `pub(crate)`), `crates/clipper-library/src/lib.rs` (exports)
- Create: `crates/clipper-library/src/assign.rs`
- Test: `crates/clipper-library/tests/assign.rs`, tests unitaires dans `assign.rs`

**Interfaces:**
- Produces:
  - `pub fn reassigned_name(file_name: &str, old_game: &str, new_game: &str) -> String` (dans `assign.rs`) : le nom de
    fichier dans le nouveau jeu (décision 2). Comparaison de l'ancien préfixe sans tenir compte de la casse ;
    `new_game` déjà nettoyé.
  - `pub struct AssignReport { pub moved: Vec<MediaItem>, pub kept: Vec<(i64, String)> }` (raison en anglais, comme
    `RecycleReport`).
  - `impl Library { pub fn assign_game(&mut self, ids: &[i64], game: &str) -> Result<AssignReport, LibraryError> }`.

- [ ] **Step 1: Write the failing tests** (unitaires dans `assign.rs`)

```rust
#[test] fn a_default_name_takes_the_new_game() {
    assert_eq!(reassigned_name("Bureau 2026-12-14 10-00-00.mp4", "Bureau", "ARC Raiders"),
               "ARC Raiders 2026-12-14 10-00-00.mp4");
}
#[test] fn the_suffixes_stay() {
    assert_eq!(reassigned_name("Bureau 2026-12-14 10-00-00 (édité) (2).mp4", "Bureau", "Jeu X"),
               "Jeu X 2026-12-14 10-00-00 (édité) (2).mp4");
    assert_eq!(reassigned_name("bureau 2026-12-14 10-00-00 (Discord).mp4", "Bureau", "Jeu X"),
               "Jeu X 2026-12-14 10-00-00 (Discord).mp4");
}
#[test] fn a_name_the_user_changed_is_kept() {
    for name in ["Mon ace.mp4", "Bureau ace 2026-12-14 10-00-00.mp4", "Bureau 2026-12-14 10-00-00 ace.mp4",
                 "Autre 2026-12-14 10-00-00.png"] {
        assert_eq!(reassigned_name(name, "Bureau", "Jeu X"), name);
    }
}
```

Intégration (`tests/assign.rs`, avec les helpers des autres tests de la crate) :
- `moves_into_an_existing_or_new_folder` : deux médias de `Bureau` vers `ARC Raiders` (nouveau) : fichiers dans
  `root\ARC Raiders\`, noms renommés, `game == "ARC Raiders"`, `Bureau\` supprimé s'il est vide, `moved.len() == 2`.
- `keeps_the_share_link` : un média avec `share_url` et `upload_status` le garde après le déplacement.
- `reuses_a_folder_whatever_its_case` : dossier `ARC Raiders` existant, `assign_game(.., "arc raiders")` → fichier
  dans `ARC Raiders\`, `game == "ARC Raiders"`.
- `same_game_moves_nothing` : `assign_game(ids, "Bureau")` sur des médias de `Bureau` → `moved` contient les items
  inchangés, aucun fichier déplacé.
- `a_taken_name_gets_a_number` : le nom cible existe déjà → ` (2)`.
- `a_locked_file_stays` : un fichier ouvert sans `FILE_SHARE_DELETE` (`std::fs::File::open` puis le garder ouvert
  suffit sous Windows) → dans `kept`, les autres déplacés.
- `refuses_an_invalid_game` : `assign_game(ids, "  ")` → `Err(LibraryError::InvalidName)`, rien ne bouge.
- `an_unknown_id_is_kept` : id absent → dans `kept` avec `"no media with id …"`.

- [ ] **Step 2: Run** `cargo test -p clipper-library assign` — Expected: FAIL (non défini).

- [ ] **Step 3: Implement** `reassigned_name` puis `assign_game` :
  - jeu nettoyé par `clipper_core::library::clean_name` (`None` → `InvalidName`) ;
  - dossier cible : un dossier existant de la racine dont le nom égale le jeu sans tenir compte de la casse, sinon
    `media_dir(root, game)` créé ;
  - pour chaque id : même dossier → item tel quel dans `moved` ; sinon `rename_to_free_name(from, dir.join(nom))`,
    puis `set_paths` (game = dossier parent), puis suppression du dossier source s'il est vide (jamais la racine) ;
  - une erreur d'E/S sur un fichier → `kept`, on continue.

- [ ] **Step 4: Run** `cargo test -p clipper-library` — Expected: PASS.

- [ ] **Step 5: Commit** `feat(bibliothèque): attribuer des médias à un autre jeu (clipper-library)`

### Task 2: commande `library_assign_game`

**Files:**
- Modify: `app/src-tauri/src/commands/library.rs`, `app/src-tauri/src/lib.rs` (enregistrement),
  `app/src-tauri/src/commands/contract.rs`, `app/src/lib/types.ts`, `app/src/lib/api.ts`, `app/src/lib/mock.ts`,
  `app/src/lib/fixtures/` (régénérées)

**Interfaces:**
- Consumes: `Library::assign_game`, `AssignReport` (T1).
- Produces:
  - Rust : `library_assign_game(app, state, ids: Vec<i64>, game: String) -> Result<AssignResult, String>` ;
    `AssignResult { moved: Vec<MediaItem>, kept: Vec<KeptMedia> }` (`KeptMedia { id, reason }`, le type que
    `library_delete` renvoie déjà ; sinon le créer à l'identique).
  - Après coup : `LIBRARY_CHANGED` avec `updated = moved` (`reset: false`, `root_missing: None`).
  - Erreurs en français : `InvalidName` → « Ce nom de jeu n'est pas valide ».
  - TS : `libraryAssignGame(ids: number[], game: string): Promise<AssignResult>`.

- [ ] **Step 1: Write the failing tests** (dans `commands/library.rs`, avec `state_with_library` et `Recorder`) :
  `assign_game_moves_and_tells_the_library` (un `library-changed` dont `updated` porte le nouveau `game`) et
  `assign_game_refuses_an_invalid_name` (message exact « Ce nom de jeu n'est pas valide », aucun événement).
- [ ] **Step 2: Run** `cargo test -p raidtech-clipper assign_game` — Expected: FAIL.
- [ ] **Step 3: Implement** `library_assign_game_impl` + la commande ; types et fixture du contrat ; `api.ts` ;
  `mock.ts` (déplace dans le jeu en mémoire, émet `library-changed`).
- [ ] **Step 4: Run** `cargo test -p raidtech-clipper` puis `npm --prefix app test` — Expected: PASS (contrat
  compris).
- [ ] **Step 5: Commit** `feat(app): commande library_assign_game`

### Task 3: « Attribuer à un jeu… » dans la bibliothèque

**Files:**
- Create: `app/src/library/AssignGameDialog.svelte`
- Modify: `app/src/library/actions.ts` (+ `actions.test.ts`), `app/src/library/App.svelte`

**Interfaces:**
- Consumes: `libraryAssignGame` (T2), `games: GameCount[]` déjà chargés par la page, `hasForbiddenCharacter`
  (`lib/format.ts`).
- Produces: l'action `'assign'` dans `Action` (`actions.ts`), disponible pour une sélection d'un ou plusieurs médias.

- [ ] **Step 1: Write the failing test** (`actions.test.ts`) : `actionsFor([clip, screenshot])` contient `'assign'` ;
  ordre du menu : après `rename`.
- [ ] **Step 2: Run** `npm --prefix app test -- actions` — Expected: FAIL.
- [ ] **Step 3: Implement** :
  - menu : « Attribuer à un jeu… », icône `game`, sur la sélection ; bouton du même nom (icône `game`) dans la barre de
    la sélection, avant « Renommer » ;
  - dialogue sur le modèle de `RenameDialog.svelte` : titre « Attribuer à un jeu », champ « Jeu » avec `<datalist>`
    des jeux existants, pré-rempli vide, texte d'aide « Un nouveau nom crée le jeu. Les noms que vous avez changés sont
    gardés. », bouton « Attribuer » désactivé si vide ou si `hasForbiddenCharacter` (message « Ces caractères ne sont
    pas permis : \ / : * ? " < > | ») ;
  - résultat : `absorb({ updated: moved, … })` comme `rename`, puis `loadGames()` ; `kept` non vide → l'avis
    existant `kept` (titre « Certains fichiers n'ont pas été déplacés. », texte « Ils sont restés dans leur jeu. ») ;
  - le média reste sélectionné et focalisé ; le jeu replié qui le reçoit est déplié.
- [ ] **Step 4: Run** `npm --prefix app run check` et `npm --prefix app test` — Expected: PASS ; vérifier dans le
  navigateur (serveur `front`, données factices) : attribuer deux clips de « Bureau » à un nouveau jeu.
- [ ] **Step 5: Commit** `feat(bibliothèque): « Attribuer à un jeu… »`

### Task 4 (Fable): une seule fenêtre côté Rust

**Files:**
- Modify: `app/src-tauri/src/windows.rs`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/tray.rs`,
  `app/src-tauri/src/commands/engine.rs`, `app/src-tauri/src/commands/editor.rs`,
  `app/src-tauri/src/commands/library.rs`, `app/src-tauri/src/editor.rs` (si besoin),
  `app/src-tauri/capabilities/default.json`, `app/src-tauri/src/commands/contract.rs`
- Delete: `app/src-tauri/capabilities/editor.json`

**Interfaces:**
- Produces:
  - `pub enum Page { Library, Games, Editor, Settings }` (serde `snake_case`, dans `windows.rs`) ; `WindowKind` et
    `WindowSpec` disparaissent au profit d'une spec unique `MAIN` (label `"main"`, page `"index.html"`, titre
    `"Raidtech Clipper"`, 1280×820, min 960×600).
  - `pub fn open(app: &AppHandle, page: Page) -> tauri::Result<()>` : crée ou montre/restaure/focalise `main`, retient
    `page` (`AppState::pending_page: Mutex<Option<Page>>`), puis émet `app-navigate` `{ page }`.
    `open_or_report(app, page)` et `open_later(app, page)` gardent leur rôle.
  - Commande `app_pending_page() -> Option<Page>` : la page demandée avant que la page web écoute (prise une fois,
    comme `library_pending_select`).
  - Commande `open_window(page: Page)` (remplace `WindowName`) ; front : `openPage(page)`.
  - Commande `editor_leave()` : `editor::window_closed(&state)` (session fermée, `pending = None`) ; un export
    continue.
  - `editor_open(id)` : `open(app, Page::Editor)` puis `editor-load` comme avant. `editor_load` ne regarde plus si une
    fenêtre `editor` existe : seul `pending` compte (`EDITOR_CLOSED` si `None`).
  - `library_show(id)` : `open(app, Page::Library)` puis `library-select` comme avant.
  - `on_window_event` : `main` détruite → `ThumbPool::cancel_pending`, `library_window_closed`,
    `editor::window_closed_since(generation)` (lue tout de suite, comme aujourd'hui), puis `PICKER.window_destroyed()`
    et `PICKER.lift(…)` sur un thread. `PICKER.window_opened()` à la création de `main`.
  - Menu de la zone de notification : « Ouvrir la bibliothèque » → `Page::Library`, « Réglages… » →
    `Page::Settings` ; clic gauche et instance unique → `Page::Library` ; config illisible au démarrage →
    `Page::Settings`.
  - `capabilities/default.json` : `"windows": ["main"]` (permissions inchangées, pas de `allow-close`).
- [ ] **Step 1: Write the failing tests** (dans `windows.rs` et `commands/*`) :
  - `the_main_window` (la spec `MAIN` ci-dessus) ; `the_windows_are_those_of_the_capabilities` → `["main"]` ;
    `only_the_editor_may_close_itself` supprimé ;
  - `open_remembers_the_page` via une fonction pure `fn remember(state: &AppState, page: Page)` /
    `app_pending_page_impl` : prise une fois, puis `None` ;
  - `editor_load_without_window_still_loads` : `editor_open_impl` puis `editor_load_impl` réussit sans fenêtre ;
    `editor_leave_closes_the_session` : après `editor_leave_impl`, `editor_load_impl` → `EDITOR_CLOSED` ;
  - les tests `PICKER` existants restent verts.
- [ ] **Step 2: Run** `cargo test -p raidtech-clipper` — Expected: FAIL.
- [ ] **Step 3: Implement** ; contrat (`Page` dans les fixtures, `types.ts` : `export type Page = 'library' | 'games' |
  'editor' | 'settings'`, `WindowKind` retiré) ; `api.ts` : `openPage`, `appPendingPage`, `onAppNavigate`,
  `editorLeave` (le front qui appelait `openWindow` est adapté en T5).
- [ ] **Step 4: Run** `cargo test -p raidtech-clipper` et `cargo clippy -p raidtech-clipper -- -D warnings` —
  Expected: PASS.
- [ ] **Step 5: Commit** `feat(app): une seule fenêtre (côté Rust)`

### Task 5: le shell du front et les pages

**Files:**
- Create: `app/index.html`, `app/src/main/main.ts`, `app/src/main/Shell.svelte`, `app/src/main/nav.ts`,
  `app/src/main/nav.test.ts`
- Modify: `app/src/lib/AppFrame.svelte` (sous-entrées), `app/src/library/App.svelte`,
  `app/src/settings/App.svelte`, `app/src/editor/App.svelte`, `app/src/settings/HotkeyPicker.svelte` (si besoin),
  `app/src/lib/mock.ts`, `app/vite.config.ts`
- Delete: `app/library.html`, `app/settings.html`, `app/editor.html`, `app/src/library/main.ts`,
  `app/src/settings/main.ts`, `app/src/editor/main.ts`

**Interfaces:**
- Consumes: `openPage`, `appPendingPage`, `onAppNavigate`, `editorLeave` (T4).
- Produces (`nav.ts`) :
  - `export type Route = { page: Page; kind: MediaKind | null }` (`kind` : sous-entrée de la Bibliothèque) ;
  - `export function navEntries(route: Route, settingsSections: NavEntry[] | null): NavEntry[]` : Bibliothèque (enfants
    Tout, Clips, Screenshots, Jeux), Éditeur, puis Réglages en bas (enfants : les sections des Réglages, seulement
    quand la page Réglages est affichée) ;
  - `NavEntry` gagne `children?: NavEntry[]` (rendues en retrait, 32 px, sous leur parent ; parent actif quand un
    enfant l'est).
  - Pages : `library/App.svelte`, `settings/App.svelte`, `editor/App.svelte` perdent leur cadre et reçoivent
    `active: boolean` et, pour la bibliothèque, `kind` lié (`bind:`) au filtre Type.
- [ ] **Step 1: Write the failing tests** (`nav.test.ts`) :
  - `navEntries({page:'library', kind:'clip'}, null)` : « Bibliothèque » actif, enfant « Clips » actif, Réglages en
    bas sans enfants ;
  - `navEntries({page:'settings', kind:null}, sections)` : « Réglages » actif avec les sections pour enfants ;
  - `navEntries({page:'games', kind:null}, null)` : enfant « Jeux » actif.
- [ ] **Step 2: Run** `npm --prefix app test -- nav` — Expected: FAIL.
- [ ] **Step 3: Implement** :
  - `main.ts` : le thème comme les anciens `main.ts` (`startTheme`, `settingsGet`, `onConfigChanged`), puis `Shell` ;
    les props initiales des Réglages (`initial`) chargées par la page Réglages à son montage ;
  - `Shell.svelte` : `AppFrame` + `navEntries` ; route initiale `appPendingPage() ?? 'library'` ; `onAppNavigate`
    change de page ; la Bibliothèque reste montée (`hidden` quand inactive), Éditeur et Réglages montés seulement
    quand affichés ;
  - quitter l'Éditeur → `editorLeave()` (après le `flushSave()` existant) ; « Fermer » → page Bibliothèque ;
  - quitter les Réglages avec des modifications → dialogue « Quitter sans enregistrer ? » (texte : « Vos
    modifications des réglages seront perdues. », boutons « Annuler » et « Quitter ») ; le `HotkeyPicker` démonté
    appelle `suspend(false)` (déjà dans son `onDestroy`) ;
  - raccourcis : chaque page n'écoute le clavier que quand `active` ;
  - liens internes : `openWindow('settings')` → `openPage('settings')`, etc. ;
  - `mock.ts` : `open_window` et `editor_open` émettent `app-navigate` au lieu d'ouvrir une fenêtre ;
  - `vite.config.ts` : une seule entrée `index.html` ;
  - l'en-tête propre de l'éditeur (`.tb` avec le logo) disparaît : le titre « Éditeur — <clip> » passe en tête de page.
- [ ] **Step 4: Run** `npm --prefix app run check`, `npm --prefix app test`, `npm --prefix app run build` —
  Expected: PASS. Dans le navigateur (`http://localhost:1420/`) : passer de page en page, Éditer un clip, Fermer,
  Réglages modifiés puis Bibliothèque → le dialogue.
- [ ] **Step 5: Commit** `feat(app): une seule fenêtre, navigation par pages`

### Task 6: page Jeux et jaquettes

**Files:**
- Create: `app/src-tauri/src/covers.rs`, `app/src/games/GamesPage.svelte`, `app/src/games/tiles.ts`,
  `app/src/games/tiles.test.ts`
- Modify: `app/src-tauri/src/protocol.rs`, `app/src-tauri/src/commands/library.rs`, `app/src-tauri/src/lib.rs`,
  `contract.rs`, `types.ts`, `api.ts`, `mock.ts`, fixtures, `app/src/main/Shell.svelte`

**Interfaces:**
- Consumes: `Library::games`, `Library::list` ; `Shell`, `Route` (T5) ; `thumbUrl`.
- Produces:
  - `covers.rs` : dossier `%APPDATA%\Raidtech Clipper\covers` (`state.paths.dir.join("covers")`) ;
    `fn cover_key(game: &str) -> String` = hex de `game.to_lowercase()` en UTF-8 ;
    `fn set_cover(dir, game, source: &Path) -> Result<Cover, String>` (png, jpg, jpeg, webp ; au plus 10 Mo ; copie
    sous `<clé>.<ext>`, remplace l'ancienne) ; `fn clear_cover(dir, game)` ; `fn cover_of(dir, game) -> Option<Cover>`
    avec `Cover { key: String, mtime_ms: i64 }`.
  - Protocole `thumb` : chemin `cover/<clé>-<mtime_ms>` → le fichier, bon `Content-Type`, 404 si absent ou périmé
    (même règle que les miniatures).
  - Commandes : `library_game_tiles() -> Vec<GameTile>` avec `GameTile { game, count, bytes, latest:
    Option<MediaItem>, cover: Option<Cover> }` (`latest` : le clip le plus récent, sinon la capture la plus récente) ;
    `library_set_cover(game, path)`, `library_clear_cover(game)`.
  - TS : `coverUrl(cover)` (`convertFileSrc('cover/<key>-<mtime>', 'thumb')`) ; `tiles.ts` :
    `tileImage(tile): string | null` (jaquette, sinon miniature de `latest`, sinon `null`).
- [ ] **Step 1: Write the failing tests** :
  - Rust (`covers.rs`) : `a_cover_is_copied_and_replaced`, `refuses_other_files` (`.gif` → « Choisissez une image PNG,
    JPEG ou WebP. » ; > 10 Mo → « Cette image dépasse 10 Mo. »), `the_key_ignores_case` ;
    (`protocol.rs`) `serves_a_cover`, `a_stale_cover_is_404` ;
    (`commands/library.rs`) `game_tiles_prefer_the_latest_clip`.
  - TS (`tiles.test.ts`) : jaquette avant miniature ; pas de `latest` ni de jaquette → `null`.
- [ ] **Step 2: Run** `cargo test -p raidtech-clipper cover` et `npm --prefix app test -- tiles` — Expected: FAIL.
- [ ] **Step 3: Implement** :
  - `GamesPage.svelte` : en-tête « Jeux » ; champ « Rechercher un jeu » ; grille
    `repeat(auto-fill, minmax(340px, 1fr))`, tuiles 16/9 à coins de 8 px, image `object-fit: cover`, dégradé sombre en
    bas, nom du jeu (20 px, gras) et « N éléments · taille » ; sans image : fond `--sub` et icône `game` ;
  - clic ou Entrée → page Bibliothèque filtrée sur le jeu (`filters.game`, sous-entrée « Tout ») ;
  - clic droit ou touche menu → `ContextMenu` : « Changer l'image… » (`dialog` open, filtres image), « Image par
    défaut » (seulement s'il y a une jaquette), « Afficher dans la bibliothèque » ;
  - rechargée sur `library-changed` (débounce 500 ms).
- [ ] **Step 4: Run** `cargo test -p raidtech-clipper`, `npm --prefix app run check`, `npm --prefix app test` —
  Expected: PASS ; dans le navigateur : tuiles, filtre par jeu, jaquette factice du mock.
- [ ] **Step 5: Commit** `feat(app): page Jeux en tuiles, jaquettes locales`

### Task 7: documentation et fiche d'essais

**Files:**
- Modify: `README.md` (fenêtre unique, Jeux, Attribuer à un jeu)
- Create: `docs/benchmarks/2026-12-plan-7.md` (fiche d'essais : chaque Décision et chaque ligne du Review Focus, sur
  l'app réelle), `docs/superpowers/plans/2026-12-14-plan-7-suivi.md` (arbitrages, points remis à plus tard)

- [ ] **Step 1:** écrire les trois documents (français, style des plans 4 à 6).
- [ ] **Step 2: Run** `cargo test --workspace` et `npm --prefix app test` — Expected: PASS.
- [ ] **Step 3: Commit** `docs: Plan 7 (README, fiche d'essais, suivi)`
