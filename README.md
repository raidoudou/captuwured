# Raidtech Clipper

Enregistreur de clips de jeu pour Windows, façon « replay buffer » : il capture l'écran ou la fenêtre du jeu via Windows.Graphics.Capture (aucune injection dans le jeu), encode en continu avec l'encodeur matériel AMD (AMF, HEVC par défaut), garde les dernières secondes en mémoire et écrit un clip MP4 dès qu'on appuie sur le raccourci (`Alt+F10` par défaut).

Licence : GPL-3.0 (voir `LICENSE`). FFmpeg est utilisé en build LGPL partagé (DLL).

## Compiler

Prérequis : Windows 10/11 x64, Rust stable (≥ 1.100), [scoop](https://scoop.sh), un GPU AMD pour les encodeurs AMF.

Versions utilisées : FFmpeg **9.1** (build BtbN `win64-lgpl-shared`) avec la crate `ffmpeg-next` **9.1.0** (`ffmpeg-sys-next` 9.1.1), qui prend en charge FFmpeg 9.1.

1. Installer LLVM (libclang, nécessaire à bindgen pour `ffmpeg-sys-next`) :

   ```powershell
   scoop install llvm
   ```

2. Télécharger FFmpeg dans `third_party/ffmpeg/` (une seule fois ; `-Force` pour réinstaller) :

   ```powershell
   .\scripts\setup-ffmpeg.ps1
   ```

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

L'app (Tauri 2 + Svelte) est dans `app/` : le front Vite dans `app/src/`, la crate Rust `raidtech-clipper` dans `app/src-tauri/`. Prérequis en plus de ceux ci-dessus : Node.js ≥ 22 avec npm (vérifiés par `dev-env.ps1`) et WebView2 (présent sous Windows 11). Le CLI Tauri n'est pas à installer : il vient des dépendances npm (`@tauri-apps/cli`).

```powershell
. .\scripts\dev-env.ps1
cd app
npm ci
npm run tauri dev
```

Autres commandes, depuis `app/` : `npm run dev` (front seul dans un navigateur, sur `http://localhost:1420`), `npm run check` (types, `svelte-check`), `npm test` (Vitest), `npm run build` (front dans `app/dist/`). `cargo build -p raidtech-clipper` compile l'exécutable de l'app depuis la racine.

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
| `--out DIR` | racine de la bibliothèque : les clips vont dans `DIR\<nom>\` | `%USERPROFILE%\Videos\Raidtech Clipper` |
| `--clip-key KEYS` | raccourci de sauvegarde | `Alt+F10` |

`--monitor` et `--window-title` s'excluent. Pendant l'enregistrement, `Alt+F10` (ou la touche de `--clip-key`) écrit les
dernières secondes dans `<racine>\<nom>\<nom> AAAA-MM-JJ HH-MM-SS.mp4`, où `<nom>` est `Bureau` pour un écran et le
titre de la fenêtre pour `--window-title` (depuis le Plan 3 : avant, les clips allaient directement dans `--out` et
commençaient par `Desktop`). `Ctrl+C` arrête proprement. Journal détaillé : variable `RUST_LOG`
(ex. `$env:RUST_LOG = "info"`).

Ces options ne s'emploient que sans sous-commande ; les sous-commandes (`daemon`, `screenshot`, `games`, `detect`) sont
décrites plus bas.

### Audio

Chaque clip contient, après la vidéo, jusqu'à cinq pistes audio AAC 48 kHz stéréo, toujours dans cet ordre (une piste
absente fait remonter les suivantes) :

| # | Piste | `--tracks` | Contenu |
|---|---|---|---|
| 1 | Mix | `mix` | tout ce que vous entendez (le système sauf Raidtech Clipper) + le micro ; seule piste lue par défaut |
| 2 | Jeu | `game` | le processus du jeu et ses enfants |
| 3 | Voix | `voice` | Discord (`Discord.exe`, `DiscordPTB.exe` ou `DiscordCanary.exe`, lancé avant l'enregistrement) |
| 4 | Micro | `mic` | le micro par défaut de Windows (rouvert sur le nouveau micro par défaut s'il change) |
| 5 | Jeu + Voix + Micro | `gvm` | jeu, voix et micro mélangés, sans les autres sons du PC (musique, notifications) |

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
`%APPDATA%\Raidtech Clipper` (tests). `daemon` et `detect` s'arrêtent avec `Ctrl+C`.

Au démarrage, `daemon` affiche le chemin de `config.toml`, le dossier des profils, la bibliothèque et les trois
raccourcis, puis une ligne horodatée par événement : jeu lancé ou arrêté, buffer démarré (taille, fps, codec, débit,
pistes) ou arrêté (et pourquoi), clip ou screenshot enregistré (chemin, temps), avertissements (dont
« HDR non pris en charge en V1 ») et erreurs.

`detect` attend environ 2 s avant sa première ligne (le temps de mesurer l'utilisation 3D d'une fenêtre inconnue), puis affiche
chaque seconde : l'exécutable et le PID de la fenêtre au premier plan, si elle couvre son écran, le verdict (jeu connu,
pas un jeu, candidat), l'utilisation 3D, la décision et le jeu courant.

### Détection et buffer

- Un exécutable connu (jeu intégré, voir `games list`, ou jeu avec un profil) est un jeu, même fenêtré.
- Une autre fenêtre est un jeu si elle couvre tout son écran (plein écran ou sans bordure) et utilise le moteur 3D du
  GPU. Navigateurs, Discord, lecteurs vidéo, explorateur… ne le sont jamais (liste intégrée, plus
  `[detection] exclude` de `config.toml`).
- Aucun handle n'est ouvert sur le processus du jeu, rien n'y est injecté.
- Jeu détecté : le buffer démarre avec le profil du jeu (`auto_buffer = true`). Jeu quitté : le buffer s'arrête, mais
  reste sauvegardable 60 s (`Alt+F10`).
- `Alt+F9` démarre ou arrête le buffer ; sans jeu, il enregistre l'écran sous la souris dans le dossier `Bureau`.
- `Alt+F1` : en jeu, screenshot de la fenêtre du jeu (agrandi si le profil a `hotsampling = true`) ; hors jeu, de
  l'écran sous la souris. PNG sans perte, curseur jamais dessiné.

Fichiers : `%USERPROFILE%\Videos\Raidtech Clipper\<Jeu>\<Jeu> AAAA-MM-JJ HH-MM-SS.mp4|png` (` (2)`… si le nom est
pris), `<Jeu>` = `Bureau` hors jeu. La racine se change avec `library_dir` dans `config.toml`.

### Raccourcis

| Action | Défaut | Clé de `[hotkeys]` |
|---|---|---|
| Enregistrer un clip | `Alt+F10` | `clip` |
| Screenshot | `Alt+F1` | `screenshot` |
| Démarrer / arrêter le buffer | `Alt+F9` | `toggle_buffer` |

Si une combinaison est déjà prise par un autre programme, le daemon refuse de démarrer et le dit : en choisir une autre
dans `config.toml`, par exemple `screenshot = "Ctrl+Alt+F1"` (modificateurs `Ctrl`, `Alt`, `Shift`, `Win`, touches
`F1` à `F24`, lettres, chiffres).

### Réglages et profils

- `%APPDATA%\Raidtech Clipper\config.toml` : réglages généraux et profil par défaut `[profile]`. Écrit avec ses
  commentaires au premier lancement. S'il est invalide, le daemon ne démarre pas et indique la ligne et la colonne.
- `%APPDATA%\Raidtech Clipper\profiles\<exe>.toml` : un fichier par jeu, qui ne contient que ce qui change par rapport à
  `[profile]`. Un profil invalide (clé mal écrite, valeur hors limites) est ignoré avec un avertissement qui nomme le
  fichier et la clé. Un profil ajouté pendant que le daemon tourne est pris en compte dans la seconde.

Exemple, `profiles\StarCitizen.toml` :

```toml
exe = "StarCitizen.exe"
name = "Star Citizen"
fps = 120
codec = "av1"
resolution = "1440p"     # native, 720p, 1080p, 1440p, 2160p (jamais d'agrandissement)
hotsampling = true       # screenshots agrandis (jeu fenêtré ou sans bordure)
hotsampling_factor = 2   # 2 à 4
```

Clés d'un profil : `auto_buffer`, `buffer_seconds`, `resolution`, `fps`, `bitrate_mbps` (`"auto"` ou un nombre),
`codec`, `tracks`, `mic`, `voice`, `hotsampling`, `hotsampling_factor` (voir les commentaires de `config.toml`).
