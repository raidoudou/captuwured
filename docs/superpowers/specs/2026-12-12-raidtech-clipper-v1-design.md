# Raidtech Clipper — Design V1

> Statut : approuvé le 2026-12-12.

## Context — intention et pourquoi

L'utilisateur clippe et fait des screenshots en jeu avec deux outils : **AMD Adrenalin** (replay + screenshots)
et **Discord Clips**. Problèmes : médias éparpillés entre deux apps, partage pénible, outils lourds / bugs / clips
ratés, qualité et réglages insuffisants. Surtout, il veut **faire mieux que l'existant** : un projet **open source**
utilisable par d'autres joueurs, avec des fonctionnalités que les autres n'ont pas.

La V1 doit remplacer complètement les deux outils au quotidien sur la machine de l'utilisateur (GPU AMD),
sur une base technique prête à accueillir les fonctionnalités différenciantes des versions suivantes.

## Objectifs V1

1. **Replay buffer** permanent : une touche sauvegarde les N dernières secondes (défaut 2 min), en < 1 s, sans jamais rater.
2. **Screenshots** par touche, sans perte (PNG), aussi sur le bureau.
3. **Audio multipiste** : pistes séparées (mix, jeu, voix/Discord, micro).
4. **Détection du jeu + profils par jeu** : démarrage auto du buffer, réglages propres à chaque jeu.
5. **Bibliothèque** simple : clips + screenshots classés par jeu, miniatures, filtres, recherche par nom.
6. **Éditeur basique** : couper début/fin, retirer des segments, rogner (crop), volume/mute par piste, export ; et,
   avancé de la V2 par le Plan 5, une copie **verticale** 9:16 (rognage ou fond flou). Design détaillé :
   `docs/superpowers/specs/2026-12-13-plan-5-editeur-design.md`.
7. **Upload Fireshare** en un geste : clip → upload → lien copié dans le presse-papier → notification.
8. **Qualité ≥ Adrenalin** à débit égal, réglages exposés (résolution, fps, débit, codec).

## Non-objectifs V1 (prévus plus tard)

