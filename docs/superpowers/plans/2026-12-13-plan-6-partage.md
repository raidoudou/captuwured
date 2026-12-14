# Plan 6 : partage — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** partager un clip ou une capture d'un geste. Trois destinations :
- **Fireshare** : lien copié, visibilité publique ou privée ;
- **Copier pour Discord** : copie sous la limite de taille, mise dans le presse-papier comme fichier ;
- **uploaders ShareX `.sxcu`**, avec catbox.moe fourni.

Une file d'attente persistée reprend toute seule. L'envoi automatique et le moment de l'envoi se règlent par profil. On
peut retirer la voix et le micro. Le jeu n'est jamais gêné et l'original n'est jamais touché.

**Architecture:**
- **Nouvelle crate `clipper-upload`**, indépendante de Tauri. Elle porte :
  - le transport HTTP (client bloquant, corps multipart en flux, débit plafonnable, classement des erreurs) ;
  - le client Fireshare et les uploaders `.sxcu` ;
  - les secrets (Gestionnaire d'identification Windows).
- **`clipper-edit`** gagne les plans des copies de partage (web et Discord), passés à l'export précis existant.
- **`clipper-library`** gagne la table `shares` (schéma v3), l'état d'envoi des médias et le suffixe « (Discord) ».
- **`clipper-core`** gagne :
  - la table `[share]` des réglages et les clés de profil ;
  - le presse-papier (fichiers et texte), extrait du code des captures.
- **L'app** :
  - transforme `ExportJobs` en file à priorités ;
  - ajoute un `ShareQueue` : copies, envois, liens, reprises, débit selon le jeu en cours, notifications ;
  - ajoute les commandes, le menu et le panneau « Partages » de la bibliothèque, la section « Partage » des réglages et
    « Partager » dans l'éditeur.

**Tech Stack:**
- Rust 2024 ; `ureq` 3 avec TLS natif de Windows (SChannel, magasin de certificats Windows) ; `xxhash-rust` (`xxh3`) ;
  `windows` 0.101 (ajout `Win32_Security_Credentials`) ; `rusqlite` ; `ffmpeg-next` 9.1 (build réduit) ; Tauri 2.
- Front : Svelte 5, TypeScript, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-13-plan-6-partage-design.md` (approuvée le 2026-12-13). Elle complète la section
« Upload (Fireshare) » de `docs/superpowers/specs/2026-12-12-raidtech-clipper-v1-design.md`. Maquette :
`docs/design/2026-12-plan-6-maquette-partage.html`, validée par l'utilisateur avant l'exécution. Pour la disposition, la
maquette fait foi ; pour les couleurs, `app/src/lib/theme.css`.

**Exécution :**
- Sous-agents, **Opus** par défaut.
- Les tâches marquées **(Fable)** sont bas niveau et délicates (HTTP en flux et débit, Win32, file à priorités, threads) :
  les confier à Fable. La relecture finale se fait aussi sur Fable.
- Branche `plan-6-partage` créée depuis `main`.
- Les essais en jeu se font à la fin de tous les plans.

**Hors périmètre :**
- webhook Discord, magasin d'extensions, YouTube, S3 ;
- double authentification Fireshare pour la mise en publique ;
- proposition au projet Fireshare d'un champ « publique/privée » à l'envoi ;
- montage de plusieurs clips.

## Global Constraints

- **L'original n'est jamais modifié**, renommé ni déplacé. Les copies de partage vont dans
  `%LOCALAPPDATA%\Raidtech Clipper\shares\<id du partage>\`. Elles sont supprimées une fois le partage fini ou abandonné,
  et au démarrage pour les partages qui n'existent plus. La copie Discord est la seule copie indexée : elle va à côté de
  l'original, sous le nom `<nom> (Discord).mp4` (` (2)`… si le nom est pris).
- **Secrets** (jeton Fireshare, mot de passe, valeurs d'en-têtes `.sxcu`) :
  - rangés uniquement dans le Gestionnaire d'identification Windows (cible `Raidtech Clipper/<clé>`, type générique) ;
  - jamais dans un TOML, un journal, un message d'erreur, une URL ou un événement envoyé au front ;
  - le front ne reçoit que « enregistré : oui ou non ».
- **Ne jamais gêner le jeu** :
  - les copies passent dans la file des exports, une à la fois, thread en `THREAD_PRIORITY_LOWEST` (Plan 5) ;
  - les envois tournent sur leur propre thread, un à la fois ;
  - pendant qu'un jeu est détecté, le débit suit le réglage `upload_when` du profil :
    - `limited` (défaut) : plafond `share.upload_limit_mbps` Mo/s, défaut **5** ;
    - `after_game` : l'envoi attend la fin du jeu ;
    - `now` : plein débit.
  - hors jeu, et pour tout partage lancé à la main, l'envoi part à plein débit.
- **Son des copies** (copie web et copie Discord) :
  - par défaut, `mix`, sinon `gvm`, sinon `game`, sinon pas de son ;
  - avec `share_strip_voice` : `game` seul. Sans piste `game`, le partage est **refusé**, avec le message exact de la T5 ;
  - un export de l'éditeur partagé depuis l'éditeur part tel quel.
- **Un seul partage réussi par média et par destination** :
  - redemander un partage déjà fait ne renvoie rien : on recopie le lien, ou pour Discord on remet la copie dans le
    presse-papier ;
  - un partage échoué ou annulé se relance.
- **Lien copié seulement quand le serveur l'a** : pour Fireshare, une fois `exists` positif.
- **Textes** :
  - UI et notifications en **français** ; détails techniques (HTTP, FFmpeg) en anglais, montrés comme détail ;
  - les notifications de l'app n'ont pas de bouton ; le lien figure dans le texte de la notification ;
  - le front n'utilise que les jetons de `theme.css`, en thèmes clair et sombre.
- **Réseau** :
  - aucun test automatique ne contacte Internet, ni catbox.moe ni Fireshare réel ;
  - les tests HTTP passent par un faux serveur local ;
  - le Fireshare réel en Docker est un test `#[ignore]` piloté par des variables d'environnement.
- **Fireshare**, routes et champs exactement ceux de la spec (section Contraintes) : `/api/upload/token`,
  `/api/upload/token/chunked`, `/api/upload/token/exists`, `/api/login`, `PUT /api/video/details/<id>`, en-tête
  `Authorization: Bearer <jeton>`.
- **Organisation** :
  - pas de commit de `.superpowers/`, `third_party/`, `app/node_modules/`, `app/dist/` ;
  - pas de fusion dans `main` sans accord de l'utilisateur.
- **Tests** :
  - lancer `. .\scripts\dev-env.ps1` avant `cargo` ;
  - tests GPU en `#[ignore = "needs AMD GPU"]`, lancés avec `--ignored --test-threads=1` ;
  - les clips de test sont fabriqués avec le `ffmpeg` complet de scoop (comme au Plan 5).

## Review Focus

1. **Serveur injoignable ou mal configuré** : mauvaise adresse, certificat refusé, `http://`, jeton révoqué, Fireshare
   trop ancien.
   - Attendu : un message français clair ; les erreurs passagères sont réessayées, les définitives passent en échec ;
     aucun secret dans l'erreur.
   - Tests : T1 (`errors_are_classified`, `the_token_never_appears_in_an_error`), T2 (`an_old_fireshare_says_update`).
2. **Original qui disparaît pendant que le partage attend** (supprimé, renommé, déplacé, média oublié).
   - Attendu : le partage échoue proprement, la copie en cache est supprimée, rien ne plante ; une ligne supprimée en
     cascade est ignorée.
   - Tests : T9 (`a_share_whose_source_vanished_fails_cleanly`, `a_share_deleted_with_its_media_is_dropped`).
3. **Arrêt de l'app ou du PC en plein envoi**.
   - Attendu : au démarrage, le partage reprend ; pas de doublon sur le serveur (409 traité comme succès) ; un envoi par
     morceaux repart du dernier morceau confirmé.
   - Tests : T2 (`a_409_is_a_success`, `chunked_upload_resumes_after_the_last_confirmed_chunk`), T9
     (`pending_shares_resume_at_startup`).
4. **Pistes inhabituelles** : sans Mix, sans piste Jeu avec « retirer voix/micro », sans audio.
   - Attendu : la règle de son des Global Constraints ; jamais la voix quand elle est retirée.
   - Tests : T5 (`share_audio_follows_the_rule`, `strip_voice_without_a_game_track_is_refused`).
5. **Fichiers trop gros ou trop longs** : clip de 5 min pour Discord, 500 Mo vers catbox, gros fichier vers Fireshare.
   - Attendu : refus avant tout encodage ou envoi, avec la raison ; Fireshare passe par l'envoi par morceaux.
   - Tests : T5 (`a_clip_too_long_for_discord_is_refused`), T3 (`a_file_over_the_known_limit_is_refused_before_sending`),
     T2 (`large_files_go_chunked`).

## Décisions de ce plan

- **Client HTTP** : `ureq` 3, feature TLS native (SChannel). Elle accepte les certificats installés dans Windows (un
  Fireshare maison avec sa propre autorité) et n'ajoute aucune chaîne de compilation C. Les cookies de session Fireshare
  sont gardés par un `ureq::Agent` dédié à une connexion. Vérifier l'API exacte de `ureq` 3 (Context7) au moment
  d'écrire T1.
- **Multipart écrit à la main** : préambule, fichier lu en flux à travers le limiteur, fin. La longueur totale est connue
  d'avance (`Content-Length`). Rien n'est chargé en mémoire, et le plafond s'applique octet par octet.
- **Limiteur de débit** (`Throttle`) partagé et modifiable à chaud :
  - `rate_bytes_per_s: AtomicU64` (0 = illimité) et `paused: AtomicBool` ;
  - lecture par blocs de 64 Kio ; l'attente vérifie l'annulation au moins toutes les 100 ms ;
  - le `ShareQueue` règle ces valeurs chaque seconde selon le jeu en cours et le profil du partage.
- **Fireshare** :
  - envoi simple jusqu'à **64 Mio** ; au-delà, envoi par morceaux de **8 Mio**. Le dernier morceau confirmé (202
    `received`) est enregistré dans la ligne du partage ;
  - à la reprise, on renvoie à partir du suivant avec le même `checkSum` (l'identifiant du partage). Une erreur de
    réassemblage (500 « File size mismatch ») relance depuis le morceau 1 avec un nouveau `checkSum` ;
  - interrogation de `exists` à 2, 4, 8, 15, puis 30 s en boucle, pendant **10 min** au plus. Au-delà, échec passager :
    « Fireshare n'a pas encore publié la vidéo » ;
  - identifiant : `xxh3_128` des **16 × 1024 × 1024** premiers octets, en hexadécimal minuscule sur 32 caractères. T2
    vérifie dans `app/server/fireshare/util.py` (Mo ou Mio) et corrige la constante si besoin, avec la valeur de
    référence de l'empreinte vide `99aa06d3014798d86001c324468d497f` ;
  - jeu inconnu (400 qui cite le jeu) : nouvel envoi sans `game` ;
  - la mise en publique ouvre une session par partage : `POST /api/login`, puis `PUT /api/video/details/<id>`
    `{"private": false}`.
- **Copie web** :
  - hauteur au plus 1080, paire, avec le format d'image gardé et la largeur paire ; fps de la source plafonné à 60 ;
  - H.264, débit `12 Mbit/s × (pixels × fps) / (1920 × 1080 × 60)`, au moins 4 Mbit/s ;
  - audio AAC 192 kbit/s ; faststart ;
  - filtre `scale=W:H,setsar=1,format=nv12`.
- **Copie Discord** : on vise `limite × 0,95`.
  - Calcul : débit vidéo = `bits visés / durée − 128 kbit/s` (audio AAC 128 kbit/s).
  - Paliers :
    - débit vidéo ≥ 2,5 Mbit/s : hauteur ≤ 1080, fps ≤ 60 ;
    - ≥ 1,0 Mbit/s : hauteur ≤ 720, fps ≤ 30 ;
    - en dessous : refus avec le texte de la spec.
  - Limite par défaut `share.discord_limit_mib` : la limite gratuite actuelle de Discord. T7 la vérifie sur
    docs.discord.com et l'écrit dans `default.toml` avec la date. Choix de l'interface :
    - « Gratuit (N Mio) » ;
    - 50 (Nitro Basic, boost niveau 2) ;
    - 100 (boost niveau 3) ;
    - 500 (Nitro).
    T7 vérifie aussi ces valeurs.
  - Si la copie dépasse quand même la limite, un deuxième essai part à 85 % du débit, puis c'est l'échec.
- **Destinations** : des chaînes stables.
  - `fireshare` ;
  - `discord` ;
  - `sxcu:<nom>` ; catbox.moe est `sxcu:catbox.moe`, intégré au code et jamais écrit sur disque.
  - Les uploaders importés sont gardés dans `%APPDATA%\Raidtech Clipper\uploaders\<nom>.sxcu`, sans leurs secrets.
    Chaque valeur d'en-tête et chaque argument dont le nom contient `key`, `token`, `auth`, `secret`, `pass` ou `hash`
    (insensible à la casse) est remplacé par `{secret:<nom>}` et rangé sous `uploader/<nom>/<champ>`. Seul `userhash`
    est vide dans catbox, et il le reste.
- **Avertissement « fichier public »** pour les `.sxcu` :
  - accepté une fois par uploader, enregistré dans `share.public_ok = ["catbox.moe", …]` ;
  - le menu le demande au premier partage manuel ;
  - un profil ne peut choisir cet uploader pour l'envoi automatique qu'une fois l'avertissement accepté. Les réglages le
    demandent au moment du choix.
- **Profil d'un média** : le jeu en cours si c'est lui ; sinon `GameProfile.name`, ou le nom tiré de l'exe, égal au
  dossier du média (insensible à la casse) ; sinon le profil par défaut.
- **Envoi automatique** : à l'indexation d'un clip sauvegardé (`AppSink::media`), si le profil du jeu en cours a
  `upload_auto`. Pour une capture, `upload_screenshots`. Les médias ajoutés par un rescan ou un export ne partent
  jamais.
- **Fireshare refuse les images (503)** : drapeau en mémoire `images_refused`, avec une seule notification. Les captures
  ne partent plus automatiquement vers Fireshare jusqu'à un test de connexion réussi qui montre `images_enabled`, ou
  jusqu'au redémarrage de l'app.
- **File des exports** :
  - priorités `Editor` > `ManualShare` > `AutoShare` ; jamais d'interruption de l'export en cours ;
  - un seul export **de l'éditeur** à la fois : un second est toujours refusé avec `BUSY`. Les copies de partage ne
    bloquent plus l'éditeur : son export passe devant elles, en phase `waiting`.
- **Raccourci** « Partager » dans la bibliothèque : touche `P` (comme `E`), sans Ctrl, Alt ni Méta, en ignorant
  `event.repeat`.
- **Notification de succès** : `Lien copié : <url>`. Avec une mise en publique ratée :
  `Lien copié : <url> — la vidéo est restée privée (<raison>)`.

## Points reportés des suivis

| Point (suivi) | Traitement |
|---|---|
| P1 : la copie de partage est faststart | T5 : plans de copie avec `faststart: true` |
| P4 : colonnes `upload_status` / `share_url` vides | T6 : `set_upload_state`, renseignées par le `ShareQueue` (T9) |
| P5 : la copie de partage peut reprendre le `Writer` et l'export de `clipper-edit` | T5 + T8 |
| P5 : « RX 7900 XT » | déjà corrigé |
| P3 : la clé `upload_auto` est lue et ignorée | T7 : elle sert, avec les nouvelles clés de profil |

## Fichiers

- **Créer** :
  - `crates/clipper-upload/` : `Cargo.toml`, `src/lib.rs`, `src/http.rs`, `src/throttle.rs`, `src/fireshare.rs`,
    `src/sxcu.rs`, `src/secrets.rs` ;
  - `crates/clipper-upload/tests/common/server.rs` (faux serveur) et `tests/{http,fireshare,sxcu,fireshare_docker}.rs` ;
  - `crates/clipper-core/src/clipboard.rs` ;
  - `crates/clipper-edit/src/share.rs`, `crates/clipper-edit/tests/share_copy.rs` ;
  - `app/src-tauri/src/shares.rs`, `app/src-tauri/src/commands/share.rs` ;
  - `app/src/library/SharesPanel.svelte`, `app/src/library/share.ts` (+ `share.test.ts`) ;
  - `app/src/settings/Sharing.svelte`, `app/src/lib/shareForm.ts` (+ `shareForm.test.ts`) ;
  - fixtures `app/src/lib/fixtures/{share_item,share_event,share_settings}.json` ;
  - `docs/benchmarks/2026-12-plan-6.md`, `docs/superpowers/plans/2026-12-13-plan-6-suivi.md`.
- **Modifier** :
  - `Cargo.toml` (membre `clipper-upload`, deps `ureq`, `xxhash-rust`, feature `Win32_Security_Credentials`) ;
  - `crates/clipper-core/src/{screenshot.rs,lib.rs,config/mod.rs,config/profile.rs,config/edit.rs,config/default.toml}` ;
  - `crates/clipper-edit/src/{lib.rs,plan.rs}` ;
  - `crates/clipper-library/src/{db.rs,model.rs,scan.rs,lib.rs}` ;
  - `app/src-tauri/src/{exports.rs,state.rs,lib.rs,host.rs}`, `app/src-tauri/src/commands/{mod.rs,editor.rs,contract.rs}`,
    `app/src-tauri/Cargo.toml` ;
  - `app/src/library/{App.svelte,actions.ts,MediaCard.svelte}`, `app/src/settings/{App.svelte,ProfileEditor.svelte}`,
    `app/src/lib/{api.ts,mock.ts,types.ts,profileForm.ts,settingsForm.ts,contract.test.ts}`, `app/src/editor/ExportStatus.svelte` ;
  - `README.md`, spec V1 (section Upload : renvoi vers la spec du Plan 6).

---

### Task 1 (Fable): crate `clipper-upload`, transport HTTP et limiteur

**Files:** créer `crates/clipper-upload/{Cargo.toml,src/lib.rs,src/http.rs,src/throttle.rs}`,
`tests/common/server.rs`, `tests/http.rs` ; modifier `Cargo.toml` (membre, `ureq = { version = "3", default-features =
false, features = ["native-tls", "json"] }` à ajuster selon l'API réelle, `xxhash-rust = { version = "0.8", features =
["xxh3"] }`).

**Interfaces — Produces:**
- `pub struct Throttle` : `new() -> Arc<Throttle>`, `set_rate(&self, bytes_per_s: u64)` (0 = illimité),
  `set_paused(&self, bool)`, `rate(&self) -> u64`, `paused(&self) -> bool`.
- `pub struct Control<'a> { pub cancel: &'a AtomicBool, pub throttle: &'a Throttle, pub progress: &'a mut dyn FnMut(u64 /*sent*/, u64 /*total*/) }`.
- `pub enum UploadError` :
  - `Transient { message: String, retry_after: Option<Duration> }` ;
  - `Permanent { title: String, detail: String }` (titre français, détail anglais) ;
  - `Cancelled`.
  Plus `pub fn is_transient(&self) -> bool`.
- `pub struct Part { pub name: String, pub value: PartValue }`, `pub enum PartValue { Text(String), File { path: PathBuf, file_name: String, mime: &'static str }, Bytes { data: Vec<u8>, file_name: String, mime: &'static str } }`.
- `pub struct Http` (client) :
  - `new(timeout_connect: Duration) -> Http` ;
  - `multipart(&self, method: &str, url: &str, headers: &[(String, String)], parts: &[Part], ctl: &mut Control) -> Result<Response, UploadError>` ;
  - `get(&self, url, headers) -> Result<Response, UploadError>` ;
  - `json(&self, method, url, headers, body: &serde_json::Value) -> Result<Response, UploadError>` ;
  - `binary(&self, method, url, headers, path: &Path, ctl) -> Result<Response, UploadError>`.
- `pub struct Response { pub status: u16, pub headers: Vec<(String, String)>, pub body: String }` (corps lu jusqu'à 1 Mio).
- `pub fn classify(status: u16, retry_after: Option<&str>, body: &str) -> Option<UploadError>`, où `None` veut dire
  succès (2xx) ; `pub fn mime_for(path: &Path) -> &'static str` (mp4, png, jpg, webp, gif).
