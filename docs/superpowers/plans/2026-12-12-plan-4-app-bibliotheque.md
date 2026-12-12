# Plan 4 : app Tauri, bibliothèque, réglages — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** un exécutable Tauri 2 qui vit dans la zone de notification, fait tourner le moteur `clipper-core` dans son
processus, signale clips et screenshots par un son et un toast, et ouvre à la demande une bibliothèque (grille de
miniatures indexée en SQLite) et une fenêtre de réglages (réglages généraux, raccourcis, profils par jeu), en style
Fluent clair ou sombre, le tout livré par un installeur NSIS.

**Architecture:** le processus principal Tauri possède l'`Engine` du Plan 3 (démarré hors du thread UI) et un thread
`clipper-app-events` qui consomme ses `EngineEvent` : état de la zone de notification, toast, insertion dans l'index de la
bibliothèque, événements vers les fenêtres ouvertes. La nouvelle crate `clipper-library` porte l'index SQLite, le rescan,
les miniatures (FFmpeg) et la corbeille (IFileOperation), indépendante de Tauri et testable seule. Le front (Svelte +
TypeScript + Vite, deux pages : `library.html`, `settings.html`) ne parle au cœur que par des commandes et des
événements Tauri ; les fenêtres sont détruites à la fermeture.

**Tech Stack:** Rust 2024, Tauri 2 (plugins single-instance, notification, autostart, dialog, opener), `rusqlite`
(feature `bundled`), `toml_edit`, FFmpeg via `ffmpeg-next` (décodage des miniatures, encodeur `mjpeg`), windows-rs 0.101
(`IFileOperation`, `CoGetApartmentType`) ; front : Node 26, npm 11, Svelte 5, TypeScript, Vite, Vitest, `svelte-check`,
`@tauri-apps/api` 2, `@tauri-apps/cli` 2 (dépendance npm de développement) ; bundler Tauri NSIS.

**Spec:** `docs/superpowers/specs/2026-12-12-raidtech-clipper-v1-design.md` (sections Processus, Bibliothèque,
Raccourcis et retours, Configuration et distribution ; contraintes). Points repris de `2026-12-12-plan-1-suivi.md`
(section Plan 4), `2026-12-12-plan-2-suivi.md` (vérification STA) et `2026-12-12-plan-3-suivi.md` (section Plan 4) :
voir « Points reportés » ci-dessous. Maquettes : `docs/design/2026-12-plan-4-maquettes.html`.

**Exécution :** sous-agents, **Opus** par défaut ; les tâches marquées **(Fable)** sont bas niveau et délicates (threads
et cycle de vie du moteur dans Tauri, instance unique, décodage FFmpeg, IFileOperation) : les confier à Fable.

**Hors périmètre :** éditeur (Plan 5 ; la fabrique de fenêtres de la T8 l'accueillera), upload Fireshare (Plan 6 : colonnes
`upload_status` et `share_url` créées, toujours `none` / vide ici), mise à jour automatique, HDR (V2), essais en jeu (à la
fin de tous les plans).

## Global Constraints

- **Un seul exécutable Tauri** dans la zone de notification ; `clipper-core` tourne dans le processus principal. Les
  fenêtres (bibliothèque, réglages, puis éditeur) sont **détruites** à la fermeture pour libérer WebView2 : « L'UI ne
  consomme rien quand sa fenêtre est fermée. »
- Moteur ≈ 20–40 Mo de RAM hors buffer, CPU < 2 % en jeu ; perte de FPS < 3 %. L'app ne fait **aucun** travail périodique
  quand aucune fenêtre n'est ouverte, hormis le sondage du moteur (1 s) ; miniatures générées seulement à l'affichage.
- Bibliothèque : `%USERPROFILE%\Videos\Raidtech Clipper\<Jeu>\` (dossier modifiable), noms
  `<Jeu> AAAA-MM-JJ HH-MM-SS.mp4|png`. Index SQLite (`rusqlite`, `bundled`) : chemin, jeu, type, date, durée, taille,
  résolution, HDR, statut d'upload, lien. **Rescan au démarrage** pour suivre les fichiers déplacés ou supprimés à la main.
- UI de la bibliothèque : grille de miniatures, filtres jeu / type / date, recherche par nom, renommer, supprimer
  (**corbeille Windows**, jamais de suppression définitive), ouvrir le dossier.
- Retours : **son court + notification Windows (toast)**. Pas d'overlay dans le jeu (il exigerait une injection).
- Réglages en TOML dans `%APPDATA%\Raidtech Clipper\` (`config.toml`, `profiles\`) ; les commentaires des fichiers sont
  conservés à l'écriture. Option « Démarrer avec Windows ». Installeur Tauri **NSIS**. Licence **GPL-3.0**, FFmpeg LGPL
  en DLL (liaison dynamique).
- Raccourcis configurables, défauts : clip `Alt+F10`, screenshot `Alt+F1`, (dés)activer le buffer `Alt+F9`.
- Windows 11 x64 et Windows 10 22H2 x64. Aucun compte, aucune télémétrie, aucune pub. Aucune injection.
- Textes de l'UI, toasts, menu de la zone de notification, README et fiches en **français** ; messages du moteur et du CLI
  en anglais (affichés tels quels comme détail, sous un titre français).
- Le front **suit la direction visuelle retenue et la maquette** (section ci-dessous) : aucune tâche n'invente de style.
  Thèmes clair et sombre ; les composants n'utilisent que les jetons CSS de `theme.css` (aucune couleur en dur).
- Toolchain constatée le 2026-12-12 : Node v26.13.1, npm 11.20.0, `cargo tauri` absent (le CLI Tauri vient de
  `@tauri-apps/cli` dans `app/package.json`, lancé par `npm run tauri`), Rust 1.100.1.
- Pas de commit de `.superpowers/`, `third_party/`, `app/node_modules/`, `app/dist/`.

## Review Focus

1. **Le moteur ne démarre pas** (raccourci déjà pris par un autre programme, `config.toml` invalide) : l'app reste dans la
   zone de notification, la bibliothèque marche, un toast et la fenêtre de réglages disent quoi corriger (ligne et
   colonne), et l'enregistrement des réglages corrigés démarre le moteur sans relancer l'app. Tests : T8 (état), T9
   (`settings_reset`, démarrage après correction).
2. **Fichiers changés dans le dos de l'app** (supprimés, déplacés ou renommés dans l'Explorateur, dossier de jeu renommé,
   bibliothèque sur un disque débranché, `.part` en cours d'écriture) : un fichier déplacé garde sa ligne (et son lien
   d'upload futur) ; un dossier racine absent ne vide jamais l'index ; un `.part` récent n'est jamais supprimé. Tests : T5.
3. **Suppression ou déplacement qui échoue** (volume sans corbeille, fichier ouvert dans un lecteur, disque cible
   plein pendant le déplacement de la bibliothèque) : jamais de suppression définitive ni de fichier perdu ; les fichiers
   gardés sont listés avec la raison, les autres sont traités. Tests : T5 (déplacement), T7, T9.
4. **Choix d'un raccourci** : combinaison actuellement enregistrée par l'app (Alt+F10 doit pouvoir être re-saisi),
   clavier AZERTY (chiffres de la rangée du haut), lettre seule, `Alt+F4`, doublon : le sélecteur reçoit bien les touches
   (raccourcis suspendus pendant la saisie, rétablis à l'annulation et à la fermeture de la fenêtre). Tests : T3, T11.
5. **Réglages enregistrés pendant une partie, ou `config.toml` édité à la main en parallèle** : les commentaires et les
   clés non gérées restent, le buffer en cours n'est pas perdu, un message dit que la vidéo et l'audio changeront au
   prochain démarrage du buffer. Tests : T3, T4.

## Direction visuelle retenue

**Direction B, « Fluent »** (choix de l'utilisateur), proche de Windows 11, en thème clair **et** sombre. Référence :
`docs/design/2026-12-plan-4-maquettes.html`, onglet B (classes `.dB`) ; en cas de doute, la maquette fait foi.

- **Disposition :** barre de titre de 48 px (logo, titre, champ « Rechercher par nom » centré de 420 px) ; colonne de
  navigation de 248 px (entrées de 36 px, entrée active sur fond léger avec un trait d'accent de 3 px à gauche) ; zone
  principale sur fond `--main` avec un coin supérieur gauche arrondi de 8 px ; titre de page en 28/36 ; barre de commandes
  (listes déroulantes Jeu, Type, Date, Tri, nombre d'éléments) ; grille groupée par jeu, en-têtes de groupe en 20/28 avec
  nombre d'éléments et taille ; 12 px d'écart. Réglages : même cadre, navigation par section, chaque réglage est une
  ligne-carte (titre 14 px, description 12 px, contrôle à droite), interrupteurs, sélecteurs segmentés, champs de 32 px.
- **Typographie :** `"Segoe UI Variable Text", "Segoe UI", system-ui` 14 px ; titres en `"Segoe UI Variable Display"`
  600 ; chiffres tabulaires.
- **Cartes :** fond `--card`, bordure 1 px `--line`, rayon 8 px, ombre légère (plus marquée au survol, avec case à cocher
  en haut à gauche et bouton « … » en haut à droite) ; miniature en haut ; nom en 13 px 600 tronqué ; date et taille en
  12 px `--mut` ; durée (clip) ou `PNG` (screenshot) en pastille sombre en bas à droite de la miniature ; menu contextuel
  Fluent (rayon 8 px, entrées de 34 px, raccourci aligné à droite, « Supprimer (corbeille) » en rouge).
- **Bandeau d'état** sous le titre : pastille ronde + texte (« **Le buffer enregistre Star Citizen.** 2 min en
  mémoire, 742 Mo. ») et rappel des trois raccourcis en touches (`.kc`) à droite. Vert (`--ok-bg`) quand le buffer tourne,
  neutre (`--sub`) en attente d'un jeu, rouge (`--danger-bg`) moteur arrêté avec le message ; bandeau « réglages
  appliqués au prochain démarrage du buffer » au même endroit.
- **Badge « Partagé » :** pastille blanche arrondie en haut à gauche de la miniature, coche + « Partagé » en couleur
  d'accent, affichée quand `upload_status == "done"` (jamais vraie avant le Plan 6, mais le composant la gère dès
  maintenant ; masquée au survol au profit de la case à cocher).
- **Jetons (CSS custom properties)**, définis une seule fois dans `app/src/lib/theme.css`, seuls porteurs de couleurs :

  | Jeton | Clair (maquette B) | Sombre (palette Windows 11) |
  |---|---|---|
  | `--mica` (fond fenêtre) | `#EEF0F3` | `#202020` |
  | `--main` (zone principale) | `#F9FAFB` | `#272727` |
  | `--card` | `#FFFFFF` | `#2D2D2D` |
  | `--sub` (champs, survol) | `#F7F8FA` | `#323232` |
  | `--tx` | `#1B1B1B` | `#FFFFFF` |
  | `--mut` | `#5C5F66` | `#C5C5C5` |
  | `--dim` | `#8A8D93` | `#9D9D9D` |
  | `--acc` / `--on-acc` | `#005FB8` / `#FFFFFF` | `#60CDFF` / `#000000` |
  | `--line` | `rgba(0,0,0,.08)` | `rgba(255,255,255,.08)` |
  | `--ok` / `--ok-bg` | `#0F7B0F` / `#DFF6DD` | `#6CCB5F` / `#393D1B` |
  | `--danger` / `--danger-bg` | `#C42B1C` / `#FDF3F2` | `#FF99A4` / `#442726` |
  | `--shadow` | `0 1px 2px rgba(0,0,0,.05)` | `0 1px 2px rgba(0,0,0,.4)` |

  Le sombre garde la même disposition, les mêmes tailles et les mêmes composants : seuls les jetons changent
  (`:root[data-theme="light"]` / `:root[data-theme="dark"]`).
