# Plan 5 : éditeur — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** une fenêtre « Éditeur », ouverte depuis la bibliothèque, qui lit un clip avec le son de chaque piste réglable
en direct, permet de couper le début, la fin et des passages, de rogner, de choisir un format vertical (rognage ou fond
flou), mémorise ces réglages par clip, et exporte une copie (rapide sans réencodage, ou précise par AMF) sans jamais
toucher l'original ni gêner l'enregistrement.

**Architecture:** une nouvelle crate `clipper-edit` (indépendante de Tauri, testable seule) porte le modèle d'édition
sérialisable, le calcul du plan d'export, l'analyse du clip (pistes, images clés, formes d'onde, frise d'images),
l'export rapide (copie des paquets vidéo), l'export précis et la copie d'aperçu (décodage logiciel, filtres FFmpeg,
encodeur AMF nourri d'images en mémoire). `clipper-library` gagne une table des réglages d'édition et reconnaît les noms
des copies. L'app Tauri ajoute la fenêtre `editor`, une session d'édition (fichiers temporaires servis par le protocole
`edit` avec requêtes partielles) et un gestionnaire d'exports en arrière-plan. Le front lit la vidéo originale (ou la
copie d'aperçu) dans un `<video>` muet et chaque piste audio dans un `<audio>` relié à un `GainNode` Web Audio, calé sur
la vidéo.

**Tech Stack:** Rust 2024, `ffmpeg-next` 9.1 (build réduit du projet, `scripts/ffmpeg/`), encodeurs `h264_amf` /
`hevc_amf` / `av1_amf`, encodeur `aac` via `clipper_core::audio::aac::AacEncoder`, `rusqlite`, Tauri 2 ; front Svelte 5,
TypeScript, Vite, Vitest, Web Audio (`MediaElementAudioSourceNode`, `GainNode`).

**Spec:** `docs/superpowers/specs/2026-12-13-plan-5-editeur-design.md` (design approuvé le 2026-12-13), qui complète la
section « Éditeur » de `docs/superpowers/specs/2026-12-12-raidtech-clipper-v1-design.md`. Maquette :
`docs/design/2026-12-plan-5-maquette-editeur.html`, **option B** ; en cas de doute, la maquette fait foi pour la
disposition, `app/src/lib/theme.css` pour les couleurs. Points repris des suivis : voir « Points reportés ».

**Exécution :** sous-agents, **Opus** par défaut ; les tâches marquées **(Fable)** sont bas niveau et délicates (FFmpeg,
AMF, protocole avec requêtes partielles, threads) : les confier à Fable. Relecture finale sur Fable. Branche
`plan-5-editeur` créée depuis `main`. Essais en jeu à la fin de tous les plans.

**Hors périmètre :** disposition verticale superposée, cadre vertical animé, store d'addons, texte et transitions, export
GIF et « Discord < 10 Mo », partage (Plan 6), montage de plusieurs clips.

## Global Constraints

- **L'original n'est jamais modifié** : ni réécrit, ni renommé, ni déplacé par l'éditeur. Une copie exportée est un
  nouveau fichier écrit via `<nom>.mp4.part` puis renommé ; un export annulé ou raté ne laisse aucun fichier.
- **Ne jamais gêner l'enregistrement** : exports et copie d'aperçu sur des threads en `THREAD_PRIORITY_LOWEST`,
  décodeur FFmpeg limité à 2 threads ; si deux sessions AMF ne cohabitent pas (constat de la T1), l'encodage attend que
  le buffer soit arrêté. L'export rapide n'encode pas d'image et n'attend jamais.
