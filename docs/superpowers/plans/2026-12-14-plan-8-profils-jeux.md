# Plan 8 : profils par jeu, page du jeu, icônes — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:**
- un **profil est créé pour chaque jeu dès sa détection** ;
- chaque jeu a **sa page** (icône, nom, onglets **Médias** et **Profil**), et son profil se règle depuis **Jeux** ;
- l'**icône du .exe** du jeu s'affiche (tuiles, page du jeu, listes) ;
- Réglages : **90** images par seconde ; exécutables exclus avec **« Jeux en cours »** et **« Choisir un .exe… »**.

**Architecture:**
- **`clipper-core`** : `ensure_game_profile` (crée `profiles\<exe>.toml` vide si le jeu n'a pas de profil), appelé par le
  moteur à chaque `GameStarted` ; `visible_programs` liste les programmes qui ont une fenêtre visible.
- **App (Rust)** : `exe_icons.rs` extrait l'icône d'un .exe en PNG 64 px (Shell + GDI, crate `png` déjà au workspace),
  la garde dans `%LOCALAPPDATA%\Raidtech Clipper\exe-icons\` et la sert par le protocole `thumb` (comme les jaquettes du
  Plan 7). Elle est extraite à la détection (le processus tourne, son chemin est connu), à l'ajout d'un profil par le
  sélecteur de fichier, et pour la liste « Jeux en cours ».
- **Front** : la page Jeux montre aussi les jeux qui n'ont qu'un profil ; une tuile ouvre la **page du jeu** (route
  locale du Shell, `page: 'game'`). L'onglet Médias réutilise la Bibliothèque (toujours montée), filtrée et verrouillée
  sur le jeu, sous l'en-tête du jeu ; l'onglet Profil réutilise `ProfileEditor.svelte`.

**Tech Stack:** Rust 2024, Tauri 2, `windows` 0.101 (features déjà présentes : `Win32_UI_Shell`, `Win32_Graphics_Gdi`,
`Win32_UI_WindowsAndMessaging`, `Win32_System_Threading`), `png` 0.18 (workspace) ; Svelte 5, TypeScript, Vitest.

**Spec:** les décisions de l'utilisateur du 2026-12-14 (conversation), reprises dans « Décisions ». Pas de document à
part.

**Exécution :**
- Branche `plan-8-profils-jeux` depuis `main`.
- **Préalable :** le dossier de travail porte un travail en cours d'une autre session (notifications « toast » :
  `toasts.rs`, `commands/toast.rs`, `app/src/toast/`, et des changements dans `host.rs`, `status.rs`, `api.ts`, `mock.ts`,
  `types.ts`, `hotkey.*`, `vite.config.ts`). Ce plan touche `host.rs`, `api.ts`, `mock.ts` et `types.ts` : **ne pas
  commencer tant que ce travail n'est pas commité** (ou mis de côté par son auteur). Les changements de logo et
  d'icônes de l'utilisateur ne vont dans aucun commit (fichiers mixtes indexés ligne par ligne, comme au Plan 7).

**Hors périmètre :** icônes téléchargées, jaquettes automatiques, supprimer un profil quand son exe est exclu, tri
de la page Jeux autre qu'alphabétique.

## Décisions

1. **Profil créé à la détection, vide** : `exe` et rien d'autre (pas de `name`, aucune clé) ; il suit le profil par
   défaut tant que l'utilisateur n'y change rien. Un jeu qui a déjà un profil n'est pas touché.
2. **Page du jeu** : en-tête (icône du .exe, ou initiales ; nom ; nombre d'éléments et taille ; nom de l'exe), onglets
   **Médias** (ses clips et screenshots) et **Profil** (ses réglages), lien « Jeux » pour revenir.
3. **Icône** : celle du .exe, 64 px, extraite en local. Pas d'icône (processus protégé, exe introuvable) → initiales.
4. **Réglages** : `FPS_CHOICES` gagne 90. Exécutables exclus : « Jeux en cours » ouvre la liste des programmes qui ont
   une fenêtre visible (le jeu détecté en tête ; Raidtech Clipper lui-même n'y est pas), un clic ajoute son exe ;
   « Choisir un .exe… » ajoute le nom du fichier choisi.
5. **« Jeux et profils » des Réglages** garde le profil par défaut ; la liste des profils est remplacée par un renvoi
   vers la page Jeux (« Les réglages de chaque jeu se font dans Jeux. » + bouton « Ouvrir Jeux »). « Ajouter un jeu… »
   (choisir un .exe) passe sur la page Jeux.

## Global Constraints

- **Textes en français** dans l'UI ; journaux et détails techniques en anglais.
- **Pas de nouvelle dépendance** : `png` est déjà une dépendance du workspace (l'ajouter à l'app par
  `png.workspace = true` si elle n'y est pas).
- **Commandes Tauri** : chaque `#[tauri::command]` enveloppe un `*_impl` testé sans runtime ; `commands/contract.rs` +
  `lib/fixtures/*.json` + `mock.ts` + `types.ts` suivent chaque type nouveau ou changé (`UPDATE_FIXTURES=1`, puis
  restaurer les fixtures qui ne changent que par leurs fins de ligne).
- **Jamais de couleur en dur** dans les composants (`theme.test.ts`).
- **Un fichier n'est jamais écrasé** : écriture à côté (`.part`) puis renommage, comme `covers.rs`.
- **Le moteur ne s'arrête jamais** pour un profil ou une icône : une erreur est journalisée (`warn`), rien de plus.

## Review Focus

1. **Faux jeu** (ShareX pris pour un jeu, comme le 2026-12-14) : son profil est créé ; l'**exclure** doit suffire à ne
   plus le détecter (l'exclusion passe avant le profil) — T1.
2. **Dossier des profils impossible à écrire** à la détection : le buffer démarre quand même, un seul `warn` par jeu et
   par lancement de l'app — T1.
3. **Processus protégé** (anti-triche, jeu lancé en administrateur) : pas de chemin, pas d'icône, initiales ; aucune
   notification d'erreur — T2.
4. **Tuile ↔ profil** quand le dossier diffère du nom (casse, `name` changé, ancien nom intégré) : la tuile trouve son
   profil par `find_profile_by_game` et un seul jeu apparaît — T3.
5. **Page d'un jeu qui se vide** (dernier média supprimé ou attribué ailleurs) pendant qu'elle est ouverte : la page
   reste, Médias montre « Aucun média », Profil reste réglable ; un jeu sans profil ni média renvoie à Jeux — T4.

---

### Task 1: Profil à la détection, programmes visibles (`clipper-core`)

**Files:**
- Modify: `crates/clipper-core/src/config/profile.rs`, `crates/clipper-core/src/engine/mod.rs`,
  `crates/clipper-core/src/game/probe.rs`, `crates/clipper-core/src/game/lists.rs` (test seulement)

**Interfaces:**
- Produces: `pub fn ensure_game_profile(paths: &ConfigPaths, profiles: &[GameProfile], exe: &str) -> Result<bool, CoreError>`
  (`true` : fichier créé ; `false` : le profil existait) ;
  `pub struct ProgramWindow { pub pid: u32, pub exe: String, pub path: Option<PathBuf>, pub title: String }` et
  `pub fn visible_programs() -> Vec<ProgramWindow>` dans `game::probe` (ré-exportés par `game`) ;
  `pub fn process_path(pid: u32) -> Option<PathBuf>` dans `game::probe`.

- [ ] **Step 1: Tests de `ensure_game_profile`** (dans `profile.rs`, module de tests existant)
  - `ensure_creates_an_empty_profile` : dossier vide → `Ok(true)` ; `load_game_profiles` rend un profil d'`exe`
    `"Risk of Rain 2.exe"`, `name == None`, `overrides == ProfileOverrides::default()`.
  - `ensure_keeps_an_existing_profile` : profil `Game.exe` avec `fps = 30` → `ensure(..., "GAME.EXE")` rend `Ok(false)`,
    le fichier est inchangé (octet pour octet).
  - `ensure_reports_a_folder_it_cannot_write` : `profiles` est un **fichier** (pas un dossier) → `Err(CoreError::Config(_))`.
- [ ] **Step 2: Test de l'exclusion** (dans `lists.rs`) : `an_excluded_exe_with_a_profile_is_not_a_game` — profil
  `ShareX.exe`, exclusion `sharex.exe` → `is_known("ShareX.exe") == false` et `is_excluded == true`.
- [ ] **Step 3:** `cargo test -p clipper-core --lib profile lists` → les trois tests `ensure_*` échouent (fonction absente) ;
  le test d'exclusion doit **passer** (comportement existant : s'il échoue, c'est un bug à corriger ici).
- [ ] **Step 4: Implémenter `ensure_game_profile`** : `find_profile` d'abord ; sinon `add_game_profile(paths, exe, None)`.
- [ ] **Step 5: Brancher le moteur** : dans `poll_detector`, sur `GameEvent::Started`, avant `reload_profiles()`,
  `ensure_game_profile(&self.paths, &self.profiles, &game.exe)` ; `Err` → `tracing::warn!` une seule fois par exe
  (un `HashSet<String>` des exe en minuscules déjà signalés, champ du moteur). Le jeu démarre dans tous les cas.
- [ ] **Step 6: `process_path` et `visible_programs`** dans `probe.rs` : `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` +
  `QueryFullProcessImageNameW` (`None` si refusé) ; `EnumWindows` → fenêtres visibles, non « cloaked » (DWM), sans
  `WS_EX_TOOLWINDOW`, avec un titre, une seule par processus, sans le processus courant ; triées par exe (casse
  ignorée). Test `#[ignore]` (bureau) `lists_this_desktop` : la liste n'est pas vide et n'a aucun doublon d'exe.
- [ ] **Step 7:** `cargo test -p clipper-core` → vert. Commit `feat(core): un profil pour chaque jeu détecté, liste des programmes visibles`.

### Task 2: Icônes des .exe (app)

**Files:**
- Create: `app/src-tauri/src/exe_icons.rs`
- Modify: `app/src-tauri/src/protocol.rs`, `app/src-tauri/src/host.rs`, `app/src-tauri/src/lib.rs`,
  `app/src-tauri/Cargo.toml` (si `png` manque)

**Interfaces:**
- Consumes: `clipper_core::game::process_path` (T1).
- Produces: `#[derive(Serialize)] pub struct ExeIcon { pub key: String, pub mtime_ms: u64 }` ;
  `pub fn icon_key(exe: &str) -> String` (hex de l'exe en minuscules, sans chemin) ;
  `pub fn icons_dir(state: &AppState) -> PathBuf` (`<dossier local>\exe-icons`) ;
  `pub fn icon_of(dir: &Path, exe: &str) -> Option<ExeIcon>` ;
  `pub fn cache_icon(dir: &Path, exe_path: &Path) -> Result<ExeIcon, String>` (n'extrait pas si déjà là) ;
  `pub fn cache_icon_of_pid(dir: &Path, exe: &str, pid: u32) -> Option<ExeIcon>` ;
  URL `http://thumb.localhost/exe-icon/<key>-<mtime_ms>` (front : `exeIconUrl(icon)`).

- [ ] **Step 1: Tests** dans `exe_icons.rs` :
  - `the_key_ignores_case_and_path` : `icon_key("C:\\Games\\Foo.EXE") == icon_key("foo.exe")`.
  - `extracts_the_icon_of_notepad` : `cache_icon(dir, C:\Windows\System32\notepad.exe)` → un fichier `<key>.png` qui
    commence par la signature PNG, 64×64 (lu avec `png::Decoder`) ; un second appel rend le même `mtime_ms`.
  - `a_missing_exe_has_no_icon` : chemin inexistant → `Err`, aucun fichier dans `dir`.
  - `a_process_that_cannot_be_opened_has_no_icon` : `cache_icon_of_pid(dir, "x.exe", 0)` → `None`.
  - Dans `protocol.rs` : `the_path_of_an_exe_icon` (`exe-icon/<hex>-<n>` lu, tout autre caractère refusé),
    `serves_an_exe_icon` (`image/png`, cache long), `a_stale_exe_icon_is_404`.
- [ ] **Step 2:** `cargo test -p raidtech-clipper --lib exe_icons protocol` → échec.
- [ ] **Step 3: Implémenter** : `SHDefExtractIconW(path, 0, 0, &mut large, None, 64)` ; `GetIconInfo` + `GetDIBits`
  (32 bits, BGRA → RGBA ; masque appliqué si l'alpha est vide) ; `DestroyIcon` et `DeleteObject` dans tous les cas ;
  encodage `png` ; écriture `.part` puis renommage. Le protocole sert `exe-icon/` comme `cover/` (thread à part).
- [ ] **Step 4: Brancher** : `host.rs`, à la réception de `EngineEvent::GameStarted { exe, pid, .. }`, un thread
  (`crate::spawn`) fait `cache_icon_of_pid` puis émet `library-changed` (reset) si une icône a été créée.
- [ ] **Step 5:** `cargo test -p raidtech-clipper` → vert ; `cargo clippy -p raidtech-clipper --all-targets -- -D warnings`.
  Commit `feat(app): icônes des .exe des jeux`.

### Task 3: Commandes (tuiles, profils, programmes)

**Files:**
- Modify: `app/src-tauri/src/commands/library.rs`, `app/src-tauri/src/commands/settings.rs`,
  `app/src-tauri/src/commands/engine.rs`, `app/src-tauri/src/commands/contract.rs`, `app/src-tauri/src/lib.rs`,
  `app/src/lib/types.ts`, `app/src/lib/api.ts`, `app/src/lib/mock.ts`, `app/src/lib/fixtures/*.json`,
  `app/src/lib/contract.test.ts`

**Interfaces:**
- Consumes: `ensure_game_profile`, `visible_programs` (T1) ; `ExeIcon`, `icon_of`, `cache_icon` (T2).
- Produces:
  - `GameTile` gagne `exe: Option<String>` et `icon: Option<ExeIcon>` ; `game_tiles(items, profiles, cover_fn, icon_fn)`
    ajoute une tuile (count 0, bytes 0, latest None) pour chaque profil sans média, nommée
    `GameLists::display_name(exe)`.
  - `profile_add` : si `exe` est un chemin existant, `cache_icon` (échec ignoré).
  - Nouvelle commande `running_programs() -> Vec<RunningProgram>` ;
    `RunningProgram { exe: String, title: String, current: bool, icon: Option<ExeIcon> }`, le jeu suivi par le moteur
    en tête (`current: true`), puis l'ordre de `visible_programs`.
  - Front : `libraryGameTiles()` (type changé), `runningPrograms(): Promise<RunningProgram[]>`, `exeIconUrl(icon: ExeIcon): string`.

- [ ] **Step 1: Tests** (`commands/library.rs`) :
  - `a_profile_without_media_has_a_tile` : profil `Hades.exe`, aucun média → tuile `Hades`, `count 0`, `exe Some("Hades.exe")`.
  - `a_tile_finds_its_profile_whatever_the_folder` : médias du dossier `arc raiders`, profil `PioneerGame.exe` nommé
    `ARC Raiders` → **une** tuile, `exe Some("PioneerGame.exe")` (Review Focus 4).
  - `the_icon_comes_from_the_profile_exe` : `icon_fn` reçoit `PioneerGame.exe`.
  - (`commands/engine.rs`) `the_current_game_comes_first` : `running_programs_impl(programs, Some("b.exe"))` sur
    `[a.exe, b.exe]` → `[b (current), a]`.
- [ ] **Step 2:** `cargo test -p raidtech-clipper --lib` → ces tests échouent.
- [ ] **Step 3: Implémenter**, enregistrer `running_programs` dans `lib.rs` ; fixtures `game_tiles`,
  `running_programs` (`UPDATE_FIXTURES=1`) ; `types.ts`, `api.ts`, `mock.ts` (deux programmes, un courant ; un jeu
  « Hades » sans média), `contract.test.ts`.
- [ ] **Step 4:** `cargo test -p raidtech-clipper` et `npm --prefix app test` → verts. Commit
  `feat(app): tuiles des jeux à profil, programmes en cours`.

### Task 4: Page Jeux et page du jeu (front)

**Files:**
- Create: `app/src/games/GamePage.svelte`, `app/src/games/GameProfile.svelte`, `app/src/games/GameIcon.svelte`
- Modify: `app/src/games/GamesPage.svelte`, `app/src/games/tiles.ts`, `app/src/games/tiles.test.ts`,
  `app/src/main/Shell.svelte`, `app/src/main/nav.ts`, `app/src/main/nav.test.ts`, `app/src/library/App.svelte`

**Interfaces:**
- Consumes: `GameTile.exe`, `GameTile.icon`, `exeIconUrl`, `profileAdd`, `profileSave`, `profileDelete`, `profilesList`,
  `settingsGet`, `pickExe` ; `ProfileEditor.svelte` tel quel.
- Produces: `Route` gagne `game?: string` et `tab?: 'media' | 'profile'` ; `navEntries` marque « Jeux » actif sur
  `page: 'game'` ; `GameIcon` (props `icon: ExeIcon | null`, `name: string`, `size: number` ; initiales sinon) ;
  Library `App.svelte` gagne `header?: Snippet` (remplace son titre « Bibliothèque ») et `lockedGame?: string | null`
  (filtre Jeu fixé et menu Jeu caché).

- [ ] **Step 1: Tests**
  - `nav.test.ts` : `the_game_page_lights_jeux` — route `{ page: 'game', game: 'Hades' }` → l'enfant « Jeux » est actif,
    « Tout » ne l'est pas.
  - `tiles.test.ts` : `tileImage` d'une tuile sans média ni jaquette rend `null` ; `tileOf(tiles, 'arc raiders')` trouve
    la tuile `ARC Raiders` (casse ignorée) et rend `null` pour un jeu absent.
- [ ] **Step 2:** `npm --prefix app test` → ces tests échouent.
- [ ] **Step 3: Implémenter**
  - `GamesPage` : `GameIcon` (28 px) à côté du nom sur chaque tuile ; une tuile sans image montre l'icône en grand
    (64 px) sur `--acc-bg` ; bouton d'en-tête « Ajouter un jeu… » (`pickExe` → `profileAdd`) ; menu de la tuile
    « Profil du jeu » (ouvre la page du jeu sur l'onglet Profil) en plus des entrées du Plan 7 ; un clic ouvre la page
    du jeu (onglet Médias).
  - `Shell` : `page: 'game'` est une route locale (comme Tout / Clips / Screenshots) ; la Bibliothèque est active sur
    l'onglet Médias avec `header` = en-tête du jeu et `lockedGame` ; `GamePage` porte l'en-tête et les onglets ;
    `GameProfile` sur l'onglet Profil. Le garde « Quitter sans enregistrer ? » des Réglages vaut aussi pour un profil
    modifié non enregistré de l'onglet Profil (même dialogue, texte « Vos modifications du profil seront perdues. »).
  - `GameProfile` : charge `settingsGet` (base, share, uploaders) et `profilesList` ; le profil du jeu par `tile.exe` ;
    pas de profil → « Ce jeu n'a pas encore de profil. » + « Créer le profil… » (`pickExe`).
  - Review Focus 5 : la page lit sa tuile à chaque `library-changed` ; si elle n'existe plus, retour à Jeux.
- [ ] **Step 4:** `npm --prefix app test`, `npm --prefix app run check`, `npm --prefix app run build` → verts ; vérifier
  dans le navigateur (faux backend) : tuile Hades sans média, page du jeu, onglets, retour à Jeux, profil modifié puis
  « Bibliothèque » → dialogue. Commit `feat(app): page du jeu (médias, profil), icônes sur les tuiles`.

### Task 5: Réglages (90 i/s, exclusions, renvoi vers Jeux)

**Files:**
- Modify: `app/src/lib/settingsForm.ts`, `app/src/lib/settingsForm.test.ts`, `app/src/settings/Detection.svelte`,
  `app/src/settings/Profiles.svelte`, `app/src/settings/App.svelte`
- Create: `app/src/settings/RunningPrograms.svelte`

**Interfaces:**
- Consumes: `runningPrograms`, `exeIconUrl`, `pickExe`, `openPage` ; `GameIcon` (T4).
- Produces: `FPS_CHOICES = [30, 60, 90, 120, 144, 180]` ; `RunningPrograms` (props `exclude: string[]`,
  `onpick(exe: string)`, `onclose()`).

- [ ] **Step 1: Tests** (`settingsForm.test.ts`) : `FPS_CHOICES` contient 90 entre 60 et 120 ; `addExclusion(list, "C:\\X\\Foo.exe")`
  rend `[..., "Foo.exe"]` et refuse un doublon à la casse près (fonction pure extraite de `Detection.svelte`).
- [ ] **Step 2:** `npm --prefix app test` → échec.
- [ ] **Step 3: Implémenter**
  - Détection : sous la liste, « Jeux en cours » (ouvre `RunningPrograms` : une ligne par programme, `GameIcon` 20 px,
    exe et titre, « Jeu détecté » sur le courant, déjà exclus grisés ; Échap ferme, focus rendu au bouton) et
    « Choisir un .exe… » (`pickExe` → `addExclusion`).
  - « Jeux et profils » : la liste des profils et l'ajout disparaissent ; à leur place « Les réglages de chaque jeu se
    font dans Jeux. » et le bouton « Ouvrir Jeux » (`openPage('games')`). Le profil par défaut reste.
- [ ] **Step 4:** tests, check, build verts ; navigateur : 90 dans le menu, « Jeux en cours », « Choisir un .exe… ».
  Commit `feat(réglages): 90 images par seconde, exclusions depuis les programmes ouverts`.

### Task 6: Documentation et essais

**Files:**
- Modify: `README.md` (seulement les lignes du plan), Create: `docs/benchmarks/2026-12-plan-8.md`,
  `docs/superpowers/plans/2026-12-14-plan-8-suivi.md`

- [ ] **Step 1:** README : profil créé à la détection, page du jeu, icônes (`%LOCALAPPDATA%\Raidtech Clipper\exe-icons\`
  dans le tableau des emplacements), exclusions.
- [ ] **Step 2:** Fiche d'essais : chaque Décision et chaque ligne de Review Focus, dans l'app réelle (dont : lancer
  un jeu sans profil → fichier créé ; ShareX exclu depuis « Jeux en cours » → plus détecté ; jeu anti-triche → initiales).
- [ ] **Step 3:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm --prefix app test`,
  check et build → verts ; chiffres dans le suivi. Commit `docs: Plan 8 (README, fiche d'essais, suivi)`.