- Le faux serveur : `tests/common/server.rs`, `Server::start(script: Vec<Reply>) -> Server`, `server.url()`,
  `server.requests() -> Vec<Recorded { method, path, headers, body: Vec<u8> }>`, `Reply { status, headers, body, delay }`.
  Il tourne sur `std::net` et lit les corps à `Content-Length`.

- [ ] **Step 1: Tests (`tests/http.rs`)**
  - `multipart_body_is_streamed_with_the_exact_length` : fichier de 3 Mio, champs `title=Clip` et `file` ; le serveur
    reçoit exactement `Content-Length` octets, les limites (boundary) sont correctes, le fichier est identique octet par
    octet.
  - `throttle_caps_the_rate` : 2 Mio à 1 Mio/s prennent entre 1,8 et 2,6 s.
  - `throttle_rate_changes_while_sending` : on passe de 256 Kio/s à illimité après 0,5 s ; la fin arrive en moins de
    2 s pour 4 Mio.
  - `pause_holds_and_cancel_wins` : en pause, aucune progression pendant 300 ms ; l'annulation renvoie `Cancelled` en
    moins de 200 ms.
  - `errors_are_classified` :
    - 500, 502, 503 et 429 (avec `Retry-After: 7`, donc `Some(7 s)`) sont passagers ;
    - une connexion refusée et un délai dépassé sont passagers ;
    - 400, 401, 403, 404 et 413 sont définitifs.
  - `the_token_never_appears_in_an_error` : un 401 dont le corps répète l'en-tête `Authorization: Bearer fsk_SECRET` →
    le `Display` de l'erreur ne contient pas `fsk_SECRET`. Les corps sont tronqués à 300 caractères, et toute valeur
    d'en-tête envoyée est masquée par `***`.
