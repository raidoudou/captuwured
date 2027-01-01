# Captuwured : le guide complet

[English](guide.md) · Français · [Retour au README](../README.fr.md)

Enregistreur de clips de jeu pour Windows, façon « replay buffer » : il capture l'écran ou la fenêtre du jeu via Windows.Graphics.Capture (aucune injection dans le jeu), encode en continu avec l'encodeur matériel de la carte graphique (HEVC par défaut), garde les dernières secondes en mémoire et écrit un clip MP4 dès qu'on appuie sur le raccourci (`Alt+F10` par défaut).

Licence : GPL-3.0-or-later (voir `LICENSE`). FFmpeg est utilisé en build LGPL partagé (DLL) ; voir « Licences ».

## Installer

Lancer `Captuwured_0.1.6_x64-setup.exe` (voir « Compiler l'installeur » pour le produire). L'installation se fait
pour l'utilisateur courant, sans droits d'administrateur, dans `%LOCALAPPDATA%\Captuwured\`, avec un raccourci
dans le menu Démarrer. Si WebView2 manque (Windows 11 l'a toujours), l'installeur télécharge son programme
d'installation depuis Microsoft. Configuration : Windows 10 22H2 x64 ou Windows 11 x64, GPU AMD, NVIDIA ou Intel.

### Cartes graphiques

| Carte | Encodeur | État |
|---|---|---|
| AMD | AMF | la carte sur laquelle l'app est faite |
| NVIDIA | NVENC (pilote 531.61 ou plus récent), sinon Media Foundation | expérimental |
| Intel, autres | Media Foundation, l'encodeur de Windows | expérimental |

Expérimental : l'app n'a pas été essayée sur une vraie carte NVIDIA ou Intel. Le chemin par Media Foundation est testé
sur une carte AMD, qui l'a aussi ; NVENC n'a jamais encodé une image ici. L'encodeur est choisi tout seul, et celui qui
échoue laisse la place au suivant ; le journal dit lequel sert (`encoder hevc_nvenc…`). Pour n'en essayer qu'un, donner
à la variable d'environnement `CAPTUWURED_ENCODER` la valeur `amf`, `nvenc`, `mf` ou `mf-memory` (Media Foundation
avec les images relues depuis la carte, plus lent) avant de lancer l'app.

Pour signaler une carte qui pose problème : Réglages > Général > Diagnostic > Copier met dans le presse-papiers la
version de l'app, votre Windows, vos cartes graphiques, les encodeurs essayés dans l'ordre et les dernières lignes du
journal qui parlent d'un encodeur (votre dossier utilisateur est remplacé par `%USERPROFILE%`). Collez-le dans votre
ticket sur GitHub. L'app n'envoie rien.

L'app vit dans la zone de notification. L'option « Démarrer avec Windows » (réglages, Général) la lance à l'ouverture de
session, sans fenêtre.

Tout se passe dans **une seule fenêtre** : la colonne de gauche mène à la Bibliothèque et à ses vues (Tout, Clips,
Screenshots, Jeux), à l'Éditeur et aux Réglages (dont les sections s'affichent sous l'entrée quand on y est). La
bibliothèque garde sa liste, sa sélection et son défilement quand on change de page ; « Éditer » ouvre la page Éditeur,
« Fermer » ramène à la bibliothèque. Quitter les Réglages avec des modifications non enregistrées demande confirmation.
Un clic sur l'icône de la zone de notification remet la fenêtre telle qu'on l'a laissée ; la fermer la détruit (WebView2
est libéré), l'app continue dans la zone de notification.

Les clips et screenshots sont rangés par jeu (un dossier par jeu). « Attribuer à un jeu… » (menu d'un média, barre de
sélection) déplace les médias choisis dans le dossier d'un autre jeu, existant ou nouveau : les noms par défaut
(« Desktop 2026-12-14 10-00-00 ») prennent le nom du jeu, un nom changé par l'utilisateur est gardé ; un fichier ouvert
ailleurs reste où il est et est signalé. La page **Jeux** montre une tuile par jeu, y compris
les jeux qui n'ont qu'un profil : l'image choisie par l'utilisateur (« Changer l'image… », PNG, JPEG ou WebP de 10 Mo au
plus), sinon la miniature du dernier clip, avec l'icône du .exe du jeu. « Ajouter un jeu… » crée le profil d'un .exe
choisi. Un clic sur une tuile ouvre la **page du jeu** : son icône (ou ses initiales quand Windows refuse de la donner,
jeu protégé par un anti-triche par exemple), son nom, ses chiffres, et deux onglets, **Médias** (ses clips et
screenshots, avec les filtres de la bibliothèque) et **Profil** (ses réglages, enregistrés dans son fichier de profil).
Quitter l'onglet Profil avec des modifications non enregistrées demande confirmation. « Afficher dans la bibliothèque »
(menu d'une tuile) ouvre la bibliothèque filtrée sur le jeu.

Désinstaller : Paramètres Windows → Applications → Captuwured. Les réglages, les profils et l'index de la
bibliothèque restent, sauf si la case de suppression des données est cochée : seuls les fichiers de l'app sont alors
supprimés (réglages, profils, index, miniatures, journaux), jamais les clips et screenshots. Les réglages refusent pour
la bibliothèque un dossier situé dans `%APPDATA%\Captuwured` ou `%LOCALAPPDATA%\Captuwured`.

### Langue

L'app est en anglais par défaut et en français en option : fenêtres, notifications, menu de la zone de notification,
dialogues et messages d'erreur. Au premier lancement, elle suit Windows (français si la langue d'affichage de Windows est
le français, anglais sinon) ; Réglages › Général › Langue la change (« Système », English, Français, puis les packs de
langue), aussitôt, sans redémarrage.

Réglages › Général › Mode anti-UwU : l'app s'appelle CaptuuuRed partout où elle affiche son nom (fenêtres,
notifications, zone de notification, récaps partagés). Le programme, ses dossiers et ses raccourcis gardent leur nom.

Un **pack de langue** est un fichier `<code>.json` dans `%APPDATA%\Captuwured\languages\`, lu au démarrage. Son nom est
une étiquette BCP 47 (`de.json`, `pt-BR.json`) ; il ajoute une langue, ou remplace des clés du français (`fr.json`).
L'anglais est la source et ne se remplace pas (`en.json` est refusé ; un anglais régional est `en-GB.json`). Le format
est celui des catalogues intégrés, `app/locales/en.json` et `app/locales/fr.json` : un objet JSON plat de clés à points
(`"tray.settings": "Réglages…"`), plus `_language` (le nom de la langue dans cette langue, affiché dans la liste) et
`_code`. Les paramètres s'écrivent `{nom}` ; un texte qui dépend d'un nombre a une clé `.one` et une clé `.other`.
Une clé absente d'un pack, ou dont les paramètres ne sont pas ceux de l'anglais, affiche son texte anglais ; un pack
cassé (JSON invalide, plus de 4 Mio) est laissé de côté. Dans les deux cas le journal dit pourquoi, et l'app démarre
quand même. Limite connue : les textes écrits côté Rust
(notifications, menu de la zone de notification) suivent les règles anglaises de pluriel et de nombres pour les packs
autres que le français.

### Emplacement des fichiers

| Quoi | Où |
|---|---|
| Programme, DLL FFmpeg, licences | `%LOCALAPPDATA%\Captuwured\` (`licenses\`) |
| Réglages | `%APPDATA%\Captuwured\config.toml` |
| Profils par jeu | `%APPDATA%\Captuwured\profiles\<exe>.toml` |
| Index de la bibliothèque (SQLite), réglages de l'éditeur par clip et par screenshot | `%APPDATA%\Captuwured\library.db` |
| Copie de l'index faite avant qu'une mise à jour change son format (`N` : l'ancien format), pour revenir à une version plus ancienne | `%APPDATA%\Captuwured\library.db.schema-<N>.bak` |
| Préréglages d'export de l'utilisateur | `%APPDATA%\Captuwured\presets\*.toml` |
| Looks de l'utilisateur (éditeur) | `%APPDATA%\Captuwured\looks\*.toml` |
| Images de logo des incrustations (éditeur) | `%APPDATA%\Captuwured\overlays\` |
| Packs de langue | `%APPDATA%\Captuwured\languages\<code>.json` |
| Images des jeux (page Jeux) | `%APPDATA%\Captuwured\covers\` |
| Icônes des .exe des jeux (cache, reconstructible) | `%LOCALAPPDATA%\Captuwured\exe-icons\` |
| Miniatures (cache, reconstructible) | `%LOCALAPPDATA%\Captuwured\thumbs\` |
| Fichiers temporaires de l'éditeur | `%LOCALAPPDATA%\Captuwured\editor\` (vidés quand on quitte l'éditeur) |
| Uploaders ShareX importés (sans leurs secrets) | `%APPDATA%\Captuwured\uploaders\<nom>.sxcu` |
| Copies de partage (le temps de l'envoi) | `%LOCALAPPDATA%\Captuwured\shares\<id du partage>\` |
| Jeton, mot de passe et clés des uploaders, accès YouTube | Gestionnaire d'identification Windows, `Captuwured/<clé>` |
| Journal de l'app (7 jours) | `%LOCALAPPDATA%\Captuwured\logs\` |
| Clips et screenshots | `%USERPROFILE%\Videos\Captuwured\<Jeu>\` (modifiable dans les réglages) |

## Compiler

Prérequis : Windows 10/11 x64, Rust stable (≥ 1.100), [scoop](https://scoop.sh), un GPU AMD pour les tests des encodeurs.

Versions utilisées : FFmpeg **9.1** (build réduit du projet, `win64-lgpl-shared`, voir « FFmpeg épinglé ») avec la crate `ffmpeg-next` **9.1.0** (`ffmpeg-sys-next` 9.1.1), qui prend en charge FFmpeg 9.1.

Les tests ont aussi besoin des outils `ffmpeg` et `ffprobe` complets dans le `PATH` (les DLL du projet n'en
contiennent pas) : `scoop install ffmpeg`.

1. Installer LLVM (libclang, nécessaire à bindgen pour `ffmpeg-sys-next`) :

   ```powershell
   scoop install llvm
   ```

2. Installer FFmpeg dans `third_party/ffmpeg/` (une seule fois ; `-Force` pour réinstaller). Tant que l'archive
   n'est pas publiée, la compiler d'abord (Docker Desktop requis, quelques minutes) :

   ```powershell
   .\scripts\build-ffmpeg.ps1
   .\scripts\setup-ffmpeg.ps1 -Archive third_party\ffmpeg-build\dist\raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2.zip
   ```

   Une fois l'archive publiée, `.\scripts\setup-ffmpeg.ps1` seul la télécharge. Dans les deux cas, le script vérifie
   le SHA-256 épinglé (voir « FFmpeg épinglé ») avant d'extraire quoi que ce soit : en cas d'écart, il s'arrête et
   `third_party/ffmpeg/` reste tel quel.

3. Dans chaque nouvelle session PowerShell, préparer l'environnement (définit `LIBCLANG_PATH` et ajoute `third_party\ffmpeg\bin` au `PATH` pour que les tests et binaires trouvent les DLL FFmpeg) :

   ```powershell
   . .\scripts\dev-env.ps1
   ```

4. Compiler et tester :

   ```powershell
   cargo build
   cargo test
   ```

`.cargo/config.toml` pointe `FFMPEG_DIR` vers `third_party/ffmpeg`, il n'y a rien d'autre à configurer.

Les `build.rs` de `clipper-cli` et de l'app copient les DLL FFmpeg à côté de l'exécutable (`target\<profil>\`) : `target\debug\clipper-cli.exe` se lance donc directement, sans `dev-env.ps1`. Les tests (`cargo test`) ont, eux, besoin du `PATH` défini par `dev-env.ps1`.

## Compiler l'app

L'app (Tauri 2 + Svelte) est dans `app/` : le front Vite dans `app/src/`, la crate Rust `captuwured` dans `app/src-tauri/`. Prérequis en plus de ceux ci-dessus : Node.js ≥ 22 avec npm (vérifiés par `dev-env.ps1`) et WebView2 (présent sous Windows 11). Le CLI Tauri n'est pas à installer : il vient des dépendances npm (`@tauri-apps/cli`).

```powershell
. .\scripts\dev-env.ps1
cd app
npm ci
npm run tauri dev
```

Autres commandes, depuis `app/` : `npm run dev` (front seul dans un navigateur, sur `http://localhost:1420`), `npm run check` (types, `svelte-check`), `npm test` (Vitest), `npm run build` (front dans `app/dist/`). `cargo build -p captuwured` compile l'exécutable de l'app depuis la racine.

Les textes de l'interface sont dans `app/locales/en.json` (la source) et `app/locales/fr.json` ; la façon d'en ajouter un
est décrite en tête de `app/src-tauri/src/i18n.rs`. Un test échoue si une chaîne française reste dans le code
(`app/src-tauri/src/french_guard.rs`).

## Compiler l'installeur

```powershell
cd app
npm ci
cd ..
.\scripts\release.ps1
```

`release.ps1` lance `setup-ffmpeg.ps1` et `dev-env.ps1`, demande le mot de passe de la clé de mise à jour
(`C:\Users\raid\captuwured-keys\updater.key`, jamais dans le dépôt), puis `npm run tauri build`. L'installeur est
signé avec cette clé pour le module de mise à jour (`bundle > createUpdaterArtifacts`) : sans la clé, la compilation
s'arrête. Il écrit tout ce qu'il faut joindre à la release GitHub, taguée `v<version>`, dans `target\release-files\` :
l'installeur, son `.sig`, le plugin Stream Deck (`.streamDeckPlugin`) et `latest.json` (version, notes tirées de « What's new » de `docs/release/notes.md`, URL et
signature de l'installeur). Les apps installées lisent le `latest.json` de la dernière release (`plugins > updater` de
`tauri.conf.json`) et refusent un installeur dont la signature ne correspond pas à la clé publique qui s'y trouve.
Perdre la clé ou son mot de passe, c'est ne plus pouvoir mettre à jour les apps installées par elles-mêmes.

`setup-ffmpeg.ps1` vient d'abord : il vérifie que `third_party\ffmpeg\` est bien le build épinglé (fichier `PIN`) et
s'arrête sinon (`-Force` le remplace). La compilation le signale aussi par un avertissement cargo (« FFmpeg in … »)
quand `PIN` manque ou ne correspond à aucun build épinglé : n'en livrer aucun installeur.

### Compiler avec YouTube

L'envoi vers YouTube demande une clé à soi : dans la console Google Cloud, un projet avec « YouTube Data API v3 » et un
client OAuth de type « Application de bureau », dont on télécharge le fichier JSON, gardé hors du dépôt. Son chemin va
dans `CAPTUWURED_YOUTUBE_CLIENT` avant la compilation :

```powershell
$env:CAPTUWURED_YOUTUBE_CLIENT = 'C:\chemin\vers\client.json'
```

Un chemin illisible arrête la compilation. Sans la variable, l'app n'a rien de YouTube. `release.ps1` l'ignore, sauf
avec `-YouTube` : tant que Google n'a pas validé l'app, seuls les testeurs nommés dans la console peuvent se connecter,
et ils doivent se reconnecter tous les 7 jours.

### Ce que contient l'installeur

Résultat : `target\release\bundle\nsis\Captuwured_0.1.6_x64-setup.exe` (installeur NSIS, anglais et français).
Au premier build, le CLI Tauri télécharge NSIS et ses greffons depuis les dépôts officiels de Tauri
(`github.com/tauri-apps/binary-releases`) dans `%LOCALAPPDATA%\tauri\NSIS`. L'installeur embarque l'exe, les DLL de
`third_party\ffmpeg\bin` (à côté de l'exe) et `app\src-tauri\licenses\` (dans `licenses\`) ; la configuration est
dans `app\src-tauri\tauri.conf.json` (section `bundle`) et `app\src-tauri\installer-hooks.nsh` (DLL FFmpeg d'une
ancienne version retirées avant la copie ; fichiers de l'app supprimés à la désinstallation si demandé).

Après un changement de dépendances (crates Rust ou paquets npm inclus dans le front), régénérer la liste des licences
tierces, puis la commiter :

```powershell
.\scripts\third-party-licenses.ps1
```

Le logo (« Anneau tranché ») vient de `docs\design\logo\`. `python docs\design\logo\make.py` (avec Pillow) écrit ses
fichiers et toutes les icônes de l'app : `app\src-tauri\icons\` (via `npm run tauri icon`), les petites tailles
calées sur la grille de pixels (`icons\sized\`, `icon.ico`) et le favicon, ainsi que `logo-title` (le logo suivi du
nom, en haut à gauche de l'app). Dans l'interface, le logo prend les trois couleurs du thème (`--logo`, `--logo-arc`,
`--logo-acc`). L'app a quatre thèmes : Captuwured clair (palette Rose poudre) et Captuwured sombre (Rose poudre
nuit), Système clair et Système sombre (le look de Windows 11, logo noir ou blanc). Au premier lancement, elle prend
Captuwured clair ou sombre selon le mode des applications Windows, puis garde le choix. Les icônes de la zone de notification et des
fenêtres suivent le thème de la barre des tâches de Windows et changent en direct ; celle du `.exe` et de l'installeur
(menu Démarrer, Explorateur) est fixée à la compilation : marque blanche sur une tuile sombre arrondie avec contour.

## FFmpeg épinglé

Le projet compile son propre FFmpeg, **réduit** à ce que l'app utilise : encodeurs AMF, NVENC, Media Foundation et AAC, décodage H.264, HEVC
et AV1 (dav1d), PNG (zlib), mux MP4 et quelques filtres pour l'éditeur (dont `avgblur`, sous licence MIT, pour le fond
flou : `boxblur` exigerait une build GPL). Pour les autres formats d'export s'ajoutent les mux Matroska, WebM et GIF,
l'encodeur Opus (libopus), l'encodeur GIF et ses filtres de palette, et l'encodeur WebP (libwebp) ; Opus et libwebp
sont compilés en statique dans les DLL. Le post-traitement de l'éditeur ajoute `exposure`, `colorlevels`,
`huesaturation`, `vibrance`, `colortemperature`, `cas`, `vignette` et `noise` (looks et curseurs), `fade` (fondus),
`ebur128` (mesure du volume) et `atempo` (vitesse sans changer la hauteur du son) ; le calque de texte et de logo passe
par `overlay`, déjà là pour le fond flou. Tous sont sous LGPL et ne demandent aucune bibliothèque extérieure ; `eq`,
`boxblur` et `smartblur`, réservés à la GPL, ne sont pas utilisés (les zones floutées prennent `avgblur`), et
`drawtext` n'est pas compilé : la page de l'éditeur dessine elle-même le texte. Le build reste LGPL (`--enable-gpl`
n'est jamais donné). Les DLL font environ 13 Mo, contre 160 Mo pour un build complet. La recette est dans
`scripts\ffmpeg\` :

- `Dockerfile` : la chaîne de compilation (Ubuntu, MinGW-w64), dans un conteneur Linux ;
- `build.sh` : la configuration exacte, avec la raison de chaque composant ;
- `sources.txt` : les archives sources épinglées et leur SHA-256.

`scripts\build-ffmpeg.ps1` télécharge les sources dans `third_party\ffmpeg-build\sources\`, vérifie leurs empreintes,
puis compile dans Docker. Il dépose deux fichiers dans `third_party\ffmpeg-build\dist\` :

- l'archive à installer (`…-slim.zip`) ;
- `…-slim-sources.tar`, qui contient les sources et la recette.

La compilation est reproductible : la même recette redonne la même archive, au bit près.

`scripts\ffmpeg-pins.txt` épingle le SHA-256 de l'archive, et l'URL où elle est publiée (`-` tant qu'elle ne l'est
pas). `scripts\setup-ffmpeg.ps1` installe l'archive, téléchargée depuis cette URL ou fournie avec `-Archive`, après
avoir vérifié son empreinte. L'installation remplace `third_party\ffmpeg\` d'un bloc (un échec laisse l'ancienne en
place) et y écrit `PIN`, le SHA-256 de l'archive. Sans `-Force`, un `third_party\ffmpeg\` dont le `PIN` correspond est
gardé ; sinon le script s'arrête.

Pour changer la recette (un composant de plus, une autre version) :

1. Modifier `scripts\ffmpeg\` : pour une nouvelle source, son nom, son SHA-256 et son URL dans `sources.txt`.
2. `.\scripts\build-ffmpeg.ps1`, puis reporter le SHA-256 affiché dans `scripts\ffmpeg-pins.txt` et dans
   `app\src-tauri\licenses\FFMPEG.md`.
3. Faire de même pour les notices de licence : `licenses\` de l'archive vers `app\src-tauri\licenses\`, et
   `LICENSE.txt` vers `FFmpeg-LGPL-2.1.txt`.
4. `.\scripts\setup-ffmpeg.ps1 -Archive <archive> -Force`, puis `cargo test`, les tests ignorés (GPU) et un nouvel
   installeur.

La version majeure de FFmpeg doit rester celle que prend en charge la crate `ffmpeg-next`.

**À la publication**, la release GitHub joint l'archive (son URL va alors dans `ffmpeg-pins.txt`) et
`…-slim-sources.tar` : c'est ainsi que les sources sont fournies, comme le demande la LGPL.

## Licences

- Captuwured : GPL-3.0-or-later (`LICENSE`).
- FFmpeg : bibliothèques sous LGPL-2.1-or-later, compilées par le projet sans modification des sources, liées
  dynamiquement et remplaçables par l'utilisateur. Seuls des filtres LGPL sont activés (pas de `--enable-gpl` ; les
  filtres de l'éditeur sont listés dans « FFmpeg épinglé »). Elles contiennent dav1d (BSD-2-Clause), zlib (licence zlib), Opus et
  libwebp (BSD-3-Clause) et les en-têtes AMD AMF et NVIDIA (MIT), dont les notices sont jointes. Version exacte, sources et conditions :
  `app\src-tauri\licenses\FFMPEG.md`.
- Crates Rust et paquets npm inclus dans l'app : `app\src-tauri\licenses\THIRD-PARTY.txt`, généré par
  `scripts\third-party-licenses.ps1`.

L'installeur copie ces fichiers dans `licenses\` du dossier d'installation.

## Utilisation (clipper-cli)

`clipper-cli` est l'exécutable de test du moteur vidéo. Le compiler en release :

```powershell
cargo build --release -p clipper-cli
```

Exemples :

```powershell
# Lister les écrans (index, nom, taille, écran principal)
.\target\release\clipper-cli.exe --list-monitors

# Enregistrer l'écran 1 (sans --monitor ni --window-title : l'écran principal)
.\target\release\clipper-cli.exe --monitor 1

# Enregistrer la première fenêtre visible dont le titre contient ce texte (titre exact préféré, casse ignorée)
.\target\release\clipper-cli.exe --window-title "Helldivers"
```

Options (toutes facultatives) :

| Option | Rôle | Défaut |
|---|---|---|
| `--seconds N` | durée du replay buffer, 1 à 3600 s | 120 |
| `--fps N` | images par seconde, 1 à 240 | 60 |
| `--codec hevc\|h264\|av1` | codec vidéo | `hevc` |
| `--bitrate-mbps N` | débit en Mbps | proportionnel à la résolution et aux fps (~50 Mbps à 3440×1440@60) |
| `--out DIR` | racine de la bibliothèque : les clips vont dans `DIR\<nom>\` | `%USERPROFILE%\Videos\Captuwured` |
| `--clip-key KEYS` | raccourci de sauvegarde | `Alt+F10` |

`--monitor` et `--window-title` s'excluent. Pendant l'enregistrement, `Alt+F10` (ou la touche de `--clip-key`) écrit les
dernières secondes dans `<racine>\<nom>\<nom> AAAA-MM-JJ HH-MM-SS.mp4`, où `<nom>` est `Desktop` pour un écran (ou
`Bureau`, quand la bibliothèque a déjà un dossier de ce nom, venu d'une version précédente) et le titre de la fenêtre
pour `--window-title` (depuis le Plan 3 : avant, les clips allaient directement dans `--out`). `Ctrl+C` arrête
proprement. Journal détaillé : variable `RUST_LOG` (ex. `$env:RUST_LOG = "info"`).

Ces options ne s'emploient que sans sous-commande ; les sous-commandes (`daemon`, `screenshot`, `games`, `detect`) sont
décrites plus bas.

### Audio

Chaque clip contient, après la vidéo, jusqu'à cinq pistes audio AAC 48 kHz stéréo, toujours dans cet ordre (une piste
absente fait remonter les suivantes) :

| # | Piste | `--tracks` | Contenu |
|---|---|---|---|
| 1 | Mix | `mix` | tout ce que vous entendez (le système sauf Captuwured) + le micro ; seule piste lue par défaut |
| 2 | Jeu | `game` | le processus du jeu et ses enfants |
| 3 | Voix | `voice` | Discord (`Discord.exe`, `DiscordPTB.exe` ou `DiscordCanary.exe`, lancé avant l'enregistrement) |
| 4 | Micro | `mic` | le micro choisi dans l'app (voir « Entrée et sortie audio »), sinon celui par défaut de Windows (rouvert sur le nouveau micro par défaut s'il change) |
| 5 | Jeu + Voix + Micro | `gvm` | jeu, voix et micro mélangés, sans les autres sons du PC (musique, notifications) |

Les titres de piste écrits dans le fichier sont en anglais (Mix, Game, Voice, Mic, Game + Voice + Mic) ; les clips des
versions précédentes, aux titres français (Jeu, Voix, Micro), sont toujours lus.

Les pistes se choisissent ainsi (par défaut : les cinq) :

| Option | Rôle |
|---|---|
| `--tracks mix,game,voice,mic,gvm` | pistes à enregistrer, séparées par des virgules ; l'ordre donné n'a pas d'effet |
| `--no-mic` | n'enregistre pas le micro : ni piste Micro, ni micro dans Mix et Jeu + Voix + Micro |
| `--no-voice` | retire la piste Voix et Discord de Jeu + Voix + Micro (Discord reste dans Mix, qui contient tout ce que vous entendez) |
| `--game-exe NOM.exe` | exécutable du jeu, pour les pistes Jeu et Jeu + Voix + Micro |
| `--no-audio` | aucune piste audio (incompatible avec les options ci-dessus) |

Le processus du jeu vient de la fenêtre capturée avec `--window-title`, ou de `--game-exe` (prioritaire ; c'est la
racine de l'arbre des processus de cet exécutable qui est suivie). Avec
`--monitor` sans `--game-exe`, il n'y a pas de jeu connu : les pistes Jeu et Jeu + Voix + Micro sont absentes, avec un
avertissement. Si l'exécutable de `--game-exe` n'est pas lancé, l'enregistrement démarre quand même, sans lui
(avertissement). De même, sans Discord lancé au démarrage la piste Voix est absente, et sans micro la piste Micro.

Au démarrage, `clipper-cli` affiche les pistes réellement enregistrées (`Audio tracks: …`), puis les avertissements
(`Audio warning: …`) ; un problème audio en cours d'enregistrement (micro débranché, source perdue) est signalé de la
même façon, et la vidéo continue toujours. L'audio exige Windows 10 2004 (build 19041) ou plus récent ; en dessous, la
vidéo est enregistrée sans audio.

Pour écouter une piste séparée dans VLC : menu Audio → Piste audio.

Exemples :

```powershell
# Écran 1, son du jeu suivi par son exécutable
.\target\release\clipper-cli.exe --monitor 1 --game-exe StarCitizen.exe

# Fenêtre du jeu, seulement le mix et le micro
.\target\release\clipper-cli.exe --window-title "Helldivers" --tracks mix,mic
```

## Daemon, screenshots et profils

### Commandes

```powershell
# Daemon : détecte le jeu au premier plan, démarre le buffer avec son profil, clips et screenshots aux raccourcis
.\target\release\clipper-cli.exe daemon

# Un screenshot de l'écran sous la souris (ou --monitor N, ou --window-title "texte")
.\target\release\clipper-cli.exe screenshot
# Screenshot agrandi 2× d'une fenêtre (hotsampling, jeu fenêtré ou sans bordure), copié dans le presse-papier
.\target\release\clipper-cli.exe screenshot --window-title "Star Citizen" --hotsample 2 --clipboard

# Jeux intégrés, profils et exécutables exclus ; ajouter un profil
.\target\release\clipper-cli.exe games list
.\target\release\clipper-cli.exe games add ARCRaiders.exe --name "ARC Raiders"

# Ce que la détection voit au premier plan, chaque seconde (pour relever le nom d'exécutable d'un jeu)
.\target\release\clipper-cli.exe detect
```

Toutes ces commandes acceptent `--config-dir DIR` pour lire les réglages ailleurs que dans
`%APPDATA%\Captuwured` (tests). `daemon` et `detect` s'arrêtent avec `Ctrl+C`.

Au démarrage, `daemon` affiche le chemin de `config.toml`, le dossier des profils, la bibliothèque et les trois
raccourcis, puis une ligne horodatée par événement : jeu lancé ou arrêté, buffer démarré (taille, fps, codec, débit,
pistes) ou arrêté (et pourquoi), clip ou screenshot enregistré (chemin, temps), avertissements (dont
« HDR non pris en charge en V1 ») et erreurs.

`detect` attend environ 2 s avant sa première ligne (le temps de mesurer l'utilisation 3D d'une fenêtre inconnue), puis affiche
chaque seconde : l'exécutable et le PID de la fenêtre au premier plan, si elle couvre son écran, le verdict (jeu connu,
pas un jeu, candidat), l'utilisation 3D, la décision et le jeu courant.

### Détection et buffer

- Un exécutable connu (jeu intégré, voir `games list`, ou jeu avec un profil) est un jeu, même fenêtré.
- Une autre fenêtre est un jeu si elle utilise le moteur 3D du GPU et, au choix, couvre tout son écran (plein écran ou
  sans bordure) ou appartient à un jeu installé par Steam ou Epic Games, même fenêtré. Les overlays (fenêtres
  transparentes par-dessus tout, fenêtres absentes de la barre des tâches) et les outils vendus sur Steam ne sont pas
  des jeux. Navigateurs, Discord, lecteurs vidéo, explorateur… ne le sont jamais (liste intégrée, plus
  `[detection] exclude` de `config.toml`). Un exécutable exclu n'est jamais un jeu, même s'il a un profil. Réglages,
  Détection : « Jeux en cours… » liste les programmes qui ont une fenêtre ouverte (le jeu détecté en tête), un clic
  exclut le sien ; « Choisir un .exe… » exclut un fichier choisi. Plus rapide : « Ce n'est pas un jeu » dans la
  notification du buffer qui démarre, qui l'arrête aussi.
- Rien n'est injecté dans le jeu. L'app demande seulement à Windows le chemin de son .exe (droit de requête limité),
  pour connaître sa boutique, son nom et son icône ; si Windows le refuse, elle s'en passe.
- Jeu détecté : un profil (`profiles\<exe>.toml`, qui hérite de tout) est créé s'il n'en a pas, nommé comme dans
  Steam ou Epic Games, sinon d'après le nom de produit de son .exe (« STAR WARS Battlefront » plutôt que « starwarsbattlefront »), sinon d'après le titre de sa
  fenêtre ; puis le buffer démarre avec le profil du jeu (`auto_buffer = true`). Jeu quitté : le buffer s'arrête, mais
  reste sauvegardable 60 s (`Alt+F10`). C'est aussi le cas d'un buffer arrêté avec `Alt+F9`, et de ce qui a été joué
  avant que la fenêtre du jeu change de taille.
- Un autre programme pris pour un jeu ne remplace celui qui tourne qu'après 10 s au premier plan : jeter un œil à un
  overlay ne coupe pas l'enregistrement. Le buffer du jeu quitté des yeux reste sauvegardable 60 s.
- Un clip impossible à écrire dans la bibliothèque (disque plein ou débranché) va dans `Vidéos\Captuwured` ; si cela
  échoue aussi, il est gardé en mémoire et réessayé pendant 10 minutes. L'app prévient quand le disque de la
  bibliothèque a de la place pour moins de trois clips.
- `Alt+F9` démarre ou arrête le buffer ; sans jeu, il enregistre l'écran sous la souris dans le dossier `Desktop`.
  Laissé actif, il le reste jusqu'à ce que tu l'arrêtes : chaque jeu est enregistré dans son propre dossier (même avec
  `auto_buffer = false`), l'écran à nouveau entre deux jeux, et le buffer revient quand l'app ou le PC redémarre
  (`buffer.toml`, à côté de `config.toml` ; pour le PC, coche « Démarrer avec Windows »).
- `Alt+F1` : en jeu, screenshot de la fenêtre du jeu, à la taille de l'écran ; hors jeu, de l'écran sous la souris.
  PNG sans perte, curseur jamais dessiné.
- `Alt+F2`, `Alt+F3`, `Alt+F5` : en jeu, capture agrandie (hotsampling) 2, 3 ou 4 fois la taille de l'écran (×3 et ×4
  peuvent faire planter certains jeux) ; jeu en fenêtre ou sans bordure seulement, sinon capture normale. Hors jeu,
  capture normale de l'écran sous la souris. `Alt+F4` est évité : il ferme les fenêtres.

Fichiers : `%USERPROFILE%\Videos\Captuwured\<Jeu>\<Jeu> AAAA-MM-JJ HH-MM-SS.mp4|png` (` (2)`… si le nom est
pris), `<Jeu>` = `Desktop` hors jeu (`Bureau` dans une bibliothèque qui a déjà ce dossier, venu d'une version
précédente). La racine se change avec `library_dir` dans `config.toml`.

Le PNG reste l'original d'un screenshot. « Exporter en… » (menu d'un screenshot dans la bibliothèque) en écrit une
copie **JPEG** (qualité ≈ 95 %) ou **WebP** (avec perte, qualité 90) à côté de lui, même nom, extension `.jpg` ou
`.webp` (` (2)`… si le nom est pris). La copie n'entre pas dans la bibliothèque (seuls les `.mp4` et `.png` en sont) :
la notification « Copie exportée : <nom> » propose « Ouvrir le dossier ». Pour rogner, flouter une zone, changer le
look, la taille ou ajouter des incrustations, « Éditer » ouvre le screenshot dans l'éditeur (voir « Éditeur de
screenshots »).

### Raccourcis

| Action | Défaut | Clé de `[hotkeys]` |
|---|---|---|
| Enregistrer un clip | `Alt+F10` | `clip` |
| Screenshot | `Alt+F1` | `screenshot` |
| Capture agrandie ×2 (hotsampling) | `Alt+F2` | `hotsample_x2` |
| Capture agrandie ×3 | `Alt+F3` | `hotsample_x3` |
| Capture agrandie ×4 | `Alt+F5` | `hotsample_x4` |
| Démarrer / arrêter le buffer | `Alt+F9` | `toggle_buffer` |

Si une combinaison est déjà prise par un autre programme, le daemon refuse de démarrer et le dit : en choisir une autre
dans `config.toml`, par exemple `screenshot = "Ctrl+Alt+F1"` (modificateurs `Ctrl`, `Alt`, `Shift`, `Win`, touches
`F1` à `F24`, lettres, chiffres).

`hotsample_x3 = ""` : pas de touche pour ce facteur (seules les trois touches de capture agrandie peuvent rester
vides). Un `config.toml` plus ancien se lit sans erreur : son unique clé `hotsample_screenshot` va au facteur choisi
(`hotsampling_factor` de `[profile]`, 2 par défaut), et chaque autre facteur prend sa touche par défaut sauf si une
autre action l'utilise déjà (alors aucune, avec un avertissement dans le journal, à choisir dans Réglages ›
Raccourcis). Les deux anciennes clés sont retirées à la prochaine sauvegarde des réglages.

### Réglages et profils

- `%APPDATA%\Captuwured\config.toml` : réglages généraux et profil par défaut `[profile]`. Écrit avec ses
  commentaires au premier lancement. S'il est invalide, le daemon ne démarre pas et indique la ligne et la colonne.
- `%APPDATA%\Captuwured\profiles\<exe>.toml` : un fichier par jeu, qui ne contient que ce qui change par rapport à
  `[profile]`. Un profil invalide (clé mal écrite, valeur hors limites) est ignoré avec un avertissement qui nomme le
  fichier et la clé. Un profil ajouté pendant que le daemon tourne est pris en compte dans la seconde.

Exemple, `profiles\StarCitizen.toml` :

```toml
exe = "StarCitizen.exe"
name = "Star Citizen"
fps = 120
codec = "av1"
resolution = "1440p"     # native, 720p, 900p, 1080p, 1440p, 2160p (jamais d'agrandissement)
```

Clés d'un profil : `auto_buffer`, `buffer_seconds`, `resolution`, `fps`, `bitrate_mbps` (`"auto"` ou un nombre),
`codec`, `tracks`, `mic`, `voice` (voir les commentaires de `config.toml`), et celles du partage (voir « Partage »).
Les anciennes clés `hotsampling = true|false` et `hotsampling_factor` sont encore lues sans erreur, mais ignorées (une
touche de capture agrandie par facteur les remplace) et retirées à la prochaine sauvegarde du profil. `resolution = "900p"` se place entre 720p et
1080p : l'image est réduite à 900 pixels de haut, format d'image gardé, et jamais agrandie (une source plus petite reste
telle quelle).

### Entrée et sortie audio

Réglages › Enregistrement, en bas. Les deux sont au départ sur « Par défaut de Windows ».

- **Entrée audio** : le micro enregistré, dans les pistes Micro, Mix et Jeu + Voix + Micro. Un autre choix s'applique au
  prochain démarrage du buffer, comme les autres réglages d'enregistrement.
- **Sortie audio** : où l'app joue le son de vos clips (l'éditeur, « Écouter le son » d'une session). Elle s'applique
  tout de suite. Elle ne change pas les enregistrements : ils ont le son du PC, quelle que soit la sortie utilisée.

Un appareil choisi mais non connecté n'arrête rien : celui par défaut de Windows prend sa place, et l'app le dit (une
notification pour le micro pendant que le buffer tourne, un message dans l'éditeur pour la sortie). L'appareil choisi
est repris quelques secondes après son retour.

La section `[audio]` de `config.toml` les garde par l'identifiant que Windows donne à chaque appareil (`input`,
`output`), avec leurs noms (`input_name`, `output_name`), qui ne servent qu'à montrer un appareil non connecté. Une clé
absente : celui par défaut de Windows. Les enregistrements de `clipper-cli` sans sous-commande prennent toujours le
micro par défaut ; `daemon` lit `[audio]`.

### Sessions

Bibliothèque › Sessions garde une page par soirée de jeu qui a au moins deux clips ou captures, les anciennes comprises.
Une session se termine quand rien n'a été joué ni capturé pendant 90 minutes : elle peut réunir plusieurs jeux et passer
minuit. Son déroulé montre quand chaque clip et chaque capture a été pris, dans l'un des trois styles
(Pellicule, Relief, Polaroids) à choisir à sa droite ; un clic sur un point le retrouve dans la
liste en dessous. Les copies modifiées sont dans la liste mais ne sont pas comptées.

« Partager la soirée » la raconte avec six clips et captures au plus, à votre choix, dans l'un des trois styles
(Pellicule, Relief, Polaroids) et aux couleurs du thème :

- **Image** : un PNG de 1600 × 900.
- **Vidéo** : un MP4 de 1280 × 720, de 6 à 13 secondes, avec un extrait de chaque clip et son son. Il faut
  l'encodeur vidéo de la carte graphique, comme pour les exports de l'éditeur.
- **GIF** : la même chose en plus rapide, sans son, en 640 × 360. Il est réduit s'il dépasse votre limite Discord.

L'extrait d'un clip est pris vers sa fin ; le curseur le déplace. La vidéo n'a que le son du jeu : « Avec les voix »
ajoute vos amis et votre micro. Un chat vocal intégré au jeu fait partie du son du jeu : « Écouter le son » joue ce qui
sera publié. **Copier** met le résultat dans le presse-papier, à coller dans Discord ; **Enregistrer…** l'écrit où vous
voulez. Il ne montre aucun nom de fichier ni de dossier, et n'est pas ajouté à la bibliothèque. Pendant un jeu, seule
l'image peut être créée.

Le temps de jeu est enregistré à partir de cette version (les soirées plus anciennes n'en montrent pas), sur ce PC
seulement. Les deux premiers sont des interrupteurs dans Réglages › Général, tous sont dans `config.toml` :

| Clé dans `[sessions]` | Défaut | Effet |
|---|---|---|
| `play_time` | `true` | Garder le temps de jeu. « Effacer le temps de jeu… » retire ce qui a été gardé ; les clips restent |
| `notify` | `true` | Montrer la session deux minutes après le jeu, si elle a au moins deux clips ou captures |
| `look` | `"film"` | Style de la soirée : `film` (Pellicule), `skyline` (Relief) ou `polaroids` |
| `recap_sound` | `true` | La vidéo a le son du jeu |

Un **récap** raconte de la même façon une semaine, un mois ou une année : temps joué, heure préférée, plus grosse soirée,
jeux (les nouveaux sont marqués) et moments, vos favoris d'abord. « Partager le récap » en fait l'image, la vidéo ou le
GIF. Rien n'en est gardé : il est recalculé à chaque fois à partir du temps de jeu et de la bibliothèque.

### Bibliothèque : liste, copie, annulation

La recherche regarde les noms et les jeux. L'ordre choisi dans la barre est gardé au démarrage suivant. Le menu
« Affichage » a un interrupteur « Grouper par jeu » : éteint, tous les jeux sont dans une seule liste, dans cet ordre,
et chaque élément dit son jeu.

`Ctrl+C` copie les fichiers choisis, à coller dans un dossier ou une conversation. Après « Mettre à la corbeille »,
« Annuler » (ou `Ctrl+Z`) remet les fichiers à leur place, avec leur montage, leurs partages et leur étoile. Cela vaut
pour la dernière suppression, jusqu'à la fermeture de l'app. Plus tard, les restaurer depuis la Corbeille de Windows
fait la même chose.

### Favoris et nettoyage

Une étoile sur une carte, ou la touche `F` sur la sélection, en fait un favori ; le filtre « Favoris » ne montre qu'eux.

Réglages › Nettoyage › « Ouvrir l'assistant… » propose ce qui pourrait partir, avec la raison, l'image et la taille de
chacun :

| Clé dans `[cleaning]` | Défaut | Propose |
|---|---|---|
| `duplicates` | `true` | un même fichier en double, des clips du même moment, des captures presque identiques ; le meilleur est gardé |
| `poor` | `true` | plus petit que 720p, plus court que 3 secondes, ou image vide |
| `old_months` | `12` | plus ancien que cela, en mois (0 : désactivé) |
| `large_mb` | `500` | de cette taille ou plus, en Mo (0 : désactivé) |

Rien n'est coché au départ et rien ne part tout seul. Ce que vous choisissez va à la Corbeille : la place est libérée
quand vous la videz. Un favori n'est jamais proposé.

## Éditeur

L'éditeur coupe un clip, le rogne, en règle le son piste par piste, lui donne un look, des fondus, un niveau de
volume, des vitesses et des incrustations, et en exporte une copie. Il édite aussi les screenshots (voir « Éditeur de
screenshots »). **L'original n'est jamais modifié** : ni réécrit, ni renommé, ni déplacé, sauf si
vous activez « Remplacer l'original » à l'export.

### Ouvrir

« Éditer » dans la bibliothèque : menu d'une carte, barre d'outils de la sélection ou touche `E` sur un clip ou un
screenshot sélectionné. Il n'y a qu'une fenêtre d'éditeur : « Éditer » sur un autre média la réutilise. Elle est
détruite à la fermeture, avec ses fichiers temporaires.

La vidéo est lue telle quelle par la fenêtre. Si WebView2 ne sait pas lire le HEVC (extension HEVC de Windows
absente), l'app fabrique une copie d'aperçu H.264 (1280 px de large au plus), avec une progression ; elle ne sert qu'à
l'aperçu, l'export part toujours de l'original. Chaque piste audio est lue à part, avec son volume, et calée sur
l'image.

### Couper, rogner, régler le son

- **Frise** : poignées de début et de fin ; « Couper ici » découpe à la tête de lecture ; un morceau peut être retiré
  (hachuré) puis rétabli. La durée affichée est celle après coupes, et la lecture saute les passages retirés.
- **Format** :
  - **Original** : l'image telle quelle, ou rognée avec « Rogner… » (proportions libres, 16:9, 4:3 ou 1:1) ;
  - **Vertical · rognage** : un cadre 9:16 sur toute la hauteur, qu'on déplace horizontalement. Il
    reste fixe sur tout le clip, ou suit l'action : « Suivre l'action », puis placez le cadre à plusieurs moments du
    clip, et il glisse d'une position à l'autre. « Cadre fixe » retire les positions ;
  - **Vertical · fond flou** : l'image entière, centrée, sur un fond fait de la même image agrandie et floutée.
- **Son** :
  - **Son d'origine** : le Mix tel quel, un volume et un bouton muet ;
  - **Pistes séparées** : Jeu, Voix et Micro (celles présentes dans le clip), chacune avec son volume (0 à 200 %) et
    son muet ; le son exporté est leur somme, sans les autres sons du PC. Toucher une piste passe dans ce mode.
  - Tout s'entend en direct pendant la lecture. La piste Jeu + Voix + Micro n'est pas proposée.
  - **Normaliser le volume** (interrupteur au-dessus des pistes) : amène la copie à −14 LUFS intégrés, crête vraie à
    −1 dBTP au plus. Le volume est mesuré sur la première piste de la copie (le Mix) avec `ebur128` de FFmpeg, et le
    même gain, entre −20 et +20 dB, va à toutes les pistes. Un clip silencieux (sous −70 LUFS) est laissé tel quel.
- **Fondu entrée/sortie** (à côté du son, ou dans la barre de lecture pour un clip sans son) : Aucun, 0,25 s, 0,5 s,
  1 s ou 2 s, la même durée aux deux bouts. L'image et le son fondent ensemble : la copie commence sur une image noire
  dans le silence et finit sur une. Les incrustations fondent avec l'image.
- **Vitesse** (barre de lecture, pour le passage sous la tête de lecture) : ×0,25, ×0,5, ×0,75, ×1, ×1,5, ×2, ×3 ou
  ×4. Le son garde sa hauteur (`atempo`). Sur la frise, un passage accéléré ou ralenti garde sa longueur d'origine et
  porte un badge « ×N » ; l'horloge et le total donnent la durée de la copie. Couper un passage donne sa vitesse aux
  deux moitiés ; une vitesse dont le passage a disparu est abandonnée.
- **Look** (barre d'outils) : voir « Looks ». **Incrustations** (barre d'outils) : voir « Incrustations ».

Les réglages sont **enregistrés au fil de l'eau** dans `library.db`, liés au clip : ils survivent au renommage et au
déplacement du fichier, et disparaissent avec lui. « Tout réinitialiser » revient au clip brut. Si le fichier a changé
de durée, les coupes sont ramenées dans le clip, avec un avertissement.

### Raccourcis

| Touche | Action |
|---|---|
| `Espace` | lire / pause (partout sauf dans un champ de texte) |
| `I` / `O` | début / fin à la tête de lecture |
| `S` | couper ici |
| `Suppr` | retirer ou rétablir le passage choisi |
| `Ctrl+Z` | annuler |
| `Ctrl+Y` ou `Ctrl+Maj+Z` | rétablir |
| `←` / `→` | image précédente / suivante (`Maj` : une seconde) |
| `Début` / `Fin` | aller au début / à la fin du clip |
| `Ctrl` avec `+`, `-`, `0` | zoomer la timeline, dézoomer, revoir tout le clip |
| Flèches (`Maj` : grand pas) | déplacer la poignée ou le cadre qui a le focus |

Sur la timeline, `Ctrl` et la molette zoome là où est le pointeur, et la molette seule avance dans une timeline
zoomée ; les formes d'onde suivent.

### Exporter

« Exporter… » ouvre le panneau : fichier, format, préréglage, qualité (**Rapide** ou **Précis**, pas de débit à
régler) et nom du fichier.

**Fichier** (MP4 par défaut) :

| Fichier | Contenu | Rapide |
|---|---|---|
| MP4 | vidéo selon le format et le préréglage (voir ci-dessous), pistes AAC | oui, aux conditions ci-dessous |
| MKV | comme le MP4, dans un conteneur Matroska | oui, aux mêmes conditions |
| WebM (AV1) | vidéo AV1 (une carte récente), son Opus | non : toujours réencodé |
| GIF animé | 480 px de haut au plus (largeur en proportion), 15 i/s au plus (un clip plus lent garde les siennes), sans son, une palette par image | non : toujours recalculé |
| Audio seul (M4A) | les pistes audio de la copie, en AAC, sans image | non : toujours réencodé |

Au-delà de 30 s, un GIF n'est pas refusé, mais le panneau prévient : « Un GIF de plus de 30 s est très lourd :
préférez un clip plus court. ». Un clip sans aucune piste à exporter est refusé en audio seul : « Ce clip n'a pas de
son. », et aucun fichier n'est écrit.

- **Rapide** : l'image est copiée sans réencodage. Les coupes tombent sur les images clés (une par seconde dans les
  clips de l'app) : un début de morceau recule à l'image clé précédente, on ne perd donc jamais ce qu'on voulait
  garder. La frise montre les coupes ajustées et le panneau l'écart. Le son est toujours réencodé (AAC). Possible
  seulement en format Original, sans rognage, et pour une vidéo sans B-frames (c'est le cas des clips de l'app) ; pas
  avec un look autre que neutre, un fondu, une vitesse sur un passage gardé ou des incrustations (la normalisation du
  volume seule garde le mode Rapide).
- **Précis** : l'image est réencodée par la carte graphique, coupée à l'image près. En format Original : codec de
  l'original (H.264 s'il est inconnu), débit de l'original ramené à la surface gardée (4 Mbit/s au moins).
- **Original** garde en tête un Mix (d'origine, ou recalculé en Pistes séparées), puis Jeu, Voix et Micro avec leurs
  volumes : la copie reste éditable.
- **Vertical** (les deux) : toujours précis, H.264 1080×1920 (16 Mbit/s au-delà de 30 fps, 10 Mbit/s sinon), une
  seule piste audio (le mix), MP4 faststart (lecture immédiate sur le web). Le fond flou coûte environ le temps réel
  sur un clip 1440p à 60 fps.

La copie va dans le même dossier de jeu que l'original : `<nom de l'original> (édité).mp4` (Original ; `(edited)`
quand l'app est en anglais) ou
`<nom de l'original> (vertical).mp4`, avec ` (2)`, ` (3)`… si le nom est pris (l'extension est celle du fichier
choisi : `.mkv`, `.webm`, `.gif`, `.m4a`). Elle est écrite via un `.part` puis renommée. Une copie MP4 apparaît aussitôt
dans la bibliothèque, au même jeu et à la date de l'original ; les autres n'y entrent pas (seuls les `.mp4` et `.png`
sont des médias). Un export annulé ou raté ne laisse aucun fichier.

**Remplacer l'original** (désactivé à chaque ouverture du panneau, MP4 seulement) met le clip exporté à la place de
l'original, une fois entièrement écrit : l'original va dans la Corbeille, l'export prend son nom, et le clip garde sa
place dans la bibliothèque, son favori et ses partages. Ses réglages de montage sont effacés, puisqu'ils sont
maintenant dans le fichier. Si l'original ne peut pas aller dans la Corbeille (ouvert dans un autre programme, disque
sans Corbeille…) ou est en cours de partage, rien n'est remplacé : la copie reste à côté, et l'éditeur dit pourquoi.

