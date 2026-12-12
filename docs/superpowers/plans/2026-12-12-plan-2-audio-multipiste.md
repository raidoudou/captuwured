# Plan 2 : audio multipiste — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** chaque clip contient, en plus de la vidéo, des pistes audio AAC séparées (mix, jeu, voix/Discord, micro,
jeu + voix + micro), synchronisées avec l'image.

**Architecture:** un thread audio, à côté du thread vidéo du recorder, lit les sources WASAPI (loopback par processus
et micro), remet chaque source sur une ligne de temps continue à 48 kHz (silence dans les trous), calcule la piste mix,
encode chaque piste en AAC et pousse les paquets dans le même replay buffer que la vidéo. Vidéo et audio datent leurs
paquets sur une même horloge QPC, dont l'origine est prise au démarrage du recorder.

**Tech Stack:** Rust 2024, windows-rs 0.101 (WASAPI : `ActivateAudioInterfaceAsync` en process loopback,
`IMMDeviceEnumerator` pour le micro), FFmpeg 9.1 via ffmpeg-next (encodeur natif `aac`, LGPL).

**Spec:** `docs/superpowers/specs/2026-12-12-raidtech-clipper-v1-design.md` (section Audio). Points repris de
`docs/superpowers/plans/2026-12-12-plan-1-suivi.md` (section « Avant / pendant le Plan 2 »).

## Global Constraints

- Pas d'injection dans le processus du jeu : uniquement les API audio publiques de Windows (WASAPI).
- Audio : 48 kHz, stéréo, AAC (encodeur FFmpeg natif `aac`), 192 kbit/s pour le mix, 160 kbit/s pour les autres pistes.
- Ordre des pistes du MP4 : vidéo, puis audio dans l'ordre fixe **1 = Mix, 2 = Jeu, 3 = Voix, 4 = Micro,
  5 = Jeu + Voix + Micro** ; une piste désactivée ou sans source est absente et les suivantes remontent. Seule la piste
  Mix porte la disposition « default », pour que tout lecteur ne joue qu'elle. Chaque piste audio a un titre (`title`) :
  `Mix`, `Jeu`, `Voix`, `Micro`, `Jeu + Voix + Micro`.
- Horodatage commun : microsecondes depuis l'origine QPC du recorder (même base que la vidéo du Plan 1).
- Encodage vidéo jamais bloqué par l'audio : le thread audio est distinct ; il ne prend le verrou du buffer que pour
  pousser ses paquets.
- Sauvegarde < 1 s et écriture atomique inchangées (Plan 1).
- Windows 10 2004 (build 19041) minimum pour le loopback par processus ; en dessous, l'audio est désactivé avec un
  avertissement, la vidéo continue.
- Une panne audio (périphérique, source) ne doit jamais arrêter l'enregistrement vidéo.
- Pas de commit de `.superpowers/` ni de `third_party/`.

### Définition des pistes (validée par l'utilisateur le 2026-12-12)

La spec prévoyait une piste 5 « autres sons système » ; l'utilisateur l'a remplacée par une piste qui regroupe jeu,
voix et micro, sans les autres sons du PC (musique, notifications).

