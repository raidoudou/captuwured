# Plan 1 — Moteur vidéo (capture → AMF → replay buffer → clip MP4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un exécutable en ligne de commande `clipper-cli` qui capture l'écran ou une fenêtre, encode en continu avec l'encodeur matériel AMD, garde les N dernières secondes en mémoire et écrit un clip MP4 valide en moins d'1 s quand on appuie sur `Alt+F10`.

**Architecture:** Workspace Cargo. La crate `clipper-core` contient toute la logique, indépendante de Tauri ; `clipper-cli` est un mince exécutable de test. Les images restent sur le GPU : la texture capturée par Windows.Graphics.Capture est copiée dans une frame D3D11 du pool FFmpeg puis envoyée à `hevc_amf`. Les paquets encodés vont dans un anneau en RAM ; à la sauvegarde, une copie des paquets (depuis une keyframe) est muxée dans un thread à part.

**Tech Stack:** Rust stable (1.100), `windows` (windows-rs : WGC, D3D11/Win32 ; *amendé* : `windows-capture` écarté, voir Amendements), `ffmpeg-next` + `ffmpeg-sys-next` (FFmpeg partagé LGPL, encodeurs `hevc_amf`/`h264_amf`/`av1_amf`), `thiserror`, `tracing`, `clap`.

**Spec:** `docs/superpowers/specs/2026-12-12-raidtech-clipper-v1-design.md`

### Découpage de la V1 en plans (celui-ci est le 1)

1. **Moteur vidéo** (ce plan) : capture, encodage AMF, replay buffer, sauvegarde MP4, raccourci, CLI.
2. **Audio multipiste** : WASAPI process loopback (jeu, Discord), micro, système → AAC, 5 pistes, synchro QPC.
3. **Screenshots + détection du jeu + profils TOML**.
4. **App Tauri** : zone de notification, réglages, bibliothèque (SQLite, miniatures), notifications.
5. **Éditeur** : aperçu, coupe/segments/crop/volume, export sans perte ou précis.
6. **Upload Fireshare** : copie H.264 de partage, upload par jeton, lien dans le presse-papier, file d'attente.

## Global Constraints