L'export tourne en arrière-plan, en priorité minimale, et ne gêne pas le replay buffer : sur une RX 7900 XT, un export
AMF et l'enregistrement tournent ensemble sans perte d'image (`docs/benchmarks/2026-12-plan-5.md`). Fermer l'éditeur ne
l'arrête pas ; un toast « Copie exportée : <nom> » annonce la fin, et l'éditeur, s'il est ouvert, propose « Afficher
dans la bibliothèque », puis « Partager » (voir « Partage ») ; pour une copie MKV, WebM, GIF ou M4A, « Ouvrir le
dossier » à la place, sans « Partager ». Un seul export de l'éditeur à la fois ; il passe devant
les copies de partage en attente, sans interrompre celle en cours.

### Préréglages d'export

Le panneau « Exporter une copie » de l'éditeur propose, pour le format choisi, le préréglage intégré (« Original »,
« Vertical · rognage », « Vertical · fond flou »), sa variante « · Discord » (voir plus bas), puis les vôtres : un
fichier `.toml` par préréglage dans
`%APPDATA%\Captuwured\presets\`. Le bouton « Importer… » du panneau y copie un fichier choisi, sans jamais en
écraser un autre (` (2)`, ` (3)`… si le nom de fichier est pris). Un fichier invalide, ou dont le nom de préréglage
est déjà pris (majuscules ignorées, intégrés compris), est refusé avec la raison à l'import, et ignoré (noté dans le
journal) s'il est déposé à la main.

« Nouveau préréglage… » écrit un tel fichier depuis le panneau, à partir du préréglage affiché : un nom, le codec, une
limite (taille du fichier ou débit) et, au format Original, les pistes gardées. Un préréglage à vous se supprime aussi
depuis le panneau (son fichier va dans la Corbeille).

Exemple, `presets\TikTok.toml` :

```toml
name = "TikTok 60 s"
format = "vertical_crop"   # original, vertical_crop, vertical_blur
width = 1080               # formats verticaux seulement
height = 1920
codec = "h264"             # same, h264, hevc
video_bitrate_mbps = 12    # absent : débit calculé
max_duration_s = 60        # absent : pas de limite (avertissement seulement)
# max_size_mb = 50         # taille maximale de la copie, en Mo ; à la place de video_bitrate_mbps
audio = "mix"              # mix, all
```

Seuls `name` et `format` sont obligatoires ; une clé absente prend la valeur du préréglage intégré du format.
`width` et `height` vont ensemble, sont paires, en 9:16, de 360×640 à 1080×1920. `video_bitrate_mbps` va de 1 à 200.
Les formats verticaux n'ont que le Mix (`audio = "all"` est refusé). Au-delà de `max_duration_s`, l'export n'est pas
bloqué : le panneau affiche « Plus long que 60 s : la plateforme refusera peut-être la copie. ». Un préréglage qui
fixe le codec (autre que `same`), la taille ou le débit exporte toujours en mode Précis.

Avec `max_size_mb` (de 1 à 10000, sans `video_bitrate_mbps`), la copie vise 95 % de cette taille : la vidéo reçoit le
débit que laisse le son (128 kbit/s par piste). Si ce débit suffit à l'image telle quelle, rien d'autre ne change ;
sinon l'image est ramenée à 1080 pixels de petit côté et 60 i/s, puis, sous 2,5 Mbit/s, à 720 pixels et 30 i/s. Sous
1 Mbit/s, le panneau prévient que le clip est trop long pour cette taille. Un GIF et le son seul (M4A) ignorent la
limite. Les préréglages intégrés « · Discord » (H.264, Mix seul) prennent la limite de Réglages → Partage, celle de
« Copier pour Discord » : une seule compression, montage compris, au lieu d'un export puis d'une copie de partage.

### Looks

« Look » (barre d'outils) ouvre un panneau latéral : des looks tout faits, puis huit curseurs pour les ajuster. Looks
intégrés : Neutre, Vif, Cinéma, Froid, Chaud, Noir et blanc ; puis les vôtres. L'aperçu suit les curseurs à peu près
(filtres CSS, sans netteté ni grain, le fond de « Vertical · fond flou » non filtré) ; l'export est exact, fait par
FFmpeg en mode Précis. Dans un GIF le look passe avant la palette ; une copie audio seule (M4A) ignore le look, les
fondus de l'image et les incrustations, et garde les réglages du son.

| Curseur | Plage (neutre d'abord) | Filtre FFmpeg |
|---|---|---|
| Exposition | 0, −2 à 2 IL | `exposure` |
| Contraste | 0, −1 à 1 | `colorlevels` |
| Saturation | 0, −1 à 1 (−1 : gris, noir et blanc) | `huesaturation` |
| Vibrance | 0, −1 à 1 | `vibrance` |
| Température | 6500, 2000 à 12000 K | `colortemperature` |
| Netteté | 0, 0 à 1 | `cas` |
| Vignette | 0, 0 à 1 | `vignette` |
| Grain | 0, 0 à 1 | `noise` |

« Enregistrer comme look… » écrit les curseurs sous un nom dans `%APPDATA%\Captuwured\looks\`, un fichier `.toml` par
look ; « Importer… » y copie un fichier choisi (` (2)`, ` (3)`… si le nom de fichier est pris) ; un look de
l'utilisateur se supprime depuis le panneau (son fichier va dans la Corbeille). Les règles sont celles des préréglages
d'export : les looks intégrés d'abord, puis les vôtres par nom ; un fichier de plus de 64 Kio, invalide, ou dont le nom
est déjà pris (majuscules ignorées, nom d'un look intégré dans n'importe quelle langue compris) est refusé avec la
raison à l'import, et ignoré (noté dans le journal) s'il est déposé à la main.

Exemple, `looks\Moody.toml` (les clés sont en anglais) :

```toml
name = "Moody"
exposure = -0.2      # −2 à 2
contrast = 0.25      # −1 à 1
saturation = -0.3    # −1 à 1
vibrance = 0.1       # −1 à 1
temperature = 5600   # 2000 à 12000, 6500 neutre
sharpness = 0.2      # 0 à 1
vignette = 0.4       # 0 à 1
grain = 0.1          # 0 à 1
```

Seul `name` est obligatoire ; un curseur absent est neutre. Toute autre clé est refusée.

### Incrustations

« Incrustations » (barre d'outils) ouvre un panneau latéral pour ajouter jusqu'à 8 incrustations sur la copie,
combinées librement :

- **Texte** (200 caractères au plus) : police (Segoe UI, Segoe UI Black, Bahnschrift, Consolas, Georgia, Impact,
  toutes fournies avec Windows), gras, ombre ;
- **Logo…** : une image PNG (16 Mo au plus), copiée dans `%APPDATA%\Captuwured\overlays\` quand on la choisit (` (2)`
  si le nom est pris) et désignée par son nom de fichier ;
- **Jeu et date** : le jeu du clip et sa date de prise, dans la langue de l'app.

Chacune se place en la faisant glisser sur l'aperçu, se redimensionne par son coin (flèches du clavier : 1 %, `Maj` :
10 %), avec une opacité et, pour un texte, une couleur parmi huit pastilles (blanc, noir, l'accent du thème, jaune,
rouge, vert, cyan, magenta). La page de l'éditeur dessine les incrustations dans un seul PNG transparent à la taille
exacte de la copie, et FFmpeg le pose sur les images (`overlay`), après le look et avant les fondus. Si le rognage, le
format ou le préréglage ont changé la taille entre-temps, le calque est redessiné à la nouvelle taille, jamais étiré.
Un logo dont le fichier ne peut pas être lu refuse l'export, en le nommant.

### Éditeur de screenshots

« Éditer » sur un screenshot l'ouvre dans le même éditeur, avec ses propres outils ; les réglages sont enregistrés au
fil de l'eau dans `library.db`, liés au screenshot, et « Tout réinitialiser » les efface.

- **Rogner…** : proportions libres, 16:9, 4:3 ou 1:1.
- **Flouter une zone** : faire glisser sur l'image pour tracer une zone floutée (16 au plus), pour cacher des noms, le
  chat ou des informations personnelles. Chaque zone est fortement floutée (`avgblur` deux fois, au moins 8 px de la
  copie), limitée au rognage.
- **Look** et **Incrustations** : comme pour les clips (logo, jeu et date compris).
- **Taille** : Originale, ½, ⅓, ¼ (par exemple pour ramener une capture agrandie ×2, ×3 ou ×4 à la taille de l'écran :
  Lanczos puis légère accentuation par `cas`),
  ou ×2 (agrandir : Lanczos puis accentuation par `cas`). Un côté fait 16384 px au plus (16383 en WebP) : un ×2 plus
  grand est refusé.
- **Format** : PNG, JPEG (qualité ≈ 95 %) ou WebP (avec perte, qualité 90).

L'aperçu est calculé par FFmpeg (les incrustations dessinées par-dessus par la page). « Exporter » écrit `<nom de
l'original> (édité).png|jpg|webp` à côté de l'original (`(edited)` quand l'app est en anglais ; ` (2)`… si le nom est
pris), via un `.part` puis renommé. Une copie PNG entre dans la bibliothèque et l'éditeur propose « Afficher dans la
bibliothèque » ; une copie JPEG ou WebP non, et l'éditeur propose « Ouvrir le dossier ».
« Remplacer l'original » marche comme pour un clip, en PNG seulement.