- V2 : clips automatiques (API officielles LoL/CS2/Dota + pics audio), repères en jeu, exports prêts à partager
  (Discord < 10 Mo, GIF ; le vertical est dans la V1 depuis le Plan 5), bibliothèque intelligente (tags, nettoyage auto), **NVIDIA NVENC et Intel QSV**,
  **HDR** (l'utilisateur ne joue pas en HDR ; V2 : clips HDR 10 bits + copie SDR au partage, screenshots JXR + PNG tone-mappé).
  En V1, un écran HDR actif est détecté et signalé (« HDR non pris en charge en V1 »).
- V3 : session longue avec timeline, webhook Discord et autres serveurs (S3, etc.), pilotage externe (Stream Deck / CLI).
- Jamais : enregistrement de flux en direct (streaming), Linux/macOS, hébergement cloud fourni par le projet,
  éditeur vidéo complet type montage multi-clips.

## Anti-objectifs (échec même si « ça marche »)

- Impact visible sur les FPS en jeu (cible : < 3 % de perte moyenne vs sans capture).
- Un clip raté ou corrompu quand l'utilisateur appuie sur la touche.
- **Toute injection dans le processus du jeu** (hook DirectX type OBS « game capture ») : risque de ban Vanguard/EAC/BattlEye.
- Compte obligatoire, télémétrie, pubs.

## Contraintes

- Windows 11 x64 (cible principale) et Windows 10 22H2 x64 (supporté).
- GPU AMD (AMF) en V1, mais l'encodeur est derrière une abstraction pour ajouter NVENC/QSV en V2.
- Moteur ≈ 20–40 Mo de RAM hors buffer, CPU < 2 % en jeu. L'UI ne consomme rien quand sa fenêtre est fermée.
- Open source dès le départ.

## Approches envisagées

| Approche | Pour | Contre |
|---|---|---|
| **A. Moteur Rust + UI Tauri** (choisie) | Perf native et sûreté mémoire côté capture ; UI web rapide à faire belle (bibliothèque, éditeur) ; WebView2 libéré quand la fenêtre est fermée | ~100 Mo RAM quand l'UI est ouverte |
| B. C++ + Qt | Tout natif, UI la plus légère, proche d'OBS | Développement lent, UI plus dure, risque de crash |
| C. C# / .NET | UI confortable | Runtime plus lourd, GC, interop capture laborieuse |

**Choix de l'utilisateur : A**, parce qu'il donne la performance native pendant le jeu et un développement rapide pour
la partie riche en fonctionnalités.

## Ce qui est décidé (utilisateur)

- Périmètre V1 ci-dessus, découpage V1/V2/V3 ci-dessus.
- Stack : Rust + Tauri.
- Cible : Fireshare comme premier serveur d'upload, architecture ouverte à d'autres.
- Projet open source destiné aussi à d'autres joueurs : **doit marcher sur n'importe quel jeu**.
- Pas de HDR en V1.
- Partage : l'original reste en **HEVC** sur le PC ; une **copie H.264** (réencodée par AMF, quelques secondes) est créée
  pour l'upload, afin d'être lisible partout (Firefox, Discord, vieux appareils).

### Machine de référence (tests)
- **RX 7900 XT** (RDNA3 : HEVC avec B-frames et AV1 disponibles), Windows 11.
- Écran principal **3440×1440 à 180 Hz** + écran secondaire Corsair **Xeneon Edge** (on capture l'écran/la fenêtre du jeu,
  jamais l'écran secondaire par défaut).
- Jeux de test : **ARC Raiders**, **Star Citizen** (Easy Anti-Cheat), **Helldivers 2** (GameGuard). Aucune injection, donc
  aucun risque anti-cheat ; ces jeux valident aussi le sans-bordure / plein écran et l'audio par processus
  (Star Citizen passe par un launcher : vérifier que le bon processus audio est suivi).
- Version Fireshare de l'utilisateur : inconnue → l'app vérifie la présence des endpoints d'upload par jeton et
  affiche un message clair (« mettez Fireshare à jour ») sinon.

## Architecture (mes propositions, corrigeables)

### Processus
- **Un seul exécutable Tauri** qui vit dans la zone de notification. Le cœur (`clipper-core`, crate Rust indépendante
  de Tauri et testable seule) tourne dans le processus principal. Les fenêtres (bibliothèque, éditeur, réglages) sont
  **détruites** à la fermeture pour libérer WebView2. *(Mon choix ; alternative : moteur et UI en deux processus via named pipe
  si l'isolation se révèle nécessaire.)*
- Workspace Cargo : `crates/clipper-core` (capture, encodage, buffer, audio, screenshots, détection jeu),
  `crates/clipper-library` (SQLite, miniatures), `crates/clipper-upload` (trait `UploadProvider` + Fireshare),
  `crates/clipper-edit` (opérations d'édition via FFmpeg), `app/` (Tauri + front).
- Front : TypeScript + framework léger (*mon choix : Svelte*), communication via commandes/événements Tauri.

### Pipeline vidéo
1. **Capture** : Windows.Graphics.Capture (crate `windows-capture` ou `windows-rs` directement) sur la fenêtre du jeu
   (défaut) ou l'écran, bordure jaune désactivée (`IsBorderRequired = false`). Repli DXGI Desktop Duplication pour l'écran
   entier si WGC échoue. Pas d'injection.
2. **Conversion couleur sur GPU** : BGRA8 → NV12 (BT.709) via shader D3D11 ou le convertisseur AMF ;
   les images ne quittent jamais la VRAM.
3. **Encodage** : FFmpeg (libavcodec, build LGPL livré en DLL) avec `hevc_amf` / `h264_amf` / `av1_amf` en mode
   frames matérielles D3D11 (zero-copy). Abstraction `Encoder` pour NVENC/QSV en V2.
   Défauts (*mon choix*) : résolution native, 60 fps (choix 30/60/120/144/180 selon l'écran), **HEVC 8 bits**,
   VBR haute qualité ~50 Mbps en 3440×1440@60 (le débit par défaut s'adapte à la résolution et aux fps) ;
   keyframe toutes les 1 s pour des sauvegardes et coupes précises. AV1 proposé en option sur RDNA3+.
4. **Replay buffer** : anneau de **paquets déjà encodés** (vidéo + audio) borné en durée. Stockage **en RAM par défaut**
   avec estimation affichée dans les réglages (ex. 2 min à 50 Mbps ≈ 750 Mo) ; option « buffer sur disque » (fichier
   circulaire) pour les longues durées. *Mon choix* : le buffer ne tourne **que pendant un jeu** (détecté ou ajouté
   à la main), pas sur le bureau.
5. **Sauvegarde** : à la touche, copie de la fenêtre de paquets depuis la keyframe la plus proche avant `now − N`, mux MP4
   dans un thread séparé ; l'encodage continue sans interruption. Le clip local est écrit **sans faststart** (moov en fin
   de fichier) pour tenir la sauvegarde < 1 s ; la copie H.264 de partage (Plan 6) est, elle, faststart. Cible < 1 s, écriture atomique (fichier
   temporaire puis renommage) pour ne jamais laisser de clip corrompu.

### Audio
- WASAPI : **process loopback** (Windows 10 2004+) pour le jeu détecté et pour Discord ; loopback système pour le reste ;
  capture micro. Encodage AAC 48 kHz (FFmpeg).
- Pistes MP4 : **1 = mix** (pour que tout lecteur joue correctement), 2 = jeu, 3 = voix/Discord, 4 = micro, 5 = autres sons système.
  Chaque piste activable par profil. Synchronisation A/V via horloge QPC commune.

### Screenshots
- Touche dédiée : en jeu, lecture de la dernière frame capturée (une seule copie GPU→CPU), encodage hors du thread de
  capture. Hors jeu (*mon choix*) : capture ponctuelle de l'écran sous la souris, à la demande.
- **PNG** sans perte (HDR : V2).
- Option : copie dans le presse-papier.

### Détection du jeu et profils
- Jeu = processus au premier plan avec une fenêtre plein écran/sans bordure qui utilise D3D11/12 ou Vulkan, filtré par
  une liste d'exclusion (navigateurs, explorateur…) + liste de jeux connus + ajout manuel par l'utilisateur.
- Profil par jeu (fichier TOML) : buffer auto oui/non, durée, résolution/fps/débit/codec, pistes audio, upload auto oui/non.
  Profil « par défaut » hérité.

### Raccourcis et retours
- Raccourcis globaux configurables (`RegisterHotKey`, avec repli sur un hook clavier bas niveau si un jeu les avale).
  Défauts (*mon choix*) : clip `Alt+F10`, screenshot `Alt+F1`, (dés)activer buffer `Alt+F9`.
- Retour : son court + notification Windows (toast). Pas d'overlay dans le jeu en V1 (il exigerait une injection).

### Bibliothèque
- Fichiers : `%USERPROFILE%\Videos\Raidtech Clipper\<Jeu>\` (dossier modifiable). Nom : `<Jeu> AAAA-MM-JJ HH-MM-SS.mp4|png`.
- Index SQLite (`rusqlite`) : chemin, jeu, type, date, durée, taille, résolution, HDR, statut d'upload, lien.
  Rescan au démarrage pour suivre les fichiers déplacés ou supprimés à la main.
- UI : grille de miniatures, filtres jeu/type/date, recherche par nom, renommer, supprimer (corbeille Windows), ouvrir le dossier.

### Éditeur
- Lecture dans la WebView (balise vidéo HTML5). **Risque** : HEVC et choix de piste audio dans WebView2. Si la lecture HEVC
  n'est pas fiable, le moteur génère un **proxy H.264 léger** pour l'aperçu (décision laissée au builder après un test).
- Opérations : couper début/fin, retirer des segments, crop, volume/mute par piste.
- Export : « rapide sans perte » (coupe aux keyframes, copie de flux) ou « précis » (réencodage AMF). Original conservé,
  l'export crée un nouveau fichier.
- Format **vertical** (Plan 5) : H.264 1080×1920, une seule piste (le mix), MP4 faststart ; cadre 9:16 fixe (rognage) ou
  image entière sur fond flou.
- Le détail (fenêtre, son en Son d'origine ou Pistes séparées, mémoire des réglages par clip, nommage des copies,
  préréglages, cohabitation de l'export avec le replay buffer) est dans le design de l'éditeur :
  `docs/superpowers/specs/2026-12-13-plan-5-editeur-design.md`. Choix d'implémentation et écarts au design (vidéo de
  l'aperçu = l'original, audio de l'export toujours réencodé…) : `docs/superpowers/plans/2026-12-13-plan-5-editeur.md`,
  « Décisions de ce plan ».

### Upload (Fireshare)
- Trait `UploadProvider { upload(file, meta) -> Result<ShareLink> }`, implémentations futures (webhook Discord, S3…).
- Fireshare : URL du serveur + **upload token** (créé dans Fireshare : Settings → Security → Upload Tokens), stocké dans le
  **Gestionnaire d'identification Windows**. `POST /api/upload/token` (multipart, champ `file`, + `title`, `game`) ou
  `/api/upload/token/chunked` au-delà d'un seuil ; header `Authorization: Bearer <token>`.
  La réponse ne donne pas le lien : calculer l'id = **xxh3_128 des 16 premiers Mo**, puis interroger
  `GET /api/upload/token/exists?video_id=<hex>` jusqu'à obtenir `url` (`/w/<id>`) ; 409 = déjà présent → récupérer l'existant.
  Screenshots acceptés si `IMAGE_DIRECTORY` est configuré côté serveur (sinon message clair).
- **Avant envoi** : copie H.264 (AMF, débit adapté au partage) avec une seule piste audio, la piste mix, muxée en MP4
  **faststart** (moov en tête, lecture web immédiate), pour être lue partout ; l'original HEVC reste intact.
- File d'attente persistée avec reprises, upload auto optionnel par profil.
- Pistes envoyées (*mon choix*) : par défaut le mix complet, tel que l'utilisateur l'entend ; option par profil
  « retirer voix/micro » → le mix de la copie est recalculé sans ces pistes.
- Lien copié dans le presse-papier + notification ; lien enregistré dans la bibliothèque.
- Le partage (Plan 6) est détaillé dans `docs/superpowers/specs/2026-12-13-plan-6-partage-design.md`, qui complète cette
  section et la remplace là où elles divergent : trois destinations (Fireshare, Copier pour Discord, uploaders ShareX
  `.sxcu` avec catbox.moe), visibilité Fireshare publique ou privée, moment de l'envoi pendant le jeu. Écart notable :
  « retirer voix/micro » envoie la piste **Jeu** seule (le Mix ne se recalcule pas proprement), et refuse le partage
  d'un clip sans piste Jeu. Choix d'implémentation : `docs/superpowers/plans/2026-12-13-plan-6-partage.md`,
  « Décisions de ce plan » ; suivi : `docs/superpowers/plans/2026-12-13-plan-6-suivi.md`.

### Configuration et distribution
- Réglages en TOML dans `%APPDATA%\Raidtech Clipper\`. Démarrage avec Windows (option).
- Installeur Tauri (NSIS). Mise à jour automatique : plus tard.
- Licence (*mon choix*) : **GPL-3.0**, comme OBS, compatible avec FFmpeg LGPL en liaison dynamique.

## Critères de réussite V1 (mesurés sur la machine de l'utilisateur)

- Perte de FPS < 3 % vs sans capture, CPU moteur < 2 %, RAM moteur hors buffer < 50 Mo.
- Sauvegarde d'un clip de 2 min < 1 s ; 0 clip corrompu sur 100 sauvegardes consécutives.
- À débit égal, qualité visuelle au moins égale à Adrenalin (comparaison côte à côte + VMAF sur une même scène).
- Fonctionne sur ARC Raiders, Star Citizen et Helldivers 2 sans alerte anti-cheat, en plein écran et sans bordure.
- Clip → lien Fireshare dans le presse-papier sans autre action que la touche (upload auto activé).

## Laissé au builder

- Choix fin des crates (ex. `ffmpeg-next` vs bindings maison, `windows-capture` vs `windows-rs` direct).
- Algorithme exact de tone-mapping, seuil de l'upload par morceaux, stratégie de proxy d'aperçu.
- Organisation du front et design visuel de l'UI (à valider avec l'utilisateur via maquettes).

## Vérification

- Tests unitaires `clipper-core` : anneau de paquets (fenêtre/keyframes), mux MP4 (fichier lisible par ffprobe, pistes attendues),
  calcul d'id Fireshare (xxh3 vs valeur connue), parsing de profils.
- Tests d'intégration : capture d'une fenêtre de test D3D11 → clip → `ffprobe` (durée, codec, pistes, sync A/V).
- Upload : Fireshare local en Docker (`docker run` de l'image officielle) → upload → lien → `exists` OK.
- Tests manuels sur la machine de l'utilisateur (RX 7900 XT, 3440×1440) : ARC Raiders, Star Citizen, Helldivers 2 ;
  mesure FPS avec PresentMon (enregistrement Adrenalin désactivé), 100 sauvegardes, clip → lien Fireshare lisible dans Firefox.

## Après approbation

Copier ce document dans `docs/superpowers/specs/`, `git init` + commit, puis rédiger le plan d'implémentation
(skill superpowers:writing-plans).