- **Hors Plan 4** dans la maquette : entrées Éditeur et Envois de la navigation, actions Éditer / Partager du menu,
  vue liste, jauge d'espace disque (plans 5 et 6 ou plus tard) ; ne pas les afficher.

## Décisions de ce plan

- **Toolchain :** pas d'installation globale ; `@tauri-apps/cli` 2 en `devDependency`, `npm run tauri dev|build`. Le bundler
  télécharge NSIS lui-même. `scripts/dev-env.ps1` vérifie Node ≥ 22 et npm, et trouve libclang via `scoop prefix llvm`
  (T1).
- **Disposition :** `app/` (front Vite, deux pages) et `app/src-tauri/` (crate `raidtech-clipper`, membre du workspace,
  bibliothèque `clipper_app`) ; nouvelle crate `crates/clipper-library`.
- **API front ↔ cœur :** commandes Tauri `snake_case` qui renvoient `Result<T, String>` (message français) ; deux
  événements poussés : `engine-status` et `library-changed`. Les types JSON sont les structures Rust sérialisées
  (`Config`, `GameProfile`, `MediaItem`…), recopiées dans `app/src/lib/types.ts` ; un test Rust écrit des exemples JSON
  dans `app/src/lib/fixtures/`, que Vitest vérifie contre les types et que le faux backend de développement réutilise (T9).
- **Miniatures :** générées à la demande, servies par le protocole `thumb` (`http://thumb.localhost/<id>-<mtime>` sous
  WebView2), cache `%LOCALAPPDATA%\Raidtech Clipper\thumbs\<id>-<mtime_ms>.jpg` (reconstructible, hors `%APPDATA%`).
  JPEG 480 px de large (hauteur au ratio, paire), encodeur FFmpeg `mjpeg`. Clip : image décodée à `min(25 % de la durée,
  5 s)` (évite l'écran noir ou de chargement du début) ; screenshot : le PNG lui-même. Au plus 2 générations en même
  temps, threads en priorité basse ; un échec est mémorisé (pas de nouvel essai avant le prochain rescan).
- **Index :** `%APPDATA%\Raidtech Clipper\library.db` (il porte les futurs liens d'upload, non reconstructibles), WAL,
  `PRAGMA user_version` pour les migrations. Seuls les fichiers `<racine>\<dossier>\*.mp4|*.png` sont indexés (profondeur
  1 ; le jeu = nom du dossier). Date `taken_at` en heure locale `"AAAA-MM-JJ HH:MM:SS"`, tirée du nom de fichier, sinon de
  la date de création du fichier.
- **Arrivée des nouveaux médias :** le thread `clipper-app-events` insère le chemin de chaque `ClipSaved` /
  `ScreenshotSaved` (`Library::add_file`) puis émet `library-changed` ; rescan complet au démarrage (en arrière-plan),
  à chaque ouverture de la bibliothèque et au changement de dossier. Un événement perdu (file pleine) est donc rattrapé.
- **Écriture des réglages :** `toml_edit` sur le texte existant : seules les clés gérées changent, commentaires et mise en
  forme conservés, clé `None` retirée, texte validé par la lecture normale avant d'être écrit (`.part` puis renommage).
- **Démarrer avec Windows :** `tauri-plugin-autostart` (clé `HKCU\…\Run`, argument `--autostart` = démarrage sans
  fenêtre) ; la vérité est la clé du Registre, pas `config.toml`.
- **Changement de réglages à chaud :** `Engine::apply_config` (pas de redémarrage du moteur, buffer conservé) ; les
  réglages d'enregistrement (durée, résolution, fps, débit, codec, pistes, micro, voix) s'appliquent au prochain
  démarrage du buffer, signalé par l'avertissement `SETTINGS_PENDING`.
- **Toasts :** `ClipSaved`, `ScreenshotSaved`, `Error`, et les avertissements liés à un appui de touche (`NO_BUFFER`,
  `SHOT_BUSY`, `HDR_WARNING`) ; les autres avertissements vont dans le journal et l'état. Le son reste celui du moteur
  (`MessageBeep`, réglage `feedback_sound`) : pas de second son côté app.
- **Changement du dossier de la bibliothèque (validé par l'utilisateur) :** par défaut les fichiers existants restent
  où ils sont et l'index suit le nouveau dossier. Case « Déplacer les fichiers existants » (décochée) au moment du
  changement : déplacement fichier par fichier (renommage sur le même volume, sinon copie vers `.part`, vérification de
  la taille, renommage, puis suppression de la source), progression affichée, chemins de l'index mis à jour (date de
  modification conservée, donc clés des miniatures inchangées), un échec laisse le fichier en place et n'arrête pas les
  autres. Aucun fichier n'est jamais perdu (T5 pour la logique, T11 pour l'UI).
- **Réglages d'enregistrement changés pendant une partie (validé par l'utilisateur) :** appliqués au prochain démarrage
  du buffer, avec un bandeau (voir « Changement de réglages à chaud »).