- [ ] **Step 2: Lancer**, puis voir échouer : `cargo test -p clipper-upload --test http`.
- [ ] **Step 3: Implémenter** `http.rs` et `throttle.rs` selon les Décisions (limiteur à blocs de 64 Kio, attente par
  tranches ≤ 100 ms). Un `Read` multipart enchaîne préambule, fichier limité et fin. Délai de connexion de 10 s,
  inactivité de 60 s.
- [ ] **Step 4: Lancer**, puis voir passer : `cargo test -p clipper-upload` ; `cargo clippy -p clipper-upload -- -D warnings`.
- [ ] **Step 5: Commit** : `feat(upload): crate clipper-upload, HTTP en flux et limiteur de débit`.

### Task 2: client Fireshare

**Files:** créer `crates/clipper-upload/src/fireshare.rs`, `tests/fireshare.rs`, `tests/fireshare_docker.rs`.

**Interfaces:**
- Consumes : T1 (`Http`, `Part`, `Control`, `UploadError`, `classify`).
- Produces :
  - `pub fn video_id(path: &Path) -> io::Result<String>` (aussi pour une image : même calcul, `image_id`).
  - `pub const ID_PREFIX_BYTES: u64 = 16 * 1024 * 1024;`.
  - `pub struct Fireshare { base: String /* sans / final */, token: String }` :
    - `new(base_url: &str, token: String) -> Result<Fireshare, UploadError>`, qui refuse une URL sans `http(s)://` ;
    - `check(&self, http: &Http) -> Result<ServerInfo, UploadError>`, avec
      `pub struct ServerInfo { pub username: String, pub images_enabled: bool }` ;
    - `upload(&self, http: &Http, file: &Path, meta: &UploadMeta, resume: &mut ChunkState, ctl: &mut Control) -> Result<UploadOutcome, UploadError>`,
      avec `pub struct UploadMeta { pub title: String, pub game: Option<String>, pub last_modified_ms: i64, pub image: bool }`,
      `pub struct ChunkState { pub check_sum: String, pub confirmed: u32 }` et `pub enum UploadOutcome { Accepted, Duplicate }` ;
    - `wait_link(&self, http: &Http, id: &str, image: bool, cancel: &AtomicBool, schedule: &[Duration], max: Duration) -> Result<String /* URL complète */, UploadError>` ;
    - `make_public(&self, http_login: &Http, user: &str, password: &str, id: &str) -> Result<(), PublicError>`,
      avec `pub enum PublicError { Mfa, BadLogin, Other(UploadError) }`.
  - `pub const SIMPLE_MAX: u64 = 64 * 1024 * 1024; pub const CHUNK: u64 = 8 * 1024 * 1024;`.

