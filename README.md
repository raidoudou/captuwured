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

Le `build.rs` de `clipper-cli` copie les DLL FFmpeg à côté de l'exécutable (`target\<profil>\`) : `target\debug\clipper-cli.exe` se lance donc directement, sans `dev-env.ps1`. Les tests (`cargo test`) ont, eux, besoin du `PATH` défini par `dev-env.ps1`.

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
| `--out DIR` | dossier des clips | `%USERPROFILE%\Videos\Raidtech Clipper` |
| `--clip-key KEYS` | raccourci de sauvegarde | `Alt+F10` |

`--monitor` et `--window-title` s'excluent. Pendant l'enregistrement, `Alt+F10` (ou la touche de `--clip-key`) écrit les
dernières secondes dans le dossier de sortie ; le nom du clip commence par `Desktop` (écran) ou par le titre de la
fenêtre. `Ctrl+C` arrête proprement. Journal détaillé : variable `RUST_LOG` (ex. `$env:RUST_LOG = "info"`).