## Partage

Un clip ou un screenshot se partage d'un geste vers trois destinations : **Fireshare** (votre serveur), **Copier pour
Discord** et les **uploaders ShareX** (`.sxcu`), avec catbox.moe fourni. **L'original n'est jamais modifié** : ce qui
part est une copie, ou le fichier lu tel quel.

### Partager

- Bibliothèque, menu d'une carte :
  - « Partager » (touche `P` sur la sélection) : vers la destination par défaut du profil du jeu. Si elle n'est pas
    configurée, les Réglages s'ouvrent (rien n'est partagé) ;
  - « Partager vers… » : Fireshare (si configuré) en « Fireshare · publique » ou « Fireshare · privée », Copier pour
    Discord, catbox.moe et vos uploaders ;
  - « Copier le lien » quand le média est déjà partagé.
- Éditeur : « Partager » dans le bandeau d'état une fois l'export fini. La copie exportée part telle que vous l'avez
  réglée, sans nouvelle copie si elle est déjà en H.264 avec une piste au plus et 1080 de haut au plus.
- Panneau « Partages » de la bibliothèque : partages en cours et récents, avec progression, « Annuler », « Réessayer »
  et « Copier le lien ». Un envoi automatique retenu par « Après la partie » affiche « En attente de la fin de la
  partie » ; une vidéo Fireshare rendue publique, « Partagé · publique ». Le panneau s'ouvre en volet flottant, comme
  celui de l'export. En bas :
  - « Retirer les indisponibles » retire de la liste les partages échoués, annulés et ceux dont le média n'existe
    plus ;
  - « Effacer l'historique » (confirmé dans le panneau) retire tous les partages terminés : les envois en cours
    continuent et restent dans la liste, et les liens déjà en ligne restent valables.

  Retirer un partage n'efface que sa ligne et, s'il en avait une, sa copie temporaire (seulement dans le dossier des
  copies de partage) ; jamais le média lui-même.
