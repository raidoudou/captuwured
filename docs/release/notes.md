# Captuwured 0.1.1

English · [Français](#français)

## What's new

- **Share several clips at once.** Select clips or screenshots in the library, then "Share (n)" (or `P`) or
  "Share to…". Each one is uploaded as if shared alone, but you get one notification when they are all done, and
  every link lands on the clipboard together, one per line.
- **Discord, ten at a time.** A Discord message takes at most 10 files, so "Copy for Discord" on a selection puts the
  first 10 on the clipboard. Paste them in one message, then click "Copy files 11–20 of n" in the library for the
  next ones.
- **catbox.moe albums.** When every link of a selection is a catbox.moe link, the library offers to make an album: one
  link for all the files. The album is anonymous, so nobody can edit or delete it afterwards; the app asks first.
- **Shorter buffer by default: 30 seconds** instead of 2 minutes. This only changes new installs: if you already have a
  `config.toml`, it keeps your value. You can change it per game in the profile.

## Install or update

Run `Captuwured_0.1.1_x64-setup.exe` over the previous version: your settings, profiles and library are kept. It
installs for your user only, without administrator rights, into `%LOCALAPPDATA%\Captuwured\`.

Requirements are unchanged: Windows 10 22H2 x64 or Windows 11 x64, an **AMD graphics card** (AMF encoders), WebView2.

**The installer is not code-signed.** Windows SmartScreen may show "Windows protected your PC": click "More info",
then "Run anyway". Check your download against the SHA-256 below.

## Licences and sources

Captuwured is under GPL-3.0-or-later. FFmpeg is the same reduced LGPL 9.1 build as in 0.1.0; that build and its
sources are attached to the [0.1.0 release](https://github.com/raidoudou/captuwured/releases/tag/v0.1.0).

## Checksums (SHA-256)

| File | SHA-256 |
|---|---|
| `Captuwured_0.1.1_x64-setup.exe` | `6a5eaf995717729edaa8c83899f0464ce8b2d55341527595fa56668614dfd1a9` |

---

## Français

### Nouveautés

- **Partager plusieurs clips d'un coup.** Sélectionne des clips ou des screenshots dans la bibliothèque, puis
  « Partager (n) » (ou `P`) ou « Partager vers… ». Chacun est envoyé comme s'il était partagé seul, mais tu n'as
  qu'une notification quand tout est fini, et tous les liens arrivent ensemble dans le presse-papiers, un par ligne.
- **Discord, dix par dix.** Un message Discord prend 10 fichiers au plus : « Copier pour Discord » sur une sélection
  met les 10 premiers dans le presse-papiers. Colle-les dans un message, puis clique sur « Copier les fichiers 11 à 20
  sur n » dans la bibliothèque pour les suivants.
- **Albums catbox.moe.** Quand tous les liens d'une sélection sont des liens catbox.moe, la bibliothèque propose d'en
  faire un album : un seul lien pour tous les fichiers. L'album est anonyme, personne ne pourra le modifier ni le
  supprimer ensuite ; l'app demande avant.
- **Buffer plus court par défaut : 30 secondes** au lieu de 2 minutes. Ça ne change que les nouvelles installations :
  si tu as déjà un `config.toml`, ta valeur est gardée. Tu peux la changer par jeu dans le profil.

### Installer ou mettre à jour

Lance `Captuwured_0.1.1_x64-setup.exe` par-dessus la version précédente : réglages, profils et bibliothèque sont
gardés. Il installe pour ton utilisateur seulement, sans droits administrateur, dans `%LOCALAPPDATA%\Captuwured\`.

La configuration requise ne change pas : Windows 10 22H2 x64 ou Windows 11 x64, une **carte graphique AMD**
(encodeurs AMF), WebView2.

**L'installateur n'est pas signé.** Windows SmartScreen peut afficher « Windows a protégé votre ordinateur » : clique
sur « Informations complémentaires », puis « Exécuter quand même ». Vérifie ton téléchargement avec l'empreinte
SHA-256 donnée plus haut.

### Licences et sources

Captuwured est sous GPL-3.0-or-later. FFmpeg est la même version réduite 9.1 sous LGPL qu'en 0.1.0 ; elle et ses
sources sont jointes à la [release 0.1.0](https://github.com/raidoudou/captuwured/releases/tag/v0.1.0).
