# Captuwured 0.1.0

English · [Français](#français)

First public release. Captuwured records game clips on Windows the "replay buffer" way: it keeps the last seconds of
the game in memory and writes a clip when you press `Alt+F10`. It captures through Windows.Graphics.Capture, so nothing
is injected into the game.

## Requirements

- Windows 10 22H2 x64 or Windows 11 x64.
- An **AMD graphics card**: the encoders are AMD's (AMF). Other cards are not supported in this version.
- WebView2 (Windows 11 has it; on Windows 10 the installer downloads it from Microsoft if needed).

## Install

Run `Captuwured_0.1.0_x64-setup.exe`. It installs for your user only, without administrator rights, into
`%LOCALAPPDATA%\Captuwured\`.

**The installer is not code-signed.** Windows SmartScreen may show "Windows protected your PC": click "More info",
then "Run anyway". The SHA-256 of the installer is given below so you can check your download.

There is no automatic update of the app yet: new versions are downloaded from the Releases page.

## What it does

- **Clips**: games are detected on their own (known games, or a fullscreen window using the GPU) and the buffer starts
  with them. `Alt+F10` saves a clip, `Alt+F9` starts or stops the buffer (outside a game it records the monitor under
  the mouse). HEVC by default, H.264 and AV1 available; separate audio tracks (game, voice, mic).
- **Screenshots**: `Alt+F1` (lossless PNG), and enlarged screenshots ×2, ×3, ×4 (`Alt+F2`, `Alt+F3`, `Alt+F5`) for
  windowed or borderless games.
- **Library**: clips and screenshots sorted by game, a Games page with one tile per game, its profile and its media.
- **Per-game profiles**: resolution, frame rate, bitrate, codec, tracks, buffer length, sharing.
- **Editor**: trim and cut sections, crop, vertical format with a blurred background, sound per track, looks, fades,
  loudness, speed per section, text and logo overlays. Export to MP4, MKV, WebM (AV1), animated GIF or audio only.
- **Screenshot editor**: crop, blurred zones, looks, overlays, size (½ ⅓ ¼ ×2), export to PNG, JPEG or WebP.
- **Sharing**: Fireshare (your server), Copy for Discord (a copy that fits under Discord's limit, pasted with
  `Ctrl+V`), catbox.moe and ShareX uploaders (`.sxcu`); optional automatic upload per game. Tokens and passwords are
  kept in the Windows Credential Manager.
- **Add-ons store**: signed, free. At launch it offers the **Discord webhook** sharing destination.
- **Languages**: English and French, following Windows at first launch.
- **Themes**: Captuwured light and dark, System light and dark.

## Licences and sources

Captuwured is under GPL-3.0-or-later. It uses FFmpeg 9.1 as a reduced LGPL build (DLLs next to the program, which you
may replace). This release attaches that build (`…-slim.zip`) and its complete sources and recipe
(`…-slim-sources.tar`). The licences of every third-party component are installed in `licenses\`.

## Checksums (SHA-256)

| File | SHA-256 |
|---|---|
| `Captuwured_0.1.0_x64-setup.exe` | `a7ccfaa27d49321566bd3637d39f0315f39d0a8ffd98fd8a91719d4326888651` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim.zip` | `bb314eca28fe4e504e17a48e1ca719d2ce9d834f91feea39c6686c1b380421da` |

---

## Français

Première version publique. Captuwured enregistre des clips de jeu sous Windows à la façon d'un « replay buffer » : il
garde en mémoire les dernières secondes du jeu et écrit un clip quand tu appuies sur `Alt+F10`. La capture passe par
Windows.Graphics.Capture : rien n'est injecté dans le jeu.

### Configuration requise

- Windows 10 22H2 x64 ou Windows 11 x64.
- Une **carte graphique AMD** : les encodeurs sont ceux d'AMD (AMF). Les autres cartes ne sont pas prises en charge
  dans cette version.
- WebView2 (présent sous Windows 11 ; sous Windows 10, l'installateur le télécharge chez Microsoft si besoin).

### Installation

Lance `Captuwured_0.1.0_x64-setup.exe`. Il installe pour ton utilisateur seulement, sans droits administrateur, dans
`%LOCALAPPDATA%\Captuwured\`.

**L'installateur n'est pas signé.** Windows SmartScreen peut afficher « Windows a protégé votre ordinateur » : clique
sur « Informations complémentaires », puis « Exécuter quand même ». L'empreinte SHA-256 de l'installateur est donnée
plus haut pour vérifier ton téléchargement.

L'app ne se met pas encore à jour toute seule : les nouvelles versions se téléchargent sur la page des Releases.

### Ce qu'elle fait

- **Clips** : les jeux sont détectés tout seuls (jeux connus, ou fenêtre plein écran qui utilise le GPU) et le buffer
  démarre avec eux. `Alt+F10` enregistre un clip, `Alt+F9` démarre ou arrête le buffer (hors jeu, il enregistre l'écran
  sous la souris). HEVC par défaut, H.264 et AV1 au choix ; pistes audio séparées (jeu, voix, micro).
- **Screenshots** : `Alt+F1` (PNG sans perte), et screenshots agrandis ×2, ×3, ×4 (`Alt+F2`, `Alt+F3`, `Alt+F5`) pour
  les jeux en fenêtré ou sans bordure.
- **Bibliothèque** : clips et screenshots rangés par jeu, une page Jeux avec une tuile par jeu, son profil et ses médias.
- **Profils par jeu** : définition, images par seconde, débit, codec, pistes, durée du buffer, partage.
- **Éditeur** : couper et retirer des morceaux, recadrer, format vertical avec fond flouté, son piste par piste, looks,
  fondus, volume égalisé, vitesse par morceau, incrustations de texte et de logo. Export en MP4, MKV, WebM (AV1), GIF
  animé ou son seul.
- **Éditeur de screenshots** : recadrage, zones floutées, looks, incrustations, taille (½ ⅓ ¼ ×2), export en PNG, JPEG
  ou WebP.
- **Partage** : Fireshare (ton serveur), Copier pour Discord (une copie sous la limite de Discord, à coller avec
  `Ctrl+V`), catbox.moe et les uploaders ShareX (`.sxcu`) ; envoi automatique par jeu au choix. Jetons et mots de passe
  sont gardés dans le Gestionnaire d'identification de Windows.
- **Boutique d'add-ons** : signée, gratuite. À la sortie, elle propose la destination de partage **Webhook Discord**.
- **Langues** : anglais et français, selon Windows au premier lancement.
- **Thèmes** : Captuwured clair et sombre, Système clair et sombre.

### Licences et sources

Captuwured est sous GPL-3.0-or-later. Il utilise FFmpeg 9.1 dans une version réduite sous LGPL (DLL à côté du
programme, que tu peux remplacer). Cette release joint cette version (`…-slim.zip`) et ses sources complètes avec la
recette (`…-slim-sources.tar`). Les licences de tous les composants tiers sont installées dans `licenses\`.