- Réussi : le lien est copié dans le presse-papier, avec la notification `Lien copié : <url>`, et la carte affiche
  « Partagé ». Un média déjà partagé vers une destination n'est jamais renvoyé : le lien est recopié (pour Discord, la
  copie est remise dans le presse-papier). Un partage échoué ou annulé se relance.

### Partager plusieurs médias d'un coup

Sélectionnez plusieurs clips ou screenshots (Ctrl+clic, Maj+clic, Ctrl+A), puis « Partager (n) » ou « Partager
vers… » dans le menu, ou `P`. Chaque média a son propre partage dans la file, comme s'il était partagé seul, mais vous
n'êtes prévenu qu'une fois, quand le dernier est terminé :

- les liens sont copiés ensemble, un par ligne, dans l'ordre de la sélection ;
- pour Discord, les fichiers sont mis ensemble dans le presse-papier, 10 au plus (ce que prend un message Discord) :
  collez-les dans un seul message. Au-delà de 10, la bibliothèque propose « Copier les fichiers 11 à 20 sur n » pour
  les suivants ;
- une seule notification dit combien sont passés et combien ont échoué (le détail est dans le panneau « Partages »).

L'avertissement « fichier public » d'un hébergeur ShareX n'est demandé qu'une fois pour toute la sélection.