| Piste | Source |
|---|---|
| Mix | loopback de tout le système sauf notre processus (= ce que l'utilisateur entend) + micro si une source micro est ouverte |
| Jeu | loopback incluant l'arbre de processus du jeu (PID) |
| Voix | loopback incluant l'arbre du processus Discord racine (`Discord.exe`, `DiscordPTB.exe`, `DiscordCanary.exe`) |
| Micro | micro par défaut de Windows (rôle console) |
| Jeu + Voix + Micro | somme, dans notre code, des lignes de temps Jeu, Voix et Micro (celles qui ont une source) |

Chaque source est capturée une seule fois, même si plusieurs pistes l'utilisent (ex. Jeu sert aux pistes 2 et 5) ; une
piste mixée peut exister même si la piste simple correspondante est désactivée.

Les loopbacks par processus suivent l'audio du processus quel que soit le périphérique de sortie : brancher un casque en
cours de partie ne casse que le micro, qui est rouvert sur le nouveau micro par défaut.

Jeu et Jeu + Voix + Micro exigent un PID de jeu ; Voix exige un Discord lancé au démarrage. Sinon la piste est absente
(avertissement). Le PID du jeu vient de la fenêtre capturée (`--window-title`) ou de `--game-exe` (avec `--monitor`).

## Review Focus

1. **Jeu silencieux / pause / menu sans son** : le loopback ne livre parfois aucun paquet pendant le silence ; la piste
   doit rester continue (silence) et synchronisée après le retour du son.
2. **Dérive d'horloge** de la carte son face au QPC sur une longue session (1 h et plus) : l'audio doit rester calé à
   ±20 ms de l'image, sans dérive cumulée.
3. **Micro débranché ou changé pendant l'enregistrement** : la vidéo et les autres pistes continuent, la piste Micro
   devient du silence puis reprend sur le nouveau micro par défaut.
4. **Discord fermé ou absent, jeu fermé** : la piste concernée devient du silence (ou est absente si la source manquait
   dès le départ), l'enregistrement continue.
5. **Clip sauvegardé juste après le démarrage** : l'audio arrivé avant la première image clé vidéo n'est pas écrit avant
   elle, et le clip reste lisible (vidéo d'abord, audio aligné).

---

### Task 1: Horloge commune, COM au niveau de la crate, pistes multiples dans le recorder

**Files:**
- Create: `crates/clipper-core/src/clock.rs`
- Modify: `crates/clipper-core/src/lib.rs`, `crates/clipper-core/src/capture.rs`, `crates/clipper-core/src/recorder.rs`, `Cargo.toml` (feature `Win32_System_Performance`)

**Interfaces:**
- Produces: `pub struct Clock` (`Clone + Send + Sync`) avec `Clock::start() -> Clock`, `fn epoch_instant(&self) -> Instant`,
  `fn instant_to_us(&self, t: Instant) -> i64`, `fn qpc_100ns_to_us(&self, qpc_100ns: u64) -> i64`, `fn now_us(&self) -> i64`.
  `qpc_100ns` est l'unité des positions QPC de WASAPI (`QPC × 10⁷ / fréquence`).
- Produces: `clipper_core::init_com()` : garde le MTA du processus vivant (l'actuel `keep_mta_alive` de `capture.rs`,
  déplacé et rendu public) ; `CaptureSession::start` l'appelle désormais.
- Produces: dans `recorder.rs`, `Buffered.streams: Vec<StreamParams>` (vidéo en premier) remplace `stream: Option<StreamParams>` ;
  la vidéo garde la position 0, les pistes audio s'ajoutent via `fn set_audio_streams(&self, Vec<StreamParams>)` sur `Shared`.

- [ ] **Step 1: tests de `clock.rs`** : `instant_to_us(epoch_instant()) == 0` ; `instant_to_us(epoch + 1,5 s) == 1_500_000` ;
  `qpc_100ns_to_us` de la position QPC lue « maintenant » est à ±2 ms de `now_us()` ; une position antérieure à l'origine
  donne un résultat négatif (pas de panique ni de débordement).
- [ ] **Step 2: les lancer, vérifier l'échec** (`cargo test -p clipper-core --lib clock`).
- [ ] **Step 3: implémenter `clock.rs`** (`QueryPerformanceCounter` / `QueryPerformanceFrequency` pris au même moment que
  `Instant::now()`), déplacer `keep_mta_alive` vers `lib.rs::init_com`.
- [ ] **Step 4: recorder** : `Recorder::start` crée le `Clock` avant de lancer le thread ; `Pipeline::run` calcule
  `base_us = clock.instant_to_us(start)` et date les images `base_us + pts_us(tick, fps)`. `save_clip` passe
  `buffered.streams` à `write_clip`. Le test existant `pts_follow_the_frame_rate_without_drift` reste vert.
- [ ] **Step 5: tests** : `cargo test --workspace` puis `cargo test -p clipper-core --test recorder -- --ignored --test-threads=1`
  (les clips vidéo seuls restent identiques).
- [ ] **Step 6: commit** `feat(core): horloge QPC commune et COM au niveau de la crate`.

### Task 2: Encodeur AAC

**Files:**
- Create: `crates/clipper-core/src/audio/mod.rs`, `crates/clipper-core/src/audio/aac.rs`
- Modify: `crates/clipper-core/src/lib.rs` (`pub mod audio;`)

**Interfaces:**
- Produces: `pub const SAMPLE_RATE: u32 = 48_000; pub const CHANNELS: usize = 2;`
- Produces: `pub struct AacEncoder` avec `AacEncoder::new(track: u8, bitrate_bps: u64, start_us: i64) -> Result<Self, CoreError>`,
  `fn push(&mut self, interleaved: &[f32]) -> Result<Vec<EncodedPacket>, CoreError>` (stéréo entrelacé, longueur
  quelconque ; mise en trames de 1024 en interne), `fn flush(&mut self) -> Result<Vec<EncodedPacket>, CoreError>`,
  `fn stream_params(&self, title: &str, default: bool) -> StreamParams`.
  Les paquets ont `stream = StreamKind::Audio(track)`, `keyframe = true`, `dts == pts`, temps en µs :
  `start_us + échantillon × 10⁶ / 48 000` (le délai d'amorçage AAC est laissé tel que l'encodeur le rapporte).

- [ ] **Step 1: tests** (CPU seul, pas d'`#[ignore]`) : 1 s de sinus 440 Hz poussé par morceaux de 480 échantillons →
  après `flush`, ~47 paquets, pts strictement croissants, écart entre paquets ≈ 21 333 µs ; le premier pts est à
  `start_us` à 1 trame près ; `push(&[])` ne renvoie rien ; une longueur impaire (échantillon stéréo coupé) est refusée.
- [ ] **Step 2: échec attendu.**
- [ ] **Step 3: implémenter** avec l'encodeur `aac` d'ffmpeg-next (`fltp`, désentrelacement, `AV_CODEC_FLAG_GLOBAL_HEADER`
  pour l'extradata MP4).
- [ ] **Step 4: tests verts.**
- [ ] **Step 5: commit** `feat(audio): encodeur AAC 48 kHz`.

### Task 3: Mux multipiste (titres, disposition par défaut)

**Files:**
- Modify: `crates/clipper-core/src/mux.rs`, `crates/clipper-core/src/replay.rs` (tests), `crates/clipper-core/tests/mux.rs`, `crates/clipper-core/tests/common/mod.rs`

**Interfaces:**
- Consumes: `AacEncoder` (Task 2).
- Produces: `StreamParams { kind, parameters, title: Option<String>, default: bool }`. Le mux écrit la métadonnée
  `title` (et `handler_name`) de chaque flux et ne met `AV_DISPOSITION_DEFAULT` que sur les flux marqués `default`
  (vidéo + Mix).
- Produces: `ClipInfo.start_us: i64`, le plus petit dts des paquets écrits (avant rebasage à 0), pour relier le clip à
  l'horloge du recorder.

- [ ] **Step 1: test d'intégration `writes_named_audio_tracks`** (CPU : vidéo `mpeg4` de `tests/common`, 3 s, plus trois
  pistes AAC Audio(0..2) titrées `Mix`, `Jeu`, `Micro`) : ffprobe voit 4 flux dans cet ordre ; titres exacts ; seule la
  première piste audio est `default` ; durée de chaque piste audio à ±50 ms de la vidéo.
- [ ] **Step 2: test replay** `snapshot_keeps_every_audio_track` : 3 pistes audio entrelacées avec la vidéo, avant et
  après la vidéo → l'instantané contient chaque piste depuis l'image clé de départ, dts croissants par piste.
- [ ] **Step 3: échec attendu, puis implémenter.** Revoir l'hypothèse « `s[0]` est la vidéo » du suivi : l'origine du
  clip reste le plus petit dts ; aucun paquet audio d'un clip ne doit précéder l'image clé de départ (Review Focus 5).
- [ ] **Step 4: tests verts** (`cargo test --workspace`).
- [ ] **Step 5: commit** `feat(mux): pistes audio nommées, seule la piste mix par défaut`.

### Task 4: Ligne de temps audio et mixage

**Files:**
- Create: `crates/clipper-core/src/audio/timeline.rs`, `crates/clipper-core/src/audio/mix.rs`

**Interfaces:**
- Produces: `pub struct AudioTimeline` avec `AudioTimeline::new(start_us: i64)`, `fn push(&mut self, interleaved: &[f32], at_us: i64)`,
  `fn pull_until(&mut self, until_us: i64) -> Vec<f32>` : renvoie exactement les échantillons stéréo de la position
  courante jusqu'à `until_us`, silence là où rien n'est arrivé.
- Produces: `pub fn mix_into(dst: &mut [f32], src: &[f32])` : somme, puis bornage à [-1, 1].
- Règle de recalage (exacte) : à chaque `push`, l'écart entre `at_us` et la position attendue de l'échantillon suivant
  est mesuré ; s'il dépasse **20 ms**, la ligne de temps se recale sur `at_us` (trou → silence, chevauchement → les
  échantillons déjà couverts sont jetés). En dessous, les échantillons sont posés à la suite, sans recalage.
  Des échantillons qui arrivent pour une période déjà tirée par `pull_until` sont jetés.

- [ ] **Step 1: tests** : flux continu → sortie identique à l'entrée ; trou de 500 ms → 24 000 trames de silence au bon
  endroit ; chevauchement de 30 ms → pas de doublon ; dérive simulée (horloge source +0,1 %, 1 h) → décalage jamais
  > 20 ms et pas de saut tant qu'il reste sous 20 ms ; aucun `push` → `pull_until` renvoie du silence de la bonne
  longueur ; arrivée tardive pour une période déjà tirée → jetée ; `mix_into` borne une somme de 0,8 + 0,8 à 1,0.
- [ ] **Step 2: échec attendu, implémenter, tests verts.**
- [ ] **Step 3: commit** `feat(audio): ligne de temps continue et mixage`.

### Task 5: Sources WASAPI (loopback par processus, micro)

**Files:**
- Create: `crates/clipper-core/src/audio/wasapi.rs`, `crates/clipper-core/src/audio/process.rs`
- Modify: `Cargo.toml` (features `Win32_Media_Audio`, `Win32_System_Com`, `Win32_System_Com_StructuredStorage`,
  `Win32_System_Variant`, `Win32_Media_KernelStreaming`, `Win32_System_Diagnostics_ToolHelp`, et ce qu'exige
  `#[implement]`)
- Test: `crates/clipper-core/tests/audio_capture.rs`

**Interfaces:**
- Produces: `pub enum AudioSource { ProcessTree(u32), AllExceptProcessTree(u32), Microphone }`.
- Produces: `pub struct AudioCapture` avec `AudioCapture::open(source: AudioSource) -> Result<Self, CoreError>`,
  `fn read(&mut self, clock: &Clock) -> Result<Vec<AudioChunk>, CoreError>` (non bloquant, tout ce qui est disponible) ;
  `pub struct AudioChunk { pub samples: Vec<f32> /* stéréo 48 kHz entrelacé */, pub at_us: i64 }`.
  Format demandé : 48 kHz, float 32, stéréo, avec `AUTOCONVERTPCM | SRC_DEFAULT_QUALITY` (le micro mono est converti).
  `at_us` vient de la position QPC de `GetBuffer` via `Clock::qpc_100ns_to_us` ; si elle vaut 0, `now_us()` moins la
  durée des trames lues. Les tampons marqués `AUDCLNT_BUFFERFLAGS_SILENT` donnent des zéros.
- Produces: `CoreError::Audio(String)` ; une perte de périphérique (`AUDCLNT_E_DEVICE_INVALIDATED`) donne
  `CoreError::AudioDeviceLost`.
- Produces (`process.rs`) : `pub fn find_root_process(exe_names: &[&str]) -> Option<u32>` (processus dont le parent n'a pas
  le même nom d'exécutable, insensible à la casse), `pub fn window_process_id(hwnd: isize) -> Option<u32>`,
  `pub fn process_id_by_exe(name: &str) -> Option<u32>`, `pub fn process_loopback_supported() -> bool` (build ≥ 19041).

- [ ] **Step 1: essai préalable (spike), consigné dans le rapport** : sur la machine, vérifier que le loopback par
  processus fonctionne en lecture par sondage (sans événement) ou s'il faut `EVENTCALLBACK`, que `GetBuffer` fournit une
  position QPC, et si la capture livre des paquets pendant le silence. Le reste de la tâche suit ce qui est observé.
- [ ] **Step 2: tests `#[ignore]` (bureau avec sortie audio)** : le test joue 1 s de sinus 1 kHz à -30 dBFS via WASAPI rendu
  dans son propre processus ; `ProcessTree(pid du test)` capture ≥ 0,9 s d'audio dont l'énergie RMS dépasse -40 dBFS ;
  `AllExceptProcessTree(pid du test)` pendant ce temps ne contient pas le sinus (RMS du 1 kHz filtré bien plus faible) ;
  `Microphone` livre ~48 000 trames par seconde (silence accepté) ; les `at_us` successifs avancent avec la durée des
  trames à ±20 ms. Tests unitaires (non ignorés) de `find_root_process` sur un arbre de processus simulé.
- [ ] **Step 3: implémenter** (activation asynchrone avec un gestionnaire `IActivateAudioInterfaceCompletionHandler` +
  `IAgileObject`, `AUDIOCLIENT_ACTIVATION_PARAMS` en `VT_BLOB`, micro via `IMMDeviceEnumerator::GetDefaultAudioEndpoint(eCapture, eConsole)`).
- [ ] **Step 4: tests** : `cargo test --workspace`, puis `cargo test -p clipper-core --test audio_capture -- --ignored --test-threads=1`.
- [ ] **Step 5: commit** `feat(audio): capture WASAPI par processus et micro`.

### Task 6: Pipeline audio dans le recorder

**Files:**
- Create: `crates/clipper-core/src/audio/recorder.rs`
- Modify: `crates/clipper-core/src/settings.rs`, `crates/clipper-core/src/recorder.rs`
- Test: `crates/clipper-core/tests/recorder.rs`

**Interfaces:**
- Consumes: `Clock` (T1), `AacEncoder` (T2), `StreamParams` titrés (T3), `AudioTimeline`/`mix_into` (T4), `AudioCapture`/`process` (T5).
- Produces (`settings.rs`) : `pub enum Track { Mix, Game, Voice, Mic, GameVoiceMic }` (ordre ci-dessus) et
  `pub struct AudioSettings { pub tracks: Vec<Track>, pub game_pid: Option<u32> }` ; `AudioSettings::default()` = les
  cinq pistes, sans PID ; `AudioSettings::disabled()` = aucune piste.
- Produces: `Recorder::start(target, video: VideoSettings, audio: AudioSettings)` ; `RecorderStatus.audio_tracks: Vec<String>`
  (titres des pistes réellement enregistrées) et `RecorderStatus.audio_warnings: Vec<String>`.
- Comportement :
  - au démarrage, résoudre les sources (piste sans source → absente + avertissement ; build < 19041 → aucune piste) ;
    si `game_pid` est `None` et que la cible est une fenêtre, le prendre de la fenêtre ;
  - un thread `clipper-audio` toutes les 10 ms : lit chaque capture, pousse dans sa ligne de temps, tire jusqu'à
    `now_us() - 100 ms` (marge pour les retardataires), calcule Mix = tout-sauf-nous (+ micro si ouvert) et
    Jeu + Voix + Micro = somme des sources disponibles parmi les trois, encode chaque
    piste, pousse les paquets dans le buffer ;
  - `AudioDeviceLost` sur le micro → réouverture sur le micro par défaut, au plus une tentative par seconde, silence
    entre-temps ; toute autre erreur d'une source → cette source devient du silence + avertissement ; jamais d'arrêt de
    la vidéo ;
  - reconstruction de l'encodeur vidéo (le buffer est vidé) : les encodeurs audio continuent, leurs paquets suivants
    sont gardés à partir de la nouvelle image clé (règle existante du replay buffer).
- [ ] **Step 1: tests unitaires** : résolution des pistes (sans PID de jeu → Mix, Voix, Micro ; build trop ancien → aucune ;
  ordre et indices `Audio(n)` contigus) avec des sources simulées.
- [ ] **Step 2: test `#[ignore]` `clip_has_synced_audio_tracks`** : enregistrer un moniteur 6 s avec
  `AudioSettings { tracks: vec![Track::Mix, Track::Game, Track::Mic], game_pid: Some(pid du test) }` (le « jeu » est le
  test lui-même : le Mix exclut notre processus, il ne contiendra donc pas le sinus) en jouant un sinus 1 kHz dans le test
  à partir d'un instant `t0` noté ; sauvegarder : ffprobe voit vidéo + 3 pistes titrées `Mix`, `Jeu`, `Micro` ; chaque
  piste audio dure la durée vidéo à ±100 ms ; dans la piste Jeu décodée, le début du sinus tombe à
  `clock.instant_to_us(t0) - clip.start_us` ± 60 ms. Pour cela : `Recorder::clock(&self) -> &Clock` et
  `ClipInfo.start_us: i64` (origine du clip sur l'horloge, = plus petit dts écrit).
- [ ] **Step 3: test `#[ignore]` `audio_failure_never_stops_video`** : source simulée qui renvoie une erreur → la vidéo
  continue, `audio_warnings` non vide, le clip se sauvegarde.
- [ ] **Step 4: implémenter, tests verts** (`--workspace`, puis `recorder` en `--ignored --test-threads=1`).
- [ ] **Step 5: commit** `feat(core): pistes audio enregistrées avec la vidéo`.

### Task 7: CLI et documentation

**Files:**
- Modify: `crates/clipper-cli/src/main.rs`, `README.md`, `docs/benchmarks/2026-12-plan-1.md` → nouveau `docs/benchmarks/2026-12-plan-2.md`

**Interfaces:**
- Consumes: `AudioSettings`, `Track`, `RecorderStatus.audio_tracks/audio_warnings` (T6).
- Options : `--no-audio`, `--no-mic`, `--no-voice`, `--game-exe <NOM.exe>` (PID du jeu avec `--monitor`),
  `--tracks mix,game,voice,mic,gvm` (sous-ensemble, ordre imposé par la règle des pistes ; `gvm` = Jeu + Voix + Micro). La ligne de démarrage
  affiche les pistes enregistrées, puis les avertissements.

- [ ] **Step 1: tests du parsing** : `--tracks mix,mic` → `[Mix, Mic]` ; `--no-mic` retire `Mic` ; `--tracks` inconnu → erreur
  claire ; `--no-audio` → `AudioSettings::disabled()`.
- [ ] **Step 2: implémenter, tests verts.**
- [ ] **Step 3: docs** : section audio du README ; fiche `2026-12-plan-2.md` pour l'utilisateur : clap test de synchro
  (taper dans les mains devant la caméra ou tir en jeu, regarder le décalage), voix Discord sur la piste Voix, micro,
  brancher/débrancher le casque, Star Citizen (bon processus audio suivi), écoute des pistes séparées dans un lecteur
  (VLC : Audio → Piste audio).
- [ ] **Step 4: commit** `feat(cli): options audio et fiche de test du plan 2`.

### Task 8: Validation

- [ ] **Step 1 (contrôleur)** : `cargo test --workspace`, puis `cargo test --workspace -- --ignored --test-threads=1`,
  puis `cargo build --release -p clipper-cli` ; consigner les résultats dans la fiche.
- [ ] **Step 2 (utilisateur)** : les essais de la fiche `2026-12-plan-2.md` en jeu.