- Windows 11 x64 (principal) et Windows 10 22H2 x64 ; GPU AMD via AMF, derrière une abstraction `VideoEncoder` (NVENC/QSV en V2).
- **Aucune injection** dans le processus du jeu : capture uniquement via Windows.Graphics.Capture (repli DXGI Desktop Duplication en V1.x si WGC échoue sur l'écran).
- Bordure jaune désactivée (`GraphicsCaptureSession::IsBorderRequired = false`, après demande d'accès « borderless » ; *amendé*, voir Amendements).
- Les images ne quittent jamais la VRAM pendant l'enregistrement (pas de lecture GPU→CPU par frame).
- Défauts vidéo : résolution native, **60 fps**, **HEVC 8 bits**, VBR haute qualité, **~50 Mbps à 3440×1440@60** (débit proportionnel aux pixels/s), **keyframe toutes les 1 s**, buffer **120 s** en RAM.
- Sauvegarde < 1 s pour un clip de 2 min ; écriture atomique (fichier `.part` puis renommage) ; l'encodage ne s'interrompt jamais.
- Raccourci par défaut : clip `Alt+F10`.
- CPU moteur < 2 %, RAM hors buffer < 50 Mo. Licence GPL-3.0. FFmpeg en build **LGPL partagé** (DLL).

## Review Focus

- **Changement de résolution / de taille de fenêtre en cours d'enregistrement** (alt-tab, passage en plein écran) : l'encodeur se réinitialise, le buffer est vidé, l'enregistrement continue sans planter.
- **Sauvegarde demandée juste après le démarrage** (buffer plus court que N) : le clip contient ce qui existe ; seul un buffer vide renvoie `CoreError::NothingToSave` (*amendé*).
- **Deux sauvegardes très rapprochées** (double appui) : deux fichiers valides aux noms distincts, aucun écrasement.
- **Dossier de sortie absent ou disque plein** : erreur claire, aucun fichier `.part` laissé derrière.
- **Fenêtre capturée fermée** (le jeu quitte) : la session s'arrête proprement et le CLI le signale, sans panique.

---

### Task 1: Workspace, FFmpeg et smoke test AMF

**Files:**
- Create: `Cargo.toml` (workspace : `crates/clipper-core`, `crates/clipper-cli`), `crates/clipper-core/Cargo.toml`, `crates/clipper-core/src/lib.rs`, `crates/clipper-cli/Cargo.toml`, `crates/clipper-cli/src/main.rs`
- Create: `.gitignore` (`/target`, `/third_party/ffmpeg`), `LICENSE` (GPL-3.0), `README.md` (FR : but du projet + section « Compiler » ci-dessous), `scripts/setup-ffmpeg.ps1`, `.cargo/config.toml`
- Test: `crates/clipper-core/tests/ffmpeg_smoke.rs`

**Interfaces:**
- Produces: `clipper_core::init() -> Result<(), CoreError>` (appelle `ffmpeg_next::init()` une seule fois, `OnceLock`) ; `clipper_core::CoreError` (enum `thiserror`, variantes ajoutées par les tâches suivantes).

- [ ] **Step 1: Préparer l'environnement de build**
  - `scoop install llvm` (bindgen a besoin de libclang) ; définir `LIBCLANG_PATH` vers `…\scoop\apps\llvm\current\bin`.
  - `scripts/setup-ffmpeg.ps1` : télécharge la dernière build **win64 LGPL shared** de BtbN (`ffmpeg-n<ver>-latest-win64-lgpl-shared-<ver>.zip` sur `github.com/BtbN/FFmpeg-Builds/releases`) dans `third_party/ffmpeg/` et l'extrait.
  - **Vérifier la compatibilité** : choisir la version majeure de FFmpeg la plus récente prise en charge par la version publiée de `ffmpeg-next` (lire son README/CHANGELOG ; FFmpeg 9.1 est installé globalement mais peut ne pas encore être supporté). Prendre la build BtbN de cette version.
  - `.cargo/config.toml` : `[env] FFMPEG_DIR = { value = "third_party/ffmpeg", relative = true }`. Les DLL de `third_party/ffmpeg/bin` sont copiées à côté des binaires par un `build.rs` de `clipper-cli` (et ajoutées au `PATH` pour `cargo test`, via un `[env]` ou une ligne dans le README).

- [ ] **Step 2: Écrire le test qui échoue**

```rust
// crates/clipper-core/tests/ffmpeg_smoke.rs
#[test]
fn ffmpeg_initializes_and_has_amf_encoders() {
    clipper_core::init().unwrap();
    for name in ["hevc_amf", "h264_amf", "av1_amf"] {
        assert!(ffmpeg_next::encoder::find_by_name(name).is_some(), "{name} missing");
    }
    assert!(ffmpeg_next::encoder::find_by_name("mpeg4").is_some()); // encodeur logiciel des tests
}
```

- [ ] **Step 3: Lancer, vérifier l'échec** — `cargo test -p clipper-core --test ffmpeg_smoke` → échec de compilation (`init` absent).
- [ ] **Step 4: Implémenter `init()` et `CoreError`** dans `crates/clipper-core/src/lib.rs` (`ffmpeg-next` réexporté pour les tests en dev-dependency).
- [ ] **Step 5: Lancer, vérifier le succès** — même commande → `1 passed`.
- [ ] **Step 6: Commit** — `git add -A && git commit -m "chore: workspace Rust, FFmpeg LGPL partagé, smoke test AMF"`

---

### Task 2: Réglages vidéo et calcul du débit par défaut

**Files:**
- Create: `crates/clipper-core/src/settings.rs`
- Test: tests unitaires dans le même fichier

**Interfaces:**
- Produces:
  - `enum Codec { Hevc, H264, Av1 }` avec `fn ffmpeg_encoder_name(self) -> &'static str` (`"hevc_amf"`, `"h264_amf"`, `"av1_amf"`)
  - `struct VideoSettings { codec: Codec, fps: u32, bitrate_bps: u64, keyframe_interval_s: u32, buffer_seconds: u32 }`
  - `fn default_bitrate_bps(width: u32, height: u32, fps: u32) -> u64`
  - `fn VideoSettings::default_for(width: u32, height: u32) -> VideoSettings` (HEVC, 60 fps, `default_bitrate_bps`, 1 s, 120 s)
  - `fn estimated_buffer_bytes(&self) -> u64` (`bitrate_bps / 8 * buffer_seconds`)

- [ ] **Step 1: Écrire les tests qui échouent**

```rust
#[test] fn bitrate_reference_point() { assert_eq!(default_bitrate_bps(3440, 1440, 60), 50_000_000); }
#[test] fn bitrate_scales_with_pixel_rate() {
    let b = default_bitrate_bps(1920, 1080, 60);
    assert!((20_000_000..=22_000_000).contains(&b)); // 1080p60 ≈ 20,9 Mbps
    assert_eq!(default_bitrate_bps(3440, 1440, 120), 100_000_000);
}
#[test] fn bitrate_has_floor_and_ceiling() {
    assert_eq!(default_bitrate_bps(640, 360, 30), 8_000_000);
    assert_eq!(default_bitrate_bps(7680, 4320, 120), 150_000_000);
}
#[test] fn defaults() {
    let s = VideoSettings::default_for(3440, 1440);
    assert_eq!((s.codec, s.fps, s.keyframe_interval_s, s.buffer_seconds), (Codec::Hevc, 60, 1, 120));
    assert_eq!(s.estimated_buffer_bytes(), 750_000_000);
}
```

- [ ] **Step 2: Lancer, vérifier l'échec** — `cargo test -p clipper-core settings` → erreurs de compilation.
- [ ] **Step 3: Implémenter** — débit = `50_000_000 × (w·h·fps) / (3440·1440·60)`, arrondi, borné à `[8 Mbps, 150 Mbps]`.
- [ ] **Step 4: Lancer, vérifier le succès** — `4 passed`.
- [ ] **Step 5: Commit** — `git commit -am "feat(core): réglages vidéo et débit par défaut"`

---

### Task 3: Replay buffer (anneau de paquets encodés)

**Files:**
- Create: `crates/clipper-core/src/replay.rs`
- Test: tests unitaires dans le même fichier

**Interfaces:**
- Produces:
  - `struct EncodedPacket { stream: StreamKind, data: bytes::Bytes, pts: i64, dts: i64, duration: i64, keyframe: bool }` — horodatages en **microsecondes** (time base commune 1/1 000 000) ; `enum StreamKind { Video, Audio(u8) }` (l'audio sera branché par le Plan 2).
  - `struct ReplayBuffer` : `fn new(max_duration_us: i64) -> Self`, `fn push(&mut self, p: EncodedPacket)`, `fn snapshot(&self, last_us: i64) -> Vec<EncodedPacket>`, `fn clear(&mut self)`, `fn len_bytes(&self) -> usize`, `fn span_us(&self) -> i64`.
- Règles : l'éviction retire des paquets en tête tant que la durée vidéo dépasse `max_duration_us`, **et coupe toujours juste avant une keyframe vidéo** (le buffer commence toujours par une keyframe). `snapshot` démarre à la dernière keyframe vidéo dont `pts <= newest_pts − last_us` (ou à la première keyframe si le buffer est plus court) et inclut les paquets audio dont `pts >=` ce point.

- [ ] **Step 1: Écrire les tests qui échouent** (générateur de test : vidéo 60 fps, keyframe toutes les 60 frames, `duration = 16_667`)

```rust
#[test] fn evicts_to_max_duration_on_keyframe_boundary() {
    let mut rb = ReplayBuffer::new(10_000_000);
    feed_video(&mut rb, 60 * 30); // 30 s
    assert!(rb.span_us() <= 11_000_000 && rb.span_us() >= 10_000_000);
    assert!(rb.snapshot(i64::MAX)[0].keyframe);
}
#[test] fn snapshot_starts_on_keyframe_at_or_before_window() {
    let mut rb = ReplayBuffer::new(120_000_000);
    feed_video(&mut rb, 60 * 20);
    let s = rb.snapshot(5_000_000);
    assert!(s[0].keyframe);
    let span = s.last().unwrap().pts - s[0].pts;
    assert!((5_000_000..6_000_000).contains(&span));
}
#[test] fn snapshot_shorter_buffer_returns_everything() { // Review Focus : sauvegarde juste après le démarrage
    let mut rb = ReplayBuffer::new(120_000_000);
    feed_video(&mut rb, 60 * 3);
    assert_eq!(rb.snapshot(120_000_000).len(), 180);
}
#[test] fn snapshot_includes_audio_after_start() { /* paquets Audio(0) entrelacés : aucun pts audio < pts de la 1re keyframe */ }
#[test] fn clear_empties() { /* après clear : len_bytes()==0, snapshot vide */ }
```

- [ ] **Step 2: Lancer, vérifier l'échec** — `cargo test -p clipper-core replay`.
- [ ] **Step 3: Implémenter** avec un `VecDeque<EncodedPacket>` (payload `Bytes` pour que `snapshot` copie seulement des compteurs de références).
- [ ] **Step 4: Lancer, vérifier le succès** — `5 passed`.
- [ ] **Step 5: Commit** — `git commit -am "feat(core): replay buffer de paquets encodés"`

---

### Task 4: Écriture du clip MP4 (atomique)

**Files:**
- Create: `crates/clipper-core/src/mux.rs`
- Test: `crates/clipper-core/tests/mux.rs` (utilise l'encodeur logiciel `mpeg4` pour produire des paquets sans GPU)
- Create: `crates/clipper-core/tests/common/mod.rs` — aides partagées par tous les tests d'intégration : `ffprobe_json(path) -> Probe` (`Probe { duration_s: f64, start_time_s: f64, streams: Vec<ProbeStream { codec_name, width, height, avg_fps: f64 }> }`, via `ffprobe -v error -show_format -show_streams -of json`), `encode_mpeg4_test_pattern(w, h, fps, frames) -> (StreamParams, Vec<EncodedPacket>)`, `tmp(name) -> PathBuf` (dossier temporaire unique par test), `color_for(i) -> [u8; 4]`.

**Interfaces:**
- Consumes: `EncodedPacket`, `StreamKind` (Task 3).
- Produces:
  - `struct StreamParams { kind: StreamKind, parameters: ffmpeg_next::codec::Parameters }` (copiés depuis l'encodeur ouvert, extradata incluse)
  - `fn write_clip(path: &Path, streams: &[StreamParams], packets: &[EncodedPacket]) -> Result<ClipInfo, CoreError>`
  - `struct ClipInfo { path: PathBuf, duration_us: i64, bytes: u64 }`
  - `CoreError::Io`, `CoreError::Ffmpeg`
- Règles : écrit dans `<path>.part`, MP4 **sans** faststart (moov en fin de fichier ; *amendé*, voir Amendements), rebase les timestamps pour que le clip commence à 0, rescale de 1/1 000 000 vers la time base du flux, `write_interleaved`, puis `std::fs::rename` vers `path`. En cas d'erreur, supprime le `.part`. Si `path` existe déjà, ajoute ` (2)`, ` (3)`… au nom (jamais d'écrasement).

- [ ] **Step 1: Écrire les tests qui échouent**

```rust
#[test] fn writes_playable_mp4_with_expected_duration() {
    let (params, packets) = encode_mpeg4_test_pattern(320, 240, 30, 90); // 3 s
    let dir = tempfile::tempdir().unwrap();
    let info = write_clip(&dir.path().join("a.mp4"), &[params], &packets).unwrap();
    let probe = ffprobe_json(&info.path); // lance ffprobe -show_format -show_streams -of json
    assert_eq!(probe.streams.len(), 1);
    assert!((probe.duration_s - 3.0).abs() < 0.1);
    assert!(!dir.path().join("a.mp4.part").exists());
}
#[test] fn never_overwrites_existing_file() { // Review Focus : double appui
    // deux write_clip sur le même chemin → "a.mp4" et "a (2).mp4", les deux lisibles par ffprobe
}
#[test] fn missing_directory_errors_and_leaves_no_part_file() { // Review Focus : dossier absent
    // chemin dans un dossier inexistant → Err(CoreError::Io(_)), aucun .part nulle part
}
#[test] fn timestamps_start_at_zero() { /* paquets dont le pts démarre à 50_000_000 → ffprobe start_time ≈ 0 */ }
```

- [ ] **Step 2: Lancer, vérifier l'échec** — `cargo test -p clipper-core --test mux`.
- [ ] **Step 3: Implémenter `write_clip`** dans `mux.rs`.
- [ ] **Step 4: Lancer, vérifier le succès** — `4 passed`.
- [ ] **Step 5: Commit** — `git commit -am "feat(core): écriture atomique de clips MP4"`

---

### Task 5: Encodeur AMF en frames D3D11 (zero-copy)

**Files:**
- Create: `crates/clipper-core/src/encode/mod.rs` (trait), `crates/clipper-core/src/encode/amf.rs`, `crates/clipper-core/src/d3d.rs` (création du device D3D11 et de textures de test)
- Test: `crates/clipper-core/tests/amf_encode.rs` (tests `#[ignore = "needs AMD GPU"]`, lancés avec `--ignored`)

**Interfaces:**
- Consumes: `VideoSettings`, `Codec` (Task 2) ; `EncodedPacket`, `StreamKind` (Task 3) ; `StreamParams` (Task 4).
- Produces:
  - `trait VideoEncoder: Send { fn encode(&mut self, texture: &ID3D11Texture2D, pts_us: i64) -> Result<Vec<EncodedPacket>, CoreError>; fn flush(&mut self) -> Result<Vec<EncodedPacket>, CoreError>; fn stream_params(&self) -> StreamParams; fn size(&self) -> (u32, u32); }`
  - `struct AmfEncoder` : `fn new(device: &ID3D11Device, width: u32, height: u32, settings: &VideoSettings) -> Result<Self, CoreError>`
  - `fn d3d::create_device() -> Result<(ID3D11Device, ID3D11DeviceContext), CoreError>` (adaptateur matériel, `D3D11_CREATE_DEVICE_BGRA_SUPPORT` + `VIDEO_SUPPORT`, multithread protégé activé)
  - `CoreError::Encoder(String)`
- Approche (via `ffmpeg_sys_next`, en `unsafe` encapsulé) : `av_hwdevice_ctx_alloc(AV_HWDEVICE_TYPE_D3D11VA)` en y plaçant **notre** `ID3D11Device` (`AVD3D11VADeviceContext.device`), `av_hwdevice_ctx_init` ; `hw_frames_ctx` avec `format = AV_PIX_FMT_D3D11`, `sw_format = AV_PIX_FMT_BGRA`, `BindFlags` incluant `D3D11_BIND_RENDER_TARGET` ; à chaque frame : `av_hwframe_get_buffer`, `CopySubresourceRegion` de la texture capturée vers `(texture, index)` de la frame, `pts` en 1/1 000 000. Options AMF : `usage=transcoding`, `quality=quality`, `rc=vbr_peak`, `b`=`bitrate_bps`, `maxrate`=1,5×, `g`=`fps×keyframe_interval_s`, `bf=0` pour H.264 et HEVC (latence nulle). **Si `hevc_amf` refuse `sw_format = BGRA`**, ajouter une conversion BGRA→NV12 par `ID3D11VideoProcessor` (même device) et passer `sw_format = NV12` ; le test ci-dessous tranche.

- [ ] **Step 1: Écrire les tests qui échouent**

```rust
#[test] #[ignore = "needs AMD GPU"]
fn encodes_two_seconds_of_hevc_from_d3d11_textures() {
    clipper_core::init().unwrap();
    let (dev, ctx) = d3d::create_device().unwrap();
    let s = VideoSettings::default_for(1920, 1080);
    let mut enc = AmfEncoder::new(&dev, 1920, 1080, &s).unwrap();
    let mut packets = vec![];
    for i in 0..120 {
        let tex = d3d::solid_bgra_texture(&dev, &ctx, 1920, 1080, color_for(i)).unwrap();
        packets.extend(enc.encode(&tex, i * 16_667).unwrap());
    }
    packets.extend(enc.flush().unwrap());
    assert!(packets[0].keyframe);
    assert_eq!(packets.iter().filter(|p| p.keyframe).count(), 2); // g = 60
    let info = write_clip(&tmp("amf.mp4"), &[enc.stream_params()], &packets).unwrap();
    let probe = ffprobe_json(&info.path);
    assert_eq!(probe.streams[0].codec_name, "hevc");
    assert!((probe.duration_s - 2.0).abs() < 0.1);
}
#[test] #[ignore = "needs AMD GPU"] fn h264_and_av1_also_encode() { /* même chose avec Codec::H264 et Codec::Av1, 30 frames */ }
#[test] #[ignore = "needs AMD GPU"] fn ultrawide_resolution_works() { /* 3440×1440, 60 frames, ffprobe width=3440 height=1440 */ }
```

- [ ] **Step 2: Lancer, vérifier l'échec** — `cargo test -p clipper-core --test amf_encode -- --ignored`.
- [ ] **Step 3: Implémenter `d3d.rs` puis `AmfEncoder`.**
- [ ] **Step 4: Lancer, vérifier le succès** — `3 passed` ; noter dans le commit si la conversion NV12 a été nécessaire.
- [ ] **Step 5: Commit** — `git commit -am "feat(core): encodeur AMF zero-copy D3D11"`

---

### Task 6: Session de capture (WGC) à cadence fixe

**Files:**
- Create: `crates/clipper-core/src/capture.rs`
- Test: `crates/clipper-core/tests/capture.rs` (`#[ignore = "needs desktop"]`)

**Interfaces:**
- Consumes: `d3d::create_device` (Task 5).
- Produces:
  - `enum CaptureTarget { Monitor(usize), Window(isize /* HWND */) }` ; `fn list_monitors() -> Vec<MonitorInfo>` ; `struct MonitorInfo { index: usize, name: String, width: u32, height: u32, primary: bool }`
  - `struct CaptureSession` : `fn start(target: CaptureTarget, device: &ID3D11Device, fps: u32) -> Result<Self, CoreError>` (*amendé* : `fps` ajouté pour `MinUpdateInterval`), `fn latest(&self) -> Option<CapturedFrame>`, `fn size(&self) -> (u32, u32)`, `fn is_closed(&self) -> bool`, `fn stop(self)`
  - `struct CapturedFrame { texture: ID3D11Texture2D, width: u32, height: u32, qpc_us: i64 }` — copie possédée par la session (texture « latest » double-bufferisée), sur **le même device** que l'encodeur.
  - `CoreError::Capture(String)`, `CoreError::TargetClosed`
- Approche : WGC ne livre une frame que quand l'écran change ; la session garde seulement la **dernière** frame (copie GPU→GPU vers une texture qu'elle possède). La cadence fixe est assurée par le Recorder (Task 7). Réglages : `CursorCaptureSettings::WithCursor` pour un écran, `WithoutCursor` pour un jeu en fenêtre, `IsBorderRequired = false` (*amendé* ; à l'origine `DrawBorderSettings::WithoutBorder`), `ColorFormat::Bgra8`, `MinimumUpdateIntervalSettings::Custom(1/fps)`. **Device partagé** : utiliser le device exposé par `windows-capture` s'il permet de fournir le nôtre ; sinon, implémenter la session directement avec `windows-rs` (`Direct3D11CaptureFramePool::CreateFreeThreaded` sur notre device) — choisir après avoir lu la doc de la version utilisée.

- [ ] **Step 1: Écrire les tests qui échouent**

```rust
#[test] #[ignore = "needs desktop"]
fn captures_primary_monitor_frames() {
    let (dev, _) = d3d::create_device().unwrap();
    let primary = list_monitors().into_iter().find(|m| m.primary).unwrap();
    let s = CaptureSession::start(CaptureTarget::Monitor(primary.index), &dev, 60).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let f = s.latest().expect("no frame");
    assert_eq!((f.width, f.height), (primary.width, primary.height));
    s.stop();
}
#[test] #[ignore = "needs desktop"]
fn closed_window_reports_target_closed() { // Review Focus : le jeu quitte
    // crée une fenêtre Win32 de test, démarre la capture, DestroyWindow → is_closed() devient true sous 1 s
}
```

- [ ] **Step 2: Lancer, vérifier l'échec** — `cargo test -p clipper-core --test capture -- --ignored`.
- [ ] **Step 3: Implémenter `capture.rs`.**
- [ ] **Step 4: Lancer, vérifier le succès** — `2 passed`.
- [ ] **Step 5: Commit** — `git commit -am "feat(core): session de capture WGC sans bordure"`

---

### Task 7: Recorder (pipeline complet + sauvegarde)

**Files:**
- Create: `crates/clipper-core/src/recorder.rs`
- Test: `crates/clipper-core/tests/recorder.rs` (`#[ignore = "needs AMD GPU + desktop"]`)

**Interfaces:**
- Consumes: Tasks 2 à 6.
- Produces:
  - `struct Recorder` : `fn start(target: CaptureTarget, settings: VideoSettings) -> Result<Self, CoreError>`, `fn save_clip(&self, dir: &Path, name_prefix: &str) -> Result<ClipInfo, CoreError>`, `fn status(&self) -> RecorderStatus`, `fn stop(self) -> Result<(), CoreError>`
  - `struct RecorderStatus { running: bool, buffered_us: i64, buffered_bytes: usize, width: u32, height: u32, dropped_frames: u64, last_error: Option<String> }`
  - Nom des clips : `<name_prefix> AAAA-MM-JJ HH-MM-SS.mp4` (heure locale).
- Approche : un thread d'encodage cadencé à `fps` (timer haute résolution `CreateWaitableTimerExW` avec `CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`) prend `session.latest()` (répète la dernière frame si rien de neuf), encode, pousse dans `Arc<Mutex<ReplayBuffer>>`. `save_clip` prend `snapshot(buffer_seconds × 1e6)` sous verrou (copie de `Bytes` seulement), puis appelle `write_clip` **hors verrou** sur le thread appelant. **Changement de taille** : si `session.size() != encoder.size()`, flush, `ReplayBuffer::clear()`, recréer l'encodeur à la nouvelle taille, continuer. **Cible fermée** : le thread s'arrête, `status().running = false`, `last_error = Some("target closed")`.

- [ ] **Step 1: Écrire les tests qui échouent**

```rust
#[test] #[ignore = "needs AMD GPU + desktop"]
fn saves_last_n_seconds_fast() {
    let mut s = VideoSettings::default_for(w, h); s.buffer_seconds = 5;
    let rec = Recorder::start(CaptureTarget::Monitor(primary), s).unwrap();
    std::thread::sleep(Duration::from_secs(10));
    let t = Instant::now();
    let info = rec.save_clip(tmp_dir, "Test").unwrap();
    assert!(t.elapsed() < Duration::from_secs(1));
    let p = ffprobe_json(&info.path);
    assert!((5.0..=6.2).contains(&p.duration_s));
    assert!((59.0..=61.0).contains(&p.streams[0].avg_fps));
    rec.stop().unwrap();
}
#[test] #[ignore = "needs AMD GPU + desktop"]
fn twenty_consecutive_saves_are_all_valid() { /* 20 save_clip enchaînés pendant l'enregistrement → 20 fichiers distincts, tous lisibles par ffprobe */ }
#[test] #[ignore = "needs AMD GPU + desktop"]
fn window_resize_reinitializes_encoder() { // Review Focus : changement de résolution
    // fenêtre Win32 de test 800×600 → SetWindowPos 1024×768 → après 1 s, status().width==1024, running==true, save_clip OK avec width 1024
}
```

- [ ] **Step 2: Lancer, vérifier l'échec** — `cargo test -p clipper-core --test recorder -- --ignored --test-threads=1`.
- [ ] **Step 3: Implémenter `recorder.rs`.**
- [ ] **Step 4: Lancer, vérifier le succès** — `3 passed`.
- [ ] **Step 5: Commit** — `git commit -am "feat(core): recorder avec replay buffer et sauvegarde < 1 s"`

---

### Task 8: Raccourci global et CLI

**Files:**
- Create: `crates/clipper-core/src/hotkey.rs`
- Modify: `crates/clipper-cli/src/main.rs`
- Test: tests unitaires dans `hotkey.rs`

**Interfaces:**
- Consumes: `Recorder`, `list_monitors` (Tasks 6–7).
- Produces:
  - `struct Hotkey { modifiers: u32 /* MOD_ALT|MOD_CONTROL|MOD_SHIFT|MOD_WIN */, vk: u32 }` ; `fn Hotkey::parse(s: &str) -> Result<Hotkey, CoreError>`
  - `struct HotkeyListener` : `fn spawn(hotkeys: Vec<(u32 /* id */, Hotkey)>) -> Result<(Self, std::sync::mpsc::Receiver<u32>), CoreError>` — thread avec boucle de messages et `RegisterHotKey` (`MOD_NOREPEAT`) ; erreur claire si le raccourci est déjà pris.
  - CLI : `clipper-cli [--monitor <index>] [--window-title <texte>] [--seconds 120] [--fps 60] [--codec hevc|h264|av1] [--bitrate-mbps N] [--out <dossier>] [--clip-key "Alt+F10"] [--list-monitors]`. Dossier par défaut : `%USERPROFILE%\Videos\Raidtech Clipper`. Affiche le chemin et le temps de sauvegarde à chaque clip, les erreurs sans paniquer.

- [ ] **Step 1: Écrire les tests qui échouent**

```rust
#[test] fn parses_default_clip_key() { assert_eq!(Hotkey::parse("Alt+F10").unwrap(), Hotkey { modifiers: MOD_ALT, vk: VK_F10 }); }
#[test] fn parses_combos_case_insensitive() { assert_eq!(Hotkey::parse("ctrl+shift+s").unwrap().modifiers, MOD_CONTROL | MOD_SHIFT); }
#[test] fn rejects_garbage() { assert!(Hotkey::parse("Alt+").is_err()); assert!(Hotkey::parse("Banana").is_err()); }
```

- [ ] **Step 2: Lancer, vérifier l'échec** — `cargo test -p clipper-core hotkey`.
- [ ] **Step 3: Implémenter `hotkey.rs` puis le `main.rs` du CLI** (clap).
- [ ] **Step 4: Lancer, vérifier le succès** — `3 passed`, puis `cargo build --release -p clipper-cli` sans warning.
- [ ] **Step 5: Commit** — `git commit -am "feat(cli): raccourci global Alt+F10 et clipper-cli"`

---

### Task 9: Validation sur la machine de référence

**Files:**
- Create: `docs/benchmarks/2026-12-plan-1.md` (résultats mesurés)

- [ ] **Step 1: Suite complète** — `cargo test --workspace` puis `cargo test --workspace -- --ignored --test-threads=1` → tout passe.
- [ ] **Step 2: Test en jeu (utilisateur)** — lancer `target\release\clipper-cli.exe --monitor <écran 3440×1440>` ; jouer 10 min à ARC Raiders, Star Citizen puis Helldivers 2 ; faire 10 clips par jeu avec `Alt+F10`. Attendu : 30 fichiers lisibles, aucune alerte anti-cheat, sauvegarde affichée < 1 s.
- [ ] **Step 3: Mesures** — FPS moyen avec PresentMon sur 2 min, enregistrement Adrenalin **désactivé**, avec puis sans `clipper-cli` (cible : < 3 % de perte) ; CPU et RAM de `clipper-cli` dans le Gestionnaire des tâches (cibles : < 2 %, < 50 Mo hors buffer).
- [ ] **Step 4: Qualité** — même scène enregistrée à 50 Mbps avec Adrenalin et `clipper-cli` (HEVC) ; comparaison côte à côte et VMAF (`ffmpeg -lavfi libvmaf` sur les deux par rapport à une capture de référence à haut débit). Consigner les résultats.
- [ ] **Step 5: Commit** — `git add docs/benchmarks && git commit -m "docs: mesures du moteur vidéo (plan 1)"`

---

## Amendements pendant l'exécution

Décisions prises pendant l'exécution du plan ; le code fait foi. Détails et points restants : `docs/superpowers/plans/2026-12-12-plan-1-suivi.md`.

- **Pas de faststart pour le clip local** (Task 4) : le MP4 est écrit avec le moov en fin de fichier. Le faststart réécrirait tout le fichier et menacerait la cible < 1 s ; la lecture et l'éditeur locaux accèdent au fichier en accès direct, donc il n'apporte rien ici. La copie H.264 de partage (Plan 6) sera, elle, faststart.
- **`windows-capture` écarté** (Task 6) : la crate dépendait d'une autre version de la crate `windows` et créait son propre device D3D11. La capture est implémentée directement avec windows-rs (`Direct3D11CaptureFramePool::CreateFreeThreaded` sur notre device). Une seule version de `windows` dans le graphe.
- **Bordure jaune** : `GraphicsCaptureSession::IsBorderRequired = false`, après une demande d'accès « borderless » (`GraphicsCaptureAccess::RequestAccessAsync`), au lieu de `DrawBorderSettings::WithoutBorder`.
- **`CaptureSession::start(target, device, fps)`** : paramètre `fps` ajouté pour régler `MinUpdateInterval`.
- **Sauvegarde juste après le démarrage** : le clip contient ce qui existe ; seul un buffer vide renvoie `CoreError::NothingToSave` (le CLI affiche « Nothing to save yet »).
- **Tailles de fenêtre impaires** : encodées à la taille arrondie au pair inférieur (copie GPU d'une boîte), l'encodeur exigeant des dimensions paires.
- **Contournements Windows** : `GraphicsCapture.dll` est épinglée (jamais déchargée) et l'appartement MTA du processus est maintenu en vie (`keep_mta_alive`), pour éviter des violations d'accès observées sur Windows 11 26300 (DLL de capture ou DLL WinRT déchargées alors que du code ou des fabriques en cache les utilisent encore, entre deux sessions).
