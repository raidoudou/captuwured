# Plan 3 : screenshots, détection du jeu, profils — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** un mode daemon du CLI qui détecte le jeu au premier plan, démarre le buffer avec le profil TOML de ce jeu, et
enregistre clips et screenshots PNG (en jeu, ou de l'écran sous la souris hors jeu) dans
`%USERPROFILE%\Videos\Raidtech Clipper\<Jeu>\`, avec une option de screenshot agrandi (hotsampling) par profil.

**Architecture:** tout est dans `clipper-core`, pour que l'app Tauri du Plan 4 réutilise le même moteur : un module
`engine` relie la détection du jeu (sondage toutes les secondes, sans aucun handle sur le processus du jeu), les profils
(TOML dans `%APPDATA%\Raidtech Clipper\`), le recorder des plans 1 et 2 et les raccourcis, et publie des
`EngineEvent`. Un screenshot en jeu demande au thread du recorder de copier la dernière image dans une texture
« staging » (copie GPU) ; la lecture CPU (`Map`) et l'encodage PNG se font sur un thread de travail. `clipper-cli daemon`
affiche ces événements : c'est le moyen de test de l'utilisateur avant l'UI.

**Tech Stack:** Rust 2024, windows-rs 0.101 (WGC, D3D11 staging et `ID3D11VideoProcessor`, DXGI 1.6, PDH, DWM,
presse-papier Win32), `png` 0.18, `serde` (derive) + `toml` 0.9, FFmpeg/AMF inchangés.

**Spec:** `docs/superpowers/specs/2026-12-12-raidtech-clipper-v1-design.md` (sections Screenshots, Détection du jeu et
profils, Raccourcis et retours, Bibliothèque pour le nommage, Configuration ; anti-objectifs). Points repris de
`2026-12-12-plan-1-suivi.md` (section Plan 3, dont la demande de hotsampling) et de `2026-12-12-plan-2-suivi.md`.

**Exécution :** sous-agents, Opus partout ; les tâches marquées **(Fable)** sont bas niveau et délicates (D3D, fenêtres
d'autres processus, compteurs de performance) : les confier à Fable.

**Hors périmètre :** app Tauri, toasts, UI de bibliothèque, démarrage avec Windows (Plan 4) ; upload auto (Plan 6, champ
réservé). Reportés : choix de l'adaptateur GPU et fabrique d'encodeur injectable (Plan 1 suivi), suivi de Discord lancé
après le début de l'enregistrement (Plan 2 suivi).

## Global Constraints

- **Aucune injection** dans le processus du jeu, et **aucun handle ouvert sur lui** : nom d'exécutable et parenté par
  l'instantané ToolHelp, activité GPU par les compteurs PDH « GPU Engine », fenêtre par les API USER/DWM. Le hotsampling
  n'appelle que `SetWindowPos` depuis notre processus.
- Anti-objectifs : perte de FPS < 3 %, CPU moteur < 2 %, RAM moteur hors buffer < 50 Mo. Détection = un sondage par
  seconde ; compteurs GPU lus seulement pour une fenêtre candidate pas encore jugée ; pas de lecture GPU→CPU par image.
- Screenshot en jeu : **une seule copie GPU→CPU**, encodage hors du thread de capture. **PNG** sans perte, RGB 8 bits.
  Option presse-papier (désactivée par défaut). Hors jeu : écran sous la souris, à la demande. Curseur jamais dessiné
  sur un screenshot.
- Écran HDR actif : détecté et signalé par le texte exact **« HDR non pris en charge en V1 »** ; le média est quand même
  enregistré (SDR).
- Fichiers : `%USERPROFILE%\Videos\Raidtech Clipper\<Jeu>\<Jeu> AAAA-MM-JJ HH-MM-SS.png|mp4` (dossier racine modifiable,
  heure locale), ` (2)`, ` (3)`… si le nom est pris, écriture atomique (`.part` puis renommage). Hors jeu, `<Jeu>` = `Bureau`.
- Réglages : `%APPDATA%\Raidtech Clipper\config.toml` (réglages généraux + profil par défaut `[profile]`) et
  `%APPDATA%\Raidtech Clipper\profiles\<exe>.toml` (un fichier par jeu, seulement ce qui change).
- Raccourcis par défaut : clip `Alt+F10`, screenshot `Alt+F1`, (dés)activer le buffer `Alt+F9`. Les trois combinaisons
  sont modifiables par l'utilisateur dans la section `[hotkeys]` de `config.toml` (demande de l'utilisateur,
  2026-12-12) ; l'interface pour les choisir viendra au Plan 4.
- Validé par l'utilisateur le 2026-12-12 : sans jeu, `Alt+F9` enregistre l'écran sous la souris dans le dossier `Bureau`.
- Le buffer ne tourne que pendant un jeu (détecté ou ajouté à la main), sauf démarrage manuel par `Alt+F9`.
- Le processus est « Per-Monitor DPI Aware V2 » (coordonnées en pixels physiques pour la détection et le hotsampling).
- Messages et aide du CLI en anglais ; README, fiches de test et modèle de `config.toml` en français.
- Sauvegarde de clip < 1 s et écriture atomique inchangées. Pas de commit de `.superpowers/` ni de `third_party/`.

## Review Focus

1. **Le jeu quitte ou plante pendant l'enregistrement** : le daemon continue, le dernier buffer reste sauvegardable
   60 s (clip du plantage), aucune panique.
2. **Alt-tab, jeu minimisé, changement de mode d'écran qui recrée la fenêtre** : le jeu reste « lancé », le buffer
   continue ou repart seul sur la nouvelle fenêtre du même processus.
3. **Hotsampling qui échoue** (jeu qui ne suit pas la taille, délai dépassé, fenêtre fermée, jeu lancé en
   administrateur) : la fenêtre retrouve toujours sa taille et sa position, le buffer n'est pas vidé, un screenshot
   normal est pris à la place avec un avertissement.
4. **Profil invalide ou faute de frappe** (`fsp = 60`) : avertissement qui nomme le fichier et la clé ; les autres
   profils et le daemon fonctionnent. Seul un `config.toml` invalide empêche le démarrage, avec ligne et colonne.
5. **Plein écran qui n'est pas un jeu** (vidéo YouTube, Discord, lecteur vidéo, explorateur) : pas détecté, pas de buffer.

---

### Task 1: Nommage de la bibliothèque, PNG et presse-papier

**Files:**
- Create: `crates/clipper-core/src/library.rs`, `crates/clipper-core/src/screenshot.rs`
- Modify: `crates/clipper-core/src/lib.rs`, `crates/clipper-core/src/mux.rs` (`reserve_path`, `numbered`, `part_path`
  déplacés dans `library.rs`), `crates/clipper-core/src/recorder.rs` (`clip_file_name` remplacé),
  `crates/clipper-cli/src/main.rs` (`clip_name_for_window` remplacé), `Cargo.toml` (`png = "0.18"` ; features
  `Win32_System_DataExchange`, `Win32_System_Memory`, `Win32_System_Ole`)

**Interfaces:**
- Produces (`library.rs`) : `pub const DESKTOP_NAME: &str = "Bureau";`, `pub fn default_library_dir() -> Result<PathBuf, CoreError>`
  (`%USERPROFILE%\Videos\Raidtech Clipper`), `pub fn sanitize_name(name: &str) -> String` (l'actuel
  `clip_name_for_window` : caractères interdits retirés, 80 caractères max, repli `"Jeu"`), `pub fn media_dir(root: &Path, game: &str) -> PathBuf`
  (`root/<sanitize_name(game)>`), `pub fn media_file_name(game: &str, t: &SYSTEMTIME, ext: &str) -> String`,
  `pub fn local_now() -> SYSTEMTIME`, `pub(crate) fn reserve_path(path: &Path) -> Result<(PathBuf, PathBuf), CoreError>`.
- Produces (`screenshot.rs`) : `pub struct BgraImage { pub width: u32, pub height: u32, pub data: Vec<u8> }` (BGRA serré,
  `data.len() == width × height × 4`), `pub struct ScreenshotInfo { pub path: PathBuf, pub width: u32, pub height: u32, pub bytes: u64 }`,
  `pub fn encode_png(image: &BgraImage) -> Result<Vec<u8>, CoreError>` (RGB 8 bits, alpha ignoré, `Compression::Fast`),
  `pub fn save_png(png: &[u8], width: u32, height: u32, dir: &Path, name_prefix: &str) -> Result<ScreenshotInfo, CoreError>`
  (nom `media_file_name(prefix, local_now(), "png")`, `.part` puis renommage), `pub fn copy_to_clipboard(image: &BgraImage, png: &[u8]) -> Result<(), CoreError>`.
- Produces: `CoreError::Screenshot(String)`.

- [ ] **Step 1: tests** (CPU, non ignorés) : `media_file_name("Star Citizen", 2026-03-07 09:04:05, "png") == "Star Citizen 2026-03-07 09-04-05.png"` ;
  `media_dir(root, "a/b:c") == root.join("abc")` ; tests de nom repris du CLI (`sanitize_name`, repli `"Jeu"`) ;
  `encode_png` d'une image 3×2 aux pixels connus → décodée par `png` : RGB 8 bits, mêmes couleurs, un pixel d'alpha 0
  garde sa couleur ; `data` de mauvaise longueur → `CoreError::Screenshot` ; deux `save_png` dans la même seconde → deux
  fichiers dont le second finit par ` (2).png`, aucun `.part` restant ; dossier absent → erreur, aucun `.part`.
  `recorder::tests::clip_names_carry_the_local_date_and_time` passe par `media_file_name(.., "mp4")`.
- [ ] **Step 2: test `#[ignore = "needs desktop"]` `clipboard_holds_dib_and_png`** : après `copy_to_clipboard`, les formats
  `CF_DIB` et `"PNG"` (format enregistré) sont présents ; l'en-tête du DIB donne la largeur et la hauteur de l'image.
- [ ] **Step 3: échec attendu, puis implémenter.** Presse-papier : `OpenClipboard` (5 essais espacés de 20 ms s'il est
  occupé), `EmptyClipboard`, `CF_DIB` 24 bits de bas en haut avec lignes alignées sur 4 octets, puis le PNG sous le format
  `RegisterClipboardFormatW("PNG")` ; mémoire `GlobalAlloc(GMEM_MOVEABLE)`.
- [ ] **Step 4: tests verts** (`cargo test --workspace`, puis le test ignoré).
- [ ] **Step 5: commit** `feat(core): nommage de la bibliothèque et screenshots PNG`.

### Task 2: Lecture GPU→CPU, screenshot du recorder, capture ponctuelle, HDR (Fable)

**Files:**
- Create: `crates/clipper-core/src/readback.rs`, `crates/clipper-core/src/display.rs`
- Modify: `crates/clipper-core/src/capture.rs`, `crates/clipper-core/src/recorder.rs`, `crates/clipper-core/src/screenshot.rs`,
  `Cargo.toml` (feature `Win32_UI_HiDpi`)
- Test: `crates/clipper-core/tests/screenshot.rs`

**Interfaces:**
- Consumes: `BgraImage` (T1).
- Produces (`readback.rs`) : `pub struct StagedFrame` (`Send` : texture `D3D11_USAGE_STAGING` + contexte immédiat, même
  justification que `capture::Shared`, protection multithread active) avec
  `pub fn stage(device: &ID3D11Device, context: &ID3D11DeviceContext, frame: &CapturedFrame) -> Result<StagedFrame, CoreError>`
  (copie GPU de la région `width × height`, sans attente) et `pub fn read(self) -> Result<BgraImage, CoreError>`
  (`Map(D3D11_MAP_READ)` sur le thread appelant, recopie ligne à ligne selon `RowPitch`, `Unmap`) ;
  `fn pack_rows(src: &[u8], row_pitch: usize, width: u32, height: u32) -> Vec<u8>`.
- Produces (`capture.rs`) : `CaptureSession::start_with_cursor(target, device, fps, cursor: bool)` (`start` garde son
  comportement) ; `CapturedFrame.complete: bool` = la texture du pool avait déjà la taille du contenu (sinon l'image
  est partielle après un agrandissement) ; `enum_monitors` devient `pub(crate)`.
- Produces (`screenshot.rs`) : `pub struct FrameGrabber` avec `FrameGrabber::start(target: CaptureTarget) -> Result<Self, CoreError>`
  (son propre device, sans curseur, 60 fps max) et
  `pub fn grab(&self, timeout: Duration, accept: impl FnMut(&CapturedFrame) -> bool) -> Result<BgraImage, CoreError>`
  (sonde `latest()` toutes les 5 ms, ne retient qu'une image `complete` que `accept` valide) ;
  `pub fn capture_once(target: CaptureTarget) -> Result<BgraImage, CoreError>` (= `start` puis `grab(2 s, |_| true)`).
- Produces (`recorder.rs`) : `pub fn screenshot(&self) -> Result<BgraImage, CoreError>` : dépose une demande dans
  `Shared` ; au tick suivant, après l'encodage, le thread du recorder appelle `stage` sur `capture.latest()` et renvoie le
  `StagedFrame` ; l'appelant attend au plus 1 s puis fait `read()`. Recorder arrêté → `CoreError::Screenshot("recorder stopped")` ;
  aucune image encore → `CoreError::Screenshot("no frame captured yet")`.
- Produces (`display.rs`) : `pub fn init_dpi_awareness()` (`SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`, une
  fois, échec journalisé), `pub fn monitor_under_cursor() -> Option<usize>` (`GetCursorPos` + `MonitorFromPoint(NEAREST)`
  comparé aux handles d'`enum_monitors`), `pub fn monitor_of_window(hwnd: isize) -> Option<usize>`,
  `pub fn hdr_active(monitor: usize) -> bool` (`IDXGIOutput6::GetDesc1` de la sortie dont `Monitor` correspond ;
  HDR = `DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`), `pub const HDR_WARNING: &str = "HDR non pris en charge en V1";`.

- [ ] **Step 1: test unitaire** `pack_rows` : largeur 600, `row_pitch` 2560, 3 lignes → 600 × 4 octets par ligne, contenu
  exact de chaque ligne, octets de bourrage absents.
- [ ] **Step 2: tests `#[ignore = "needs AMD GPU + desktop"]`** (`tests/screenshot.rs`, `init_dpi_awareness()` en tête) :
  - `recorder_screenshot_reads_the_window` : fenêtre de test blanche 640×360 enregistrée ; après 1 s, `screenshot()` →
    640×360, tous les pixels à 255 ± 2 ; `dropped_frames` n'augmente pas de plus de 1 pendant l'appel ; durée affichée.
  - `screenshot_before_the_first_frame_is_a_clear_error` : demande immédiatement après `start` sur une fenêtre jamais
    repeinte → `Ok` ou `CoreError::Screenshot` contenant `no frame`, jamais de blocage au-delà de 1 s.
  - `capture_once_of_each_monitor` : pour chaque moniteur, l'image a la taille donnée par `list_monitors`.
  - `display_queries_do_not_fail` : `monitor_under_cursor()` est `Some` ; `hdr_active(i)` répond pour chaque moniteur.
- [ ] **Step 3: échec attendu, implémenter, tests verts** (`cargo test --workspace`, puis
  `cargo test -p clipper-core --test screenshot -- --ignored --test-threads=1`).
- [ ] **Step 4: commit** `feat(core): screenshot de la dernière image et capture ponctuelle`.

### Task 3: Recorder : débit qui suit la taille, résolution de sortie, gel pour le hotsampling (Fable)

**Files:**
- Create: `crates/clipper-core/src/scale.rs`
- Modify: `crates/clipper-core/src/settings.rs`, `crates/clipper-core/src/recorder.rs`, `crates/clipper-cli/src/main.rs`
  (`--bitrate-mbps` met `auto_bitrate = false`), `Cargo.toml` (features D3D11 vidéo si besoin)
- Test: `crates/clipper-core/tests/recorder.rs`

**Interfaces:**
- Produces (`settings.rs`) : `VideoSettings.auto_bitrate: bool` (vrai dans `default_for`) et
  `VideoSettings.output_height: Option<u32>` (`None` = native) ;
  `pub fn encoder_settings(settings: &VideoSettings, size: (u32, u32)) -> VideoSettings` : débit recalculé par
  `default_bitrate_bps(size, fps)` si `auto_bitrate`, inchangé sinon. Utilisée à chaque (re)création de l'encodeur.
- Produces (`scale.rs`) : `pub fn output_size(captured: (u32, u32), output_height: Option<u32>) -> (u32, u32)` : jamais
  d'agrandissement, ratio conservé, largeur `⌊w × h_out / h⌋` puis arrondies au pair inférieur ;
  `pub struct Scaler` (`ID3D11VideoProcessor`, BGRA → BGRA) avec
  `Scaler::new(device: &ID3D11Device, context: &ID3D11DeviceContext, input: (u32, u32), output: (u32, u32)) -> Result<Self, CoreError>`
  et `fn scale(&mut self, input: &ID3D11Texture2D) -> Result<ID3D11Texture2D, CoreError>` (sa propre texture de sortie).
  Taille de sortie = taille capturée paire → chemin actuel (copie de recadrage), sinon `Scaler`, recréé quand la
  taille capturée change.
- Produces (`recorder.rs`) : `pub fn freeze(&self) -> FreezeGuard<'_>` : tant que la garde vit, le thread vidéo encode
  à chaque tick une copie GPU de la dernière entrée d'encodeur faite au gel et ignore les changements de taille de la
  capture (pas de reconstruction, buffer intact) ; `Drop` dégèle. `RecorderStatus.bitrate_bps: u64` (débit de
  l'encodeur courant).

- [ ] **Step 1: tests unitaires** : `output_size((3440,1440), Some(1080)) == (2580,1080)` ; `((1366,768), Some(720)) == (1280,720)` ;
  `((1920,1080), Some(1440)) == (1920,1080)` ; `((801,601), None) == (800,600)` ; `encoder_settings` : auto à 1920×1080@60
  → `default_bitrate_bps(1920,1080,60)`, fixe à 40 Mbps → 40 Mbps quelle que soit la taille.
- [ ] **Step 2: tests `#[ignore = "needs AMD GPU + desktop"]`** :
  - `scaled_recording_has_the_output_size` : moniteur principal, `output_height: Some(720)` → ffprobe : hauteur 720,
    largeur paire, ratio à ±1 % de l'écran.
  - `auto_bitrate_follows_a_resize` : fenêtre de test 640×360 puis 1920×1080 → `status().bitrate_bps` passe de
    8 000 000 à `default_bitrate_bps(1920, 1080, 60)`.
  - `a_frozen_recorder_ignores_a_resize` : fenêtre 640×360 enregistrée 3 s ; `freeze()` ; fenêtre passée à 1280×720
    pendant 500 ms puis remise à 640×360 ; attendre une image complète à 640×360 ; dégeler ; 1 s plus tard, sauvegarde :
    un seul flux vidéo 640×360, durée ≥ 4 s (le buffer n'a pas été vidé).
- [ ] **Step 3: échec attendu, implémenter, tests verts** (`--workspace`, puis `recorder` en `--ignored --test-threads=1`).
- [ ] **Step 4: commit** `feat(core): débit qui suit la taille, mise à l'échelle et gel du recorder`.

### Task 4: Configuration et profils TOML

**Files:**
- Create: `crates/clipper-core/src/config/mod.rs`, `crates/clipper-core/src/config/profile.rs`, `crates/clipper-core/src/config/default.toml`
- Modify: `crates/clipper-core/src/settings.rs`, `crates/clipper-core/src/lib.rs`, `crates/clipper-cli/src/main.rs`
  (`audio_settings_for` utilise `AudioSettings::with_tracks`), `Cargo.toml` (`serde = { version = "1", features = ["derive"] }`, `toml = "0.9"`)

**Interfaces:**
- Produces (`settings.rs`) : `AudioSettings::with_tracks(tracks: &[Track], mic: bool, voice: bool, game_pid: Option<u32>) -> AudioSettings`
  (tri, dédoublonnage, `Mic` retiré si `!mic`, `Voice` retiré si `!voice` : la règle actuelle du CLI, déplacée).
- Produces (`config/mod.rs`) : `pub struct ConfigPaths { pub dir: PathBuf }` avec `ConfigPaths::default_dir() -> Result<Self, CoreError>`
  (`%APPDATA%\Raidtech Clipper`), `fn config_file(&self) -> PathBuf`, `fn profiles_dir(&self) -> PathBuf` ;
  `pub struct Config { pub library_dir: Option<PathBuf>, pub feedback_sound: bool, pub hotkeys: HotkeyConfig, pub screenshots: ScreenshotConfig, pub detection: DetectionConfig, pub profile: ProfileOverrides }`,
  `HotkeyConfig { clip, screenshot, toggle_buffer: String }`, `ScreenshotConfig { clipboard: bool }`,
  `DetectionConfig { exclude: Vec<String> }` ; `Config::default()` = valeurs du modèle ci-dessous ;
  `fn hotkeys(&self) -> Result<[Hotkey; 3], CoreError>` (clip, screenshot, toggle ; refuse une combinaison en double) ;
  `pub fn load_config(paths: &ConfigPaths) -> Result<Config, CoreError>` : fichier absent → `default.toml` écrit puis
  `Config::default()` ; erreur → `CoreError::Config(String)` avec chemin, ligne, colonne et message de `toml`.
- Produces (`config/profile.rs`) : `pub struct ProfileOverrides` (tout en `Option`) : `auto_buffer: bool`,
  `buffer_seconds: u32`, `resolution: Resolution`, `fps: u32`, `bitrate_mbps: Bitrate`, `codec: Codec`,
  `tracks: Vec<Track>`, `mic: bool`, `voice: bool`, `hotsampling: bool`, `hotsampling_factor: u32`,
  `upload_auto: bool` (réservé au Plan 6, lu et ignoré) ; `pub enum Resolution { Native, Height(u32) }` lu depuis
  `"native" | "720p" | "1080p" | "1440p" | "2160p"` ; `pub enum Bitrate { Auto, Mbps(u64) }` lu depuis `"auto"` ou un
  entier ; codecs `"hevc" | "h264" | "av1"` ; pistes `"mix" | "game" | "voice" | "mic" | "gvm"` ;
  `fn validate(&self) -> Result<(), String>` (1..=3600 s, 1..=240 fps, 1..=1000 Mbps, facteur 2..=4).
  `pub struct Profile` (mêmes champs, résolus) avec `Profile::builtin()` (true, 120, Native, 60, Auto, Hevc, les cinq
  pistes, true, true, false, 2, false), `pub fn resolve(default: &ProfileOverrides, game: Option<&ProfileOverrides>) -> Profile`
  (intégré ← `[profile]` ← jeu), `fn video_settings(&self, captured: (u32, u32)) -> VideoSettings`,
  `fn audio_settings(&self, game_pid: Option<u32>) -> AudioSettings`.
  `pub struct GameProfile { pub exe: String, pub name: Option<String>, pub overrides: ProfileOverrides, pub file: PathBuf }`,
  `pub fn load_game_profiles(paths: &ConfigPaths) -> (Vec<GameProfile>, Vec<String>)` (fichiers invalides ignorés avec
  un avertissement ; même `exe` dans deux fichiers → le premier par nom de fichier, avertissement),
  `pub fn find_profile<'a>(profiles: &'a [GameProfile], exe: &str) -> Option<&'a GameProfile>` (insensible à la casse),
  `pub fn add_game_profile(paths: &ConfigPaths, exe: &str, name: Option<&str>) -> Result<PathBuf, CoreError>`
  (`profiles/<nom sans .exe>.toml` avec `exe` et `name`, refusé si un profil existe déjà pour cet exe).
- Toutes les structures lues refusent les clés inconnues (`deny_unknown_fields`). `flatten` ne se combine pas avec
  `deny_unknown_fields` : le fichier de jeu est lu dans une struct qui répète `exe`, `name` et les champs du profil.
- Produces: `CoreError::Config(String)`.

Modèle exact de `config/default.toml` (inclus avec `include_str!`) :

```toml
# Raidtech Clipper : réglages généraux.
# Profils par jeu : dossier « profiles » à côté de ce fichier, un fichier par jeu
# qui ne contient que ce qui change par rapport à [profile]. Exemple :
#   exe = "StarCitizen.exe"
#   name = "Star Citizen"
#   hotsampling = true

# Dossier des clips et screenshots (défaut : %USERPROFILE%\Videos\Raidtech Clipper).
# library_dir = 'D:\Clips'

# Son court quand un clip ou un screenshot est enregistré, ou échoue.
feedback_sound = true

[hotkeys]
clip = "Alt+F10"
screenshot = "Alt+F1"
toggle_buffer = "Alt+F9"

[screenshots]
# Copier aussi chaque screenshot dans le presse-papier.
clipboard = false

[detection]
# Exécutables à ne jamais prendre pour un jeu, en plus de la liste intégrée.
exclude = []

# Profil par défaut, hérité par tous les jeux.
[profile]
auto_buffer = true       # démarrer le buffer quand le jeu est détecté
buffer_seconds = 120
resolution = "native"    # native, 720p, 1080p, 1440p, 2160p (jamais d'agrandissement)
fps = 60
bitrate_mbps = "auto"    # "auto" ou un nombre de Mbit/s
codec = "hevc"           # hevc, h264, av1
tracks = ["mix", "game", "voice", "mic", "gvm"]
mic = true
voice = true
hotsampling = false      # screenshots agrandis, fenêtré ou sans bordure seulement
hotsampling_factor = 2   # 2 à 4
# upload_auto = false    # réservé : upload Fireshare (plan 6)
```

- [ ] **Step 1: tests** (CPU, dossiers temporaires) : le modèle se lit en `Config::default()` ; dossier vide →
  `config.toml` créé, identique au modèle ; héritage : `[profile] fps = 120` + jeu `codec = "av1"` → fps 120, AV1, le
  reste intégré ; la valeur du jeu bat celle de `[profile]` ; `fsp = 60` dans un profil → ignoré, avertissement qui
  contient le nom du fichier et `fsp`, les autres profils chargés ; `fsp` dans `config.toml` → `CoreError::Config` avec
  `line` ; `bitrate_mbps = "auto"` et `= 40` ; `resolution = "999p"` → erreur qui liste les valeurs permises ;
  `fps = 0` → avertissement ; deux fichiers pour `StarCitizen.exe` → le premier gagne, avertissement ;
  `find_profile(.., "starcitizen.EXE")` trouve ; raccourci invalide ou en double → `CoreError::Config` ;
  `upload_auto = true` accepté ; `add_game_profile` crée le fichier puis refuse un second ajout ;
  `audio_settings` avec `mic = false` → pas de `Mic`, `mic == false` ; tests existants du CLI sur l'audio inchangés.
- [ ] **Step 2: échec attendu, implémenter, tests verts** (`cargo test --workspace`).
- [ ] **Step 3: commit** `feat(core): configuration et profils par jeu en TOML`.

### Task 5: Détection du jeu (Fable)

**Files:**
- Create: `crates/clipper-core/src/game/mod.rs` (types, `GameTracker`, `Detector`), `crates/clipper-core/src/game/classify.rs`,
  `crates/clipper-core/src/game/probe.rs` (Win32, PDH), `crates/clipper-core/src/game/lists.rs`
- Modify: `crates/clipper-core/src/audio/process.rs` (`ProcessEntry` et `snapshot` en `pub(crate)`), `Cargo.toml`
  (features `Win32_Graphics_Dwm`, et ce qu'exige PDH)
- Test: `crates/clipper-core/tests/game_detection.rs`

**Interfaces:**
- Consumes: `GameProfile` (T4), `monitor_of_window` (T2), `process::snapshot`.
- Produces: `pub struct WindowFacts { pub hwnd: isize, pub pid: u32, pub exe: String, pub covers_monitor: bool, pub cloaked: bool, pub minimized: bool, pub own_process: bool }` ;
  `pub enum Verdict { Game, NotGame, NeedsGpuCheck }` ; `pub fn classify(facts: &WindowFacts, lists: &GameLists) -> Verdict` :
  notre processus, fenêtre masquée (`DWMWA_CLOAKED`) ou minimisée → `NotGame` ; exclu → `NotGame` ; connu ou profil →
  `Game` (même fenêtré) ; rectangle **client** qui couvre tout le moniteur → `NeedsGpuCheck` ; sinon `NotGame`.
  `pub fn covers(client: RECT, monitor: RECT) -> bool`.
- Produces (`lists.rs`) : `pub struct GameLists` avec `GameLists::new(profiles: &[GameProfile], user_excluded: &[String]) -> Self`,
  `fn is_excluded(&self, exe: &str) -> bool`, `fn is_known(&self, exe: &str) -> bool`, `fn display_name(&self, exe: &str) -> String`
  (nom du profil, sinon nom intégré, sinon nom de fichier sans `.exe`). Priorité : exclusion de l'utilisateur > profil >
  exclusion intégrée > jeu connu intégré. Comparaisons insensibles à la casse.
  Exclusions intégrées : `explorer.exe`, `chrome.exe`, `msedge.exe`, `firefox.exe`, `opera.exe`, `brave.exe`,
  `vivaldi.exe`, `Discord.exe`, `DiscordPTB.exe`, `DiscordCanary.exe`, `vlc.exe`, `mpc-hc64.exe`, `mpc-be64.exe`,
  `mpv.exe`, `PotPlayerMini64.exe`, `obs64.exe`, `steamwebhelper.exe`, `Spotify.exe`, `Teams.exe`, `ms-teams.exe`,
  `ApplicationFrameHost.exe`, `LockApp.exe`, `SearchHost.exe`, `StartMenuExperienceHost.exe`,
  `ShellExperienceHost.exe`, `TextInputHost.exe`, `RadeonSoftware.exe`, `Code.exe`, `devenv.exe`.
  Jeux connus intégrés : `StarCitizen.exe` → `Star Citizen`, `helldivers2.exe` → `Helldivers 2` (ARC Raiders : nom
  d'exécutable à relever pendant les essais, voir T8).
- Produces (`probe.rs`) : `pub fn foreground_facts(processes: &[ProcessEntry]) -> Option<WindowFacts>`,
  `pub fn main_window_of(pid: u32) -> Option<isize>` (plus grande fenêtre visible, non masquée, de premier niveau),
  `pub struct GpuUsage` avec `GpuUsage::new() -> Result<Self, CoreError>` et `fn sample(&mut self) -> HashMap<u32, f64>`
  (somme par PID de `\GPU Engine(*engtype_3D)\Utilization Percentage` ; `PdhAddEnglishCounterW`, car Windows est en
  français ; le premier appel peut être vide), `fn pid_of_instance(name: &str) -> Option<u32>`.
- Produces (`game/mod.rs`) : `pub struct DetectedGame { pub pid: u32, pub exe: String, pub name: String, pub hwnd: isize }` ;
  `pub enum GameEvent { Started(DetectedGame), Stopped(DetectedGame), WindowChanged(DetectedGame) }` ;
  `pub struct GameTracker` avec `fn tick(&mut self, foreground: Option<(WindowFacts, bool)>, alive: &dyn Fn(u32) -> bool, window_of: &dyn Fn(u32) -> Option<isize>, lists: &GameLists) -> Vec<GameEvent>`
  (logique pure : le `bool` dit si la fenêtre est un jeu) ; `pub struct Detector` avec
  `Detector::new(lists: GameLists) -> Self`, `fn set_lists(&mut self, lists: GameLists)`, `fn poll(&mut self, now: Instant) -> Vec<GameEvent>`,
  `fn current(&self) -> Option<&DetectedGame>`.
- Règles du tracker : sans jeu, une fenêtre de jeu au premier plan → `Started`. Le jeu reste le jeu courant tant que
  son processus vit, même s'il passe en arrière-plan ou se minimise. Processus mort → `Stopped`. Fenêtre détruite,
  processus vivant → `WindowChanged` dès que `window_of(pid)` donne une nouvelle fenêtre. Un autre jeu au premier plan
  → `Stopped(ancien)` puis `Started(nouveau)`.
- Règles du `Detector` : un candidat `NeedsGpuCheck` est un jeu si son utilisation 3D cumulée est ≥ 1 % sur deux
  échantillons à une seconde d'intervalle ; un verdict « pas un jeu » est gardé 30 s par PID ; `GpuUsage` n'est
  échantillonné que s'il y a un candidat en attente.

- [ ] **Step 1: tests unitaires** : table de `classify` (navigateur plein écran → `NotGame` ; jeu connu fenêtré → `Game` ;
  inconnu plein écran → `NeedsGpuCheck` ; fenêtre maximisée dont le client ne couvre pas le moniteur (barre de titre,
  barre des tâches) → `NotGame` ; masquée → `NotGame` ; notre processus → `NotGame` ; exclusion de l'utilisateur sur un
  exe qui a un profil → `NotGame` ; profil sur `vlc.exe` (exclusion intégrée) → `Game`) ; `covers` (égal, plus grand, décalé d'un pixel) ;
  `pid_of_instance("pid_1234_luid_0x00000000_0x0000D1E2_phys_0_eng_0_engtype_3D") == Some(1234)`, nom sans `pid_` → `None` ;
  tracker : démarrage, alt-tab vers le bureau (jeu gardé), minimisé (gardé), sortie (`Stopped`), fenêtre recréée
  (`WindowChanged` avec le nouveau hwnd), second jeu (`Stopped` puis `Started`) ; `display_name` dans les trois cas.
- [ ] **Step 2: tests `#[ignore = "needs desktop + GPU"]`** : `a_borderless_window_covering_its_monitor_is_a_candidate`
  (fenêtre de test aux dimensions du moniteur principal, mise au premier plan → `covers_monitor`, `classify` donne
  `NeedsGpuCheck` avec des listes vides) ; `gpu_usage_sees_a_process_that_renders` (le test vide en boucle une cible
  de rendu 3840×2160 pendant 2 s : `sample()` donne une valeur > 0 pour notre PID au second appel).
- [ ] **Step 3: échec attendu, implémenter, tests verts** (`--workspace`, puis `game_detection` en `--ignored`).
- [ ] **Step 4: commit** `feat(core): détection du jeu au premier plan`.

### Task 6: Screenshots en hotsampling (Fable)

**Files:**
- Create: `crates/clipper-core/src/hotsample.rs`
- Modify: `crates/clipper-core/src/lib.rs`, `crates/clipper-core/tests/common/mod.rs` (fenêtre de test dont la taille est
  plafonnée par `WM_GETMINMAXINFO`)
- Test: `crates/clipper-core/tests/hotsample.rs`

**Interfaces:**
- Consumes: `FrameGrabber` (T2), `Recorder::freeze` (T3).
- Produces: `pub fn hotsample_screenshot(hwnd: isize, factor: u32, recorder: Option<&Recorder>) -> Result<BgraImage, CoreError>`,
  `pub fn target_client_size(client: (u32, u32), factor: u32) -> Result<(u32, u32), CoreError>` (facteur réduit au plus
  grand qui tient dans 16 384 px par côté, limite des textures D3D11 ; moins de 2 → erreur),
  `pub fn outer_size(window: RECT, client: (u32, u32), target_client: (u32, u32)) -> (i32, i32)` (bordures conservées),
  `CoreError::Hotsample(String)`.
- Déroulé : fenêtre minimisée → erreur ; `FrameGrabber::start(Window)` **avant** l'agrandissement ;
  `recorder.freeze()` ; position et taille sauvegardées ; `SetWindowPos(.., SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS)` ;
  attendre la 2e image complète à la taille visée (3 s max, réglé par l'essai) ; puis, dans un `Drop` qui s'exécute
  aussi en cas d'erreur : remettre la position et la taille, attendre une image complète à la taille d'origine (2 s
  max) et seulement ensuite dégeler le recorder. Erreurs exactes : refus d'accès →
  `game runs as administrator: hotsampling is not possible` ; taille non suivie →
  `the game did not follow the window size (got WxH)` ; délai → `no frame at WxH within 3 s`.

- [ ] **Step 1: essai préalable (spike), consigné dans le rapport**, sur des fenêtres de test (Star Citizen est essayé par
  l'utilisateur à la fin, voir T8) : une fenêtre `WS_POPUP` et une `WS_OVERLAPPEDWINDOW`, placées à cheval sur le bord
  droit de l'écran puis agrandies ×2 : WGC livre-t-il les parties hors écran ? Windows plafonne-t-il la taille (taille de
  suivi maximale) ? Délai entre `SetWindowPos` et la première image complète à la nouvelle taille. Le délai d'attente et
  le nombre d'images à attendre suivent ce qui est observé.
- [ ] **Step 2: tests unitaires** : `target_client_size((3440,1440), 2) == (6880,2880)` ; `((3440,1440), 4) == (13760,5760)` ;
  `((7680,2160), 4) == (15360,4320)` ; `((9000,2000), 2)` → erreur ; `outer_size` avec une bordure de 8 px et une barre
  de titre de 31 px.
- [ ] **Step 3: tests `#[ignore = "needs desktop + GPU"]`** :
  - `hotsample_doubles_a_window_and_restores_it` : fenêtre blanche 400×300 à cheval sur le bord droit, facteur 2 →
    image 800×600 toute blanche ; rectangle de fenêtre ensuite identique à l'original.
  - `hotsample_keeps_the_recorder_buffer` : même fenêtre enregistrée 3 s → après le hotsampling, le statut reste à
    400×300 et `buffered_us` n'est pas retombé.
  - `a_window_that_refuses_the_size_is_restored` : fenêtre plafonnée → erreur `did not follow`, rectangle d'origine.
  - `a_window_closed_during_hotsampling_is_a_clean_error` : fenêtre détruite depuis un autre thread juste après
    l'agrandissement → `Err`, pas de panique, recorder dégelé.
- [ ] **Step 4: implémenter, tests verts** (`--workspace`, puis `hotsample` en `--ignored --test-threads=1`).
- [ ] **Step 5: commit** `feat(core): screenshots agrandis par hotsampling`.

### Task 7: Moteur de session (`engine`)

**Files:**
- Create: `crates/clipper-core/src/engine/mod.rs` (thread du moteur, effets), `crates/clipper-core/src/engine/state.rs` (décisions, logique pure)
- Modify: `crates/clipper-core/src/lib.rs`
- Test: `crates/clipper-core/tests/engine.rs`

**Interfaces:**
- Consumes: tout ce qui précède ; `HotkeyListener` (Plan 1) ; `Recorder` (partagé en `Arc<Recorder>`, arrêté au
  dernier `drop`).
- Produces: `pub struct Engine` avec `Engine::start(config: Config, paths: ConfigPaths) -> Result<(Engine, Receiver<EngineEvent>), CoreError>`,
  `pub fn request(&self, action: EngineAction)`, `pub fn stop(self)` ; `pub enum EngineAction { SaveClip, Screenshot, ToggleBuffer }`
  (les raccourcis 1 = clip, 2 = screenshot, 3 = buffer passent par le même canal ; le Plan 4 s'en servira pour le menu
  de la zone de notification).
- Produces: `pub enum EngineEvent { GameStarted { name: String, exe: String, pid: u32 }, GameStopped { name: String }, BufferStarted { target: String, width: u32, height: u32, fps: u32, codec: Codec, bitrate_bps: u64, seconds: u32, audio_tracks: Vec<String> }, BufferStopped { reason: StopReason }, ClipSaved { info: ClipInfo, elapsed: Duration }, ScreenshotSaved { info: ScreenshotInfo, clipboard: bool, hotsampled: bool, elapsed: Duration }, Warning(String), Error(String) }`,
  `pub enum StopReason { Toggled, GameExited, Replaced, Failed(String) }`.
- `state.rs` : `pub(crate) struct SessionState` avec `fn on(&mut self, input: Input, now: Instant) -> Vec<Action>` ;
  `Input { Game(GameEvent), Toggle, RecorderStarted, RecorderStartFailed(String), RecorderFailed(String), Tick }`,
  `Action { StartRecorder(RecordTarget), StopRecorder(StopReason), KeepLastBuffer, DropLastBuffer, Emit(EngineEvent) }`,
  `RecordTarget { Game(DetectedGame), Desktop }`. Règles :
  - jeu démarré avec `auto_buffer` → `StartRecorder(Game)` ; sans `auto_buffer` → rien, `Alt+F9` le démarre ;
  - `Toggle` en enregistrement → `StopRecorder(Toggled)`, et pas de redémarrage automatique pour ce jeu jusqu'à sa
    sortie ; `Toggle` à l'arrêt → `StartRecorder(Game)` si un jeu tourne, sinon `StartRecorder(Desktop)` ;
  - jeu démarré pendant un enregistrement du bureau → `StopRecorder(Replaced)` puis `StartRecorder(Game)` si `auto_buffer` ;
  - jeu terminé → `KeepLastBuffer` (le recorder arrêté reste sauvegardable 60 s), puis `DropLastBuffer` au premier
    `Tick` après 60 s ou au prochain `StartRecorder` ;
  - `WindowChanged` ou `RecorderFailed("target closed")` avec le jeu vivant → redémarrage sur la nouvelle fenêtre ;
    autre `RecorderFailed` → redémarrage, au plus 3 fois en 60 s, puis `Emit(Error)` et plus de tentative jusqu'au
    prochain `Toggle` ou jeu ;
  - `RecorderStartFailed` (fenêtre minimisée, taille 0) → nouvel essai toutes les 2 s tant que le jeu vit, un seul
    `Warning`.
- Effets (`engine/mod.rs`) :
  - sondage du `Detector` toutes les secondes sur le thread `clipper-engine` ; les profils sont relus à chaque
    `Started` (une modification d'un profil s'applique au prochain lancement du jeu) ;
  - enregistrement d'un jeu : `CaptureTarget::Window(hwnd)` ; si la capture de la fenêtre ne démarre pas pour une autre
    raison que la minimisation, repli sur le moniteur du jeu avec un avertissement ; `profile.video_settings(taille client)`,
    `profile.audio_settings(Some(pid))` ; bureau : profil par défaut sur `monitor_under_cursor()`, sans les pistes
    `Game` et `GameVoiceMic` ; `hdr_active` du moniteur concerné → `Warning(HDR_WARNING)`, une fois par
    enregistrement ; surveillance de `status().running` à chaque tick ;
  - clip : sur un thread `clipper-save` : recorder actif, sinon dernier buffer gardé, sinon `Warning("no buffer running")` ;
    dossier `media_dir(racine, nom)` créé, préfixe = nom du jeu ou `Bureau` ;
  - screenshot (un seul à la fois ; un appui pendant un hotsampling donne `Warning("screenshot already in progress")`) :
    jeu + `profile.hotsampling` → `hotsample_screenshot(hwnd, factor, recorder)`, en cas d'échec `Warning` puis capture
    normale ; jeu + recorder actif → `recorder.screenshot()` ; jeu sans recorder → `capture_once(Window(hwnd))` ;
    pas de jeu → `capture_once(Monitor(monitor_under_cursor()))`. HDR actif → `Warning(HDR_WARNING)`. Puis
    `encode_png`, `save_png`, presse-papier si `screenshots.clipboard`, sur un thread `clipper-shot` ;
  - son court si `feedback_sound` : `MessageBeep(MB_OK)` en cas de succès, `MessageBeep(MB_ICONHAND)` en cas d'échec.

- [ ] **Step 1: tests unitaires de `SessionState`** (chaque règle ci-dessus, plus) : jeu qui quitte puis clip demandé dans
  les 60 s → la sauvegarde utilise le dernier buffer ; après 61 s → `DropLastBuffer` ; alt-tab (aucun `GameEvent`) → aucune
  action ; 4e échec en 60 s → `Error` et plus de `StartRecorder` ; `Toggle` sans jeu → `Desktop`.
- [ ] **Step 2: test `#[ignore = "needs AMD GPU + desktop"]` `engine_records_the_desktop_on_demand`** : dossiers de config et de
  bibliothèque temporaires, raccourcis improbables (`Ctrl+Alt+Shift+F20/F21/F22`), pas de jeu au premier plan ;
  `request(ToggleBuffer)` → `BufferStarted` en moins de 5 s ; 3 s plus tard `request(SaveClip)` → `ClipSaved` dans
  `<bibliothèque>\Bureau\Bureau AAAA-MM-JJ HH-MM-SS.mp4` ; `request(Screenshot)` → `ScreenshotSaved` en `.png` dans le même
  dossier ; `request(ToggleBuffer)` → `BufferStopped { reason: Toggled }` ; `stop()` rend la main en moins de 2 s.
- [ ] **Step 3: échec attendu, implémenter, tests verts** (`--workspace`, puis `engine` en `--ignored --test-threads=1`).
- [ ] **Step 4: commit** `feat(core): moteur de session (détection, profils, clips, screenshots)`.

### Task 8: CLI (daemon, screenshot, jeux) et documentation

**Files:**
- Modify: `crates/clipper-cli/src/main.rs`, `README.md`
- Create: `docs/benchmarks/2026-12-plan-3.md`

**Interfaces:**
- Consumes: `Engine`, `EngineEvent` (T7), `capture_once`, `hotsample_screenshot` (T2, T6), `GameLists`, `Detector`,
  `probe::foreground_facts` (T5), `load_config`, `load_game_profiles`, `add_game_profile` (T4), `init_dpi_awareness` (T2).
- Commandes (clap ; sans sous-commande, les options actuelles gardent leur comportement d'enregistrement, pour que les
  fiches des plans 1 et 2 restent valables : `args_conflicts_with_subcommands`) :
  - `daemon [--config-dir DIR]` : `load_config`, `Engine::start`, une ligne par événement, Ctrl+C pour quitter ; au
    démarrage, affiche les chemins de config et de bibliothèque et les trois raccourcis ;
  - `screenshot [--monitor N | --window-title TEXT] [--clipboard] [--hotsample FACTOR]` : sans cible, l'écran sous la
    souris ; `--hotsample` exige `--window-title` ;
  - `games list` (jeux intégrés, profils et exclusions) et `games add <EXE> [--name NAME]` ;
  - `detect` : chaque seconde, la fenêtre au premier plan (exe, PID, couvre le moniteur, verdict, utilisation 3D) et le
    jeu courant ; sert à relever le nom d'exécutable d'un jeu.
- Enregistrement sans sous-commande : les clips vont dans `media_dir(--out ou racine par défaut, nom)` ; `--game-exe`
  prend la racine de l'arbre de processus (`find_root_process`), comme le demande le suivi du Plan 2.
- `fn describe(event: &EngineEvent) -> String` : texte d'une ligne par événement (anglais, sauf `HDR_WARNING` tel quel).

- [ ] **Step 1: tests du parsing et de l'affichage** : `daemon --config-dir X` ; `--monitor 1` sans sous-commande donne
  toujours un enregistrement ; `screenshot --monitor 0 --window-title x` → erreur ; `screenshot --hotsample 2` sans
  `--window-title` → erreur ; `games add StarCitizen.exe --name "Star Citizen"` dans un dossier temporaire crée
  `profiles\StarCitizen.toml` ; `describe` d'un `ClipSaved` contient le chemin et les ms, d'un `Warning(HDR_WARNING)`
  contient exactement `HDR non pris en charge en V1`.
- [ ] **Step 2: implémenter, tests verts** (`cargo test --workspace`).
- [ ] **Step 3: docs** : README, section « Daemon, screenshots et profils » (commandes, emplacement et exemple de
  profil, raccourcis). Fiche `2026-12-plan-3.md` pour l'utilisateur, en jeu (ARC Raiders, Star Citizen, Helldivers 2) :
  relever avec `detect` l'exécutable de chaque jeu (ARC Raiders en particulier) et vérifier la détection, plein écran et
  sans bordure ; démarrage et arrêt automatiques du buffer ; alt-tab ; clip après avoir quitté le jeu ; `Alt+F1` en jeu
  et sur le bureau (écran sous la souris, les deux écrans), collage depuis le presse-papier ; profil qui change fps et
  codec (vérifier avec ffprobe) ; plein écran YouTube, Discord et lecteur vidéo non détectés ; HDR Windows activé →
  message ; **essai du hotsampling sur Star Citizen** (sans bordure, `hotsampling = true`) : image à 6880×2880 complète
  ou non, délai, fenêtre restaurée, buffer intact ; CPU du daemon au repos et en jeu (< 2 %) et perte de FPS avec
  PresentMon (< 3 %).
- [ ] **Step 4: commit** `feat(cli): mode daemon, screenshots et profils, fiche de test du plan 3`.

### Task 9: Validation

- [ ] **Step 1 (contrôleur)** : `cargo test --workspace`, puis `cargo test --workspace -- --ignored --test-threads=1`,
  puis `cargo build --release -p clipper-cli` ; lancer `clipper-cli daemon` sur le bureau 30 s (`Alt+F9`, `Alt+F10`,
  `Alt+F1`, fichiers présents dans `Bureau\`) ; consigner les résultats dans la fiche, et le rapport de l'essai de la T6.
- [ ] **Step 2 (utilisateur, reporté à la fin de tous les plans)** : les essais en jeu de la fiche `2026-12-plan-3.md`,
  dont l'essai du hotsampling sur Star Citizen. Jusque-là, le hotsampling reste désactivé par défaut et non validé en jeu.