- **Fenêtres détruites à la fermeture** (WebView2 libéré) ; à la fermeture de l'éditeur, sa session et ses fichiers
  temporaires disparaissent ; rien ne tourne pour lui ensuite, sauf un export lancé (qui continue jusqu'au bout).
- **Une seule fenêtre d'éditeur** (label `editor`) ; « Éditer » sur un autre clip la réutilise. Seuls les clips
  s'éditent.
- **Fichiers temporaires** : `%LOCALAPPDATA%\Raidtech Clipper\editor\<jeton>\`, supprimés à la fermeture de l'éditeur
  et au démarrage de l'app.
- **Copies** : même dossier de jeu que l'original ; nom `<nom de l'original> (édité).mp4` (format Original) ou
  `<nom de l'original> (vertical).mp4` (formats verticaux), ` (2)`, ` (3)`… si le nom est pris ; indexées aussitôt, au
  même jeu et à la date de l'original.
- **Vertical** : toujours précis, **H.264 1080×1920**, **une seule piste audio** (le mix, AAC), MP4 **faststart**.
  Cadre vertical **fixe** sur tout le clip.
- **Original** : en tête un Mix (d'origine, ou recalculé en Pistes séparées), puis Jeu, Voix, Micro présents, volumes
  appliqués ; la piste « Jeu + Voix + Micro » n'est jamais reprise. Seul le Mix porte la disposition « default ».
- **Son** : deux modes, **Son d'origine** (Mix seul, un volume, un muet) et **Pistes séparées** (Jeu, Voix, Micro ;
  les autres sons du PC n'y sont pas). Volume de 0 à 200 %. Toucher une piste passe en Pistes séparées.
- **Lecture** : écart image/son visé **≤ 40 ms**, recalé après chaque saut, pause ou reprise ; la lecture saute les
  passages retirés ; durée affichée « après coupes ».
- **Mode rapide** : on ne retire jamais ce que l'utilisateur voulait garder ; la frise montre les coupes ajustées et le
  panneau l'écart. La qualité se résume à **Rapide / Précis** (pas de débit réglable).
- **Réglages mémorisés** au fil de l'eau dans `library.db`, liés à l'`id` du média (survivent au renommage et au
  déplacement), supprimés avec le média ; « Tout réinitialiser » revient au clip brut.
- Textes de l'UI et toasts en **français** ; messages du moteur et de FFmpeg en anglais, affichés comme détail. Le front
  n'utilise que les jetons de `theme.css` (aucune couleur en dur), thèmes clair et sombre.
- **FFmpeg** : rester LGPL-2.1+ (aucun encodeur GPL : pas de x264/x265 dans le build). Tout composant ajouté passe par
  `scripts/ffmpeg/build.sh`, avec nouveau SHA-256 épinglé.
- Pas de commit de `.superpowers/`, `third_party/`, `app/node_modules/`, `app/dist/`. Pas de fusion dans `main` sans
  accord de l'utilisateur.
- Tests : `. .\scripts\dev-env.ps1` avant `cargo` ; les tests qui fabriquent des clips utilisent le `ffmpeg` complet de
  scoop sur le `PATH` (libx264/libx265 pour les sources, jamais pour l'app) ; tests GPU en
  `#[ignore = "needs AMD GPU"]`, lancés avec `--ignored --test-threads=1`.

## Review Focus

1. **Clips aux pistes inhabituelles** : sans Discord ni micro, sans piste Mix, sans audio, ou MP4 étranger dont l'audio
   n'a pas de titre : l'éditeur montre exactement les pistes présentes (la première piste audio sans titre compte comme
   Mix), l'export garde les bonnes pistes et ne plante pas. Tests : T5 (`tracks_are_recognized_by_title`), T6
   (`a_clip_without_audio_exports_video_only`).
2. **Coupes extrêmes** : début à 0, fin à la toute fin, passage retiré plus court que l'écart entre deux images clés en
   mode rapide, presque tout retiré : la copie est valide et jamais vide ; un passage « avalé » par le mode rapide est
   signalé. Tests : T3 (`a_removal_shorter_than_the_keyframe_gap_is_dropped_and_counted`,
   `at_least_100_ms_must_stay`).
3. **Original qui change pendant l'édition ou l'export** (renommé, déplacé, supprimé dans l'Explorateur, réécrit) :
   l'export échoue proprement sans `.part` restant si le fichier a disparu ; à la réouverture les réglages sont ramenés
   dans la nouvelle durée avec un avertissement. Tests : T3 (`fit_clamps_to_a_shorter_source`), T9
   (`an_export_whose_source_vanished_fails_cleanly`).
4. **Fermer ou changer de clip pendant un travail** : fermer l'éditeur pendant la copie d'aperçu ou l'export, rouvrir un
   autre clip pendant un export, lancer un second export : la copie d'aperçu s'arrête, l'export continue, le second
   export est refusé avec un message, l'ancienne session répond `404`. Tests : T8
   (`a_new_session_replaces_and_deletes_the_old_one`), T9 (`a_second_export_is_refused_while_one_runs`).
5. **Dimensions non standard** : 1920×1080, 2560×1080, 3440×1440, 1280×720, rognage aux coordonnées impaires : toutes les
   dimensions passées à l'encodeur sont paires et le cadre 9:16 reste dans l'image. Tests : T3 (`video_filters`).

## Décisions de ce plan

- **Vidéo de l'aperçu = l'original lui-même**, servi tel quel par le protocole `edit` (le spec parlait d'un « MP4 vidéo
  seule » extrait : le copier coûterait ~750 Mo de disque et plusieurs secondes pour rien, le `<video>` est muet de
  toute façon). Seules les pistes audio utiles sont extraites sans réencodage (`track-<i>.m4a`, quelques Mo).
- **Son de l'aperçu** : un `<audio>` par piste → `MediaElementAudioSourceNode` → `GainNode` (0 à 2) → sortie. Rien n'est
  décodé en entier en mémoire. Recalage : voir T10 (`syncAction`).
- **HEVC non lisible** par la fenêtre (erreur du `<video>`, ou pas d'image 3 s après le chargement) : le front demande
  la copie d'aperçu (`editor_proxy`) : H.264, 1280 px de large au plus, vidéo seule, faststart, 8 Mbit/s, fps de
  l'original ; progression affichée.
- **Modèle d'édition** : les coupes sont des points de découpe ; chaque morceau entre deux points peut être retiré.
  Le modèle vit dans le front (état, Annuler/Rétablir) et dans `clipper-edit` (mêmes champs JSON, validation, export) ;
  le calcul des parties gardées existe des deux côtés, tenu en phase par un fichier de cas commun (T3 l'écrit, Vitest
  le relit).
- **Plan d'export calculé par le cœur seul** (`plan_export`) : la frise en mode rapide et le panneau d'export
  l'affichent tel quel ; le front ne refait jamais l'ajustement aux images clés.
- **Mode rapide, ajustement** : les clips n'ont pas de B-frames, donc un morceau gardé peut **finir** sur n'importe quelle
  image : seul un **début** de morceau recule à l'image clé précédente (début du clip, reprise après un passage retiré).
  Un passage retiré rétrécit donc seulement par sa fin (plus fidèle que « des deux côtés » du spec, même principe : rien
  de voulu n'est perdu). Un clip avec B-frames n'a pas de mode rapide.
- **Audio de l'export toujours réencodé** (AAC, 192 kbit/s pour le Mix, 160 kbit/s pour les autres : `Track::bitrate_bps`),
  mixé en Rust (somme des pistes × volumes, écrêtée à ±1), y compris en mode rapide. La vidéo, elle, est copiée en
  rapide.
- **Encodeur d'export** : `h264_amf` / `hevc_amf` / `av1_amf` ouverts sur des images NV12 en mémoire (pas de texture
  D3D11), options comme l'enregistrement (`usage=transcoding`, `quality=quality`, `rc=vbr_peak`, plafond = 1,5 × le
  débit), une image clé par seconde.
- **Débits** : Vertical 16 Mbit/s au-delà de 30 fps, 10 Mbit/s sinon ; Original précis = débit vidéo de la source ×
  (surface gardée / surface source), au moins 4 Mbit/s, codec de la source ; copie d'aperçu 8 Mbit/s.
- **Fond flou** : arrière-plan réduit à 270×480 (remplissage puis recadrage), `avgblur=sizeX=10` appliqué deux fois (équivalent LGPL de `boxblur=10:2`, qui est sous GPL), agrandi à 1080×1920 ;
  premier plan à 1080 px de large, centré verticalement. Filtres ajoutés à FFmpeg : `split`, `avgblur`, `overlay`,
  `setsar`.
- **Fin d'export** : toast `Copie exportée : <nom>` (les toasts de l'app n'ont pas de bouton) ; si l'éditeur est ouvert,
  il affiche « Afficher dans la bibliothèque », qui ouvre la bibliothèque sur la copie sélectionnée.
- **Frise et formes d'onde calculées au chargement** du clip (`editor_load`, sur le pool bloquant : 12 images décodées
  aux images clés et l'audio des pistes, quelques centaines de millisecondes), plutôt qu'en tâche de fond comme le
  suggérait le spec : plus simple, et l'éditeur n'est pas utilisable avant de toute façon. À revoir si la fiche
  d'essais trouve l'ouverture lente.
- **Un seul export à la fois** ; il appartient à l'app, pas à la session : fermer l'éditeur ne l'arrête pas.
- **Préréglages** : les trois intégrés (un par format) existent dès la T3 ; les préréglages de l'utilisateur
  (`%APPDATA%\Raidtech Clipper\presets\*.toml`) arrivent en T13, dernière tâche fonctionnelle, retirable.

## Points reportés des suivis

| Point (suivi) | Traitement |
|---|---|
| P1 : la copie de partage est faststart | T6 : `Writer` avec option faststart ; les copies verticales l'utilisent |
| P1 : moov en fin de fichier, lu en accès direct | T8 : le protocole `edit` sert les requêtes partielles (`Range`) |
| P4 : la fabrique de fenêtres doit accueillir l'éditeur | T8 : `WindowKind::Editor` |
| P2 : sans Mix, FFmpeg marque la première piste par défaut | T6 : disposition « default » posée explicitement sur le Mix, retirée ailleurs |
| P4 : `kept_offline` / `incomplete` non affichés | Hors Plan 5 (bibliothèque) ; reste au suivi |

---

### Task 1: Crate `clipper-edit`, encodeur AMF sur images en mémoire, essai de cohabitation (Fable)

**Files:**
- Create: `crates/clipper-edit/Cargo.toml`, `crates/clipper-edit/src/lib.rs`, `crates/clipper-edit/src/encode.rs`,
  `crates/clipper-edit/tests/amf_alongside_buffer.rs`
- Modify: `Cargo.toml` (membre `crates/clipper-edit`)

**Interfaces:**
- Produces: `clipper_edit::EditError` (`thiserror`) avec au moins `Ffmpeg(String)`, `Io(std::io::Error)`,
  `Cancelled`, `Invalid(String)`, `Core(clipper_core::CoreError)`.
- Produces: `pub struct AmfSoftEncoder` ; `AmfSoftEncoder::new(codec: clipper_core::settings::Codec, width: u32,
  height: u32, fps: ffmpeg_next::Rational, bitrate_bps: u64) -> Result<Self, EditError>` (largeur et hauteur paires,
  sinon `Invalid`) ; `encode(&mut self, frame: &ffmpeg_next::frame::Video) -> Result<Vec<ffmpeg_next::Packet>, EditError>`
  (image NV12 de la taille annoncée, pts en `1/fps`) ; `flush(&mut self) -> Result<Vec<ffmpeg_next::Packet>, EditError>` ;
  `parameters(&self) -> ffmpeg_next::codec::Parameters` ; `time_base(&self) -> ffmpeg_next::Rational` (`1/fps` inversé :
  `fps.invert()`).
- Produces (constat, dans le rapport et le ledger) : **les deux sessions AMF cohabitent-elles ?** Le contrôleur en tire
  la constante `AMF_SHARED` de la T9.

- [ ] **Step 1: test unitaire** `odd_sizes_are_refused` : `AmfSoftEncoder::new(Codec::H264, 1081, 1920, 60/1, 1e7)` →
  `Err(EditError::Invalid(_))` (sans GPU : la vérification précède l'ouverture).
- [ ] **Step 2: test `#[ignore = "needs AMD GPU"]` `encodes_two_seconds_of_nv12`** : 120 images NV12 1080×1920 unies
  (gris qui varie), `h264_amf` 60 fps 10 Mbit/s → au moins 100 paquets, le premier est une image clé, une image clé par
  seconde (paquets clés aux indices 0 et 60 à ±1) ; `parameters()` porte `codec_id == H264`, 1080×1920.
- [ ] **Step 3: test `#[ignore = "needs AMD GPU + desktop"]` `an_export_encoder_runs_alongside_the_buffer`** (fichier
  `tests/amf_alongside_buffer.rs`) : démarrer un `clipper_core::recorder::Recorder` sur l'écran principal (réglages par
  défaut, HEVC), attendre 3 s, encoder en parallèle 600 images 1080×1920 avec `AmfSoftEncoder` (H.264) sur un autre
  thread, sauvegarder un clip pendant cet encodage ; vérifier : l'encodeur d'export produit ses paquets, le clip sauvé
  s'ouvre avec `ffprobe`, sa durée ≥ 3 s, le recorder ne signale aucune image perdue au-delà de son niveau sans export
  (`dropped_frames` comparé à un premier passage sans export, tolérance 2 %).
- [ ] **Step 4: échec attendu, implémenter, tests verts** (`cargo test -p clipper-edit`, puis les deux tests ignorés en
  `--ignored --test-threads=1`). Résultat du Step 3 consigné dans le rapport : « cohabitent » ou « ne cohabitent pas »
  avec l'erreur exacte.
- [ ] **Step 5: commit** `feat(edit): crate clipper-edit et encodeur AMF sur images en mémoire`.

### Task 2: Filtres FFmpeg du fond flou (Opus)

> Amendement (exécution) : `boxblur` dépend de `--enable-gpl` dans FFmpeg ; remplacé par `avgblur` (MIT), appliqué deux fois.

**Files:**
- Modify: `scripts/ffmpeg/build.sh` (`--enable-filter` : ajouter `split,avgblur,overlay,setsar`),
  `scripts/ffmpeg-pins.txt`, `app/src-tauri/licenses/FFMPEG.md` (SHA, liste des filtres), `README.md` si la liste y
  figure, `docs/benchmarks/2026-12-plan-4.md` (tailles des DLL si elles changent)
- Test: `crates/clipper-edit/src/lib.rs` (test `the_ffmpeg_build_has_the_editor_filters`)

**Interfaces:**
- Produces: un FFmpeg réduit qui contient les filtres `split`, `avgblur`, `overlay`, `setsar` en plus des précédents.

- [ ] **Step 1: test** `the_ffmpeg_build_has_the_editor_filters` : pour chaque nom de `["buffer", "buffersink",
  "abuffer", "abuffersink", "format", "null", "scale", "crop", "split", "avgblur", "overlay", "setsar"]`,
  `ffmpeg_next::filter::find(name).is_some()`.
- [ ] **Step 2: échec attendu** (`cargo test -p clipper-edit the_ffmpeg_build`).
- [ ] **Step 3: recette** : ajouter les quatre filtres, `.\scripts\build-ffmpeg.ps1` (Docker), deux constructions →
  même SHA-256 ; nouvelle ligne d'épinglage ; `.\scripts\setup-ffmpeg.ps1 -Archive <zip>` ; `FFMPEG.md` à jour.
- [ ] **Step 4: tests verts** : `cargo test --workspace --no-fail-fast` (miniatures comprises).
- [ ] **Step 5: commit** `build(ffmpeg): filtres split, avgblur, overlay et setsar pour l'éditeur`.

### Task 3: Modèle d'édition, préréglages intégrés, plan d'export (Opus)

**Files:**
- Create: `crates/clipper-edit/src/model.rs`, `crates/clipper-edit/src/plan.rs`, `crates/clipper-edit/src/filters.rs`,
  `crates/clipper-edit/src/presets.rs`
- Modify: `crates/clipper-edit/src/lib.rs` (réexports)

**Interfaces:**
- Produces (`model.rs`, `serde`, noms JSON en `snake_case`, champ `version: 1`) :
  - `EditState { version: u32, source: SourceStamp, start_ms: u64, end_ms: u64, splits_ms: Vec<u64>,
    removed_ms: Vec<u64>, format: Format, audio: AudioEdit, quality: Quality, preset: Option<String> }` (`preset` : nom
    du dernier préréglage choisi, `None` = l'intégré du format ; avec `quality`, c'est le « dernier choix d'export »
    mémorisé) ;
  - `SourceStamp { bytes: u64, mtime_ms: i64, duration_ms: u64 }` ;
  - `Format` : `#[serde(tag = "kind")]` `Original { crop: Option<Rect> }` (`"original"`), `VerticalCrop { center_x: f64 }`
    (`"vertical_crop"`, 0 à 1, centre du cadre sur la largeur), `VerticalBlur` (`"vertical_blur"`) ;
    `FormatKind { Original, VerticalCrop, VerticalBlur }` et `Format::kind()` ;
  - `Rect { x: u32, y: u32, w: u32, h: u32 }` (pixels de la source) ;
  - `AudioEdit { mode: AudioMode, mix: TrackGain, game: TrackGain, voice: TrackGain, mic: TrackGain }`,
    `AudioMode { Original, Separate }` (`"original"`, `"separate"`), `TrackGain { gain: f32, muted: bool }`
    (`gain` de 0.0 à 2.0, défaut 1.0) ;
  - `Quality { Fast, Precise }` (`"fast"`, `"precise"`) ;
  - `EditState::new(stamp: SourceStamp, has_mix: bool) -> EditState` (tout le clip, aucun point, Original sans
    rognage, mode `Original` si `has_mix` sinon `Separate`, `Fast`) ;
  - `EditState::kept_ranges(&self) -> Vec<(u64, u64)>` (ms, triés, morceaux contigus fusionnés) ;
  - `EditState::kept_ms(&self) -> u64` ;
  - `EditState::validate(self) -> Result<EditState, EditError>` (bornes : `start < end <= duration`, points dans
    `(start, end)` triés sans doublon, `removed_ms` ⊂ {start} ∪ points, gains ramenés dans 0..=2, `center_x` dans 0..=1,
    rognage dans l'image, **au moins 100 ms gardées** sinon `Invalid("Il faut garder au moins 100 ms du clip")`) ;
  - `EditState::fit(self, stamp: SourceStamp) -> (EditState, Option<String>)` : nouvelle empreinte ; ce qui dépasse la
    nouvelle durée est ramené ou retiré ; avertissement
    `"Le clip a changé depuis la dernière édition : les coupes au-delà de sa durée ont été ramenées."` seulement si
    quelque chose a bougé.
- Produces (`presets.rs`) : `Preset { name: String, format: FormatKind, width: Option<u32>, height: Option<u32>,
  codec: PresetCodec, video_bitrate_bps: Option<u64>, max_duration_s: Option<u32>, audio: PresetAudio }`,
  `PresetCodec { Same, H264, Hevc }`, `PresetAudio { AllTracks, MixOnly }` ; `builtin_presets() -> Vec<Preset>` :
  `"Original"` (Original, `Same`, débit calculé, `AllTracks`), `"Vertical · rognage"` et `"Vertical · fond flou"`
  (1080×1920, `H264`, débit calculé, `MixOnly`).
- Produces (`plan.rs`) :
  - `SourceInfo` (rempli par la T5 ; défini ici) : `{ duration_us: i64, width: u32, height: u32, fps: (i32, i32),
    codec: Option<Codec>, video_bitrate_bps: u64, has_b_frames: bool, keyframes_us: Vec<i64>, tracks: Vec<SourceTrack> }`,
    `SourceTrack { stream_index: usize, track: Track }` (`clipper_core::settings::Track`, hors `GameVoiceMic` qui n'est
    jamais listé) ;
  - `ExportPlan { quality: Quality, fast_allowed: bool, segments_us: Vec<(i64, i64)>, start_extra_ms: u64,
    removals_dropped: u32, duration_ms: u64, width: u32, height: u32, codec: Codec, video_bitrate_bps: u64,
    video_filter: String, audio: Vec<OutTrack>, faststart: bool, file_stem: String, warnings: Vec<String> }` ;
  - `OutTrack { title: String, track: Track, sources: Vec<(usize, f32)>, default: bool }` (`(stream_index, gain)`,
    gain 0 si muet) ;
  - `plan_export(state: &EditState, info: &SourceInfo, preset: &Preset, source_stem: &str) -> Result<ExportPlan, EditError>` ;
  - `export_stem(source_stem: &str, kind: FormatKind) -> String`.
- Produces (`filters.rs`) : `video_filter(format: &Format, width: u32, height: u32) -> String`,
  `proxy_filter(width: u32) -> String`, `even(n: u32) -> u32` (arrondi pair inférieur).
- Produces (fixture) : `app/src/lib/fixtures/kept-ranges.json` (liste de `{ state, kept }`) et
  `app/src/lib/fixtures/edit-state.json` (un `EditState` complet), écrits par un test de cette tâche (même mécanisme que
  `app/src-tauri/src/commands/contract.rs`).

- [ ] **Step 1: tests du modèle** :
  - `kept_ranges_skip_removed_pieces` : durée 120 000, `start_ms` 12 000, `end_ms` 120 000, points `[48 000, 65 000]`,
    retiré `[48 000]` → `[(12 000, 48 000), (65 000, 120 000)]`, `kept_ms() == 91 000` ;
  - `at_least_100_ms_must_stay` : tous les morceaux retirés → `Err(Invalid)` avec le texte exact ; 99 ms gardées →
    erreur, 100 ms → `Ok` ;
  - `validate_drops_points_outside_and_clamps_gains` : point à 5 000 avec `start_ms` 6 000 → retiré ; `gain` 3.5 → 2.0,
    -1 → 0.0 ; `center_x` 1.4 → 1.0 ;
  - `fit_clamps_to_a_shorter_source` : `end_ms` 120 000, nouvelle durée 90 000 → `end_ms` 90 000, points au-delà
    retirés, avertissement exact ; même empreinte → `None` ;
  - `new_state_follows_the_tracks` : `has_mix == false` → `AudioMode::Separate` ;
  - `json_round_trip_and_field_names` : sérialiser l'état de la fixture → mêmes clés (`start_ms`, `splits_ms`,
    `removed_ms`, `format.kind == "vertical_crop"`, `audio.mode`, `quality == "fast"`) ; écrit les deux fixtures.
- [ ] **Step 2: tests du plan** (images clés toutes les 1 000 ms, source 3440×1440, 60/1, HEVC, 50 Mbit/s, pistes
  Mix 1, Jeu 2, Voix 3, Micro 4) :
  - `fast_moves_segment_starts_back_to_keyframes` : `start_ms` 12 400, point 48 000 et 65 300, retiré 48 000 →
    `segments_us == [(12_000_000, 48_000_000), (65_000_000, 120_000_000)]`, `start_extra_ms == 400`,
    `removals_dropped == 0` ;
  - `precise_keeps_exact_cuts` : mêmes coupes en `Precise` → `[(12_400_000, 48_000_000), (65_300_000, 120_000_000)]` ;
  - `a_removal_shorter_than_the_keyframe_gap_is_dropped_and_counted` : images clés `[0, 10 000 000]`, points 3 000 et
    4 000, retiré 3 000, fin 20 000 → rapide : `[(0, 20_000_000)]`, `removals_dropped == 1`, un avertissement
    `"1 passage retiré est trop court pour l'export rapide : il sera gardé. Choisissez Précis pour le retirer."` ;
  - `fast_is_not_allowed_with_crop_vertical_or_b_frames` : `fast_allowed == false` et `quality == Precise` dans les trois
    cas, même si l'état demande `Fast` ;
  - `vertical_has_one_mix_track_h264_1080x1920_faststart` : `width 1080`, `height 1920`, `codec H264`, débit
    16 000 000 (60 fps) et 10 000 000 (30 fps), `faststart`, `audio.len() == 1`, `default` ;
  - `original_tracks_by_audio_mode` : mode `Original`, Mix 50 % → pistes `Mix [(1, 0.5)]`, `Jeu [(2, 1.0)]`,
    `Voix [(3, 1.0)]`, `Micro [(4, 1.0)]` ; mode `Separate`, Voix muette → `Mix [(2, g), (3, 0.0), (4, g)]` puis les
    trois pistes ; seul le Mix est `default` ; source sans Voix → pas de piste Voix ; source sans audio → `audio` vide ;
  - `original_precise_bitrate_follows_the_kept_area` : rognage 1720×720 sur 3440×1440, 50 Mbit/s → 12 500 000 ;
    petit rognage qui donnerait 1 Mbit/s → 4 000 000 ;
  - `export_stems` : `export_stem("Star Citizen 2026-12-12 21-14-03", Original) == "Star Citizen 2026-12-12 21-14-03 (édité)"` ;
    `VerticalBlur` → `… (vertical)` ; `"X (édité)"` et `"X (édité) (2)"` en Original → `"X (édité)"` (pas
    d'imbrication) ; `"X (vertical)"` en Original → `"X (édité)"`.
- [ ] **Step 3: tests des filtres** `video_filters` :
  - Original sans rognage → `"setsar=1,format=nv12"` ;
  - Original rognage `{x: 101, y: 51, w: 1001, h: 701}` → `"crop=1000:700:100:50,setsar=1,format=nv12"` ;
  - VerticalCrop 0.5 sur 3440×1440 → `"crop=810:1440:1314:0,scale=1080:1920,setsar=1,format=nv12"` ; sur 1920×1080 →
    `"crop=606:1080:656:0,scale=1080:1920,setsar=1,format=nv12"` ; `center_x` 0 → `x = 0` ; 1 → `x = 1314` sur 1920
    (le cadre reste dans l'image) ; 2560×1080 et 1280×720 → largeur `even(h × 9 / 16)` ;
  - VerticalBlur → `"split=2[bg][fg];[bg]scale=270:480:force_original_aspect_ratio=increase,crop=270:480,avgblur=sizeX=10,avgblur=sizeX=10,scale=1080:1920,setsar=1[b];[fg]scale=1080:-2,setsar=1[f];[b][f]overlay=0:(H-h)/2,format=nv12"` ;
  - `proxy_filter(3440) == "scale=1280:-2,setsar=1,format=nv12"`, `proxy_filter(1280) == "setsar=1,format=nv12"`.
- [ ] **Step 4: échec attendu, implémenter, tests verts** (`cargo test -p clipper-edit`).
- [ ] **Step 5: commit** `feat(edit): modèle d'édition, préréglages intégrés et plan d'export`.

### Task 4: Bibliothèque : réglages d'édition et noms des copies (Opus)

**Files:**
- Modify: `crates/clipper-library/src/db.rs`, `crates/clipper-library/src/scan.rs`, `crates/clipper-library/src/lib.rs`

**Interfaces:**
- Produces: schéma **2** : table `edits (media_id INTEGER PRIMARY KEY REFERENCES media(id) ON DELETE CASCADE, data TEXT
  NOT NULL, updated_at INTEGER NOT NULL)`, `PRAGMA foreign_keys = ON` à chaque ouverture ; migration 1 → 2 dans une
  transaction ; un index en version 2 ouvert par l'ancienne app reste refusé comme aujourd'hui (« newer version »).
- Produces: `Library::edit(&self, id: i64) -> Result<Option<String>, LibraryError>` ;
  `Library::set_edit(&mut self, id: i64, data: Option<&str>) -> Result<(), LibraryError>` (`None` efface ; id inconnu →
  `NotFound`). Le JSON est opaque pour la bibliothèque.
- Produces: `taken_at_from_name` et `is_own_part` acceptent après la date toute suite de ` (n)`, ` (édité)`,
  ` (vertical)` (casse exacte).

- [ ] **Step 1: tests** :
  - `an_index_of_schema_1_is_migrated` : créer un index v1 à la main (SQL du schéma 1, une ligne) → `Library::open`
    garde la ligne, `user_version == 2`, `edit(id) == None` ;
  - `edits_round_trip_and_follow_the_media` : `set_edit(id, Some("{\"a\":1}"))` → `edit(id)` le rend ; `rename` → gardé ;
    fichier déplacé puis rescan (même taille et date, nouveau nom) → gardé (même `id`) ; `forget(&[id])` → table vide ;
    fichier supprimé puis rescan → table vide ; `set_edit(9999, …)` → `NotFound` ;
  - `copy_names_keep_the_date` : `taken_at_from_name` donne `"2026-12-12 21:14:03"` pour
    `"Star Citizen 2026-12-12 21-14-03 (édité)"`, `"… (vertical) (2)"`, `"… (2) (édité) (3)"` ; `None` pour
    `"… (Édité)"` et `"… (édité"` ;
  - `an_orphan_copy_part_is_the_apps` : `is_own_part("Jeu 2026-12-12 21-14-03 (vertical).mp4.part") == true`.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`cargo test -p clipper-library`, puis `--workspace`).
- [ ] **Step 3: commit** `feat(library): réglages d'édition par média et noms des copies exportées`.

### Task 5: Analyse du clip : pistes, images clés, extraction, formes d'onde, frise (Fable)

**Files:**
- Create: `crates/clipper-edit/src/source.rs`, `crates/clipper-edit/tests/common/mod.rs`,
  `crates/clipper-edit/tests/source.rs`
- Modify: `crates/clipper-library/src/thumbs.rs` et `lib.rs` (rendre public `encode_jpeg`), `crates/clipper-edit/Cargo.toml`
  (dépendance `clipper-library`)

**Interfaces:**
- Consumes: `SourceInfo`, `SourceTrack` (T3).
- Produces: `analyze(path: &Path) -> Result<SourceInfo, EditError>` : durée, taille, fps (`r_frame_rate`), codec
  (`H264`/`HEVC`/`AV1`, sinon `None`), débit vidéo (celui du flux, sinon `taille × 8 / durée`), `has_b_frames`
  (`has_b_frames > 0` du décodeur), images clés lues sur les paquets vidéo sans décoder (pts en µs depuis 0), pistes
  reconnues par leur titre (`Track::title()` : `Mix`, `Jeu`, `Voix`, `Micro` ; `Jeu + Voix + Micro` ignorée) ; un clip
  dont **aucune** piste audio n'a de titre : la première compte comme Mix, les autres sont ignorées.
- Produces: `extract_track(path: &Path, stream_index: usize, out: &Path) -> Result<(), EditError>` : copie du flux
  audio seul dans un MP4 (`.m4a`), faststart, sans réencodage.
- Produces: `waveform(path: &Path, stream_index: usize, buckets: usize) -> Result<Vec<u8>, EditError>` : crête absolue
  par tranche (mono = moyenne des deux canaux), 0..=255.
- Produces: `filmstrip(path: &Path, count: usize, height: u32) -> Result<Vec<u8>, EditError>` : un JPEG de `count` images
  côte à côte, prises à l'image clé la plus proche de `(i + 0.5) / count` de la durée, chacune `even(height × w / h)` de
  large.
- Produces (tests) : `tests/common/mod.rs::make_clip(path: &Path, spec: &ClipSpec)` qui appelle le `ffmpeg` du `PATH` :
  `ClipSpec { width, height, fps, seconds, codec: "libx264" | "libx265", keyint: fps (1 s), tracks: Vec<(&str /*titre*/, f32 /*Hz, 0 = silence*/)> }`,
  vidéo `testsrc2`, pistes AAC 48 kHz stéréo titrées (`-metadata:s:a:i title=…`), réutilisé par les T6 et T7.

- [ ] **Step 1: tests** (`tests/source.rs`) sur un clip 640×360, 30 fps, 8 s, libx264, pistes `Mix` 440 Hz, `Jeu` 220 Hz,
  `Voix` 0 Hz, `Micro` 660 Hz, `Jeu + Voix + Micro` 330 Hz :
  - `analyze_reads_size_rate_codec_and_keyframes` : 640×360, `(30, 1)`, `Some(H264)`, durée 8 000 000 ± 50 000 µs,
    `keyframes_us` = `0, 1 000 000, …, 7 000 000` (±1 image), `has_b_frames == false` (`-bf 0` dans le générateur) ;
  - `tracks_are_recognized_by_title` : pistes `[Mix, Game, Voice, Mic]` aux bons index, sans la gvm ; clip à une piste
    sans titre → `[Mix]` ; clip sans audio → `[]` ;
  - `waveform_is_flat_for_silence` : 1 000 tranches ; Voix : toutes ≤ 2 ; Jeu : médiane ≥ 100 ;
  - `an_extracted_track_is_one_aac_stream` : `ffprobe` du `.m4a` → un seul flux `aac`, durée ± 50 ms, `moov` avant
    `mdat` ;
  - `the_filmstrip_is_one_jpeg_strip` : `filmstrip(…, 12, 72)` décodé → 1536×72 (12 × 128).
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`cargo test -p clipper-edit`).
- [ ] **Step 3: commit** `feat(edit): analyse du clip, extraction des pistes, formes d'onde et frise`.

### Task 6: Écriture des copies, rendu audio, export rapide (Fable)

**Files:**
- Create: `crates/clipper-edit/src/mux.rs`, `crates/clipper-edit/src/audio.rs`, `crates/clipper-edit/src/export.rs`,
  `crates/clipper-edit/tests/export_fast.rs`
- Modify: `crates/clipper-core/src/mux.rs` (`pub fn add_stream`), `crates/clipper-core/src/library.rs`
  (`reserve_path` public)

**Interfaces:**
- Consumes: `ExportPlan`, `OutTrack` (T3), `analyze` (T5), `AacEncoder` et `Track::bitrate_bps` du cœur.
- Produces (cœur) : `clipper_core::mux::add_stream(octx: &mut ffmpeg_next::format::context::Output, params: &StreamParams)
  -> Result<(), CoreError>` (titre, `handler_name`, disposition « default », étiquette `hvc1`, extraite de `mux`, qui
  l'utilise) ; `clipper_core::library::reserve_path` devient `pub`.
- Produces: `Writer::create(path: &Path, streams: &[StreamParams], faststart: bool) -> Result<Writer, EditError>`
  (réserve le nom via `reserve_path`) ; `Writer::write(&mut self, stream: usize, packet: ffmpeg_next::Packet,
  time_base: ffmpeg_next::Rational) -> Result<(), EditError>` ; `Writer::finish(self) -> Result<PathBuf, EditError>` ;
  un `Writer` abandonné sans `finish` supprime son `.part`.
- Produces: `mix_into(out: &mut [f32], inputs: &[(&[f32], f32)])` (somme × gain, écrêtée à ±1) ;
  `render_audio(path: &Path, plan: &ExportPlan, cancel: &AtomicBool) -> Result<Vec<Vec<EncodedPacket>>, EditError>`
  (une liste de paquets AAC par `OutTrack`, temps continus sur les `segments_us`, par tranches de 4 800 échantillons).
- Produces: `export(source: &Path, info: &SourceInfo, plan: &ExportPlan, out_dir: &Path, cancel: &AtomicBool,
  progress: &mut dyn FnMut(f32)) -> Result<PathBuf, EditError>` : point d'entrée unique des exports ; en `Fast`, copie
  des paquets vidéo des `segments_us` (chaque morceau commence à son image clé, temps rendus continus), audio de
  `render_audio`, écriture entrelacée par dts ; `progress` de 0 à 1 ; `cancel` vérifié à chaque paquet → `Cancelled`.
  La branche `Precise` arrive en T7.

- [ ] **Step 1: tests unitaires** `mix_into_sums_gains_and_clips` : `[0.8]` + `[0.8]` gains 1 → `1.0` ; `[0.8]` gain 0.5 →
  `0.4` ; gain 0 → `0.0` ; `[-0.9]` + `[-0.9]` → `-1.0`.
- [ ] **Step 2: tests** (`tests/export_fast.rs`, clip de la T5 en 8 s) :
  - `fast_export_cuts_on_keyframes` : début 1 400 ms, point 3 000 et 5 200, retiré 3 000 → durée 5,0 s ± 0,05 s
    (`ffprobe`), pistes titrées `Mix`, `Jeu`, `Voix`, `Micro` dans cet ordre, seul `Mix` « default », vidéo `h264`
    identique en taille, fichier `… (édité).mp4` dans le dossier de la source ;
  - `a_muted_track_is_silent_and_gains_apply` : Pistes séparées, Micro muet → piste Micro ≤ -60 dBFS, piste Mix
    contient 220 Hz et pas 660 Hz (énergie mesurée par décodage, rapport ≥ 30 dB) ;
  - `the_source_is_untouched` : SHA-256 et date de modification de la source identiques avant et après ;
  - `a_second_export_gets_a_number` : deux exports → `… (édité).mp4` puis `… (édité) (2).mp4` ;
  - `a_clip_without_audio_exports_video_only` ;
  - `cancel_leaves_nothing` : `cancel` levé au premier `progress` → `Err(Cancelled)`, aucun `.mp4` ni `.part` nouveau ;
  - `a_dropped_writer_removes_its_part`.
- [ ] **Step 3: échec attendu, implémenter, tests verts** (`cargo test -p clipper-edit`, puis `--workspace` : le cœur
  doit rester vert après l'extraction d'`add_stream`).
- [ ] **Step 4: commit** `feat(edit): export rapide, rendu audio et écriture des copies`.

### Task 7: Export précis et copie d'aperçu (Fable)

**Files:**
- Create: `crates/clipper-edit/src/video.rs`, `crates/clipper-edit/tests/export_precise.rs`
- Modify: `crates/clipper-edit/src/export.rs`

**Interfaces:**
- Consumes: `AmfSoftEncoder` (T1), `video_filter`, `proxy_filter` (T3), `Writer`, `render_audio` (T6).
- Produces: branche `Precise` d'`export` : décodage logiciel (`thread_count = 2`), saut à l'image clé ≤ début de chaque
  morceau, images hors morceau jetées, graphe de filtres `video_filter`, encodage `AmfSoftEncoder` au codec et au débit
  du plan, pts continus `i × 1/fps`, audio de `render_audio`, faststart selon le plan.
- Produces: `make_proxy(source: &Path, info: &SourceInfo, out: &Path, cancel: &AtomicBool,
  progress: &mut dyn FnMut(f32)) -> Result<(), EditError>` : H.264, `proxy_filter`, 8 Mbit/s, vidéo seule, faststart,
  écrit à `out` (via `.part`).

- [ ] **Step 1: tests `#[ignore = "needs AMD GPU"]`** (`tests/export_precise.rs`, sources faites par `make_clip`) :
  - `vertical_crop_is_1080x1920_h264_one_track_faststart` (source 1280×720, 8 s, 5 pistes) : `ffprobe` → vidéo `h264`
    1080×1920, un seul flux audio titré `Mix`, `moov` avant `mdat`, nom `… (vertical).mp4` ;
  - `vertical_blur_has_the_same_shape` ;
  - `precise_cuts_are_frame_accurate` : début 1 400, retiré 3 000 → 5 200 → durée 4,4 s ± 1 image ; nombre d'images =
    132 ± 1 (30 fps) ;
  - `original_crop_keeps_the_crop_size` : rognage `{x: 100, y: 50, w: 640, h: 360}` sur 1280×720 → 640×360 ;
  - `an_hevc_source_exports_in_hevc` (libx265, 3440×1440, 2 s) : Original précis avec rognage → `hevc` ;
  - `the_proxy_is_1280_wide_h264_without_audio` (source 3440×1440) : 1280×536, `h264`, aucun flux audio ;
  - `cancel_stops_a_precise_export`.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`cargo test -p clipper-edit -- --ignored --test-threads=1`,
  puis `cargo test -p clipper-edit`).
- [ ] **Step 3: mesure consignée dans le rapport** : temps d'un export vertical de 2 min en 3440×1440 HEVC (clip fait par
  `scripts/new-test-library.ps1` ou par le moteur) et charge CPU pendant l'export.
- [ ] **Step 4: commit** `feat(edit): export précis par AMF et copie d'aperçu`.

### Task 8: App : fenêtre de l'éditeur, session, protocole `edit` (Fable)

**Files:**
- Create: `app/src-tauri/src/editor.rs` (session), `app/src-tauri/src/edit_protocol.rs`,
  `app/src-tauri/src/commands/editor.rs`, `app/editor.html`, `app/src/editor/main.ts`, `app/src/editor/App.svelte`
  (page minimale : titre et nom du clip chargé)
- Modify: `app/src-tauri/src/windows.rs`, `app/src-tauri/src/lib.rs`, `app/src-tauri/src/state.rs`,
  `app/src-tauri/src/commands/mod.rs`, `app/src-tauri/src/commands/contract.rs`, `app/src-tauri/capabilities/default.json`,
  `app/src-tauri/tauri.conf.json` (CSP), `app/src-tauri/Cargo.toml` (`clipper-edit`), `app/vite.config.ts` (page
  `editor`), `app/src/lib/types.ts`, `app/src/lib/api.ts`, `app/src/lib/mock.ts`

**Interfaces:**
- Consumes: `analyze`, `extract_track`, `waveform`, `filmstrip`, `make_proxy`, `EditState`, `plan_export`,
  `builtin_presets` (T3, T5, T7) ; `Library::edit`, `set_edit` (T4).
- Produces: `WindowKind::Editor` → `WindowSpec { label: "editor", page: "editor.html", title: "Raidtech Clipper —
  Éditeur", size: (1280.0, 820.0), min_size: (960.0, 600.0) }` ; capacités : `"windows": ["library", "settings",
  "editor"]`.
- Produces: CSP : `media-src 'self' http://edit.localhost` et `http://edit.localhost` ajouté à `img-src`.
- Produces: protocole `edit` : `http://edit.localhost/<jeton>/<fichier>`, `<jeton>` = 16 chiffres hexadécimaux
  aléatoires de la session, `<fichier>` ∈ `source` (l'original), `proxy.mp4`, `track-<stream_index>.m4a`,
  `filmstrip.jpg` ; `Range: bytes=a-b`, `a-`, `-n` → `206` + `Content-Range`, réponse plafonnée à 4 Mio quand la fin
  n'est pas demandée ; sans `Range` → `200` (fichier entier pour les petits, 4 Mio + `Accept-Ranges` sinon : le
  `<video>` redemande) ; plage invalide → `416` ; jeton ou fichier inconnu, session fermée → `404` ; `Content-Type`
  `video/mp4`, `audio/mp4` ou `image/jpeg` ; servi par 2 threads sous la priorité normale (même modèle que
  `protocol.rs`).
- Produces: `AppState.editor: Mutex<EditorSlot>` avec `EditorSlot { pending: Option<i64>, session:
  Option<EditorSession> }`, `EditorSession { media_id: i64, token: String, dir: PathBuf, source: PathBuf, info:
  SourceInfo, proxy_cancel: Arc<AtomicBool> }`.
- Produces (commandes, `Result<T, String>` en français) :
  - `editor_open(id: i64)` : média inconnu → `"Ce média n'est plus dans la bibliothèque"` ; screenshot →
    `"Seuls les clips s'éditent"` ; sinon `pending = Some(id)`, fenêtre ouverte ou ramenée, événement `editor-load`
    (`{ id }`) ;
  - `editor_pending() -> Option<i64>` (au chargement de la page) ;
  - `editor_load(id: i64) -> EditorView` : remplace la session (l'ancien dossier est supprimé), analyse, extrait les
    pistes, formes d'onde (1 000 tranches), frise (12 images, 72 px), lit les réglages enregistrés (`fit`) ou
    `EditState::new` ; `EditorView { item: MediaItem, duration_ms, width, height, fps: (i32, i32), codec: Option<Codec>,
    source_url, filmstrip_url, tracks: Vec<TrackView>, state: EditState, warning: Option<String>, presets: Vec<Preset> }`,
    `TrackView { track: Track, url: String, waveform: Vec<u8> }` (ordre Mix, Jeu, Voix, Micro) ;
  - `editor_save(id: i64, state: EditState)` : `validate` puis `set_edit` ; erreur de validation → son texte ;
  - `editor_reset(id: i64) -> EditState` : réglages effacés, état neuf ;
  - `editor_plan(id: i64, state: EditState, preset: String) -> ExportPlan` (préréglage par nom) ;
  - `editor_proxy(id: i64) -> String` (URL de `proxy.mp4`, faite une fois par session ; événements
    `editor-proxy-progress` `{ progress }` ; annulée à la fermeture de la fenêtre ou au changement de clip).
- Produces: fenêtre `editor` détruite → `proxy_cancel` levé, session retirée, dossier supprimé (hors du thread UI) ;
  au démarrage de l'app, `%LOCALAPPDATA%\Raidtech Clipper\editor\` vidé.

- [ ] **Step 1: tests Rust** (sans runtime Tauri, sur des fonctions `*_impl` et pures) :
  - `the_editor_window` (spec exacte ci-dessus) ; `the_windows_are_those_of_the_capabilities` mis à jour ;
  - `the_csp_lets_the_editor_play_media` (lit `tauri.conf.json` : `media-src` contient `http://edit.localhost`) ;
  - `ranges` : `parse_range("bytes=0-99", 1000) == Some(0..=99)`, `"bytes=900-"` → `900..=999`, `"bytes=-50"` →
    `950..=999`, `"bytes=1000-"` et `"bytes=5-2"` → erreur `416`, plage ouverte sur 100 Mio → 4 Mio ;
  - `edit_paths` : `/0123456789abcdef/track-2.m4a` reconnu ; `/0123456789abcdef/../x`, `/xyz/source`,
    `/0123456789abcdef/autre` → `404` ;
  - `a_new_session_replaces_and_deletes_the_old_one` : deux `editor_load` → premier dossier supprimé, ancien jeton `404` ;
  - `loading_a_screenshot_is_refused` ; `saved_settings_come_back` (save puis load → même état) ;
    `an_invalid_state_is_not_saved` ;
  - `leftovers_are_cleaned_at_startup` ;
  - `closing_the_window_cancels_the_proxy` (fermeture de la session → `proxy_cancel` levé, dossier supprimé ; un
    `make_proxy` factice qui attend le drapeau se termine en `Cancelled`) ;
  - contrat : `EditorView`, `EditState`, `ExportPlan`, `Preset` écrits dans `app/src/lib/fixtures/` et vérifiés par
    `contract.test.ts`.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`cargo test -p raidtech-clipper`, `cd app; npm run check;
  npm test`).
- [ ] **Step 3: essai manuel consigné** : `npm run tauri dev`, `editor_open` d'un clip HEVC de test (depuis la console
  du front ou un bouton temporaire non commité) → la page affiche le nom ; `http://edit.localhost/<jeton>/source` se lit
  dans un `<video>` de test, saut au milieu possible.
- [ ] **Step 4: commit** `feat(app): fenêtre de l'éditeur, session et protocole edit`.

### Task 9: App : exports en arrière-plan (Opus)

**Files:**
- Create: `app/src-tauri/src/exports.rs`
- Modify: `app/src-tauri/src/commands/editor.rs`, `app/src-tauri/src/commands/library.rs`, `app/src-tauri/src/lib.rs`,
  `app/src/lib/types.ts`, `app/src/lib/api.ts`, `app/src/lib/mock.ts`

**Interfaces:**
- Consumes: `export`, `make_proxy` (T6, T7), session (T8), `EngineStatus.buffer`, `EngineHost::request`.
- Produces: `const AMF_SHARED: bool` (valeur fixée par le constat de la T1) ; `ExportJobs` dans l'état de l'app :
  un seul export à la fois, thread `clipper-app-export` en `THREAD_PRIORITY_LOWEST`.
- Produces: trait `Exporter` (vrai : `clipper_edit::export` ; faux dans les tests) et trait de lecture de l'état du
  buffer (vrai : `host.status().buffer.is_some()`), pour tester sans GPU.
- Produces: événement `editor-export` : `ExportEvent { media_id: i64, phase: ExportPhase, progress: f32, path:
  Option<PathBuf>, copy_id: Option<i64>, error: Option<String> }`, `ExportPhase { Waiting, Running, Done, Failed,
  Cancelled }` (`snake_case`).
- Produces (commandes) : `editor_export(id: i64, state: EditState, preset: String, name: String)` (plan recalculé
  par `plan_export`, puis `name` nettoyé par `clean_name` remplace `plan.file_stem` ; vide → `"Ce nom n'est pas valide"` ; déjà un export → `"Un export est déjà en cours"`) ;
  `editor_export_cancel()` ; `editor_pause_buffer()` (demande `ToggleBuffer` seulement si le buffer tourne) ;
  `library_show(id: i64)` : ouvre la bibliothèque et émet `library-select` (`{ id }`).
- Produces: en `Precise` (et pour la copie d'aperçu) avec `AMF_SHARED == false` et le buffer en marche : phase
  `Waiting`, état relu chaque seconde **seulement tant qu'un travail attend**, départ dès l'arrêt du buffer.
- Produces: fin : copie indexée (`Library::add_file`), `library-changed` (`added`), toast
  `Toast::info(format!("Copie exportée : {name}"))` ; échec : `Toast::error(format!("L'export de {name} a échoué : {e}"))`,
  aucun fichier ; annulation : pas de toast.

- [ ] **Step 1: tests** (faux `Exporter`, faux état du buffer, `Recorder` d'événements de `commands::testing`) :
  - `a_second_export_is_refused_while_one_runs` (texte exact) ;
  - `precise_waits_for_the_buffer_when_amf_is_not_shared` : buffer en marche → `Waiting`, puis arrêté → `Running` puis
    `Done` (test paramétré par la valeur d'`AMF_SHARED`, les deux cas) ; `fast_never_waits` ;
  - `a_finished_export_is_indexed_and_told` : `added` contient la copie au jeu et à la date de l'original, toast exact ;
  - `an_export_whose_source_vanished_fails_cleanly` (vrai `export`, source supprimée avant le départ) : `Failed`, toast
    d'erreur, aucun `.part` dans le dossier ;
  - `cancel_ends_without_toast` ;
  - `closing_the_editor_does_not_stop_an_export` (session retirée pendant `Running` → l'export finit).
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`cargo test -p raidtech-clipper`, `npm run check`,
  `npm test`).
- [ ] **Step 3: commit** `feat(app): exports de l'éditeur en arrière-plan`.

### Task 10: Front : lecture, frise et pistes (Opus)

**Files:**
- Create: `app/src/editor/edit.ts`, `app/src/editor/edit.test.ts`, `app/src/editor/timeline.ts`,
  `app/src/editor/timeline.test.ts`, `app/src/editor/player.ts`, `app/src/editor/player.test.ts`,
  `app/src/editor/Preview.svelte`, `app/src/editor/Timeline.svelte`, `app/src/editor/Lanes.svelte`
- Modify: `app/src/editor/App.svelte`, `app/src/lib/mock.ts`, `app/src/lib/Icon.svelte` (icônes haut-parleur, muet,
  ciseaux si absentes)

**Interfaces:**
- Consumes: `EditorView`, `EditState`, `ExportPlan` (types de la T8), commandes `editor_pending`, `editor_load`,
  `editor_save`, `editor_plan`, `editor_proxy`, événement `editor-load`.
- Produces (`edit.ts`, fonctions pures qui rendent un nouvel état) : `keptRanges(s)`, `keptMs(s)`, `setStart(s, ms)`,
  `setEnd(s, ms)`, `splitAt(s, ms)`, `pieceAt(s, ms) -> number | null` (index du morceau),
  `toggleRemoved(s, piece)` (refusé s'il resterait moins de 100 ms), `setGain(s, track, gain)`, `setMuted(s, track, muted)`
  (`track` ∈ `"mix" | "game" | "voice" | "mic"` ; toucher `game`, `voice` ou `mic` passe `audio.mode` à `"separate"`),
  `setAudioMode(s, mode)`, `setFormat(s, format)`, `setQuality(s, q)` ; `History` (Annuler/Rétablir, 100 états).
- Produces (`timeline.ts`) : `msToX(ms, width, duration)`, `xToMs(x, width, duration)`, `outputMs(s, sourceMs)` (position
  après coupes), `nextKept(s, ms) -> number | null` (prochaine position gardée, `null` après la fin).
- Produces (`player.ts`) : `syncAction(video: number, audio: number, playing: boolean)` →
  `{ kind: 'none' } | { kind: 'rate', rate: number } | { kind: 'seek', to: number }` ; `class Player` (un `<video>` muet,
  un `<audio>` par piste → `GainNode`, `setGain(track, value)` immédiat, recalage toutes les 200 ms en lecture, saut des
  passages retirés par `requestVideoFrameCallback`, pause à la fin).

- [ ] **Step 1: tests Vitest** :
  - `edit.test.ts` : les cas de `app/src/lib/fixtures/kept-ranges.json` donnent les mêmes `kept` ; `splitAt` hors
    `(start, end)` ne change rien ; `toggleRemoved` deux fois revient à l'état ; tout retirer est refusé ; `setGain('voice',
    0.5)` en mode `original` → mode `separate` ; `setGain('mix', 0.5)` ne change pas le mode ; gains bornés 0..2 ;
    Annuler/Rétablir (trois changements, deux annulations, un rétablissement → deuxième état ; un nouveau changement vide
    le « rétablir ») ;
  - `timeline.test.ts` : `msToX`/`xToMs` réciproques ; avec l'état de la maquette (début 12 000, retiré 48 000–65 000),
    `outputMs(s, 70 000) == 41 000`, `nextKept(s, 50 000) == 65 000`, `nextKept(s, 5 000) == 12 000`,
    `nextKept(s, 120 000) == null` ;
  - `player.test.ts` : `syncAction` : écart ≤ 0,015 s → `none` ; 0,1 s (vidéo en avance) → `rate` 1,03 ; -0,1 s →
    `rate` 0,97 ; 0,3 s → `seek` vers le temps vidéo ; à l'arrêt → `seek` dès 0,015 s d'écart.
- [ ] **Step 2: échec attendu, implémenter les modules purs, tests verts** (`npm test`).
- [ ] **Step 3: composants** selon la maquette (option B) : `Preview` (vidéo, étiquette de format, repli vers
  `editor_proxy` sur erreur ou sans image après 3 s, avec progression) ; barre de lecture (lecture/pause, temps
  « 0:31.4 / 1:31.0 (après coupes) », « Couper ici », « Début ici », « Fin ici ») ; `Timeline` (règle, frise
  `filmstrip_url`, poignées de début et de fin déplaçables, morceaux retirés hachurés, tête de lecture, clic sur un
  morceau = sélection avec bouton « Retirer ce passage » / « Rétablir ce passage » ; en mode rapide, les
  `plan.segments_us` dessinés à la place des coupes demandées) ; `Lanes` (sélecteur « Son d'origine | Pistes séparées »,
  une ligne par piste de `view.tracks` : nom, muet, curseur 0–200 %, forme d'onde sur un `<canvas>` alignée sur la frise ;
  note « Les autres sons du PC ne sont pas dans les pistes séparées. » quand le mode bascule ; sans piste Jeu, Voix ni
  Micro, pas de sélecteur : Son d'origine seul ; sans Mix, Pistes séparées seul ; sans audio, pas de section Son). Chaque changement validé
  (fin de glisser, clic) passe par `History` et `editor_save` ; pendant un glisser de volume, seul le `GainNode` change.
- [ ] **Step 4: vérifier** : `npm run check`, `npm test`, `npm run build` ; `npm run dev` (faux backend) comparé à la
  maquette en sombre et en clair, captures jointes au rapport.
- [ ] **Step 5: commit** `feat(app): lecture, frise et pistes de l'éditeur`.

### Task 11: Front : format, rognage, export (Opus)

**Files:**
- Create: `app/src/editor/Toolbar.svelte`, `app/src/editor/FrameOverlay.svelte`, `app/src/editor/ExportPanel.svelte`,
  `app/src/editor/ExportStatus.svelte`, `app/src/editor/keys.ts`, `app/src/editor/keys.test.ts`
- Modify: `app/src/editor/App.svelte`, `app/src/editor/Preview.svelte`, `app/src/lib/mock.ts`

**Interfaces:**
- Consumes: `edit.ts`, `History` (T10) ; commandes `editor_plan`, `editor_export`, `editor_export_cancel`,
  `editor_pause_buffer`, `editor_reset`, `library_show` ; événement `editor-export`.
- Produces (`keys.ts`) : `editorKey(event: { key: string; ctrlKey: boolean; target: EventTarget | null }) ->
  EditorCommand | null` : Espace → `play`, `i`/`I` → `start`, `o`/`O` → `end`, `s`/`S` → `split`, Suppr → `toggle_piece`,
  Ctrl+Z → `undo`, Ctrl+Y et Ctrl+Maj+Z → `redo` ; rien quand la cible est un champ de saisie.

- [ ] **Step 1: tests Vitest** `keys.test.ts` (chaque raccourci ; `null` dans un `<input>`).
- [ ] **Step 2: échec attendu, implémenter, tests verts**.
- [ ] **Step 3: composants** :
  - `Toolbar` : « FORMAT » `Original | Vertical · rognage | Vertical · fond flou`, « Rogner… » (Original seulement),
    Annuler, Rétablir, « Tout réinitialiser » (demande confirmation, puis `editor_reset`), Fermer, « Exporter… » ;
  - `FrameOverlay` : Vertical · rognage → cadre 9:16 sur toute la hauteur, glissé horizontalement (et flèches gauche/
    droite au clavier), hors cadre assombri ; Original + « Rogner… » → cadre à poignées, proportions « Libre | 16:9 |
    4:3 | 1:1 », Valider / Annuler ; Vertical · fond flou → composition simulée en CSS (même vidéo floutée derrière, image
    entière au centre) ;
  - `ExportPanel` : préréglage (ceux de `view.presets` du format courant), « Rapide | Précis » (Rapide grisé avec la raison
    quand `fast_allowed` est faux), nom prérempli `plan.file_stem`, résumé (`width×height`, codec, durée, pistes), écart
    du mode rapide (« +0,4 s au début », avertissements du plan), « Exporter une copie » ;
  - `ExportStatus` : phases de `editor-export` (« En attente : le replay buffer utilise l'encodeur » + « Mettre le
    buffer en pause » ; progression + « Annuler » ; « Copie exportée » + « Afficher dans la bibliothèque » ; erreur).
- [ ] **Step 4: vérifier** : `npm run check`, `npm test`, `npm run build`, revue visuelle avec le faux backend
  (captures jointes) ; essai `npm run tauri dev` sur un clip de test : export rapide puis vertical, copie présente dans
  la bibliothèque.
- [ ] **Step 5: commit** `feat(app): format vertical, rognage et export dans l'éditeur`.

### Task 12: Front : entrée depuis la bibliothèque (Opus)

**Files:**
- Modify: `app/src/library/App.svelte`, `app/src/library/selection.ts` si besoin, `app/src/lib/api.ts`,
  `app/src/lib/mock.ts`, `app/src/settings/App.svelte` (entrée de navigation)

**Interfaces:**
- Consumes: `editor_open`, `library_show`, événement `library-select` (T8, T9).
- Produces: menu contextuel d'un clip seul : « Éditer » (icône ciseaux, raccourci `E`) après « Ouvrir » ; absent pour
  un screenshot et pour une sélection multiple ; bouton « Éditer » dans la barre d'outils de la sélection (un clip seul) ;
  entrée « Éditeur » dans la navigation des deux fenêtres (ouvre l'éditeur avec le clip sélectionné, sinon l'éditeur
  vide : « Choisissez un clip dans la bibliothèque, puis Éditer. ») ; `library-select` sélectionne la copie, la fait
  défiler à l'écran et lui donne le focus (filtres effacés si elle était masquée).

- [ ] **Step 1: tests Vitest** (logique pure dans `selection.ts` ou un petit module) : quelles actions pour un clip, un
  screenshot, deux clips ; `E` sur un clip focalisé → `editor_open`.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`npm test`, `npm run check`).
- [ ] **Step 3: essai** `npm run tauri dev` : Éditer depuis le menu, depuis la barre, depuis la navigation ;
  « Afficher dans la bibliothèque » après un export.
- [ ] **Step 4: commit** `feat(app): ouvrir l'éditeur depuis la bibliothèque`.

### Task 13: Préréglages de l'utilisateur (Opus)

**Files:**
- Modify: `crates/clipper-edit/src/presets.rs`, `app/src-tauri/src/commands/editor.rs`,
  `app/src/editor/ExportPanel.svelte`, `app/src/lib/api.ts`, `app/src/lib/types.ts`, `app/src/lib/mock.ts`, `README.md`

**Interfaces:**
- Produces: format TOML d'un préréglage :
  ```toml
  name = "TikTok 60 s"
  format = "vertical_crop"   # original, vertical_crop, vertical_blur
  width = 1080               # formats verticaux seulement
  height = 1920
  codec = "h264"             # same, h264, hevc
  video_bitrate_mbps = 12    # absent : débit calculé
  max_duration_s = 60        # absent : pas de limite (avertissement seulement)
  audio = "mix"              # mix, all
  ```
- Produces: `load_presets(dir: &Path) -> (Vec<Preset>, Vec<(PathBuf, String)>)` (intégrés d'abord, puis ceux du dossier
  par nom ; fichiers invalides listés avec la raison, jamais bloquants ; nom déjà pris → ignoré avec raison) ;
  `plan_export` ajoute l'avertissement `"Plus long que 60 s : la plateforme refusera peut-être la copie."` au-delà de
  `max_duration_s`.
- Produces: commande `editor_import_preset() -> Vec<Preset>` (sélecteur de fichier `.toml`, copie dans
  `%APPDATA%\Raidtech Clipper\presets\` sans écraser, relecture) ; `EditorView.presets` vient de `load_presets`.

- [ ] **Step 1: tests** : fichier valide lu ; `width` impaire → refus avec raison ; `format = "carré"` → refus ;
  doublon de nom → ignoré ; avertissement de durée exact ; « Importer » n'écrase pas un fichier existant (` (2)`).
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`cargo test -p clipper-edit`, `-p raidtech-clipper`,
  `npm test`).
- [ ] **Step 3: README** : section « Préréglages d'export » (exemple ci-dessus).
- [ ] **Step 4: commit** `feat(edit): préréglages d'export de l'utilisateur`.

### Task 14: Documentation et fiche d'essais (Opus)

**Files:**
- Create: `docs/benchmarks/2026-12-plan-5.md`
- Modify: `README.md` (section « Éditeur »), `docs/superpowers/specs/2026-12-12-raidtech-clipper-v1-design.md` (le
  vertical est dans la V1 via le Plan 5 ; renvoi au design de l'éditeur), `THIRD-PARTY.txt` si des dépendances ont
  changé (`scripts/third-party-licenses.ps1`)

- [ ] **Step 1: fiche d'essais** (cases à cocher, à faire par l'utilisateur à la fin de tous les plans) :
  lecture fluide d'un clip 3440×1440 60 fps HEVC (et repli H.264 sur un PC sans extension HEVC) ; son en direct sans
  décalage perceptible, volumes et muets entendus aussitôt ; saut des passages retirés ; export rapide et précis d'un
  clip de 2 min (durées, pistes, aucun original touché) ; copie verticale lue sur un téléphone et acceptée par une
  plateforme ; export pendant une partie (FPS et clip sauvé pendant l'export, comparé à sans export) ; mémoire des
  réglages après fermeture et réouverture, après renommage du clip ; fermeture de l'éditeur pendant un export ; clavier
  seul (Espace, I, O, S, Suppr, Ctrl+Z).
- [ ] **Step 2: README et spec** mis à jour ; `cargo test --workspace --no-fail-fast`, `npm test`, `npm run check`,
  `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` → verts.
- [ ] **Step 3: commit** `docs: éditeur, fiche d'essais du Plan 5`.