Quand tous les liens sont des liens catbox.moe, la bibliothèque propose « Créer un album catbox.moe » : un seul lien
pour tous les fichiers. L'album est anonyme : personne, pas même vous, ne pourra le modifier ni le supprimer ensuite ;
l'app demande avant de le créer.

La copie envoyée (Fireshare, `.sxcu`) est un MP4 H.264 faststart : 1080 de haut au plus (format d'image gardé), 60 fps
au plus, environ 12 Mbit/s en 1080p60 (4 Mbit/s au moins), une piste AAC. Le son est le Mix ; sans Mix, la piste
« Jeu + Voix + Micro », sinon la piste Jeu, sinon pas de son. Elle est fabriquée dans la file des exports, en
priorité minimale, puis supprimée une fois le partage fini. Un screenshot part en PNG tel quel.

Un partage coupé (réseau, arrêt du PC) reprend tout seul, y compris au lancement suivant. Les erreurs passagères
sont réessayées (30 s, 2 min, 10 min, puis toutes les 30 min, 8 essais au plus), les autres passent en échec avec la
raison, dans la langue de l'app.

### Fireshare

Réglages → Partage : adresse du serveur, **jeton d'envoi** (créé dans Fireshare : Settings → Security → Upload
Tokens), et, pour rendre les vidéos publiques, l'identifiant et le mot de passe du compte. « Tester » vérifie le jeton
et le compte, et dit si le serveur accepte les images.

