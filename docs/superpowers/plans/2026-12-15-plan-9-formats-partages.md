# Plan 9 : formats d'export, 900p, panneau Partages — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Exporter un clip en MP4 (défaut), MKV, WebM (AV1 + Opus), GIF animé ou audio seul (M4A), un screenshot en JPEG ou WebP (le PNG reste l'original), enregistrer en 900p, et un panneau Partages au style de l'app avec « Retirer les indisponibles » et « Effacer l'historique ».

**Architecture:** Le FFmpeg allégé est recompilé avec libopus, libwebp, les conteneurs Matroska/WebM/GIF, l'encodeur GIF et les filtres de palette. Dans `clipper-edit`, un `Container` choisi dans l'éditeur (`EditState.container`) décide du conteneur, des codecs et des règles du plan (`ExportPlan.container`) ; `Writer` écrit le conteneur demandé. Les screenshots passent par une fonction `export_image` de `clipper-edit`. Les partages gagnent une suppression en base (`Library::delete_shares`) et une commande `shares_clear`.

**Tech Stack:** Rust 2024 (ffmpeg-next, rusqlite), FFmpeg 9.1 allégé (mingw, Docker), Tauri 2, Svelte 5 + TypeScript, Vitest.

**Spec:** les demandes de l'utilisateur du 2026-12-15 et ses réponses, résumées ici (pas de document à part) :
- clips : MP4 par défaut, plus MKV, WebM (AV1), GIF animé, audio seul (M4A) ;
- screenshots : exporter dans d'autres formats, le PNG restant celui par défaut ;
- une résolution d'enregistrement entre 720p et 1080p (900p) ;
- panneau Partages au style visuel du reste de l'app, un bouton qui efface tous les partages (les envois en cours continuent), un bouton qui retire les partages plus disponibles (échoués, annulés, et ceux dont le média n'existe plus) ;
- libopus et libwebp ajoutés à FFmpeg (accord explicite de l'utilisateur, seule exception à « aucune nouvelle dépendance »).

## Global Constraints

- Textes de l'interface en français, journaux en anglais.
- Aucune nouvelle dépendance Rust ou npm. Seules libopus et libwebp entrent, compilées en statique dans les DLL FFmpeg (le contrôle `allowed=` de `build.sh` doit rester vert : DLL dépendant seulement de Windows).
- Chaque commande Tauri enveloppe un `*_impl` testé.
- Aucune couleur en dur dans le front : jetons de `app/src/lib/theme.css` seulement.
- Fichiers écrits en `.part` puis renommés (`clipper_core::library::reserve_path`).
- Le moteur ne s'arrête jamais pour une erreur d'export, de profil ou d'icône.
- Le style par défaut ressemble aux Paramètres de Windows 11 : pas de contour blanc sur les contrôles, pas de liste déroulante native (`Select.svelte`).
- `cargo fmt` seulement sur les fichiers touchés (`rustfmt --edition 2024 <fichiers>`) : `icons.rs` a des changements non commités de l'utilisateur, qui n'entrent dans aucun commit.
- Docker Desktop doit tourner pour la tâche 2 (`docker version` répond) ; sinon demander à l'utilisateur de le lancer.
- Bibliothèque : seuls `.mp4` et `.png` sont des médias. Les copies dans les nouveaux formats ne sont pas indexées : l'éditeur et la bibliothèque proposent « Ouvrir le dossier » à leur place.

## Review Focus

- Un clip long exporté en GIF (5 min) : l'export ne doit pas saturer la mémoire ; le plan prévient dès 30 s et le GIF est limité à 480 px de haut, 15 i/s.
- Un clip sans piste Mix ou sans aucune piste audio exporté en M4A : refus clair (« Ce clip n'a pas de son »), pas de fichier vide.
- Deux exports successifs vers le même nom dans un autre format : la numérotation ` (2)` doit tenir compte de l'extension du format choisi (`free_stem`).
- Un `EditState` enregistré avant ce plan (sans `container`) se relit en MP4.
- « Effacer l'historique » pendant un envoi : l'envoi continue et reste dans la liste ; son fichier temporaire n'est pas touché.

---

### Task 1: 900p

**Files:**
- Modify: `crates/clipper-core/src/config/profile.rs` (`RESOLUTIONS`, `Deserialize`), `crates/clipper-core/src/config/default.toml:31`, `README.md:373`
- Modify: `app/src/lib/types.ts:193`, `app/src/lib/settingsForm.ts:50`, `app/src/lib/contract.test.ts:126`

**Interfaces:**
- Produces: la valeur `"900p"` (Rust `Resolution::Height(900)`, TS `Resolution` inclut `'900p'`).

- [ ] **Step 1: Tests qui échouent.** Dans `profile.rs` : `nine_hundred_p_is_read_and_written` — `overrides("resolution = \"900p\"").unwrap().resolution == Some(Resolution::Height(900))` et la sérialisation JSON donne `"900p"`. Dans `contract.test.ts`, ajouter `'900p'` à `RESOLUTIONS` (entre `'720p'` et `'1080p'`).
- [ ] **Step 2:** `cargo test -p clipper-core --lib profile` et `npm --prefix app test` : échec attendu.
- [ ] **Step 3:** Ajouter `"900p"` à `RESOLUTIONS` (ordre `native, 720p, 900p, 1080p, 1440p, 2160p`) et au `match` ; `Resolution` TS ; `{ value: '900p', label: '900p' }` entre 1080p et 720p dans `settingsForm.ts` ; commentaires de `default.toml` et du README : `native, 720p, 900p, 1080p, 1440p, 2160p`.
- [ ] **Step 4:** Les deux suites passent ; `npm --prefix app run check` : 0 erreur.
- [ ] **Step 5:** Commit `feat: résolution d'enregistrement 900p`.

### Task 2: FFmpeg avec libopus, libwebp, MKV, WebM, GIF

**Files:**
- Modify: `scripts/ffmpeg/build.sh`, `scripts/ffmpeg/sources.txt`, `scripts/ffmpeg/Dockerfile` (si un outil manque), `scripts/ffmpeg-pins.txt`
- Modify: `app/src-tauri/licenses/FFMPEG.md`, `README.md:152-169`, `scripts/third-party-licenses.ps1:170`
- Modify: `crates/clipper-core/tests/ffmpeg_smoke.rs`, `crates/clipper-edit/src/lib.rs:64`

**Interfaces:**
- Produces: dans les DLL : encodeurs `libopus`, `libwebp`, `gif` ; muxers `matroska`, `webm`, `gif`, `image2`, `webp` ; filtres `fps`, `palettegen`, `paletteuse`. Nouvelle archive épinglée dans `ffmpeg-pins.txt`, installée dans `third_party/ffmpeg`.

- [ ] **Step 1: Tests qui échouent.** `ffmpeg_smoke.rs` : `ffmpeg_has_the_export_formats` vérifie que `ffmpeg::encoder::find_by_name` trouve `libopus`, `libwebp`, `gif`, et que `ffmpeg::format::output_as` accepte `matroska`, `webm`, `gif` (sur des chemins temporaires). `lib.rs` : ajouter `fps`, `palettegen`, `paletteuse` à `the_ffmpeg_build_has_the_editor_filters`.
- [ ] **Step 2:** Lancés sur l'ancienne build : échec attendu.
- [ ] **Step 3:** Sources : ajouter à `sources.txt` les archives officielles `opus-1.5.2.tar.gz` (downloads.xiph.org) et `libwebp-1.5.0.tar.gz` (storage.googleapis.com/downloads.webmproject.org), avec leur SHA-256 calculé au téléchargement et comparé à celui publié par le projet quand il existe. Dans `build.sh`, après dav1d et sur le modèle de zlib (statique dans `$DEPS`) : `./configure --host=$HOST --prefix=$DEPS --enable-static --disable-shared` puis `make install`, avec `--disable-doc --disable-extra-programs` pour opus et `--disable-libwebpdemux --disable-libwebpmux` laissés par défaut pour webp (garder `libsharpyuv`, dont libwebp a besoin). Configure FFmpeg : `--enable-libopus --enable-libwebp`, encodeurs `+libopus,libwebp,gif`, muxers `mp4,matroska,webm,gif,image2,webp`, filtres `+fps,palettegen,paletteuse`. Copier `opus-COPYING.txt` et `libwebp-COPYING.txt` dans `$STAGE/licenses`, les lister dans `BUILDINFO.txt` et dans l'en-tête du script.
- [ ] **Step 4:** `.\scripts\build-ffmpeg.ps1`, puis `.\scripts\setup-ffmpeg.ps1 -Archive third_party\ffmpeg-build\dist\<nom>.zip -Force` après avoir mis la nouvelle ligne (même version `9.1`, nouveau SHA) dans `ffmpeg-pins.txt` à la place de l'ancienne. Contrôle : `build.sh` ne signale aucune DLL hors Windows.
- [ ] **Step 5:** `cargo test --workspace` (tous verts, dont les deux tests de l'étape 1) ; `cargo test -p clipper-core --test ffmpeg_smoke`.
- [ ] **Step 6:** `FFMPEG.md` (liste des composants, licences, table version/archive/SHA, sources), README « FFmpeg épinglé », `third-party-licenses.ps1` (« dav1d, zlib, Opus, libwebp et les en-têtes AMF »).
- [ ] **Step 7:** Commit `build(ffmpeg): libopus, libwebp, conteneurs MKV/WebM/GIF, encodeur GIF, filtres de palette` (sans l'archive : `third_party/` n'est pas versionné).

### Task 3: Export d'une image (JPEG, WebP)

**Files:**
- Create: `crates/clipper-edit/src/image.rs`
- Modify: `crates/clipper-edit/src/lib.rs` (module et `pub use`)
- Test: dans `image.rs` (`#[cfg(test)]`)

**Interfaces:**
- Consumes: `clipper_core::library::reserve_path`, le décodage PNG déjà utilisé par `shares.rs:490` (`decode_png`, à déplacer dans `clipper_core::screenshot` s'il est privé à l'app, en gardant son appelant).
- Produces:
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub enum ImageFormat { Jpeg, Webp }`
  - `impl ImageFormat { pub fn extension(self) -> &'static str }` → `"jpg"`, `"webp"`
  - `pub fn export_image(source: &Path, format: ImageFormat) -> Result<PathBuf, EditError>` : écrit `<stem de la source>.<ext>` à côté de la source (` (2)`… si pris), `.part` puis renommé.

- [ ] **Step 1: Tests qui échouent.** `a_png_becomes_a_jpeg_beside_it` : un PNG 64×48 écrit par `encode_png`, exporté en JPEG → fichier `x.jpg`, commence par `FF D8 FF`, `ffprobe` (helper de `tests/common` ou commande `ffprobe`) donne 64×48. `a_png_becomes_a_webp_beside_it` : commence par `RIFF`, octets 8..12 = `WEBP`. `a_taken_name_is_numbered` : `x.jpg` existe déjà → `x (2).jpg`. `a_missing_source_is_an_error` : `EditError::Io`.
- [ ] **Step 2:** `cargo test -p clipper-edit --lib image` : échec.
- [ ] **Step 3:** Implémenter : décodage PNG → RGB24 → `sws_scale` vers `yuvj420p` (mjpeg, `qscale` 2, soit ~95 %) ou `yuv420p` (libwebp, `quality` 90) ; un paquet encodé écrit tel quel (mjpeg donne un JFIF complet ; pour WebP, passer par le muxer `webp` pour l'en-tête RIFF).
- [ ] **Step 4:** Tests verts ; `cargo clippy -p clipper-edit --all-targets -- -D warnings`.
- [ ] **Step 5:** Commit `feat(edit): export d'une image en JPEG ou WebP`.

### Task 4: « Exporter en… » pour les screenshots

**Files:**
- Modify: `app/src-tauri/src/commands/library.rs` (+ enregistrement de la commande dans `lib.rs` / `main.rs` là où sont les autres `library_*`)
- Modify: `app/src/lib/api.ts`, `app/src/lib/types.ts`, `app/src/lib/mock.ts`, `app/src/library/App.svelte`, `app/src/library/actions.ts` (ou le fichier qui définit `actionsFor` / `Action`)

**Interfaces:**
- Consumes: `clipper_edit::{export_image, ImageFormat}` (tâche 3).
- Produces:
  - `pub(crate) fn library_export_image_impl(state: &AppState, id: i64, format: ImageFormat) -> Result<String, String>` : le chemin écrit ; refus `"Seuls les screenshots s'exportent en image."` pour un clip.
  - Commande `library_export_image(app, id: i64, format: ImageFormat) -> Result<String, String>` (dans `blocking`).
  - Commande `library_reveal_path(app, path: String) -> Result<(), String>` : ouvre l'Explorateur sur un fichier **dans le dossier de la bibliothèque seulement** (`library_reveal_path_impl(state, path)` refuse un chemin hors de la racine : `"Ce fichier n'est pas dans la bibliothèque."`). Sert aussi à la tâche 9.
  - TS : `export type ImageFormat = 'jpeg' | 'webp'`, `libraryExportImage(id, format)`, `libraryRevealPath(path)`.

- [ ] **Step 1: Tests qui échouent (Rust).** `a_screenshot_is_exported_as_jpeg` (PNG indexé → `.jpg` écrit à côté, retourné, non indexé : `library.list` inchangé) ; `a_clip_is_not_exported_as_an_image` ; `reveal_refuses_a_path_outside_the_library`.
- [ ] **Step 2:** Échec, puis implémentation, puis vert (`cargo test -p raidtech-clipper --lib export_image reveal`).
- [ ] **Step 3: Front.** Menu contextuel d'un screenshot seul (pas de sélection multiple) : entrée `{ label: 'Exporter en…', icon: 'export' (ou l'icône de l'export de l'éditeur), submenu: [JPEG, WebP] }` après « Ouvrir le dossier ». Au succès, la notice/toast existante de la bibliothèque : `Copie exportée : <nom>` avec un bouton `Ouvrir le dossier` (`libraryRevealPath`) ; à l'échec, le message reçu. Faux backend : `library_export_image` renvoie `<dossier>/<stem>.jpg|webp`, `library_reveal_path` ne fait rien.
- [ ] **Step 4:** Test Vitest sur la construction du menu si `actionsFor` est pur (screenshot → contient l'entrée ; clip → non) ; `npm --prefix app test`, `check` à 0.
- [ ] **Step 5:** Commit `feat(app): exporter un screenshot en JPEG ou WebP`.

### Task 5: Le conteneur dans le modèle et le plan d'export

**Files:**
- Modify: `crates/clipper-edit/src/model.rs`, `crates/clipper-edit/src/plan.rs`, `crates/clipper-edit/src/lib.rs`
- Modify: `app/src-tauri/src/commands/editor.rs` (`free_stem`, `editor_export_impl`), `app/src-tauri/src/commands/contract.rs:174`
- Modify: `app/src/lib/types.ts`, fixtures `app/src/lib/fixtures/*.json` concernées

**Interfaces:**
- Produces:
  - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)] #[serde(rename_all = "snake_case")] pub enum Container { #[default] Mp4, Mkv, Webm, Gif, M4a }` dans `model.rs`, avec `pub fn extension(self) -> &'static str` (`mp4`, `mkv`, `webm`, `gif`, `m4a`) et `pub fn muxer(self) -> &'static str` (`mp4`, `matroska`, `webm`, `gif`, `mp4`).
  - `EditState.container: Container` avec `#[serde(default)]`.
  - `ExportPlan.container: Container` ; `ExportPlan.audio_codec: AudioCodec` (`#[serde(rename_all = "snake_case")] pub enum AudioCodec { Aac, Opus }`) ; `ExportPlan.has_video: bool`.
  - Constantes : `pub const GIF_MAX_HEIGHT: u32 = 480; pub const GIF_FPS: i32 = 15; pub const GIF_WARN_S: u64 = 30;`
  - TS : `Container`, `AudioCodec`, champs ajoutés à `EditState` et `ExportPlan`.
- Règles de `plan_export` (en plus des actuelles) :
  - `Mp4` : inchangé. `Mkv` : comme `Mp4`, `faststart = false`.
  - `Webm` : `fast_allowed = false`, `codec = Codec::Av1`, `audio_codec = Opus`.
  - `Gif` : `fast_allowed = false`, `audio` vide, hauteur ramenée à `min(hauteur, GIF_MAX_HEIGHT)` (largeur proportionnelle, paire), `fps = (GIF_FPS, 1)`, avertissement `"Un GIF de plus de 30 s est très lourd : préférez un clip plus court."` au-delà de `GIF_WARN_S`.
  - `M4a` : `fast_allowed = false`, `has_video = false`, `width = height = 0`, refus `EditError::Invalid("Ce clip n'a pas de son.")` si aucune piste source.
  - `quality` vaut `Precise` dès que `fast_allowed` est faux (règle existante).
- `free_stem(dir, stem, ext: &str)` teste `<candidat>.<ext>` et `<candidat>.<ext>.part`. `editor_export_impl` passe `plan.container.extension()` et met `ExportJob.index = plan.container == Container::Mp4`.

- [ ] **Step 1: Tests qui échouent** (dans `plan.rs`) : `mkv_keeps_the_fast_export`, `webm_is_av1_and_opus_and_precise`, `a_gif_is_480p_15_fps_without_sound`, `a_long_gif_warns`, `m4a_has_no_video`, `m4a_of_a_silent_clip_is_refused`, et dans `model.rs` `an_edit_without_container_is_mp4` (JSON d'un `EditState` sans `container`). Dans `editor.rs` : `the_free_name_follows_the_extension` (`x.gif` pris → `x (2)` pour gif, `x` pour mp4), `only_mp4_copies_are_indexed`.
- [ ] **Step 2:** Échec, implémentation, vert (`cargo test -p clipper-edit --lib`, `cargo test -p raidtech-clipper --lib editor`).
- [ ] **Step 3:** Fixtures et `contract.rs` mis à jour ; `npm --prefix app test` (contrat) vert.
- [ ] **Step 4:** Commit `feat(edit): conteneur d'export dans le modèle et le plan`.

### Task 6: Écrire MKV et M4A

**Files:**
- Modify: `crates/clipper-edit/src/mux.rs`, `crates/clipper-edit/src/export.rs`, `crates/clipper-edit/src/video.rs` (`export_precise`)
- Test: `crates/clipper-edit/tests/export_fast.rs`, nouveau `crates/clipper-edit/tests/export_formats.rs`

**Interfaces:**
- Consumes: `Container` (tâche 5).
- Produces: `Writer::create(path: &Path, streams: &[StreamParams], container: Container, faststart: bool) -> Result<Writer, EditError>` (le paramètre `container` remplace le `"mp4"` en dur ; `movflags` seulement pour `Mp4`/`M4a`). Les deux chemins de sortie (`export.rs:95`, `video.rs:728`) utilisent `plan.container.extension()`. `export_precise` saute la vidéo quand `!plan.has_video`.

- [ ] **Step 1: Tests qui échouent.** `export_fast.rs` : `fast_export_to_mkv` (clip de `make_clip`, plan `Mkv` → fichier `.mkv`, `ffprobe` : `format_name` contient `matroska`, mêmes flux que l'export MP4). `export_formats.rs` (non ignoré, pas d'AMF) : `m4a_holds_the_sound_only` → `.m4a`, un seul flux audio `aac` par piste du plan, aucun flux vidéo, durée à ±50 ms de celle du plan.
- [ ] **Step 2:** Échec, implémentation, vert (`cargo test -p clipper-edit`).
- [ ] **Step 3:** Commit `feat(edit): export MKV et audio seul (M4A)`.

### Task 7: WebM (AV1 + Opus)

**Files:**
- Create: `crates/clipper-edit/src/opus.rs`
- Modify: `crates/clipper-edit/src/audio.rs` (`encoder`, `audio_streams`), `crates/clipper-edit/src/lib.rs`
- Test: `crates/clipper-edit/tests/export_formats.rs`

**Interfaces:**
- Consumes: `ExportPlan.audio_codec` (tâche 5), `Writer` (tâche 6), `AmfSoftEncoder::new(Codec::Av1, …)`.
- Produces: `pub(crate) struct OpusEncoder` offrant les mêmes méthodes publiques que `clipper_core::audio::AacEncoder` utilisées par `audio.rs` (même découpage en trames par l'encodeur : 960 échantillons à 48 kHz, `libopus`, `application=audio`, débit `track.bitrate_bps` ramené entre 64 et 192 kb/s). `audio.rs` choisit `AacEncoder` ou `OpusEncoder` selon `plan.audio_codec` via un `enum` local.

- [ ] **Step 1: Tests qui échouent.** `opus.rs` : `opus_encodes_a_second_of_silence` (48 000 échantillons stéréo → paquets non vides, `time_base` 1/48000). `export_formats.rs`, `#[ignore = "needs AMD GPU"]` : `webm_is_av1_and_opus` → `.webm`, `format_name` contient `webm`, vidéo `av1`, audio `opus`, durée à ±100 ms.
- [ ] **Step 2:** Échec, implémentation, vert : `cargo test -p clipper-edit` puis `cargo test -p clipper-edit --test export_formats -- --ignored`.
- [ ] **Step 3:** Commit `feat(edit): export WebM en AV1 et Opus`.

### Task 8: GIF animé

**Files:**
- Modify: `crates/clipper-edit/src/filters.rs`, `crates/clipper-edit/src/video.rs`
- Test: `crates/clipper-edit/tests/export_formats.rs`, tests unitaires de `filters.rs`

**Interfaces:**
- Consumes: plan `Gif` (tâche 5), `Writer` (tâche 6).
- Produces: `pub fn gif_filter(base: &str, width: u32, height: u32) -> String` : le filtre vidéo du plan suivi de `fps=15,scale=W:H:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4`. Un chemin d'encodage logiciel dans `video.rs` (`encoder gif`, frames `pal8`, `loop=0` sur le muxer) choisi quand `plan.container == Gif`, à la place d'`AmfSoftEncoder`.

- [ ] **Step 1: Tests qui échouent.** `filters.rs` : `the_gif_filter_makes_a_palette` (contient `palettegen` et `paletteuse`, `fps=15`). `export_formats.rs` (non ignoré : pas d'AMF) : `a_gif_is_15_fps_480p_without_sound` → `.gif`, un seul flux `gif`, hauteur ≤ 480, `r_frame_rate` 15/1, aucun flux audio.
- [ ] **Step 2:** Échec, implémentation, vert (`cargo test -p clipper-edit`).
- [ ] **Step 3:** Commit `feat(edit): export en GIF animé`.

### Task 9: Le format dans le panneau d'export

**Files:**
- Modify: `app/src/editor/ExportPanel.svelte`, `app/src/editor/exporting.ts` (+ `exporting.test.ts`), `app/src/editor/App.svelte`, `app/src/editor/ExportStatus.svelte`, `app/src/lib/mock.ts` (`fakePlan`)

**Interfaces:**
- Consumes: `EditState.container`, `ExportPlan.{container, audio_codec, has_video}` (tâche 5), `libraryRevealPath` (tâche 4).
- Produces:
  - `export const CONTAINERS: readonly { value: Container; label: string }[]` = MP4 (« MP4 »), MKV (« MKV »), WebM (« WebM (AV1) »), GIF (« GIF animé »), M4A (« Audio seul (M4A) »).
  - `export function describeCopy(plan: ExportPlan): string` : `3440×1440 · HEVC · 0:42 · 5 pistes` (actuel) ; GIF `480×200 · GIF · 15 i/s · sans son · 0:12` ; M4A `Audio seul · AAC · 0:42 · Mix`.
  - `fastRefusal` connaît les nouveaux cas : `"Le WebM est toujours réencodé en AV1."`, `"Un GIF est toujours recalculé."`, `"L'audio seul est toujours réencodé."`.

- [ ] **Step 1: Tests qui échouent** (`exporting.test.ts`) : `describeCopy` pour MP4, GIF, M4A ; `fastRefusal` pour WebM, GIF, M4A.
- [ ] **Step 2:** Échec, implémentation, vert.
- [ ] **Step 3: Panneau.** Ligne « Fichier » (avant « Préréglage ») : `Select` `id="export-container"` sur `CONTAINERS`, qui met à jour `edit.container` comme `onquality` met à jour la qualité (nouveau callback `oncontainer`). L'extension affichée à côté du nom devient `.{extension}` du plan. La ligne « Copie » utilise `describeCopy`. Faux backend : `fakePlan` applique les règles de la tâche 5 (GIF 480p sans son, M4A sans vidéo, WebM AV1).
- [ ] **Step 4: Fin d'export.** `ExportStatus` : quand `phase === 'done'` et `copy_id === null` (copie non indexée), le bouton « Afficher dans la bibliothèque » devient « Ouvrir le dossier » (`libraryRevealPath(event.path)`), « Partager » est masqué.
- [ ] **Step 5:** `npm --prefix app test`, `check` à 0 ; vérification dans le navigateur (port 1430, faux backend) : choisir GIF met la qualité à « Précis » grisée avec le motif, la copie dit « 15 i/s · sans son », l'extension `.gif`.
- [ ] **Step 6:** Commit `feat(app): choix du format dans l'export de l'éditeur`.

### Task 10: Effacer des partages (backend)

**Files:**
- Modify: `crates/clipper-library/src/db.rs`, `app/src-tauri/src/commands/share.rs`, `app/src-tauri/src/shares.rs` (constante d'événement), enregistrement de la commande

**Interfaces:**
- Produces:
  - `Library::delete_shares(&mut self, ids: &[i64]) -> Result<u32, LibraryError>` : supprime ces lignes si leur étape n'est pas ouverte (`ShareStage::is_open`), renvoie le nombre supprimé. Une ligne ouverte n'est jamais supprimée.
  - `#[derive(Deserialize)] #[serde(rename_all = "snake_case")] pub enum ShareClear { History, Unavailable }`
  - `pub(crate) fn shares_clear_impl(state: &AppState, events: &dyn Events, which: ShareClear) -> Result<Vec<i64>, String>` : `History` = tous les partages non ouverts ; `Unavailable` = étape `Failed` ou `Cancelled`, ou média dont le fichier n'existe plus (`!item.path.exists()`). Supprime aussi leur `copy_path` s'il existe encore. Envoie `SHARES_CLEARED` (`"shares-cleared"`, charge utile `{ ids: [...] }`). Renvoie les ids supprimés. L'état de partage du média (`upload_status`, `share_url`) n'est pas modifié : le lien reste en ligne.
  - Commande `shares_clear(app, which: ShareClear) -> Result<Vec<i64>, String>`.
  - TS : `sharesClear(which: 'history' | 'unavailable')`, `onSharesCleared(cb: (ids: number[]) => void)`.

- [ ] **Step 1: Tests qui échouent.** `db.rs` : `an_open_share_is_never_deleted`, `finished_shares_are_deleted`. `share.rs` : `history_keeps_the_uploads_in_progress`, `unavailable_takes_failures_cancels_and_missing_files` (un partage `Done` dont le fichier a été supprimé du disque est retiré, un `Done` dont le fichier existe reste), `clearing_tells_the_ids`.
- [ ] **Step 2:** Échec, implémentation, vert (`cargo test -p clipper-library`, `cargo test -p raidtech-clipper --lib share`).
- [ ] **Step 3:** Commit `feat(app): effacer l'historique des partages, retirer les indisponibles`.

### Task 11: Le panneau Partages au style de l'app

**Files:**
- Modify: `app/src/library/SharesPanel.svelte`, `app/src/library/App.svelte` (props), `app/src/library/share.ts` (+ test), `app/src/lib/api.ts`, `app/src/lib/mock.ts`

**Interfaces:**
- Consumes: `sharesClear`, `onSharesCleared` (tâche 10).
- Produces: props ajoutées à `SharesPanel` : `onclear: (which: 'history' | 'unavailable') => Promise<void>`. `share.ts` : `export function clearable(list: readonly ShareItem[]): { history: number; unavailable: number }` (`unavailable` compte `failed`/`cancelled` ; les fichiers manquants ne sont connus que du backend) et `export function removeShares(list, ids): ShareItem[]`.

- [ ] **Step 1: Tests qui échouent** (`share.test.ts`) : `clearable` sur une liste mêlant en cours / terminés / échoués / annulés ; `removeShares` retire seulement ces ids.
- [ ] **Step 2:** Échec, implémentation, vert.
- [ ] **Step 3: Style.** Le panneau devient un volet flottant comme `ExportPanel` : `background: var(--menu)`, `border: 1px solid var(--line)`, `border-radius: 8px`, `box-shadow: var(--shadow-menu)`, posé à 8 px du bord droit et du bas, sous la barre. En-tête : `h2.display` 16 px « Partages » + bouton `btn ghost x` comme l'export. Titres de section « En cours » / « Récents » comme `.grp` des réglages (13.5 px, 600, `--tx`). Lignes : boutons d'action en `btn ghost` icône (28 px) toujours visibles au clavier et au survol comme maintenant ; la puce de destination devient un texte `--mut` avec son icône (pas de pastille). Pied : texte « Les envois reprennent… » puis une rangée `.actions` (passage à la ligne permis) : `btn` « Retirer les indisponibles » (désactivé seulement quand `clearable().history === 0` : un partage terminé peut avoir perdu son fichier, ce que seul le backend sait) et `btn ghost danger-text` « Effacer l'historique » (désactivé si `history === 0`).
- [ ] **Step 4: Confirmation.** « Effacer l'historique » remplace la rangée par une confirmation en ligne : « Effacer l'historique des partages ? Les liens déjà en ligne restent valables. » + `btn danger` « Effacer » + `btn` « Annuler » ; le focus va sur « Annuler ». Après chaque action, une ligne d'état `role="status"` : « N partages retirés. » ou « Aucun partage à retirer. ».
- [ ] **Step 5: Branchement.** `App.svelte` passe `onclear` (`sharesClear` puis retrait local), écoute `onSharesCleared` pour retirer les ids de `shares`. Faux backend : `shares_clear` applique les règles de la tâche 10 (sans les fichiers manquants), émet `shares-cleared`.
- [ ] **Step 6:** `npm --prefix app test`, `check` à 0 ; navigateur (port 1430) : volet aux couleurs de l'app en thème sombre et clair, « Retirer les indisponibles » retire l'échec, « Effacer l'historique » demande confirmation et garde l'envoi en cours ; Échap ferme toujours le volet.
- [ ] **Step 7:** Commit `feat(app): panneau Partages au style de l'app, effacer et retirer les partages`.

### Task 12: Documentation et fiche d'essais

**Files:**
- Modify: `README.md` (export : formats ; screenshots : « Exporter en… » ; partages : les deux boutons ; résolution 900p)
- Create: `docs/benchmarks/2026-12-plan-9.md` (même plan que `2026-12-plan-8.md` : section 3 = essais de l'utilisateur : chaque format sur un vrai clip HEVC 3440×1440, ouverture dans VLC/navigateur, GIF dans Discord, M4A dans le lecteur Windows, JPEG/WebP d'un screenshot, 900p enregistré, panneau Partages)
- Create: `docs/superpowers/plans/2026-12-15-plan-9-suivi.md`

- [ ] **Step 1:** Rédiger, relire les commandes citées.
- [ ] **Step 2:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm --prefix app test`, `npm --prefix app run check`, `npm --prefix app run build` : tous verts.
- [ ] **Step 3:** Commit `docs: Plan 9 (README, fiche d'essais, suivi)`.