- [ ] **Step 1: Tests (`tests/fireshare.rs`, faux serveur)**
  - `video_id_matches_reference` : fichier vide → `99aa06d3014798d86001c324468d497f` ; fichier de 20 Mio → égal à
    `xxh3_128` de ses 16 premiers Mio, calculé dans le test. D'abord vérifier `util.py` (voir Décisions) et noter le
    résultat dans le rapport.
  - `small_files_go_in_one_request` : `POST /api/upload/token`, en-tête `Authorization: Bearer t`, champs `file`,
    `title`, `game`, `lastModified`.
  - `large_files_go_chunked` : 20 Mio avec `CHUNK` réduit par un paramètre de test (`upload_with(…, chunk, simple_max)`)
    → morceaux numérotés 1..N, `totalChunks`, `fileSize` et `fileName` justes, même `checkSum` partout, et `title` et
    `game` sur chaque morceau.
  - `chunked_upload_resumes_after_the_last_confirmed_chunk` : `ChunkState { confirmed: 2 }` → le premier envoyé est le 3.
  - `a_size_mismatch_restarts_from_chunk_one_with_a_new_checksum`.
  - `a_409_is_a_success` → `Duplicate`.
  - `an_unknown_game_is_retried_without_it` : 400 avec un corps qui cite le jeu, puis 201 sans le champ `game`.
  - `wait_link_polls_until_exists` : `{"exists":false}` deux fois, puis `{"exists":true,"url":"/w/abc"}` →
    `http://127.0.0.1:<port>/w/abc`. Le calendrier de test est en millisecondes.
  - `wait_link_gives_up_after_max` → erreur passagère « Fireshare n'a pas encore publié la vidéo ».
  - `an_image_uses_image_id_and_a_503_is_explained` : un 503 donne un `Permanent` dont le titre est
    « Votre Fireshare n'accepte pas les images ».
  - `an_old_fireshare_says_update` : 404 sur `/api/upload/token` → titre « Mettez Fireshare à jour ».
  - `make_public_logs_in_then_puts_private_false` : le PUT porte le cookie de session reçu et le corps
    `{"private":false}`.
  - `mfa_and_bad_login_are_reported` : `{"mfa_required":true}` donne `Mfa` ; 401 donne `BadLogin`.
- [ ] **Step 2: Test Docker** `tests/fireshare_docker.rs`, `#[ignore = "needs a Fireshare server"]`. Il lit
  `FIRESHARE_URL`, `FIRESHARE_TOKEN`, `FIRESHARE_USER` et `FIRESHARE_PASSWORD`, puis :
  - envoie un MP4 fabriqué ;
  - attend le lien ;
  - vérifie que `GET <lien>` répond 200 sans cookie ;
  - le rend public.
- [ ] **Step 3: Lancer**, puis voir échouer : `cargo test -p clipper-upload --test fireshare`.
- [ ] **Step 4: Implémenter** `fireshare.rs` selon les Décisions.
- [ ] **Step 5: Lancer**, puis voir passer, plus clippy.
- [ ] **Step 6: Commit** : `feat(upload): client Fireshare (envoi, morceaux, lien, mise en publique)`.

### Task 3: uploaders ShareX `.sxcu`

**Files:** créer `crates/clipper-upload/src/sxcu.rs`, `tests/sxcu.rs`.