- Le jeton et le mot de passe sont rangés dans le **Gestionnaire d'identification Windows**, jamais dans
  `config.toml` ni dans le journal : `Captuwured/fireshare/token` et `Captuwured/fireshare/password`. La
  fenêtre affiche seulement « enregistré ».
- Une adresse en `http://` est acceptée avec un avertissement : le jeton et le mot de passe passent en clair. Le
  `https` utilise les certificats de Windows : un serveur signé par votre propre autorité marche si elle est installée
  dans Windows.
- Au-delà de 64 Mio, l'envoi se fait par morceaux de 8 Mio et reprend au dernier morceau reçu.
- Le lien n'est copié qu'une fois que Fireshare a la vidéo (interrogé pendant 10 min au plus).
- Visibilité : **privée** par défaut (la vidéo est cachée des listes, le lien marche quand même sans compte), à
  changer par profil (`fireshare_public`) ou au moment de partager (« Fireshare · publique » / « Fireshare · privée »
  dans « Partager vers… »). En « publique », l'app ouvre une session avec le compte et rend la vidéo publique. Avec la
  double authentification, elle reste privée et la notification le dit.
- Un jeu inconnu de Fireshare est renvoyé sans le champ `game`. Un Fireshare trop ancien donne « Mettez Fireshare à
  jour ». Un serveur sans dossier d'images refuse les screenshots (une seule notification).