- **Alt+F1 avec le jeu en arrière-plan (validé par l'utilisateur) :** le jeu seulement si sa fenêtre est au premier
  plan ; sinon l'écran sous la souris, dossier `Bureau` (T3).
- **Thème (choix de l'utilisateur) :** réglage « Thème : Système / Clair / Sombre » dans Général, stocké dans
  `config.toml` (`[ui] theme = "system" | "light" | "dark"`, défaut `system`). `system` suit le réglage clair/sombre des
  applications Windows (`prefers-color-scheme` de WebView2) et change en direct quand Windows change ; la barre de titre
  suit (`Window::setTheme`). Une sauvegarde émet `config-changed` : toutes les fenêtres ouvertes appliquent le thème.
- **AV1 dans l'UI (validé par l'utilisateur) :** non proposé (1082 lignes en 1080p, suivi du Plan 1) ; un
  `codec = "av1"` déjà présent dans un fichier est affiché et conservé.
- **Icône et identifiant (validés par l'utilisateur) :** icône provisoire générée depuis
  `app/src-tauri/icons/source.svg` (l'utilisateur fournira un logo plus tard : seul ce fichier changera) ; identifiant
  Tauri `com.raidtech.clipper` (il porte l'AUMID des toasts).
- **Pistes audio :** la liste réelle du code (`Track::ALL`, titres de `Track::title`) : Mix (`mix`), Jeu (`game`), Voix
  (`voice`), Micro (`mic`), Jeu + Voix + Micro (`gvm`). La piste 5 « autres sons système » de la spec est périmée
  (décision de l'utilisateur) ; l'UI ne la propose pas.
- **Tests du front :** Vitest pour la logique pure (`app/src/lib/*.ts`), `svelte-check` pour les types ; logique des
  commandes testée en Rust sur des fonctions sans runtime Tauri ; un faux backend (`mock.ts`, activé hors Tauri) permet
  de voir les pages dans un navigateur avec `npm run dev`, pour la revue visuelle contre la maquette.
- **Journal :** `tracing` vers `%LOCALAPPDATA%\Raidtech Clipper\logs\app.log` (rotation quotidienne, 7 fichiers) : l'exe
  n'a pas de console.

## Points reportés des plans 1 à 3 : tâche ou décision

| Point (suivi) | Traitement |
|---|---|
| P1 : `.part` orphelins au rescan | T5 : `.part` de plus de 10 min supprimés au rescan |
| P1 : métadonnées lues après le renommage | T2 : taille lue sur le `.part` avant le renommage |
| P1 : niveau de log FFmpeg global | Décision : déjà fait une fois dans `clipper_core::init()` (Warning) ; l'app l'appelle au démarrage, rien d'autre |
| P1 : `start()` bloque sur `RequestAccessAsync` | T8 : `Engine::start` et `apply_config` jamais sur le thread UI (thread `clipper-app-start`, commandes `async`) |
| P1 : AV1 à 1082 lignes | Décision : AV1 non proposé dans l'UI (voir Décisions) |
| P1 : `stop()` `Ok` après échec, panique → `Encoder` | Décision : l'`Engine` ne remonte pas le résultat de `Recorder::stop` ; l'UI ne s'appuie que sur `BufferStopped { Failed }` et `Error`. Rien à changer |
| P1 : `rc_buffer_size` + plafond en octets | T11 : estimation de la mémoire du buffer affichée, avertissement au-delà de 2 Go ; `rc_buffer_size` : à mesurer pendant les essais en jeu (pics VBR), ajouté à la fiche T14 |
| P1 : épingler FFmpeg + somme de contrôle | T13 |
| P1 : chemin scoop dans `dev-env.ps1`, `OUT_DIR` dans `build.rs` | T1 |
| P1 : obligations LGPL des DLL FFmpeg | T13 |
| P2 : `AudioCapture` hors STA (`CoGetApartmentType`) | T3 |
| P3 : Alt+F1 avec le jeu en arrière-plan | T3, règle validée par l'utilisateur : jeu au premier plan → le jeu ; sinon l'écran sous la souris, dossier `Bureau` |
| P3 : canal d'événements non borné | T3 |
| P3 : `screenshot` du CLI duplique le moteur | T2 : `shot::take_screenshot` partagé |
| P3 : `sanitize_name` (points finaux, noms réservés), exe avec chemin | T2 |
| P3 : profil modifié sur place pris au prochain lancement | T3 : rechargement à chaud |
| Plan 3 : interface de choix des raccourcis | T3 (suspension), T11 (sélecteur) |

---

### Task 1: Toolchain et squelette de l'app (Opus)

**Files:**
- Create: `app/package.json`, `app/package-lock.json`, `app/vite.config.ts`, `app/tsconfig.json`, `app/svelte.config.js`,
  `app/library.html`, `app/settings.html`, `app/src/library/main.ts`, `app/src/library/App.svelte`,
  `app/src/settings/main.ts`, `app/src/settings/App.svelte`, `app/src/lib/smoke.test.ts`,
  `app/src-tauri/Cargo.toml`, `app/src-tauri/build.rs`, `app/src-tauri/tauri.conf.json`,
  `app/src-tauri/capabilities/default.json`, `app/src-tauri/src/main.rs`, `app/src-tauri/src/lib.rs`,
  `app/src-tauri/icons/` (icônes provisoires générées par `npm run tauri icon` depuis `icons/source.svg`),
  `scripts/build/copy_ffmpeg_dlls.rs`
- Modify: `Cargo.toml` (membre `app/src-tauri`), `crates/clipper-cli/build.rs` (inclut le helper partagé),
  `scripts/dev-env.ps1`, `.gitignore` (`/app/node_modules`, `/app/dist`), `README.md` (section « Compiler l'app »)

**Interfaces:**
- Produces: scripts npm `dev` (Vite seul, faux backend), `build`, `check` (`svelte-check`), `test` (`vitest run`),
  `tauri` ; Vite multi-pages (`library.html`, `settings.html`) servi sur le port 1420 ; `tauri.conf.json` :
  `productName` `Raidtech Clipper`, `identifier` `com.raidtech.clipper`, `app.windows: []` (aucune fenêtre au démarrage),
  `build.devUrl` `http://localhost:1420`, `frontendDist` `../dist`, CSP `default-src 'self'; img-src 'self' http://thumb.localhost; style-src 'self' 'unsafe-inline'`.
- Produces: `clipper_app::run()` (squelette : `tauri::Builder::default().run(...)`, rempli par la T8).
- Produces (`scripts/build/copy_ffmpeg_dlls.rs`, inclus par `include!` dans les deux `build.rs`) :
  `fn copy_ffmpeg_dlls()` : comportement actuel du `build.rs` du CLI, mais le dossier des binaires est
  `OUT_DIR.ancestors().nth(3)`, accepté seulement si `nth(2)` s'appelle `build` (un `build` plus haut dans le chemin
  de `target` ne trompe plus le calcul).

- [ ] **Step 1: constater la toolchain** : `node -v` (≥ 22), `npm -v`, `cargo --version` ; consigner dans le rapport.
- [ ] **Step 2: `scripts/dev-env.ps1`** : erreur claire si `node` manque ou est < 22 ; `LIBCLANG_PATH` pris de
  `scoop prefix llvm` si scoop existe, sinon `$env:SCOOP\apps\llvm\current\bin`, sinon `C:\Program Files\LLVM\bin` ;
  avertissement si aucun ne contient `libclang.dll`.
- [ ] **Step 3: test Vitest `smoke.test.ts`** (`expect(1 + 1).toBe(2)`) et test Rust du helper : chemin
  `X:\build\target\debug\build\pkg-123\out` → `X:\build\target\debug` ; chemin sans `build` à la bonne place → `None`
  (fonction pure `artifact_dir(out_dir: &Path) -> Option<PathBuf>` dans le helper, testée depuis le CLI).
- [ ] **Step 4: créer le squelette** (`npm create vite` modèle `svelte-ts`, puis multi-pages, `@tauri-apps/cli` et
  `@tauri-apps/api` en version 2, Vitest, `svelte-check`). Chaque page affiche son titre, sans style.
- [ ] **Step 5: vérifier** : `cd app; npm ci; npm run check; npm test; npm run build` → OK ;
  `cargo build -p raidtech-clipper` → OK, DLL FFmpeg copiées à côté de l'exe ; `cargo test --workspace` → vert.
- [ ] **Step 6: README** : « Compiler l'app » (`. .\scripts\dev-env.ps1`, `cd app`, `npm ci`, `npm run tauri dev`).
- [ ] **Step 7: commit** `feat(app): squelette Tauri + Svelte et toolchain`.

### Task 2: Cœur : noms Windows, taille du clip, screenshot partagé (Opus)

**Files:**
- Create: `crates/clipper-core/src/shot.rs`
- Modify: `crates/clipper-core/src/library.rs`, `crates/clipper-core/src/mux.rs`, `crates/clipper-core/src/config/profile.rs`,
  `crates/clipper-core/src/engine/mod.rs` (`Screenshot::capture_and_save` remplacé), `crates/clipper-core/src/lib.rs`,
  `crates/clipper-cli/src/main.rs` (`screenshot` passe par `take_screenshot`)
- Test: `crates/clipper-core/tests/screenshot.rs`

**Interfaces:**
- Produces (`library.rs`) : `sanitize_name` retire aussi les points et espaces finaux, et ajoute `_` juste après un radical
  réservé (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, casse ignorée ; radical = avant le premier `.`).
- Produces (`profile.rs`) : un `exe` qui contient `\` ou `/` dans un fichier de profil → avertissement
  `"<fichier>: exe = \"<valeur>\" contains a folder; only the file name <nom> is used"`, et le profil utilise le nom de
  fichier ; `add_game_profile` garde seulement le nom de fichier de `exe` (le sélecteur de fichier de l'UI passe un chemin).
- Produces (`shot.rs`) : `pub enum ShotSource { Recorder(Arc<Recorder>, isize), Once(CaptureTarget) }` (l'actuel
  `Normal`, même repli) ; `pub struct HotsampleRequest { pub hwnd: isize, pub factor: u32, pub recorder: Option<Arc<Recorder>> }` ;
  `pub struct ShotRequest { pub name: String, pub dir: PathBuf, pub source: ShotSource, pub hotsample: Option<HotsampleRequest>, pub monitor: Option<usize>, pub clipboard: bool }` ;
  `pub struct ShotOutcome { pub info: ScreenshotInfo, pub clipboard: bool, pub hotsampled: bool }` ;
  `pub fn take_screenshot(request: &ShotRequest, warn: &mut dyn FnMut(String)) -> Result<ShotOutcome, CoreError>` :
  le déroulé actuel de `Screenshot::capture_and_save` (hotsampling puis repli, `HDR_WARNING`, `encode_png`, dossier créé,
  `save_png`, presse-papier avec avertissement en cas d'échec). Le moteur et le CLI n'ont plus d'autre chemin.
- Produces (`mux.rs`) : la taille de `ClipInfo.bytes` est lue sur le `.part` avant le renommage ; après le renommage,
  plus rien ne peut faire échouer la sauvegarde.

- [ ] **Step 1: tests unitaires** : `sanitize_name("CON") == "CON_"`, `("nul") == "nul_"`, `("Com1.beta") == "Com1_.beta"`,
  `("LPT9") == "LPT9_"`, `("Console") == "Console"`, `("COM10") == "COM10"`, `("Game...") == "Game"`,
  `("Game. . ") == "Game"`, `("...") == "Jeu"` ; tests existants inchangés. Profil avec
  `exe = 'C:\Games\StarCitizen.exe'` → avertissement contenant le fichier et `StarCitizen.exe`, et
  `find_profile(.., "StarCitizen.exe")` le trouve ; `add_game_profile(paths, r"D:\SC\StarCitizen.exe", None)` écrit
  `profiles\StarCitizen.toml` avec `exe = "StarCitizen.exe"`.
- [ ] **Step 2: test `#[ignore = "needs AMD GPU + desktop"]` `take_screenshot_of_a_monitor_saves_a_png`** : `ShotRequest`
  sur `Once(Monitor(0))`, dossier temporaire absent → PNG créé à la taille de l'écran 0, `hotsampled == false`, aucun
  avertissement ; avec `hotsample` sur un `hwnd` invalide → un avertissement contenant `taking a normal screenshot instead`
  puis `Ok`.
- [ ] **Step 3: échec attendu, implémenter, tests verts** (`cargo test --workspace`, puis
  `cargo test -p clipper-core --test screenshot -- --ignored --test-threads=1`).
- [ ] **Step 4: commit** `refactor(core): screenshot partagé, noms réservés Windows, taille lue avant renommage`.

### Task 3: Moteur : file bornée, réglages à chaud, raccourcis suspendus, Alt+F1 (Fable)

**Files:**
- Modify: `crates/clipper-core/src/engine/mod.rs`, `crates/clipper-core/src/engine/state.rs`,
  `crates/clipper-core/src/config/profile.rs`, `crates/clipper-core/src/audio/wasapi.rs`, `crates/clipper-cli/src/main.rs`
  (`describe` des nouveaux textes si besoin)
- Test: `crates/clipper-core/tests/engine.rs`

**Interfaces:**
- Consumes: `take_screenshot` (T2).
- Produces (`engine/mod.rs`) :
  - `pub const EVENT_QUEUE: usize = 256;` : `mpsc::sync_channel(EVENT_QUEUE)` ; tous les émetteurs (thread du moteur,
    `clipper-save`, `clipper-shot`) font `try_send` ; file pleine → événement perdu, compteur partagé incrémenté ; au
    sondage suivant où la file a de la place, le moteur émet `Warning("<n> engine events dropped")` et remet le compteur à
    zéro. Aucun émetteur ne bloque jamais.
  - `pub const NO_BUFFER: &str = "no buffer running";`, `pub const SHOT_BUSY: &str = "screenshot already in progress";`,
    `pub const SETTINGS_PENDING: &str = "recording settings changed: they apply when the buffer restarts";` (textes
    actuels réutilisés).
  - `pub fn apply_config(&mut self, config: Config) -> Result<(), CoreError>` : `config.hotkeys()` validé d'abord ; si
    les raccourcis changent : l'ancien `HotkeyListener` (et son thread de relais) est libéré **avant** d'enregistrer les
    nouveaux (permutation clip ↔ screenshot possible) ; échec → les anciens sont réenregistrés et l'erreur renvoyée
    (rien d'autre n'est appliqué) ; si même les anciens échouent, le moteur continue sans raccourcis et émet
    `Error`. Puis `Request::Config(Box<Config>)` au thread du moteur : dossier de la bibliothèque, son, presse-papier,
    exclusions (`Detector::set_lists`), `[profile]` ; profil du jeu courant re-résolu ; si le recorder tourne et que
    `!old.same_recording(&new)` → `Warning(SETTINGS_PENDING)`.
  - `pub fn suspend_hotkeys(&mut self, suspended: bool) -> Result<(), CoreError>` : `true` libère le listener (les
    combinaisons ne sont plus réservées : le sélecteur de l'UI peut les recevoir) ; `false` le recrée ; idempotent.
  - Profils rechargés à chaud : l'empreinte de `profiles\` devient la liste triée `(nom, mtime, taille)` de ses `*.toml`
    (plus la date du dossier) ; un fichier modifié sur place est relu au sondage suivant, le profil du jeu courant est
    re-résolu (hotsampling et `auto_buffer` tout de suite) et `SETTINGS_PENDING` est émis comme ci-dessus.
- Produces (`profile.rs`) : `impl Profile { pub fn same_recording(&self, other: &Profile) -> bool }` (compare
  `buffer_seconds`, `resolution`, `fps`, `bitrate_mbps`, `codec`, `tracks`, `mic`, `voice`).
- Produces (`state.rs`) : `pub(crate) enum ShotSubject { Game, Desktop }` et
  `pub(crate) fn screenshot_subject(game: Option<&DetectedGame>, foreground_pid: Option<u32>) -> ShotSubject` : `Game`
  seulement si un jeu tourne **et** que la fenêtre au premier plan appartient à son PID ; sinon `Desktop` (écran sous la
  souris, dossier `Bureau`). `plan_screenshot` l'utilise (`GetForegroundWindow` + `window_process_id`). Alt+F10 et Alt+F9
  ne changent pas.
- Produces (`wasapi.rs`) : `AudioCapture::open` sur un thread STA (`CoGetApartmentType` = `APTTYPE_STA` ou
  `APTTYPE_MAINSTA`) → `CoreError::Audio("audio capture cannot be opened on an STA thread")`, avant tout appel COM.

- [ ] **Step 1: tests unitaires** : `screenshot_subject` (pas de jeu → `Desktop` ; jeu, premier plan = son PID → `Game` ;
  jeu, premier plan = autre PID → `Desktop` ; jeu, premier plan inconnu → `Desktop`) ; `same_recording` (fps différent →
  `false`, hotsampling différent → `true`) ; empreinte des profils : fichier réécrit sur place avec un autre `mtime`
  (`File::set_modified`) → empreinte différente, dossier inchangé sinon → même empreinte ; thread
  `CoInitializeEx(COINIT_APARTMENTTHREADED)` → `AudioCapture::open(..)` renvoie l'erreur contenant `STA`.
- [ ] **Step 2: tests `#[ignore = "needs desktop"]`** (raccourcis improbables `Ctrl+Alt+Shift+F20/F21/F22`,
  `feedback_sound = false`) :
  - `a_full_event_queue_never_blocks_the_engine` : sans lire les événements, 300 × `request(SaveClip)` → `stop()` rend
    la main en moins de 2 s ; variante : vider 256 événements, une requête de plus, attendre 1,5 s → un `Warning`
    contenant `events dropped`.
  - `suspended_hotkeys_are_released` : `suspend_hotkeys(true)` → le test enregistre lui-même `Ctrl+Alt+Shift+F20`
    (`RegisterHotKey` réussit), le libère ; `suspend_hotkeys(false)` → `Ok`.
  - `a_hotkey_swap_is_applied` : `apply_config` qui permute clip et screenshot → `Ok` ; raccourci pris par le test →
    `Err`, et l'ancien jeu de raccourcis marche encore (un second `apply_config` sans changement → `Ok`).
- [ ] **Step 3: test `#[ignore = "needs AMD GPU + desktop"]` `new_settings_keep_the_buffer`** : buffer du bureau
  démarré, 3 s ; `apply_config` avec `fps = 30` et `clipboard = true` → pas de `BufferStopped`, un `Warning(SETTINGS_PENDING)` ;
  `SaveClip` → durée ≥ 3 s.
- [ ] **Step 4: échec attendu, implémenter, tests verts** (`--workspace`, puis `engine` en `--ignored --test-threads=1`).
- [ ] **Step 5: commit** `feat(core): file d'événements bornée, réglages à chaud, raccourcis suspendus`.

### Task 4: Écriture des réglages et des profils (Opus)

**Files:**
- Create: `crates/clipper-core/src/config/edit.rs`
- Modify: `crates/clipper-core/src/config/mod.rs`, `crates/clipper-core/src/config/default.toml`,
  `crates/clipper-core/src/config/profile.rs`, `crates/clipper-core/src/settings.rs`, `crates/clipper-core/Cargo.toml`,
  `Cargo.toml` (`toml_edit`, même version que celle tirée par `toml 0.9` dans `Cargo.lock`)

**Interfaces:**
- Produces (`config/mod.rs`) : `Config.ui: UiConfig` ; `pub struct UiConfig { pub theme: Theme }` (`serde(default, deny_unknown_fields)`) ;
  `pub enum Theme { System, Light, Dark }` (`"system" | "light" | "dark"`, défaut `System`). Le modèle `default.toml`
  gagne, à la fin :

  ```toml
  [ui]
  theme = "system"         # system (suit Windows), light, dark
  ```

  Un `config.toml` existant sans `[ui]` reste valide (thème `system`).
- Produces: `Serialize` sur `Config`, `HotkeyConfig`, `ScreenshotConfig`, `DetectionConfig`, `UiConfig`, `Theme`, `ProfileOverrides`
  (`skip_serializing_if = "Option::is_none"`), `GameProfile`, `Codec`, `Track` (mêmes noms qu'en lecture) ;
  `Resolution` → `"native"` / `"<h>p"`, `Bitrate` → `"auto"` / entier. Ce JSON est aussi celui de l'IPC (T9).
- Produces (`edit.rs`) : `pub fn save_config(paths: &ConfigPaths, config: &Config) -> Result<(), CoreError>` et
  `pub fn save_game_profile(profile: &GameProfile) -> Result<(), CoreError>` (écrit `profile.file` : `exe`, `name`,
  surcharges). Règles : partir du texte actuel (modèle `DEFAULT_CONFIG` si `config.toml` manque) en
  `toml_edit::DocumentMut` ; pour chaque clé gérée, valeur `Some` → remplacée en gardant la décoration de l'ancienne
  (commentaire de fin de ligne compris), `None` → clé retirée ; tables créées si absentes ; le texte obtenu est relu par
  `toml::from_str` + `validate` + `hotkeys()` (erreur → rien n'est écrit) ; écriture `<fichier>.part` puis renommage.

- [ ] **Step 1: tests** (dossiers temporaires) : le test existant « le modèle se lit en `Config::default()` » couvre
  `[ui]` ; un `config.toml` sans `[ui]` → `Theme::System` ; `theme = "blue"` → `CoreError::Config` avec la ligne et les
  valeurs permises ; `save_config` avec `Theme::Dark` sur un fichier sans `[ui]` → table ajoutée, relue `Dark` ;
  `save_config(Config::default())` dans un dossier vide → texte identique à `DEFAULT_CONFIG` ; sur le modèle, `fps = 120` et `clip = "Ctrl+F10"` → seules ces deux lignes changent (diff ligne à
  ligne), `codec = "hevc"           # hevc, h264, av1` garde son commentaire, `load_config` rend la config enregistrée ;
  `library_dir = Some(D:\Clips)` puis `None` → clé ajoutée puis retirée, commentaire `# library_dir = …` intact ;
  `fps = 0` → `Err`, fichier inchangé, aucun `.part` ; un commentaire ajouté à la main par l'utilisateur dans `[profile]`
  survit ; `save_game_profile` d'un profil dont `codec` passe à `h264` garde les commentaires du fichier et
  `load_game_profiles` relit la valeur ; aller-retour JSON : `serde_json` d'une `Config` puis `from_value` → égal.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`cargo test --workspace`).
- [ ] **Step 3: commit** `feat(core): écriture des réglages et profils en gardant les commentaires`.

### Task 5: Crate `clipper-library` : index, rescan, renommage, déplacement (Opus)

**Files:**
- Create: `crates/clipper-library/Cargo.toml`, `crates/clipper-library/src/lib.rs` (`LibraryError`, réexports),
  `crates/clipper-library/src/model.rs`, `crates/clipper-library/src/db.rs`, `crates/clipper-library/src/scan.rs`,
  `crates/clipper-library/src/probe.rs`, `crates/clipper-library/src/relocate.rs`
- Modify: `Cargo.toml` (membre, `rusqlite = { version = …, features = ["bundled"] }` dans `[workspace.dependencies]`)

**Interfaces:**
- Consumes: `clipper_core::init`, `clipper_core::library::{sanitize_name, DESKTOP_NAME}`.
- Produces (`model.rs`, tous `Serialize`, `Deserialize` pour la requête) :
  `pub enum MediaKind { Clip, Screenshot }` (`"clip"` / `"screenshot"`) ;
  `pub enum UploadStatus { None, Queued, Uploading, Done, Failed }` (minuscules) ;
  `pub struct MediaItem { pub id: i64, pub path: PathBuf, pub name: String /* nom de fichier */, pub game: String, pub kind: MediaKind, pub taken_at: String, pub duration_ms: Option<u64>, pub bytes: u64, pub width: Option<u32>, pub height: Option<u32>, pub hdr: bool, pub upload_status: UploadStatus, pub share_url: Option<String>, pub mtime_ms: i64 }` ;
  `pub struct LibraryQuery { pub game: Option<String>, pub kind: Option<MediaKind>, pub from: Option<String>, pub to: Option<String>, pub search: Option<String> }`
  (`from`/`to` = `"AAAA-MM-JJ"` inclus, `Default`) ; `pub struct GameCount { pub game: String, pub count: u64 }` ;
  `pub struct RescanReport { pub added: Vec<MediaItem>, pub updated: Vec<MediaItem>, pub removed: Vec<i64>, pub parts_deleted: u32, pub root_missing: bool }`.
- Produces (`lib.rs`) : `pub enum LibraryError { Sqlite(rusqlite::Error), Io(std::io::Error), NotFound(i64), NameTaken(PathBuf), InvalidName, Recycle(String), Thumbnail(String) }` (thiserror) ;
  `pub fn default_thumbs_dir() -> Result<PathBuf, LibraryError>` (`%LOCALAPPDATA%\Raidtech Clipper\thumbs`).
- Produces (`db.rs`) : `pub struct Library` avec `Library::open(db: &Path, root: PathBuf) -> Result<Library, LibraryError>`
  (base absente → créée ; base illisible → renommée `library.db.corrupt-<AAAAMMJJ-HHMMSS>` et recréée, avertissement
  `tracing`), `fn root(&self) -> &Path`, `fn set_root(&mut self, root: PathBuf)`,
  `fn rescan(&mut self) -> Result<RescanReport, LibraryError>`, `fn add_file(&mut self, path: &Path) -> Result<Option<MediaItem>, LibraryError>`
  (`None` : hors de `<racine>\<dossier>\`, ou pas `.mp4`/`.png` ; chemin déjà indexé → ligne mise à jour),
  `fn list(&self, query: &LibraryQuery) -> Result<Vec<MediaItem>, LibraryError>` (tri `taken_at` puis `id` décroissants ;
  `search` = nom de fichier contient, casse ignorée, `%` et `_` échappés), `fn games(&self) -> Result<Vec<GameCount>, LibraryError>`
  (par nom), `fn get(&self, id: i64) -> Result<MediaItem, LibraryError>`,
  `fn rename(&mut self, id: i64, new_name: &str) -> Result<MediaItem, LibraryError>` (`sanitize_name(new_name)` + extension
  d'origine, même dossier ; nom vide après nettoyage → `InvalidName` ; cible existante → `NameTaken`),
  `fn forget(&mut self, ids: &[i64]) -> Result<(), LibraryError>`.
  Table `media` : `path TEXT UNIQUE COLLATE NOCASE`, `game`, `kind`, `taken_at`, `duration_ms`, `bytes`, `width`,
  `height`, `hdr`, `upload_status`, `share_url`, `mtime_ms` ; index sur `taken_at` et `game` ; `user_version = 1`.
- Produces (`scan.rs`) : `pub(crate) fn taken_at_from_name(stem: &str) -> Option<String>` (` AAAA-MM-JJ HH-MM-SS` en fin
  de nom, suivi ou non de ` (n)` → `"AAAA-MM-JJ HH:MM:SS"`, date invalide → `None`). Règles du rescan :
  - racine absente → `root_missing = true`, **aucune** ligne retirée ;
  - ligne dont le chemin n'est pas sous la racine actuelle (dossier changé sans déplacement) → retirée (`removed`) ;
  - `<racine>\<dossier>\*.part` dont la date de modification a plus de **10 min** → supprimé (compté) ; plus récent → gardé ;
  - chemin connu, même `(bytes, mtime_ms)` → rien ; changé → nouvelle lecture des métadonnées (`updated`) ;
  - ligne dont le fichier a disparu → rattachée à un fichier non indexé de même `(bytes, mtime_ms)` s'il y en a
    exactement un (déplacé ou renommé : `id`, statut et lien conservés, `game` = nouveau dossier), sinon retirée ;
  - nouveau fichier → inséré (`added`).
- Produces (`probe.rs`) : `pub(crate) fn probe(path: &Path, kind: MediaKind) -> Probe` (`duration_ms`, `width`, `height`
  en `Option` : MP4 par `ffmpeg_next::format::input`, PNG par l'en-tête du crate `png`) ; un fichier illisible est
  indexé quand même, sans durée ni taille d'image.
- Produces (`relocate.rs`, déplacement de la bibliothèque, en trois temps pour ne pas garder le verrou de `Library`
  pendant les copies) :
  `pub struct Move { pub id: i64, pub from: PathBuf, pub to: PathBuf }` ;
  `pub struct MoveProgress { pub done: u32, pub total: u32, pub current: PathBuf }` (`Serialize`) ;
  `pub struct MoveReport { pub moved: Vec<Move>, pub failed: Vec<(PathBuf, String)>, pub source_kept: Vec<PathBuf> }` (`Serialize`) ;
  `Library::plan_move(&self, new_root: &Path) -> Result<Vec<Move>, LibraryError>` (chaque ligne de l'ancienne racine →
  `new_root\<dossier>\<nom>` ; même racine → liste vide) ;
  `pub fn move_files(moves: Vec<Move>, progress: &mut dyn FnMut(MoveProgress)) -> MoveReport` (sans verrou) ;
  `Library::apply_moves(&mut self, report: &MoveReport) -> Result<(), LibraryError>` (chemins et `game` des lignes
  déplacées mis à jour, `id`, statut d'upload et lien conservés) ;
  `pub(crate) fn move_one(from: &Path, to: &Path, same_volume: bool) -> Result<PathBuf, MoveError>` (renvoie le chemin
  final). Règles de `move_one` : dossier cible créé ; nom pris → ` (2)`, ` (3)`… ; même volume → `fs::rename` ; sinon
  copie vers `<cible>.part`, taille comparée à la source (écart → `.part` supprimé, échec), date de modification de la
  source reportée sur la copie, renommage `.part` → cible, puis suppression de la source ; source impossible à supprimer
  → succès avec la source dans `source_kept` (deux exemplaires, aucun perdu). Tout échec avant le renommage final laisse
  la source intacte et pas de `.part`. `move_files` continue après un échec, appelle `progress` une fois par fichier, et
  retire les dossiers de jeu de l'ancienne racine devenus vides (`remove_dir`, jamais récursif). La date de modification
  étant conservée, les clés des miniatures (`<id>-<mtime_ms>`) ne changent pas.

- [ ] **Step 1: tests** (dossiers temporaires ; les MP4 de test sont écrits par un petit générateur commun aux tests,
  encodeur logiciel `mpeg4` de FFmpeg, 2 s à 320×180) : `taken_at_from_name("Star Citizen 2026-03-07 09-04-05")`,
  avec ` (2)`, sans date, date `2026-13-40` ; rescan d'une racine avec `Jeu A\a.mp4`, `Jeu A\b.png`, `c.mp4` à la racine
  (ignoré), `Jeu A\sous\d.mp4` (ignoré) → deux lignes, durée ≈ 2000 ms ± 100, 320×180, jeu `Jeu A` ; second rescan →
  rapport vide ; fichier renommé dans le même dossier puis rescan → même `id`, nouveau `name` ; dossier `Jeu A` renommé
  `Jeu B` → mêmes `id`, `game == "Jeu B"` ; fichier supprimé → `removed` ; racine renommée → `root_missing`, `list` rend
  toujours les deux lignes ; `.part` vieux de 11 min (`set_modified`) supprimé, `.part` récent gardé ; MP4 tronqué à
  100 octets → indexé, `duration_ms == None` ; `list` : filtre jeu, type, `from`/`to` bornes incluses, recherche `"citizen"`
  trouve `Star Citizen …`, recherche `"50%"` ne prend pas tout ; `rename` vers `"Mon clip"` → `Mon clip.mp4`, `id`
  inchangé ; vers un nom pris → `NameTaken` ; vers `"??"` → `InvalidName` ; `add_file` hors racine → `None` ; base corrompue
  (octets aléatoires) → rouverte vide, fichier `.corrupt-*` présent.
  Déplacement : racine A avec `Jeu\a.mp4` et `Jeu\b.png` → `plan_move(B)` + `move_files` + `apply_moves` → fichiers dans
  `B\Jeu\`, absents de A, `A\Jeu` supprimé, mêmes `id`, `mtime_ms` inchangé, `progress` appelé deux fois (`total == 2`) ;
  `move_one(.., same_volume: false)` (chemin de copie) → contenu identique octet pour octet, date de modification
  identique, ni `.part` ni source restants ; cible déjà prise → ` (2)` ; source ouverte sans partage (`share_mode(0)`)
  → dans `failed`, toujours dans A, sa ligne inchangée, l'autre fichier déplacé ; `plan_move` vers la même racine →
  vide ; échec simulé de la vérification de taille (`#[cfg(test)]` qui tronque la copie) → source intacte, aucun `.part`.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`cargo test -p clipper-library`, puis `--workspace`).
- [ ] **Step 3: commit** `feat(library): index SQLite, rescan, renommage et déplacement`.

### Task 6: Miniatures par FFmpeg (Fable)

**Files:**
- Create: `crates/clipper-library/src/thumbs.rs`
- Modify: `crates/clipper-library/src/lib.rs`
- Test: `crates/clipper-library/tests/thumbs.rs`

**Interfaces:**
- Consumes: `MediaItem` (T5).
- Produces: `pub struct Thumbnailer` avec `Thumbnailer::new(dir: PathBuf) -> Self`,
  `pub fn get(&self, item: &MediaItem) -> Result<PathBuf, LibraryError>` (fichier en cache
  `<dir>\<id>-<mtime_ms>.jpg` s'il existe, sinon généré : sémaphore interne de 2 générations, les autres attendent ;
  les anciennes versions `<id>-*.jpg` sont effacées), `pub fn forget(&self, id: i64)` (efface `<id>-*.jpg`),
  `pub fn clear_failures(&self)` (appelé après un rescan), `pub const THUMB_WIDTH: u32 = 480;`,
  `pub fn frame_time_us(duration_us: Option<i64>) -> i64` (`min(durée / 4, 5 000 000)`, 0 sans durée).
- Déroulé : ouvrir le fichier (`format::input`), flux vidéo « best » ; clip : `seek` en arrière vers `frame_time_us`, décoder
  jusqu'à la première image de pts ≥ cible (ou la dernière si la fin arrive) ; PNG : première image ; `swscale` vers
  `YUVJ420P` 480 × hauteur au ratio arrondie au pair ; encodeur `mjpeg` (`qscale` 4) ; écriture `.part` puis renommage.
  Décodeur logiciel (`thread_count` 2). Un échec est mémorisé pour `(id, mtime_ms)` : `get` renvoie l'erreur sans
  rouvrir le fichier jusqu'à `clear_failures`.

- [ ] **Step 1: tests unitaires** : `frame_time_us(None) == 0`, `(Some(8_000_000)) == 2_000_000`,
  `(Some(60_000_000)) == 5_000_000`, `(Some(0)) == 0`.
- [ ] **Step 2: tests** (générateur de la T5) : clip de 8 s rouge pendant 1 s puis vert → miniature JPEG 480×270
  (décodée par FFmpeg), pixel central vert ; PNG 1000×500 bleu (`encode_png`) → 480×240 bleue ; second `get` → même
  chemin, fichier non réécrit (date inchangée) ; `mtime_ms` changé → nouveau fichier, l'ancien effacé ; fichier tronqué →
  `Err(Thumbnail)`, second appel → `Err` sans relire (compteur d'ouvertures interne exposé en `#[cfg(test)]`) ; 6 `get`
  en parallèle sur 6 clips → jamais plus de 2 générations simultanées (compteur de test).
- [ ] **Step 3: test `#[ignore = "needs AMD GPU"]` `thumbnail_of_a_real_hevc_clip`** : clip HEVC enregistré par
  `Recorder` (écran 0, 3 s) → miniature 480 de large, moins de 150 ms (affiché).
- [ ] **Step 4: échec attendu, implémenter, tests verts** (`-p clipper-library`, puis le test ignoré).
- [ ] **Step 5: commit** `feat(library): miniatures JPEG des clips et screenshots`.

### Task 7: Suppression vers la corbeille (Fable)

**Files:**
- Create: `crates/clipper-library/src/recycle.rs`
- Modify: `crates/clipper-library/src/lib.rs`, `Cargo.toml` (features windows `Win32_UI_Shell`, `Win32_UI_Shell_Common`,
  `Win32_System_Com` déjà là)
- Test: `crates/clipper-library/tests/recycle.rs`

**Interfaces:**
- Produces: `pub struct RecycleReport { pub recycled: Vec<PathBuf>, pub kept: Vec<(PathBuf, String)> }` et
  `pub fn move_to_recycle_bin(paths: &[PathBuf]) -> Result<RecycleReport, LibraryError>`.
- Déroulé : sur un thread à soi, `CoInitializeEx(COINIT_APARTMENTTHREADED)` ; `IFileOperation` avec
  `FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOFX_RECYCLEONDELETE` ; un
  `IFileOperationProgressSink` dont `PreDeleteItem` renvoie `E_ABORT` pour un élément sans
  `TSF_DELETE_RECYCLE_IF_POSSIBLE` (**jamais** de suppression définitive) et dont `PostDeleteItem` note le résultat par
  élément. Un chemin absent ou verrouillé va dans `kept` avec sa raison (texte de `HRESULT`) ; les autres partent quand
  même. `Err` seulement si COM ou l'opération elle-même ne peut pas être créée.

- [ ] **Step 1: tests `#[ignore = "needs desktop shell; leaves files in the recycle bin"]`** (fichiers `clipper-test-*.txt`
  dans `%TEMP%`) : un fichier → `recycled`, plus sur le disque, présent dans la corbeille (énumération de
  `FOLDERID_RecycleBinFolder`, nom d'affichage) ; chemin inexistant → `kept`, pas de panique ; trois fichiers dont un
  ouvert sans partage (`share_mode(0)`) → deux `recycled`, un `kept` avec une raison non vide, ce fichier toujours là.
- [ ] **Step 2: implémenter, tests verts** (`cargo test -p clipper-library --test recycle -- --ignored --test-threads=1`).
- [ ] **Step 3: contrôle manuel consigné dans le rapport** : sur un volume sans corbeille si la machine en a un (clé USB
  FAT32 ou lecteur `subst`), le fichier reste, raison affichée.
- [ ] **Step 4: commit** `feat(library): suppression vers la corbeille Windows`.

### Task 8: Hôte Tauri : moteur, instance unique, zone de notification, toasts (Fable)

**Files:**
- Create: `app/src-tauri/src/host.rs`, `app/src-tauri/src/status.rs`, `app/src-tauri/src/tray.rs`,
  `app/src-tauri/src/windows.rs`, `app/src-tauri/src/logging.rs`, `app/src-tauri/src/state.rs`
- Modify: `app/src-tauri/src/lib.rs`, `app/src-tauri/Cargo.toml` (`tauri` feature `tray-icon`, plugins single-instance,
  notification, autostart, dialog, opener ; `tracing-appender`), `app/src-tauri/capabilities/default.json`

**Interfaces:**
- Consumes: `Engine`, `EngineAction`, `EngineEvent`, `NO_BUFFER`, `SHOT_BUSY`, `SETTINGS_PENDING`, `HDR_WARNING`,
  `apply_config`, `suspend_hotkeys` (T3) ; `Library`, `Thumbnailer` (T5, T6).
- Produces (`state.rs`) : `pub struct AppState { pub paths: ConfigPaths, pub config: Mutex<Result<Config, String>>, pub host: EngineHost, pub library: Mutex<Library>, pub thumbs: Thumbnailer }`.
  `#[derive(Serialize, Clone)] pub struct LibraryChange { pub added: Vec<MediaItem>, pub updated: Vec<MediaItem>, pub removed: Vec<i64>, pub reset: bool }`
  (charge de l'événement `library-changed`).
  Ordre des verrous : `config` → `library` ; `host` n'est jamais pris avec `library` ; le thread d'événements ne prend
  jamais le verrou du moteur.
- Produces (`status.rs`, logique pure) : `#[derive(Serialize, Clone, Default, PartialEq)] pub struct EngineStatus { pub running: bool, pub error: Option<String>, pub game: Option<String>, pub game_exe: Option<String>, pub buffer: Option<BufferStatus>, pub pending_settings: bool }`,
  `pub struct BufferStatus { pub target: String, pub width: u32, pub height: u32, pub fps: u32, pub codec: String, pub bitrate_bps: u64, pub seconds: u32 }`
  (le bandeau d'état en tire « 2 min en mémoire, 742 Mo » = `bitrate_bps / 8 × seconds`),
  `impl EngineStatus { pub fn apply(&mut self, event: &EngineEvent) }` (`BufferStopped` efface `buffer` et
  `pending_settings` ; `Warning(SETTINGS_PENDING)` met `pending_settings`) ;
  `pub struct Toast { pub title: String, pub body: String }`, `pub fn toast_for(event: &EngineEvent) -> Option<Toast>` :
  `ClipSaved` → (`Clip enregistré`, `<nom du fichier> · <durée arrondie> s`) ; `ScreenshotSaved` →
  (`Screenshot enregistré`, `<nom>` + ` · copié dans le presse-papier` si `clipboard`) ; `Error(m)` →
  (`Raidtech Clipper : erreur`, `m`) ; `Warning(NO_BUFFER)` → (`Raidtech Clipper`, `Aucun buffer en cours`) ;
  `Warning(SHOT_BUSY)` → (`Raidtech Clipper`, `Screenshot déjà en cours`) ; `Warning(HDR_WARNING)` → (`Raidtech Clipper`,
  `HDR non pris en charge en V1`) ; le reste → `None`. `pub fn media_path(event: &EngineEvent) -> Option<&Path>`.
  `pub fn tray_tooltip(status: &EngineStatus) -> String` : `Raidtech Clipper — buffer : <target>, <seconds> s` /
  `— en attente d'un jeu` / `— moteur arrêté : <erreur>`, coupé à 127 caractères sur une frontière de caractère.
- Produces (`host.rs`) : `pub struct EngineHost` avec `fn start(&self, app: &AppHandle, config: Config, paths: ConfigPaths)`
  (thread `clipper-app-start` : `Engine::start` ; succès → moteur gardé, thread `clipper-app-events` lancé ; échec →
  `status.error`, toast), `fn request(&self, action: EngineAction) -> Result<(), String>` (`Le moteur ne tourne pas`),
  `fn apply_config(&self, app: &AppHandle, config: Config) -> Result<(), String>` (moteur arrêté → `start`),
  `fn suspend_hotkeys(&self, suspended: bool) -> Result<(), String>`, `fn status(&self) -> EngineStatus`,
  `fn shutdown(&self)` (prend le moteur et appelle `stop()`). Thread `clipper-app-events`, par événement : `status.apply`,
  infobulle et libellé du menu, `media_path` → `library.add_file` puis émission `library-changed`
  (`LibraryChange { added: [item], reset: false, .. }`), toast (`tauri-plugin-notification`), émission
  `engine-status`. Il se termine quand le moteur s'arrête (canal fermé).
- Produces (`windows.rs`) : `pub enum WindowKind { Library, Settings }` ; `pub fn open(app: &AppHandle, kind: WindowKind) -> tauri::Result<()>`
  (fenêtre existante → affichée, restaurée, focus ; sinon créée : `library` / `library.html` / `Raidtech Clipper — Bibliothèque`
  1280×800, min 800×500 ; `settings` / `settings.html` / `Raidtech Clipper — Réglages` 960×720, min 720×520). Fermer une
  fenêtre la détruit. Destruction de `settings` → `host.suspend_hotkeys(false)` (filet de sécurité du sélecteur).
- Produces (`tray.rs`) : menu (ids) `library` « Ouvrir la bibliothèque », `clip` « Enregistrer un clip (<raccourci>) »,
  `screenshot` « Screenshot (<raccourci>) », `toggle` « Démarrer le buffer (<raccourci>) » / « Arrêter le buffer
  (<raccourci>) », `settings` « Réglages… », `quit` « Quitter » ; clic gauche sur l'icône → bibliothèque ;
  `pub fn refresh(app: &AppHandle, status: &EngineStatus, hotkeys: &HotkeyConfig)`.
- Démarrage (`lib.rs::run`) : plugin single-instance **en premier** (seconde instance → la première ouvre la bibliothèque,
  sauf si les arguments contiennent `--autostart` ; la seconde se termine) ; `logging::init()` ; `clipper_core::init()` ;
  `load_config` (échec → `config = Err(message)`, moteur non démarré, toast, fenêtre de réglages ouverte) ;
  `Library::open(paths.dir/library.db, racine)` ; zone de notification ; `host.start` ; rescan sur un thread
  `clipper-app-rescan` puis `library-changed { reset: true }` ; sans `--autostart` → bibliothèque ouverte.
  `RunEvent::ExitRequested` sans code (dernière fenêtre fermée) → `prevent_exit()` ; menu Quitter → `host.shutdown()`
  sur un thread puis `app.exit(0)` ; `RunEvent::Exit` → `host.shutdown()` si pas déjà fait.

- [ ] **Step 1: tests unitaires de `status.rs`** : chaque ligne de `toast_for` ci-dessus (textes exacts) ; `apply` :
  `BufferStarted` puis `BufferStopped` → `buffer == None` ; `GameStarted` puis `GameStopped` ; `Warning(SETTINGS_PENDING)`
  → `pending_settings` ; `tray_tooltip` d'une cible de 200 caractères ≤ 127 caractères, se termine proprement sur un
  caractère accentué ; `media_path` d'un `ClipSaved`.
- [ ] **Step 2: implémenter** ; `cargo test -p raidtech-clipper` vert, `cargo clippy -p raidtech-clipper -- -D warnings`.
- [ ] **Step 3: vérification manuelle consignée** (`npm run tauri dev`) : icône et menu présents ; Alt+F9 / Alt+F10 /
  Alt+F1 sur le bureau → toasts et fichiers dans `Bureau\` ; menu « Enregistrer un clip » idem ; seconde instance →
  bibliothèque de la première, un seul processus ; fermer toutes les fenêtres → l'app reste ; plus aucun processus
  `msedgewebview2.exe` enfant de l'app 10 s après (`Get-CimInstance Win32_Process` par `ParentProcessId`) — sinon,
  enquêter (environnement WebView2 partagé gardé vivant) et le dire dans le rapport ; raccourci Alt+F10 pris par un autre
  programme (petit script PowerShell qui fait `RegisterHotKey`) → l'app démarre, toast d'erreur, bibliothèque utilisable.
- [ ] **Step 4: commit** `feat(app): moteur dans l'app, zone de notification, toasts, instance unique`.

### Task 9: Commandes Tauri, protocole des miniatures, contrat front (Opus)

**Files:**
- Create: `app/src-tauri/src/commands/mod.rs`, `app/src-tauri/src/commands/library.rs`,
  `app/src-tauri/src/commands/settings.rs`, `app/src-tauri/src/commands/engine.rs`, `app/src-tauri/src/protocol.rs`,
  `app/src/lib/types.ts`, `app/src/lib/api.ts`, `app/src/lib/mock.ts`, `app/src/lib/fixtures/*.json`,
  `app/src/lib/contract.test.ts`
- Modify: `app/src-tauri/src/lib.rs` (`invoke_handler`, protocole `thumb`)

**Interfaces:**
- Consumes: `AppState`, `EngineHost`, `EngineStatus` (T8) ; `Library` (dont `plan_move`, `apply_moves`), `move_files`,
  `Thumbnailer`, `move_to_recycle_bin` (T5–T7) ;
  `save_config`, `save_game_profile` (T4) ; `load_game_profiles`, `add_game_profile`, `Config::hotkeys`.
- Chaque commande est un `#[tauri::command]` mince autour d'une fonction `*_impl` testable sans runtime Tauri.
- Produces (commandes) :
  - bibliothèque : `library_list(query: LibraryQuery) -> Vec<MediaItem>`, `library_games() -> Vec<GameCount>`,
    `library_rename(id: i64, name: String) -> MediaItem`, `library_delete(ids: Vec<i64>) -> DeleteResult`
    (`{ deleted: Vec<i64>, kept: Vec<{ id, reason }> }` : corbeille, puis `forget` + `thumbs.forget` des supprimés),
    `library_reveal(id: Option<i64>)` (`explorer /select,<chemin>` ou la racine), `library_open(id: i64)` (application
    par défaut, plugin opener), `library_rescan() -> RescanReport` (+ `thumbs.clear_failures()`, émission
    `library-changed`) ;
  - réglages : `settings_get() -> SettingsView` (`{ config: Option<Config>, error: Option<String>, config_file: String, library_dir: String /* effectif */, autostart: bool }`),
    `settings_save(config: Config, autostart: bool, move_files: bool) -> SettingsView` (`save_config` → état →
    `host.apply_config` → autostart → émission `config-changed` (`Config`) → si la racine change : avec `move_files`,
    `plan_move` (verrou court), `move_files` sur un thread `clipper-app-move` qui émet `library-move-progress`
    (`MoveProgress`) puis `library-move-done` (`MoveReport`), `apply_moves` (verrou court) ; dans tous les cas `set_root`,
    rescan, `library-changed { reset: true }` ; la commande rend la main sans attendre la fin du déplacement), `settings_reset() -> SettingsView`
    (`config.toml` copié en `config.toml.bak`, modèle réécrit, moteur démarré), `buffer_estimate(profile: ProfileOverrides, game: Option<ProfileOverrides>) -> u64`
    (`resolve`, taille de l'écran principal, `video_settings`, `estimated_buffer_bytes`), `open_config_file()` ;
  - profils : `profiles_list() -> ProfilesView` (`{ profiles: Vec<GameProfile>, warnings: Vec<String> }`),
    `profile_add(exe: String, name: Option<String>) -> GameProfile`, `profile_save(profile: GameProfile) -> GameProfile`,
    `profile_delete(exe: String)` (fichier vers la corbeille) ;
  - raccourcis : `hotkeys_check(hotkeys: HotkeyConfig) -> ()` (erreur = message de `Config::hotkeys`, qui nomme la clé),
    `hotkeys_suspend(suspended: bool)` ;
  - moteur : `engine_request(action: "clip" | "screenshot" | "toggle_buffer")`, `engine_status() -> EngineStatus`.
- Produces (événements) : `engine-status` (`EngineStatus`), `library-changed` (`LibraryChange` de la T8, recopié en TS),
  `config-changed` (`Config`), `library-move-progress` (`MoveProgress`), `library-move-done` (`MoveReport`).
- Produces (`protocol.rs`) : protocole asynchrone `thumb` ; chemin `/<id>-<mtime_ms>` → `thumbs.get` sur un pool de
  2 threads en priorité `THREAD_PRIORITY_BELOW_NORMAL` → `200 image/jpeg` avec `Cache-Control: max-age=31536000, immutable` ;
  inconnu ou échec → `404`.
- Produces (`api.ts`) : une fonction typée par commande, `onEngineStatus(cb)`, `onLibraryChanged(cb)`,
  `onConfigChanged(cb)`, `onMoveProgress(cb)`, `onMoveDone(cb)`,
  `thumbUrl(item: MediaItem): string` (`convertFileSrc(\`${id}-${mtime_ms}\`, 'thumb')`) ; hors Tauri
  (`!('__TAURI_INTERNALS__' in window)`), `api.ts` délègue à `mock.ts` (données des fixtures, 5 000 médias générés pour
  la grille, miniatures en SVG de couleur unie).

- [ ] **Step 1: tests Rust des `*_impl`** (dossiers temporaires, sans moteur) : `library_delete_impl` d'un fichier gardé
  ouvert → dans `kept` avec raison, ligne conservée ; `settings_save_impl` avec `fps = 0` → `Err` contenant `fps`, fichier
  intact ; `settings_reset_impl` sur un `config.toml` invalide → `.bak` présent, `SettingsView.error == None` ;
  `buffer_estimate_impl` HEVC 120 s à 50 Mbit/s fixes → 750 000 000 ± 1 % ; `hotkeys_check_impl` avec deux fois
  `Alt+F10` → `Err` contenant `toggle_buffer` ou `screenshot` ; `profile_add_impl` d'un chemin complet → `exe` sans dossier ;
  `relocate_impl` (partie de `settings_save` qui suit le changement de racine, émetteur d'événements injecté) : sans
  déplacement → fichiers restés dans A, index vide de A puis rempli depuis B ; avec déplacement → fichiers dans B,
  mêmes `id`, un `library-move-progress` par fichier puis un `library-move-done`.
- [ ] **Step 2: test de contrat** : un test Rust sérialise `MediaItem`, `RescanReport`, `EngineStatus`, `SettingsView`
  (`Config::default()`), `ProfilesView`, `DeleteResult`, `MoveProgress`, `MoveReport` et compare au contenu de `app/src/lib/fixtures/<nom>.json` (variable
  `UPDATE_FIXTURES=1` pour les réécrire) ; `contract.test.ts` importe chaque fixture avec `satisfies <Type>` et vérifie
  quelques valeurs (`codec === "hevc"`, `resolution === "native"`, `bitrate_mbps === "auto"`, `ui.theme === "system"`,
  `tracks` = `["mix", "game", "voice", "mic", "gvm"]`).
- [ ] **Step 3: échec attendu, implémenter, tests verts** (`cargo test -p raidtech-clipper`, `npm run check`, `npm test`).
- [ ] **Step 4: commit** `feat(app): commandes, protocole des miniatures et contrat du front`.

### Task 10: Thèmes et fenêtre bibliothèque (Opus)

**Files:**
- Create: `app/src/library/Grid.svelte`, `app/src/library/MediaCard.svelte`, `app/src/library/Filters.svelte`,
  `app/src/library/RenameDialog.svelte`, `app/src/library/ConfirmDelete.svelte`, `app/src/lib/StatusBanner.svelte`,
  `app/src/lib/AppFrame.svelte` (barre de titre + navigation, partagé avec les réglages), `app/src/lib/theme.css`,
  `app/src/lib/theme.ts`, `app/src/lib/filters.ts`, `app/src/lib/format.ts`, `app/src/lib/filters.test.ts`,
  `app/src/lib/format.test.ts`, `app/src/lib/theme.test.ts`
- Modify: `app/src/library/App.svelte`, `app/src/library/main.ts` et `app/src/settings/main.ts` (thème appliqué avant
  le premier rendu), `app/src/lib/mock.ts` (paramètre d'URL `?theme=` pour la revue visuelle)

**Interfaces:**
- Consumes: `api.ts`, `types.ts`, `thumbUrl`, `onConfigChanged` (T9).
- Produces (`theme.css`) : les jetons de la section « Direction visuelle retenue », pour `:root[data-theme="light"]` et
  `:root[data-theme="dark"]` ; c'est le seul fichier du front qui contient des couleurs.
- Produces (`theme.ts`) : `type ThemeSetting = 'system' | 'light' | 'dark'` ;
  `function resolveTheme(setting: ThemeSetting, systemDark: boolean): 'light' | 'dark'` ;
  `function startTheme(initial: ThemeSetting): { set(setting: ThemeSetting): void; stop(): void }` : pose `data-theme` sur
  `<html>`, appelle `getCurrentWindow().setTheme(...)` (`null` pour `system`), écoute
  `matchMedia('(prefers-color-scheme: dark)')` et réapplique en direct quand Windows change si le réglage est `system` ;
  chaque page l'appelle avec `config.ui.theme` (de `settings_get`) avant de monter, et `set` sur `config-changed`.
- Produces (`StatusBanner.svelte`) : bandeau d'état de la maquette, alimenté par `engine_status` / `onEngineStatus` ;
  utilisé par la bibliothèque (et repris par les réglages pour `pending_settings`).
- Produces (`filters.ts`) : `type DatePreset = 'all' | 'today' | '7d' | '30d' | 'custom'` ;
  `type FilterState = { game: string | null; kind: MediaKind | null; date: DatePreset; from?: string; to?: string; search: string }` ;
  `function toQuery(state: FilterState, today: string): LibraryQuery` (`7d` = `from` = aujourd'hui − 6 jours,
  `to` = aujourd'hui ; recherche coupée et vide → absente) ; `applyChange(items: MediaItem[], change: LibraryChange, query: LibraryQuery): MediaItem[]`
  (ajoute les nouveaux qui passent le filtre, à leur place dans le tri ; met à jour ; retire) ;
  `type SortKey = 'newest' | 'oldest' | 'largest'`, `sortItems(items, key): MediaItem[]` (côté front, liste déjà chargée) ;
  `groupByGame(items): { game: string; items: MediaItem[]; count: number; bytes: number }[]` (groupes dans l'ordre du
  premier élément de chacun après tri).
- Produces (`format.ts`) : `formatDuration(ms)` (`0:07`, `2:00`, `1:02:03`), `formatBytes(n)` (`12,3 Mo`, `1,2 Go`,
  `850 ko`, virgule décimale), `formatTakenAt(s)` (`12 déc. 2026 · 21:04`), `formatResolution(w, h)` (`3440×1440`).
- Comportement : grille de miniatures groupée par jeu comme la maquette (`loading="lazy"`, `content-visibility: auto`,
  pas de bibliothèque de virtualisation) ; bandeau d'état en haut ; barre de commandes jeu (`library_games`, avec
  compte), type (Clips et screenshots / Clips / Screenshots), date (presets + plage), tri (Plus récents / Plus anciens /
  Plus gros) ; recherche par nom dans la barre de titre (anti-rebond 200 ms) ; carte : miniature, durée ou `PNG`, badge
  « Partagé », nom, date, taille ; navigation : Bibliothèque (active) et Réglages (ouvre la fenêtre de réglages) ; double-clic →
  `library_open` ; menu contextuel et boutons : Renommer (F2), Mettre à la corbeille (Suppr, confirmation « Mettre N
  élément(s) à la corbeille ? »), Ouvrir le dossier ; sélection multiple Ctrl/Maj ; bouton « Ouvrir le dossier de la
  bibliothèque ». À l'ouverture : `library_rescan` ; ensuite `onLibraryChanged` (`reset` → recharger la liste).
  États : bibliothèque vide (« Aucun clip pour l'instant. En jeu, <raccourci clip> enregistre les dernières
  secondes. »), aucun résultat pour les filtres (bouton « Effacer les filtres »), dossier introuvable
  (`root_missing` : chemin affiché, bouton vers les réglages), miniature en échec (icône du type). Éléments gardés à la
  suppression : message par fichier. **Suivre la direction retenue et la maquette** pour la mise en page, les couleurs,
  la typographie et les états.

- [ ] **Step 1: tests Vitest** : `toQuery` pour chaque preset avec `today = "2026-12-12"` (`7d` → `from "2026-12-06"`,
  `to "2026-12-12"`), recherche `"  "` → absente ; `applyChange` : ajout d'un clip qui ne passe pas le filtre de jeu →
  ignoré, qui passe → en tête, `removed` → retiré ; `sortItems` pour les trois clés (égalité départagée par `id`) ;
  `groupByGame` de 3 éléments sur 2 jeux → 2 groupes, comptes et tailles justes ; les exemples de format ci-dessus.
  `theme.test.ts` : `resolveTheme('system', true) === 'dark'`, `('system', false) === 'light'`, `('light', true) === 'light'`,
  `('dark', false) === 'dark'` ; avec un faux `matchMedia`, `startTheme('system')` puis bascule du système → `data-theme`
  passe à `dark` ; `set('light')` → `light` et la bascule suivante ne change plus rien ; `theme.css` lu comme texte :
  les deux blocs définissent exactement le même ensemble de jetons ; aucun fichier `.svelte` de `app/src` ne contient de
  couleur en dur (`#rgb[a]`, `#rrggbb[aa]`, `rgb(`, `hsl(`), seulement des `var(--…)`.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`npm test`, `npm run check`).
- [ ] **Step 3: revue visuelle** : `npm run dev`, page `library.html` (faux backend, 5 000 médias) comparée à l'onglet B
  de la maquette, **dans les deux thèmes** (`?theme=light` / `?theme=dark`, lus par le faux backend) ; défilement fluide ;
  captures des deux thèmes jointes au rapport.
- [ ] **Step 4: vérification dans l'app** (`npm run tauri dev`) : renommer, corbeille, ouvrir le dossier, un clip
  Alt+F10 apparaît sans recharger ; bibliothèque ouverte, mode Windows « clair » puis « sombre » (Paramètres →
  Personnalisation → Couleurs) → la fenêtre et sa barre de titre suivent sans la rouvrir.
- [ ] **Step 5: commit** `feat(app): fenêtre bibliothèque`.

### Task 11: Fenêtre réglages et sélecteur de raccourcis (Opus)

**Files:**
- Create: `app/src/settings/General.svelte`, `app/src/settings/Hotkeys.svelte`, `app/src/settings/HotkeyPicker.svelte`,
  `app/src/settings/Recording.svelte`, `app/src/settings/Detection.svelte`, `app/src/settings/ConfigError.svelte`,
  `app/src/settings/MoveLibrary.svelte`, `app/src/lib/hotkey.ts`, `app/src/lib/settingsForm.ts`,
  `app/src/lib/hotkey.test.ts`, `app/src/lib/settingsForm.test.ts`
- Modify: `app/src/settings/App.svelte`

**Interfaces:**
- Consumes: `api.ts` (T9) ; `theme.ts`, `theme.css`, `AppFrame.svelte`, `StatusBanner.svelte` (T10).
- Produces (`hotkey.ts`) : `type KeyInput = { code: string; altKey: boolean; ctrlKey: boolean; shiftKey: boolean; metaKey: boolean }` ;
  `function comboFromKey(e: KeyInput): { combo: string } | { error: string } | null` : `null` tant que seules des
  touches de modification sont pressées ; touche lue sur `code` (indépendante de la disposition : `KeyA`→`A`,
  `Digit1`→`1`, `F1`…`F24`) ; texte au format de `Hotkey` (`Ctrl+Alt+Shift+Win+<touche>`, dans cet ordre) ; refus :
  autre touche (`Touche non prise en charge : F1–F24, A–Z, 0–9`), lettre ou chiffre sans Ctrl, Alt ni Win
  (`Ajoutez Ctrl, Alt ou Win : cette touche sert à écrire`), `Alt+F4` (`Alt+F4 ferme les fenêtres`).
- Produces (`settingsForm.ts`) : `toForm(config: Config): SettingsForm`, `fromForm(form: SettingsForm, base: Config): Config`
  (ne touche pas aux champs que le formulaire n'expose pas ; `SettingsForm` porte aussi `autostart` et `moveFiles`,
  passés à côté de la `Config` à `settings_save`), `validate(form): Record<string, string>` (mêmes bornes que
  `ProfileOverrides::validate` : 1–3600 s, 1–240 fps, 1–1000 Mbit/s, facteur 2–4), `isDirty(form, saved): boolean`,
  `estimateWarning(bytes: number): string | null` (> 2 Go → `Le buffer occupera environ <x> Go de mémoire`).
- Sections : Général (**Thème : Système / Clair / Sombre**, sélecteur segmenté, défaut Système, appliqué tout de suite
  en aperçu dans la fenêtre et aux autres fenêtres après Enregistrer ; dossier de la bibliothèque + Parcourir via le
  plugin dialog ; quand le dossier change, case **« Déplacer les fichiers existants »** décochée par défaut, avec le texte
  « Sinon, les fichiers déjà enregistrés restent dans <ancien dossier> et n'apparaissent plus dans la bibliothèque » ;
  Démarrer avec Windows ; son ; copie des screenshots dans le presse-papier) ;
  Raccourcis (trois `HotkeyPicker`) ; Enregistrement = profil par défaut `[profile]` (buffer auto, durée, résolution,
  fps 30/60/120/144/180 + valeur actuelle si autre, débit auto ou Mbit/s, codec HEVC / H.264, AV1 affiché seulement s'il
  est déjà dans le fichier, pistes = les cinq de `Track::ALL` avec leurs titres : Mix, Jeu, Voix, Micro,
  Jeu + Voix + Micro, micro, voix, hotsampling + facteur ; estimation mémoire via `buffer_estimate`) ;
  Détection (exécutables exclus, ajout/retrait). Bouton Enregistrer actif si `isDirty` et sans erreur ; après
  enregistrement, `pending_settings` de `engine-status` → bandeau « Les réglages vidéo et audio s'appliqueront au prochain
  démarrage du buffer ». `config.toml` invalide → `ConfigError` (message avec ligne et colonne, « Ouvrir config.toml »,
  « Recharger », « Rétablir les valeurs par défaut »).
- `MoveLibrary.svelte` : après un Enregistrer avec déplacement, panneau de progression (`onMoveProgress` : « <done> sur
  <total> », nom du fichier en cours, barre) qui reste ouvert si la fenêtre change de section ; à la fin (`onMoveDone`)
  : nombre de fichiers déplacés, liste des échecs (fichier + raison, « laissé dans l'ancien dossier ») et des originaux
  qui n'ont pas pu être supprimés après copie ; bouton « Ouvrir l'ancien dossier ».
- `HotkeyPicker` : « Modifier » → `hotkeys_suspend(true)` → saisie (`keydown` avec `preventDefault`) → combo valide →
  `hotkeys_check` avec les trois valeurs → erreur affichée sous le champ ou valeur retenue ; Échap ou perte de focus →
  annulation ; dans tous les cas `hotkeys_suspend(false)` à la fin de la saisie (et la T8 rétablit à la destruction de la
  fenêtre). **Suivre la direction retenue et la maquette.**

- [ ] **Step 1: tests Vitest** : `comboFromKey` : `{code:"F10", altKey}` → `Alt+F10` ; `{code:"Digit1", ctrlKey, altKey}`
  → `Ctrl+Alt+1` (AZERTY : `code` et non `key`) ; `{code:"KeyS", ctrlKey, shiftKey}` → `Ctrl+Shift+S` ;
  `{code:"KeyA"}` et `{code:"KeyA", shiftKey}` → erreur « Ajoutez Ctrl, Alt ou Win… » ; `{code:"F9"}` → `F9` ;
  `{code:"F4", altKey}` → erreur Alt+F4 ; `{code:"Tab", altKey}` → erreur touche ; `{code:"AltLeft", altKey}` → `null` ;
  `settingsForm` : `fromForm(toForm(c), c)` égal à `c` pour `Config` par défaut et pour une config avec `codec: "av1"`
  (conservé) et `ui.theme: "dark"` ; `toForm(Config::default)` expose cinq pistes dans l'ordre Mix, Jeu, Voix, Micro,
  Jeu + Voix + Micro ; formulaire où seul le dossier change → `moveFiles` décoché par défaut ; `validate` sur `fps 0` et `buffer_seconds 3601` ; `estimateWarning(3e9)` non nul, `(1e9)` nul.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`npm test`, `npm run check`).
- [ ] **Step 3: revue visuelle** (`npm run dev`, `settings.html`, y compris l'état `ConfigError`, le conflit de
  raccourci et la progression du déplacement) contre l'onglet B de la maquette, dans les deux thèmes.
- [ ] **Step 4: vérification dans l'app** : re-saisir `Alt+F10` pour le clip fonctionne (raccourci suspendu) ; permuter
  clip et screenshot puis Enregistrer → les deux touches marchent sans relancer ; fermer la fenêtre pendant une saisie →
  Alt+F10 refonctionne ; changer fps pendant un buffer → bandeau, buffer conservé ; « Démarrer avec Windows » → valeur
  présente puis absente dans `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` ; commentaires de `config.toml` intacts ;
  Thème Sombre enregistré → la bibliothèque ouverte passe en sombre ; Système → suit Windows ; dossier changé sans la case
  → fichiers restés, bibliothèque vide puis remplie par les nouveaux clips ; avec la case, vers un autre disque (ou une
  clé USB) → progression, fichiers déplacés, miniatures toujours là, un fichier ouvert dans un lecteur pendant le
  déplacement → signalé et resté en place.
- [ ] **Step 5: commit** `feat(app): fenêtre réglages et choix des raccourcis`.

### Task 12: Profils par jeu dans les réglages (Opus)

**Files:**
- Create: `app/src/settings/Profiles.svelte`, `app/src/settings/ProfileEditor.svelte`, `app/src/lib/profileForm.ts`,
  `app/src/lib/profileForm.test.ts`
- Modify: `app/src/settings/App.svelte` (section Jeux)

**Interfaces:**
- Consumes: `profiles_list`, `profile_add`, `profile_save`, `profile_delete`, `buffer_estimate`, `engine_status` (T9) ;
  `validate` de `settingsForm.ts` (T11).
- Produces (`profileForm.ts`) : `type Field = keyof ProfileOverrides` ; `effective(field, base: ProfileOverrides, game: ProfileOverrides)`
  (valeur du jeu sinon de `[profile]` sinon intégrée, avec sa provenance `'jeu' | 'défaut'`) ;
  `setInherited(game, field): ProfileOverrides` (retire la clé) ; `setValue(game, field, value): ProfileOverrides`.
- Comportement : liste des profils (nom, exe, fichier) et des avertissements de `profiles_list` (fichier ignoré + raison) ;
  Ajouter : depuis un `.exe` choisi (dialog, filtre `*.exe`) ou « Jeu en cours » (`game_exe` de l'état), nom facultatif ;
  éditeur : chaque champ du profil est « hérité » (valeur du défaut affichée) ou défini pour ce jeu ; Enregistrer →
  `profile_save` ; Supprimer → confirmation, fichier à la corbeille ; jeu en cours modifié → même bandeau que la T11.
  **Suivre la direction retenue et la maquette.**

- [ ] **Step 1: tests Vitest** : `effective("fps", {fps:120}, {})` → 120 provenance `défaut` ; `(.., {fps:120}, {fps:30})`
  → 30 `jeu` ; `(.., {}, {})` → 60 (intégré) ; `setInherited` retire la clé ; `setValue` puis `setInherited` → objet de
  départ.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`npm test`, `npm run check`).
- [ ] **Step 3: vérification dans l'app**, dans les deux thèmes : ajouter `StarCitizen.exe` depuis un chemin → `profiles\StarCitizen.toml` ;
  passer `hotsampling` à vrai pendant que l'app suit un jeu factice (exécutable d'une fenêtre de test ajouté comme
  profil) → pris en compte au screenshot suivant sans relancer l'app ; supprimer → fichier dans la corbeille ; profil invalide écrit à la main →
  avertissement visible avec le nom du fichier.
- [ ] **Step 4: commit** `feat(app): profils par jeu dans les réglages`.

### Task 13: Installeur NSIS, FFmpeg épinglé, licences (Opus)

**Files:**
- Create: `app/src-tauri/licenses/` (copie de `LICENSE`, `FFmpeg-LGPL-2.1.txt` et `FFMPEG.md` : version exacte, URL de
  l'archive et des sources, rappel que les DLL peuvent être remplacées), `docs/benchmarks/2026-12-plan-4.md` (squelette)
- Modify: `scripts/setup-ffmpeg.ps1`, `app/src-tauri/tauri.conf.json`, `README.md`

**Interfaces:**
- `setup-ffmpeg.ps1` : URL d'une version datée de BtbN (pas `latest`), SHA-256 attendu en dur, vérifié par
  `Get-FileHash` avant extraction (écart → arrêt, rien d'installé) ; `-Version` garde son rôle ; la licence de l'archive
  (`LICENSE.txt` / `COPYING.LGPLv2.1`) est copiée dans `third_party/ffmpeg/`.
- `tauri.conf.json` : `bundle.targets: ["nsis"]`, `nsis.installMode: "currentUser"`, langues `French` et `English`,
  `webviewInstallMode` `downloadBootstrapper`, `bundle.resources` : DLL FFmpeg à côté de l'exe et `licenses/*` dans
  `licenses\`, `bundle.license` `GPL-3.0-or-later`, `bundle.publisher`, raccourci du menu Démarrer (porteur de l'AUMID des
  toasts).

- [ ] **Step 1: épingler FFmpeg** : choisir la version datée actuelle compatible `ffmpeg-next 9.1`, relever son SHA-256 ;
  `.\scripts\setup-ffmpeg.ps1 -Force` → OK ; hachage modifié à la main → échec propre.
- [ ] **Step 2: configurer le bundle** (icône provisoire de la T1 et identifiant `com.raidtech.clipper`, validés par
  l'utilisateur ; le futur logo remplacera seulement `icons/source.svg`, puis `npm run tauri icon`), puis `npm run tauri build` → `Raidtech Clipper_0.1.0_x64-setup.exe`.
- [ ] **Step 3: vérifier l'installation** (rapport) : installer, l'app démarre depuis le menu Démarrer, les DLL et
  `licenses\` sont dans le dossier d'installation, un toast porte le nom « Raidtech Clipper » (pas PowerShell),
  « Démarrer avec Windows » pointe vers l'exe installé avec `--autostart` ; désinstaller : l'exe et la clé Run partent,
  `%APPDATA%\Raidtech Clipper` reste sauf si l'utilisateur coche la suppression des données.
- [ ] **Step 4: README** : installer, compiler l'installeur, emplacement des réglages, de l'index et des miniatures,
  licences.
- [ ] **Step 5: commit** `feat(app): installeur NSIS, FFmpeg épinglé et licences`.

### Task 14: Validation

- [ ] **Step 1 (contrôleur)** : `cargo test --workspace` ; `cargo test --workspace -- --ignored --test-threads=1` ;
  `cd app; npm run check; npm test` ; `npm run tauri build`. Installer, puis consigner dans
  `docs/benchmarks/2026-12-plan-4.md` : RAM (octets privés) et CPU de l'app au repos **sans fenêtre** (cible : moteur
  < 50 Mo hors buffer, ~0 % CPU hors sondage), avec la bibliothèque ouverte, puis 10 s après sa fermeture (processus
  WebView2 disparus) ; temps d'ouverture de la bibliothèque avec 1 000 médias ; premier affichage des miniatures.
- [ ] **Step 2 (contrôleur)** : dérouler à la main les cinq points de la Review Focus et noter le résultat de chacun.
- [ ] **Step 3 (utilisateur, reporté à la fin de tous les plans)** : fiche `2026-12-plan-4.md` : toasts et son en jeu
  (plein écran et sans bordure, ARC Raiders, Star Citizen, Helldivers 2), Alt+F1 jeu au premier plan / jeu en
  arrière-plan, changement de réglages pendant une partie, démarrage avec Windows après un redémarrage réel, perte de FPS
  avec la bibliothèque fermée (< 3 %), et mesure des pics de débit VBR pour décider de `rc_buffer_size` (suivi du Plan 1).