**Interfaces:**
- Consumes : T1.
- Produces :
  - `pub struct Uploader` :
    - `name: String`, `method: String` (`POST`/`PUT`), `url: String` ;
    - `body: SxcuBody` (`Multipart { file_field: String }` ou `Binary`) ;
    - `arguments: Vec<(String, String)>`, `headers: Vec<(String, String)>` ;
    - `link: LinkRule` (`Body` ou `Json(Vec<String>)`, chemin) ;
    - `error: Option<LinkRule>` ;
    - `max_bytes: Option<u64>`.
  - `pub fn parse_sxcu(text: &str) -> Result<Uploader, String>` : message français qui nomme ce qui n'est pas géré.
    64 Kio au plus.
  - `pub fn split_secrets(u: &Uploader) -> (Uploader /* {secret:…} */, Vec<(String /* champ */, String /* valeur */)>)`.
  - `pub fn fill_secrets(u: &Uploader, get: &dyn Fn(&str) -> Option<String>) -> Result<Uploader, String>`.
  - `pub fn to_sxcu(u: &Uploader) -> String`, pour l'enregistrer sans secrets.
  - `pub fn catbox() -> Uploader` : `https://catbox.moe/user/api.php`, `reqtype=fileupload`, `userhash` vide, champ
    `fileToUpload`, lien = corps, `max_bytes` = limite catbox vérifiée par T3 (200 Mo d'après la page connue ; à
    confirmer sur https://catbox.moe/faq.php).
  - `pub fn upload(u: &Uploader, http: &Http, file: &Path, ctl: &mut Control) -> Result<String /* lien */, UploadError>`.
  - `pub fn extract_link(rule: &LinkRule, body: &str) -> Option<String>`. Elle accepte `{json:a.b}`, `{json:files[0].url}`,
    `$json:a.b$`, `{response}` et `$response$`. Le lien doit commencer par `http`.

- [ ] **Step 1: Tests**
  - `catbox_template_parses_and_round_trips`.
  - `supported_fields_parse` : un fichier Zipline type (`Headers.Authorization`, `Body: MultipartFormData`,
    `FileFormName: file`, `URL: {json:files[0].url}`).
  - `unsupported_features_are_refused_with_the_reason` : `Body: JSON` ; `RegexList` ; `{regex:…}` ; une méthode `GET` ;
    plus de 64 Kio. Chaque message est en français et nomme l'élément refusé.
  - `secrets_are_split_and_filled` : `Authorization`, `token` et `apikey` vont dans les secrets, `reqtype` non.
  - `extract_link_variants`.
  - `a_file_over_the_known_limit_is_refused_before_sending` : aucune requête n'arrive au faux serveur.
  - `upload_multipart_and_binary` : faux serveur, lien extrait.
  - `an_error_message_is_read_from_the_response`.
- [ ] **Step 2: Lancer**, puis voir échouer. **Step 3: Implémenter.** **Step 4: Lancer**, puis voir passer, plus clippy.
- [ ] **Step 5: Commit** : `feat(upload): uploaders ShareX (.sxcu) et catbox.moe`.

### Task 4 (Fable): secrets Windows et presse-papier

**Files:** créer `crates/clipper-upload/src/secrets.rs` et `crates/clipper-core/src/clipboard.rs` ; modifier
`crates/clipper-core/src/{screenshot.rs,lib.rs}` et `Cargo.toml` (`Win32_Security_Credentials`).

**Interfaces — Produces:**
- `clipper_upload::secrets` :
  - `pub const PREFIX: &str = "Raidtech Clipper/";` ;
  - `pub fn set(key: &str, value: &str) -> Result<(), String>` ;
  - `pub fn get(key: &str) -> Result<Option<String>, String>` ;
  - `pub fn delete(key: &str) -> Result<(), String>` (absent = Ok) ;
  - `pub fn has(key: &str) -> bool`.
  Le type est `CRED_TYPE_GENERIC`, avec `CRED_PERSIST_LOCAL_MACHINE` ; la valeur est en UTF-16, 2 560 octets au plus,
  sinon l'erreur est en français. Les clés utilisées : `fireshare/token`, `fireshare/password`,
  `uploader/<nom>/<champ>`.
- `clipper_core::clipboard` :
  - `pub fn copy_text(text: &str) -> Result<(), CoreError>` (`CF_UNICODETEXT`) ;
  - `pub fn copy_files(paths: &[PathBuf]) -> Result<(), CoreError>` (`CF_HDROP` avec `DROPFILES`, `fWide = TRUE`,
    plus le format enregistré `Preferred DropEffect` = `DROPEFFECT_COPY`) ;
  - `pub fn copy_image(image: &BgraImage, png: &[u8]) -> Result<(), CoreError>`, code actuel déplacé.
  - `screenshot::copy_to_clipboard` appelle `clipboard::copy_image` ; `MessageWindow` et `OpenedClipboard` sont déplacés
    dans `clipboard.rs`.

- [ ] **Step 1: Tests**
  - `secrets_round_trip` : clé `test/<nombre aléatoire>` ; set, get, puis delete ; supprimée même en cas d'échec, grâce à
    un garde.
  - `a_missing_secret_is_none`.
  - `an_oversized_secret_is_refused`.
  - `copy_text_round_trips` (relecture `CF_UNICODETEXT`).
  - `copy_files_puts_a_drop_list` : relecture `CF_HDROP` avec `DragQueryFileW` → les deux chemins, y compris des
    accents (`Clip é.mp4`).
  - Le test d'image existant passe toujours.
  - Les tests du presse-papier sont sérialisés par un verrou de test.
- [ ] **Step 2: Lancer**, puis voir échouer. **Step 3: Implémenter.** **Step 4:**
  `cargo test -p clipper-core clipboard`, `cargo test -p clipper-upload secrets`, puis clippy.
- [ ] **Step 5: Commit** : `feat: secrets Windows et presse-papier (texte, fichiers)`.

### Task 5: copies de partage dans `clipper-edit`

**Files:** créer `crates/clipper-edit/src/share.rs` et `tests/share_copy.rs` ; modifier
`crates/clipper-edit/src/{lib.rs,plan.rs}` (suffixe) et `crates/clipper-library/src/scan.rs` (`strip_suffixes` reconnaît
`Discord`, doc et test `copy_names_keep_the_date`).

**Interfaces — Produces:**
- `pub enum ShareCopy { Web, Discord { limit_bytes: u64 } }`
- `pub enum ShareAudio { Default, StripVoice }`
- `pub fn share_plan(info: &SourceInfo, copy: ShareCopy, audio: ShareAudio, source_stem: &str) -> Result<ExportPlan, ShareRefusal>`.
  - Le plan est `Quality::Precise`, `Codec::H264`, `faststart: true`, `segments_us` = clip entier.
  - Son selon les Global Constraints, en `OutTrack` (titre `Mix`, `default: true`).
  - `file_stem` : `<stem>` pour la copie web, `export_stem(stem, …)` avec le suffixe ` (Discord)` pour la copie Discord.
- `pub struct ShareRefusal(pub String)` : message français exact.
- `pub const DISCORD: &str = " (Discord)";`, ajouté à la chaîne de `export_stem` sous la forme
  `pub fn discord_stem(source_stem: &str) -> String`.
- `pub fn fits_as_is(info: &SourceInfo, copy: ShareCopy, bytes: u64) -> bool` : le fichier est-il déjà du H.264 à une
  seule piste audio, d'au plus 1080 de haut et assez petit pour la destination ? Sert au partage d'un export de
  l'éditeur.

- [ ] **Step 1: Tests unitaires (`share.rs`)**
  - `web_plan_scales_to_1080` : 3440×1440 à 60 fps → 2580×1080 (pair), filtre `scale=2580:1080,setsar=1,format=nv12`,
    débit 12 × (2580 × 1080 × 60) / (1920 × 1080 × 60) Mbit/s, soit environ 16,1 Mbit/s. 1280×720 n'est pas agrandi.
  - `discord_ladder` (limite de 20 Mio) : 30 s → hauteur 1080 ; 90 s → 720 à 30 fps ; 180 s → refus.
  - `a_clip_too_long_for_discord_is_refused` : texte exact « Trop long pour Discord, coupez-le dans l'éditeur ou
    partagez vers Fireshare ».
  - `share_audio_follows_the_rule` : pistes [mix, game, voice, mic, gvm] → mix ; [gvm, game] → gvm ; [game] → game ;
    aucune → pas d'audio ; StripVoice avec [mix, game, voice] → game.
  - `strip_voice_without_a_game_track_is_refused` : texte exact « Impossible de retirer la voix et le micro : ce clip n'a
    pas de piste Jeu. Partagez-le depuis l'éditeur pour choisir le son. »
  - `discord_stem_replaces_other_suffixes` : `Jeu 2026-12-13 21-04-00 (édité) (2)` → `… 21-04-00 (Discord)`.
  - `fits_as_is_cases`.
- [ ] **Step 2: Test GPU** (`tests/share_copy.rs`, `#[ignore = "needs AMD GPU"]`) :
  - un clip HEVC de 40 s fabriqué, copie Discord à 8 Mio → fichier ≤ 8 Mio, H.264, faststart (`moov` avant `mdat`), une
    piste audio ;
  - copie web d'un 2560×1080 → 2560×1080 (pas agrandie), H.264.
- [ ] **Step 3: Lancer**, puis voir échouer. **Step 4: Implémenter** selon les Décisions (deuxième essai à 85 % : dans
  l'app, T9 ; ici seulement le plan, avec un paramètre `scale: f32` = 1,0 ou 0,85 sur le débit vidéo).
- [ ] **Step 5: Lancer**, puis voir passer : `cargo test -p clipper-edit`, puis `cargo test -p clipper-edit --test
  share_copy -- --ignored --test-threads=1`, puis `cargo test -p clipper-library`.
- [ ] **Step 6: Commit** : `feat(edit): copies de partage (web, Discord) et suffixe « (Discord) »`.

### Task 6: table `shares` et état d'envoi dans la bibliothèque

**Files:** modifier `crates/clipper-library/src/{db.rs,model.rs,lib.rs}`, `tests/index.rs`.

**Interfaces — Produces:**
- **Schéma v3** (`MIGRATE_V3`) :
  ```sql
  CREATE TABLE shares (
    id INTEGER PRIMARY KEY,
    media_id INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
    destination TEXT NOT NULL, settings TEXT NOT NULL, manual INTEGER NOT NULL,
    stage TEXT NOT NULL, progress REAL NOT NULL DEFAULT 0, error TEXT, attempts INTEGER NOT NULL DEFAULT 0,
    next_try_ms INTEGER, chunks_confirmed INTEGER NOT NULL DEFAULT 0, copy_path TEXT, remote_id TEXT, url TEXT,
    note TEXT, created_ms INTEGER NOT NULL, updated_ms INTEGER NOT NULL);
  CREATE INDEX shares_media ON shares(media_id, destination);
  PRAGMA user_version = 3;
  ```
- **Types** :
  - `pub enum ShareStage { Pending, Copying, Uploading, Linking, Publishing, Done, Failed, Cancelled }`, en snake_case ;
    `fn is_open(self) -> bool`, vrai pour les cinq premiers.
  - `pub struct Share { id, media_id, destination: String, settings: String /* JSON figé */, manual: bool, stage: ShareStage, progress: f32, error: Option<String>, attempts: u32, next_try_ms: Option<i64>, chunks_confirmed: u32, copy_path: Option<PathBuf>, remote_id: Option<String>, url: Option<String>, note: Option<String>, created_ms: i64, updated_ms: i64 }`.
- **Méthodes de `Library`** :
  - `add_share(&mut self, media_id, destination, settings, manual) -> Result<Share>`. Elle refuse s'il existe déjà un
    partage ouvert ou `done` pour ce couple ; erreur `ShareExists(Share)`, nouvelle variante de `LibraryError`, qui rend
    l'existant ;
  - `share(&self, id) -> Result<Share>` (`NotFound`) ;
  - `open_shares(&self) -> Result<Vec<Share>>` (par `created_ms`) ;
  - `recent_shares(&self, limit: u32) -> Result<Vec<Share>>` ;
  - `shares_of(&self, media_id) -> Result<Vec<Share>>` ;
  - `update_share(&mut self, s: &Share) -> Result<()>` (`updated_ms` mis à jour) ;
  - `reopen_share(&mut self, id) -> Result<Share>` : un partage `failed` ou `cancelled` repasse en `pending`, avec
    `attempts`, `error`, `next_try_ms` et `chunks_confirmed` remis à zéro et `copy_path` gardé ;
  - `set_upload_state(&mut self, media_id, status: UploadStatus, url: Option<&str>) -> Result<()>` : seule écriture de ces
    colonnes ; `update_row` et le rescan continuent de les ignorer.

- [ ] **Step 1: Tests** :
  - `an_index_of_schema_2_is_migrated_to_3` ;
  - `the_index_of_schema_1_is_migrated` (le test existant, mis à jour pour aller jusqu'à 3) ;
  - `one_share_per_media_and_destination` (ouvert ou fait : refusé ; échoué : `reopen_share`) ;
  - `shares_are_deleted_with_their_media` (`forget`) ;
  - `upload_state_survives_rescan_and_rename` ;
  - `open_shares_round_trip_every_field`.
- [ ] **Step 2: Lancer**, puis voir échouer. **Step 3: Implémenter.** **Step 4:** `cargo test -p clipper-library`, puis
  clippy.
- [ ] **Step 5: Commit** : `feat(library): partages (schéma v3) et état d'envoi`.

### Task 7: réglages de partage et clés de profil

**Files:** modifier `crates/clipper-core/src/config/{mod.rs,profile.rs,edit.rs,default.toml}`, `app/src/lib/types.ts`.

**Interfaces — Produces:**
- `[share]`, `pub struct ShareConfig`, `#[serde(default, deny_unknown_fields)]` :
  - `default_destination: String` = `"fireshare"` ;
  - `fireshare_url: Option<String>`, `fireshare_user: Option<String>` ;
  - `discord_limit_mib: u32`, valeur vérifiée (voir Décisions) ;
  - `upload_limit_mbps: f32` = `5.0` (Mo/s) ;
  - `public_ok: Vec<String>` = `[]`.
  `validate()` exige une URL `http(s)://`, une limite de 1 à 2 048, un plafond de 0,1 à 1 000 et une destination de la
  forme `fireshare`, `discord` ou `sxcu:<nom>`. `Config.share` et `CONFIG_KEYS` sont mis à jour.
- Profil (`ProfileOverrides`, `Profile`, `GameFile`, `apply`, `PROFILE_KEYS`) :
  - `upload_auto` sert désormais ; défaut `false` ;
  - `upload_screenshots: bool`, défaut `false` ;
  - `share_destination: Option<String>`, `None` = destination globale ;
  - `upload_when: UploadWhen` (`limited` | `after_game` | `now`, défaut `limited`) ;
  - `fireshare_public: bool`, défaut `false` ;
  - `share_strip_voice: bool`, défaut `false`.
- `default.toml` : le commentaire « réservé » remplacé par les six clés commentées, et une section `[share]` commentée.
- `pub fn find_profile_by_game<'a>(profiles: &'a [GameProfile], game: &str) -> Option<&'a GameProfile>` : `name`, sinon
  le nom de l'exe sans extension, insensible à la casse.
- Les types TypeScript correspondants dans `types.ts` : `ShareConfig`, les champs de `ProfileOverrides` et `UploadWhen`.

- [ ] **Step 1: Tests** :
  - `share_section_round_trips_and_keeps_comments` ;
  - `invalid_share_values_are_refused` (URL sans schéma, limite à 0, destination inconnue) ;
  - `profile_share_keys_inherit` (défaut → `[profile]` → jeu) ;
  - `find_profile_by_game_matches_name_or_exe` ;
  - `every_config_key_is_managed` ;
  - le test `upload_auto_is_accepted_and_kept_for_later` est renommé `upload_auto_is_read`.
- [ ] **Step 2: Lancer**, puis voir échouer. **Step 3: Implémenter.** **Step 4:** `cargo test -p clipper-core`, `cd app;
  npm run check`.
- [ ] **Step 5: Commit** : `feat(config): réglages de partage et clés de profil`.

### Task 8 (Fable): file d'exports à priorités

**Files:** modifier `app/src-tauri/src/exports.rs` et `app/src-tauri/src/commands/editor.rs`.

**Interfaces:**
- Consumes : `ExportJob` et `start` actuels (Plan 5).
- Produces :
  - `pub enum Priority { Editor, ManualShare, AutoShare }` (ordre décroissant) ;
  - `pub(crate) struct ExportJob { …existant…, priority: Priority, index: bool, on_end: Option<Box<dyn FnOnce(JobEnd) + Send>> }`,
    avec `pub(crate) enum JobEnd { Done(PathBuf), Failed(String), Cancelled }` ;
  - `pub(crate) fn enqueue(env: Arc<dyn ExportEnv>, exporter: Arc<dyn Exporter>, job: ExportJob) -> Result<JobId, String>`,
    avec `pub type JobId = u64`. `start` disparaît : l'éditeur passe par `enqueue` avec `Priority::Editor`.
  - `ExportJobs::cancel_job(&self, id: JobId)` (en attente : retiré ; en cours : annulé) ; `ExportJobs::cancel()` annule
    seulement l'export de l'éditeur, comme avant ; `ExportJobs::cancel_all()` sert à la sortie ;
    `ExportJobs::stop(timeout)` est inchangé.
- **Règles** :
  - un seul thread d'export, qui prend la tâche de plus haute priorité, en FIFO à priorité égale ;
  - un second job `Editor` pendant qu'un autre `Editor` est en attente ou en cours est refusé avec `BUSY` ;
  - un job `Editor` en attente derrière une copie envoie `ExportEvent { phase: Waiting }` ;
  - les événements `editor-export` et les toasts « Copie exportée » ne concernent que les jobs `Editor`. Les jobs de
    partage n'envoient que leur `on_end`, et ne sont indexés que si `index` est vrai (copie Discord) ;
  - `on_end` est appelé exactement une fois, aussi en cas de panic (garde `Finish`) ;
  - priorité du thread : `LOWEST` pendant l'export, `NORMAL` avant l'indexation (inchangé).

- [ ] **Step 1: Tests** (dans `exports.rs`, avec les faux existants) :
  - `editor_jumps_ahead_of_pending_share_copies` ;
  - `a_running_copy_is_never_interrupted_by_the_editor` ;
  - `a_second_editor_export_is_still_refused` ;
  - `manual_share_copies_run_before_auto_ones` ;
  - `on_end_is_called_once_even_after_a_panic` ;
  - `cancel_job_removes_a_pending_job` ;
  - `share_jobs_send_no_editor_events_and_are_indexed_only_when_asked`.
  Les tests existants des exports et de l'éditeur passent.
- [ ] **Step 2: Lancer**, puis voir échouer. **Step 3: Implémenter.** **Step 4:** `cargo test -p raidtech-clipper`, puis
  clippy.
- [ ] **Step 5: Commit** : `refactor(app): file d'exports à priorités pour les copies de partage`.

### Task 9 (Fable): `ShareQueue`, le moteur des partages

**Files:** créer `app/src-tauri/src/shares.rs` ; modifier `app/src-tauri/src/{state.rs,lib.rs}`,
`app/src-tauri/Cargo.toml` (`clipper-upload`) et `commands/settings.rs` (`app_dirs` / `is_reserved` : dossiers
`shares` et `uploaders`).

**Interfaces:**
- Consumes : T1–T8.
- Produces :
  - `pub const SHARE_CHANGED: &str = "share-changed";` : charge utile `ShareItem` (voir T10).
  - `pub struct SharePrefs { destination: String, public: bool, strip_voice: bool, upload_when: UploadWhen, exe: Option<String> }`,
    sérialisé dans `shares.settings`, figé à la demande.
  - `pub struct ShareQueue` dans `AppState.shares`, avec :
    - `new(cache: PathBuf) -> ShareQueue` ;
    - `start(&self, env: Arc<dyn ShareEnv>)`, qui lance le thread `clipper-app-shares` ;
    - `request(&self, env: &dyn ShareEnv, media_id: i64, destination: Option<&str>, manual: bool, as_is: bool) -> Result<ShareRequest, String>`,
      avec `pub enum ShareRequest { Queued(i64), AlreadyDone { url: Option<String> }, InProgress(i64) }` ;
    - `cancel(&self, share_id)`, `retry(&self, share_id)` ;
    - `stop(&self, timeout: Duration) -> bool` ;
    - `game_changed(&self)` : réveille le thread pour recalculer débit et pause.
  - `pub(crate) trait ShareEnv: ExportEnv` :
    - `fn status(&self) -> EngineStatus` ;
    - `fn config(&self) -> Result<Config, String>` ;
    - `fn profiles(&self) -> Vec<GameProfile>` ;
    - `fn secret(&self, key: &str) -> Option<String>` ;
    - `fn clipboard_text(&self, &str) -> Result<(), String>` ;
    - `fn clipboard_files(&self, &[PathBuf]) -> Result<(), String>` ;
    - `fn http(&self) -> Arc<dyn Transport>`.
    `Transport` regroupe les appels de T2 et T3 et se remplace par un faux dans les tests.
- **Déroulé d'un partage** :
  1. `pending`.
  2. `copying` : `share_plan`, puis `exports::enqueue` (`AutoShare` ou `ManualShare`), sauf une capture d'écran ou un
     export de l'éditeur `as_is` qui passe `fits_as_is`.
  3. `uploading`, avec la `Throttle` réglée chaque seconde :
     - un jeu est en cours, le partage n'est pas manuel et `upload_when` vaut `limited` : `upload_limit_mbps` ;
     - `after_game` : pause tant qu'un jeu est en cours ;
     - sinon : 0, c'est-à-dire illimité.
  4. `linking`.
  5. `publishing`, si Fireshare et `public`.
  6. `done` : presse-papier, notification, `set_upload_state(Done, url)` et suppression de la copie en cache.
- **Discord** :
  - copie indexée, sans envoi, puis `copy_files` et la notification « Prêt — collez-le dans Discord (Ctrl+V) » ;
  - une copie Discord déjà faite et toujours présente est réutilisée ;
  - si la copie dépasse la limite : un nouvel essai à 85 %, puis l'échec ;
  - pour une capture d'écran : le PNG est décodé (crate `png`) puis copié avec `clipboard::copy_image`. Au-delà de la
    limite, il est réencodé en JPEG (`clipper_library::encode_jpeg`, qualité 90) dans le cache, puis copié avec
    `copy_files`. `ShareEnv` gagne `fn clipboard_image(&self, png: &Path) -> Result<(), String>`.
- **Reprises** :
  - attente de 30 s, 2 min, 10 min, puis 30 min, et `Retry-After` s'il est plus long ;
  - après **8** essais passagers, l'échec ;
  - au démarrage, les partages ouverts reprennent à leur étape (une copie au chemin absent est refaite) ;
  - les copies en cache orphelines sont supprimées.
- **Notifications** (texte exact) :
  - `Lien copié : <url>` ;
  - `Lien copié : <url> — la vidéo est restée privée (<raison>)`, où la raison vaut « double authentification activée »,
    « identifiant ou mot de passe refusé » ou le titre de l'erreur ;
  - `Prêt — collez-le dans Discord (Ctrl+V)` ;
  - échec : `Le partage de <nom> a échoué : <titre>`.
  - Un partage automatique ne notifie que la fin, une fois.

- [ ] **Step 1: Tests** (faux `ShareEnv`, faux `Transport`, exporteur factice qui copie le fichier) :
  - `a_share_goes_through_every_stage_and_copies_the_link` ;
  - `fireshare_public_failure_still_copies_the_link_and_says_why` ;
  - `discord_copy_is_indexed_put_on_the_clipboard_and_reused` ;
  - `a_second_request_for_a_done_share_returns_the_link` ;
  - `transient_errors_back_off_then_fail_after_8_attempts` ;
  - `pending_shares_resume_at_startup` ;
  - `a_share_whose_source_vanished_fails_cleanly` (copie en cache supprimée) ;
  - `a_share_deleted_with_its_media_is_dropped` ;
  - `limited_mode_caps_the_rate_only_while_a_game_runs` ;
  - `after_game_waits_for_the_game_to_stop` ;
  - `manual_shares_ignore_the_game` ;
  - `strip_voice_refusal_fails_with_the_message` ;
  - `orphan_cache_folders_are_removed_at_startup` ;
  - `secrets_never_reach_events_or_errors`.
- [ ] **Step 2: Lancer**, puis voir échouer. **Step 3: Implémenter.** **Step 4:** brancher la sortie dans `lib.rs`
  (`RunEvent::Exit`) dans cet ordre : `exports.cancel_all()`, `shares.stop(3 s)`, `host.shutdown()`,
  `exports.stop(EXPORT_STOP_TIMEOUT)`, `editor::window_closed`. L'envoi en cours est simplement coupé : il reprendra.
- [ ] **Step 5:** `cargo test -p raidtech-clipper`, puis clippy.
- [ ] **Step 6: Commit** : `feat(app): file des partages (copie, envoi, lien, reprises, débit en jeu)`.

### Task 10: envoi automatique, commandes et contrat

**Files:** créer `app/src-tauri/src/commands/share.rs` ; modifier `app/src-tauri/src/{host.rs,lib.rs}`,
`commands/{mod.rs,contract.rs}`, `app/src/lib/{api.ts,mock.ts,types.ts,contract.test.ts}` et les fixtures.

**Interfaces — Produces** (commandes Tauri, minces, sur `blocking`) :
- `share_start(id: i64, destination: Option<String>) -> ShareStartResult`, en manuel. Le type `{ kind: 'queued' |
  'already_done' | 'in_progress', share_id: number | null, url: string | null }` ; `already_done` recopie le lien.
- `share_cancel(share_id)`, `share_retry(share_id)`.
- `shares_list(limit: u32) -> Vec<ShareItem>`, avec
  `ShareItem { id, media_id, media_name, destination, destination_label, stage, progress, error: Option<String>, note: Option<String>, url: Option<String>, attempts, next_try_ms: Option<i64>, updated_ms }`.
- `share_copy_link(id: i64) -> Result<String, String>` (lien du média).
- `share_destinations(id: Option<i64>) -> Vec<Destination { id, label, configured: bool, done: bool, needs_public_ok: bool }>`.
- `share_settings() -> ShareSettingsView { config: ShareConfig, fireshare_token_set: bool, fireshare_password_set: bool, uploaders: Vec<UploaderView { name, url, secrets: Vec<String> /* noms seulement */ }> }`.
- `share_set_secret(key: String, value: Option<String>)`. Seules les clés `fireshare/token`, `fireshare/password` et
  `uploader/<nom existant>/<champ existant>` sont permises ; `None` efface.
- `share_test_fireshare() -> FireshareTest { token: Result<ServerInfo>, login: 'ok' | 'mfa' | 'bad' | 'skipped' | 'error', message: Option<String> }`.
  Un succès avec `images_enabled` remet `images_refused` à faux.
- `share_import_sxcu(path: String) -> UploaderView` (aperçu et enregistrement : T3 `parse_sxcu`, `split_secrets`, secrets
  rangés) ; `share_remove_uploader(name)` (fichier et secrets supprimés).
- `share_accept_public(name)`, qui ajoute à `public_ok`.
- **Envoi automatique** dans `host.rs` (`AppSink::media`, uniquement pour un `ClipSaved` ou un `ScreenshotSaved`) : profil
  du jeu en cours (`status.game_exe`), puis `upload_auto` ou `upload_screenshots`. Pour un `.sxcu`, l'uploader doit être
  dans `public_ok` ; pour une capture vers Fireshare, `images_refused` doit être faux. Puis
  `shares.request(…, manual = false)`.
- `GameStopped` et `GameStarted` → `shares.game_changed()`.
- `editor_share(copy_id: i64)` : partage d'un export de l'éditeur, `as_is = true`, destination par défaut.

- [ ] **Step 1: Tests**
  - Rust :
    - `auto_upload_follows_the_profile_of_the_running_game` ;
    - `screenshots_go_only_with_upload_screenshots` ;
    - `an_sxcu_without_public_ok_is_never_auto` ;
    - `images_refused_blocks_auto_screenshots_until_a_good_test` ;
    - `only_known_secret_keys_can_be_set` ;
    - `share_settings_never_carry_a_secret_value` ;
    - fixtures `share_item`, `share_event`, `share_settings` dans `contract.rs`.
  - Vitest : `contract.test.ts` (`expectKeys` des trois types, stages) ; le mock répond à chaque commande.
- [ ] **Step 2: Lancer**, puis voir échouer. **Step 3: Implémenter.**
- [ ] **Step 4:**
  - `UPDATE_FIXTURES=1 cargo test -p raidtech-clipper contract` une fois, puis `cargo test -p raidtech-clipper` ;
  - `cd app; npm run check; npx vitest run`.
- [ ] **Step 5: Commit** : `feat(app): commandes de partage et envoi automatique`.

### Task 11: bibliothèque — menu, raccourci, panneau « Partages »

**Files:** créer `app/src/library/SharesPanel.svelte`, `app/src/library/share.ts` et `share.test.ts` ; modifier
`app/src/library/{App.svelte,actions.ts,actions.test.ts,MediaCard.svelte}`.

**Interfaces:**
- Consumes : T10.
- Produces, selon la maquette :
  - menu d'un média :
    - `Partager` (destination par défaut, raccourci `P`) ;
    - `Partager vers… ▸`, avec une coche pour les destinations déjà faites et les non configurées masquées sauf Discord
      et catbox ;
    - `Copier le lien`, s'il y a un lien ;
  - un premier `.sxcu` déclenche la confirmation « Ce fichier sera public sur <nom> » avec « Partager » et « Annuler » ;
    l'acceptation appelle `share_accept_public` ;
  - carte : badge selon l'état (`queued`/`uploading` → « Envoi… » avec la progression, `done` → « Partagé »,
    `failed` → « Échec ») ;
  - panneau « Partages » : bouton dans la barre de la bibliothèque, liste de `shares_list(50)` mise à jour par
    `share-changed`, avec Annuler, Réessayer, Copier le lien, la note de visibilité et la prochaine tentative ;
  - `share.ts` contient la logique pure : `shareShortcut(event, selection)`, `menuFor(destinations)`,
    `badgeFor(item, shares)`, `stageLabel(stage)`.
  - Libellés de `stageLabel` :

    | `stage` | Libellé |
    |---|---|
    | `pending` | En attente |
    | `copying` | Préparation |
    | `uploading` | Envoi |
    | `linking` | Lien… |
    | `publishing` | Mise en publique |
    | `done` | Partagé |
    | `failed` | Échec |
    | `cancelled` | Annulé |

- [ ] **Step 1: Tests Vitest** :
  - `shareShortcut` (`P`, pas de répétition, une seule sélection) ;
  - `menuFor` (masquage, coches) ;
  - `badgeFor` ;
  - `stageLabel` pour chaque stage.
- [ ] **Step 2: Lancer**, puis voir échouer. **Step 3: Implémenter.** **Step 4:** `npm run check`, `npx vitest run`,
  `npm run build`.
- [ ] **Step 5: Commit** : `feat(library): partager depuis la bibliothèque, panneau des partages`.

### Task 12: réglages — section « Partage » et profils

**Files:** créer `app/src/settings/Sharing.svelte`, `app/src/lib/shareForm.ts` et `shareForm.test.ts` ; modifier
`app/src/settings/{App.svelte,ProfileEditor.svelte}`, `app/src/lib/{profileForm.ts,settingsForm.ts}` et leurs tests.

**Contenu, selon la maquette :**
- **Section « Partage »** :
  - destination par défaut ;
  - **Fireshare** :
    - adresse (avertissement si elle commence par `http://`) ;
    - jeton, identifiant et mot de passe : champs « enregistré », avec « Remplacer » et « Effacer », qui ne relisent
      jamais la valeur ;
    - visibilité par défaut ;
    - bouton « Tester », qui affiche l'utilisateur, les images acceptées ou non, et la connexion (ok, double
      authentification, refusée) ;
  - **Discord** : limite, avec les choix des Décisions ;
  - **Débit en jeu** : plafond en Mo/s ;
  - **Uploaders** : liste avec catbox.moe fixe ; « Importer un .sxcu… » (dialogue de fichier, aperçu, confirmation) ;
    « Supprimer ».
- **Profils**, champs ajoutés :
  - Envoi automatique des clips ;
  - Envoi automatique des captures ;
  - Destination ;
  - Moment de l'envoi (« Débit limité » / « Après la partie » / « Tout de suite ») ;
  - Visibilité Fireshare ;
  - « Retirer voix et micro ».
  `upload_auto` n'est plus masqué. Choisir un `.sxcu` pour l'envoi automatique demande l'avertissement public.

- [ ] **Step 1: Tests Vitest** :
  - `shareForm` : aller-retour, validation (URL, limite, plafond), `isDirty`, aucun secret dans le formulaire ;
  - `profileForm` : héritage des six clés.
- [ ] **Step 2: Lancer**, puis voir échouer. **Step 3: Implémenter.** **Step 4:** `npm run check`, `npx vitest run`,
  `npm run build`.
- [ ] **Step 5: Commit** : `feat(settings): section Partage et réglages de partage des profils`.

### Task 13: éditeur — « Partager » après un export

**Files:** modifier `app/src/editor/ExportStatus.svelte` et `app/src/editor/App.svelte` ; ajouter un test dans
`exporting.test.ts`.

- Une fois l'export fini (`done` avec `copy_id`), le bandeau propose « Partager » (`editor_share(copy_id)`) à côté de
  « Afficher dans la bibliothèque ». L'état du partage suit `share-changed`.
- Test : `share_is_offered_only_after_a_done_export_with_a_copy`.
- [ ] Étapes TDD comme ci-dessus ; commit `feat(editor): partager une copie exportée`.

### Task 14: documentation, fiche d'essais et suivi

**Files:** créer `docs/benchmarks/2026-12-plan-6.md` et `docs/superpowers/plans/2026-12-13-plan-6-suivi.md` ; modifier
`README.md` (section « Partage » : Fireshare et jeton, copie Discord, `.sxcu` et catbox, réglages de profil) et la spec V1
(section Upload, renvoi vers la spec du Plan 6).

- **Fiche d'essais**, une ligne par essai de la section « Vérification » de la spec, plus :
  - Fireshare en Docker : commande, avec le test `fireshare_docker` lancé avec ses variables ;
  - certificat maison : un Fireshare en `https` signé par une autorité installée dans Windows ;
  - vérifier la limite catbox et celle de Discord le jour de l'essai ;
  - mesurer le ping en jeu avec et sans `limited`.
- **Suivi** : décisions et rulings, petits points reportés et points ouverts, comme au Plan 5.
- [ ] Vérification finale :
  - `cargo test --workspace` ;
  - `cargo clippy --workspace -- -D warnings` ;
  - `cargo fmt --check` ;
  - `cd app; npm run check; npx vitest run; npm run build` ;
  - tests GPU `--ignored --test-threads=1`.
- [ ] Commit : `docs: partage (README, fiche d'essais, suivi du Plan 6)`.