### Copier pour Discord

« Copier pour Discord » encode une copie qui tient sous la limite de Discord et la met dans le presse-papier comme
fichier : la coller avec `Ctrl+V` dans un salon ou un message privé. Rien n'est envoyé sur le réseau.

- Limite : `discord_limit_mib`, par défaut **20 Mio** (limite gratuite, docs.discord.com, décembre 2026). Les
  réglages proposent aussi 50 (Nitro Basic, boost niveau 2), 100 (boost niveau 3) et 500 Mio (Nitro).
- La copie vise 95 % de la limite. Elle passe en 720p à 30 fps quand le débit manque pour du 1080p à 60 fps ; trop
  longue même ainsi, elle est refusée avant tout encodage (« Trop long pour Discord, coupez-le dans l'éditeur ou
  partagez vers Fireshare »). Si elle dépasse quand même, un second essai part à 85 % du débit.
- Elle reste à côté de l'original, `<nom> (Discord).mp4` (` (2)`… si le nom est pris), et apparaît dans la
  bibliothèque. Un screenshot est copié comme image (en JPEG seulement si le PNG dépasse la limite).

### YouTube

Seulement dans une version compilée avec une clé YouTube (voir « Compiler avec YouTube ») : les versions publiques n'en
ont pas pour l'instant, et n'en montrent rien. Ce qui est gardé et envoyé : `PRIVACY.md` (en anglais).

- **Connecter :** Réglages → Partage → YouTube → « Connecter… ». La page de Google s'ouvre dans votre navigateur :
  laisser cochée la case qui autorise l'envoi. Captuwured reçoit le droit d'envoyer des vidéos, rien d'autre. L'accès
  est gardé dans le Gestionnaire d'identification (`Captuwured/youtube/refresh_token`). « Déconnecter » le rend à
  Google et l'efface.
- **Envoyer :** « Partager vers… » → « YouTube… », un clip à la fois. La fenêtre demande le titre, la description, qui
  peut voir la vidéo (publique, non répertoriée ou privée) et son son : « Jeu, voix et micro » ou « Jeu seul » ; un clip
  qui n'a que le Mix propose « Tout le son du PC ». La dernière visibilité revient, mais jamais « Publique ».
- **Qualité :** la vidéo part à sa taille et à sa qualité, sans réencodage ; seul son son est réuni en une piste. Un
  export de l'éditeur part tel quel.
- Une vidéo ne part jamais toute seule : YouTube n'est ni une destination par défaut, ni une destination de l'envoi
  automatique. Pendant un jeu, le débit est celui du profil de ce jeu.
- Après une coupure ou un redémarrage, l'envoi reprend là où YouTube en était, jamais deux fois. Déconnecté entre-temps,
  la vidéo attend (« Reconnectez-vous ») et repart une fois la connexion revenue. Quand YouTube a tout le fichier, le
  partage ne s'annule plus : supprimer la vidéo sur YouTube. Si YouTube ne confirme jamais une vidéo, Captuwured ne la
  renvoie pas de lui-même : il dit de regarder d'abord la chaîne.
- YouTube refuse une vidéo de plus de 15 minutes sur une chaîne dont le numéro de téléphone n'est pas validé.

### Uploaders ShareX (`.sxcu`) et catbox.moe

- **catbox.moe** est fourni : envoi anonyme, sans compte, fichiers de 200 Mo au plus.
- « Importer un .sxcu… » (Réglages → Partage) montre d'abord le service, l'adresse et les champs envoyés. L'uploader
  est gardé dans `%APPDATA%\Captuwured\uploaders\<nom>.sxcu` **sans ses secrets** : chaque valeur d'en-tête, et
  chaque argument dont le nom contient `key`, `token`, `auth`, `secret`, `pass` ou `hash`, va dans le Gestionnaire
  d'identification (`Captuwured/uploader/<nom>/<champ>`).
- Sous-ensemble pris en charge : `POST` ou `PUT`, corps `MultipartFormData` ou `Binary`, `Headers`, `Arguments`,
  `Parameters`, `URL` et `ErrorMessage` en `{response}` ou `{json:…}` (et `$json:…$`). Le reste (regex, XML, autres
  corps…) est refusé à l'import avec la raison, comme un fichier de plus de 64 Kio, une adresse qui contient un
  identifiant ou le nom `catbox.moe`.
- **Fichier public** : avant le premier envoi vers un uploader, l'app prévient une fois que le fichier devient public
  chez un hébergeur tiers (accord gardé dans `share.public_ok`). Un profil ne peut choisir cet uploader pour l'envoi
  automatique qu'une fois l'avertissement accepté. Retirer un uploader, ou en importer un sous le même nom, efface son
  accord : l'avertissement revient. Un import qui échoue laisse l'ancien uploader et ses secrets intacts.

### Réglages de profil et envoi automatique

Section `[share]` de `config.toml` : `default_destination` (`fireshare`, `discord` ou `sxcu:<nom>`), `fireshare_url`,
`fireshare_user`, `discord_limit_mib`, `upload_limit_mbps` (débit des envois en jeu, 5 Mo/s par défaut), `public_ok`.

Clés de profil (fenêtre Réglages, profil du jeu, groupe « Partage ») :

| Clé | Défaut | Effet |
|---|---|---|
| `upload_auto` | `false` | partager chaque clip sauvegardé |
| `upload_screenshots` | `false` | partager aussi chaque screenshot |
| `share_destination` | celle de `[share]` | destination du profil |
| `upload_when` | `limited` | pendant le jeu : `limited` (débit plafonné), `after_game` (envoi à la fin du jeu), `now` (plein débit) |
| `fireshare_public` | `false` | vidéos Fireshare publiques |
| `share_strip_voice` | `false` | copies sans voix ni micro : la piste Jeu seule ; sans piste Jeu, le partage est refusé |

Le profil d'un média est celui du jeu en cours, sinon celui dont le nom correspond au dossier du média, sinon le
profil par défaut. L'envoi automatique ne vaut que pour les clips et screenshots pris en jeu, jamais pour un rescan
ou un export. `upload_when` ne s'applique qu'aux envois automatiques pendant qu'un jeu est détecté : hors jeu, et pour
tout partage lancé à la main, l'envoi part à plein débit. `after_game` est celui du partage, au moment de la demande :
l'envoi ne démarre qu'une fois le jeu quitté. Le débit d'un envoi qui part suit le profil du **jeu en cours**, à
chaque changement de jeu : plafonné pour `limited`, et pour `after_game` (un envoi lancé n'est jamais mis en pause),
plein débit pour `now`. « Retirer voix/micro » ne s'applique pas à un export de l'éditeur partagé depuis l'éditeur.

## Stream Deck (expérimental)

Un plugin pour le logiciel Stream Deck, version 7.1 ou plus récente, met Captuwured sur les touches d'un Stream Deck
branché au même PC. **Expérimental : il a été écrit sans Stream Deck sous la main**, et testé seulement avec une
imitation de son logiciel. Dites-nous dans une issue ce qui marche et ce qui ne marche pas.

| Touche | Effet |
|---|---|
| Enregistrer un clip | garde les derniers instants ; affiche leur durée pendant l'enregistrement |
| Prendre un screenshot | prend un screenshot du jeu |
| Démarrer ou arrêter l'enregistrement | un point rouge : les derniers instants sont gardés ; maintenir la touche une seconde pour arrêter (un simple appui les perdrait) |
| Dernière capture | l'affiche, et l'ouvre dans Captuwured ; plusieurs touches montrent les précédentes, rangée par rangée |

Une coche dit que le clip ou le screenshot est enregistré, un panneau d'alerte qu'il a échoué. « App fermée » :
Captuwured n'est pas lancé, est trop ancien, ou « Contrôle depuis d'autres appareils » est désactivé (Réglages >
Général). Le plugin parle à l'app par un canal de votre utilisateur Windows : rien ne passe par le réseau.

Pour l'installer, double-cliquer sur `xyz.raidtech.captuwured.streamDeckPlugin`. Pour produire ce fichier, avec
Node 24 ou plus récent :

```powershell
npm --prefix streamdeck ci
npm --prefix streamdeck run pack    # dans streamdeck\dist\
```
