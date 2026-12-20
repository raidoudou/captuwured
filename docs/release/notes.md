# Captuwured 0.1.2

English · [Français](#français)

## What's new

- **Automatic updates.** From this version on, Captuwured looks for a new version when it starts and shows a bar at
  the top of the window. "Install and restart" downloads it, checks its signature, installs it and starts the app
  again: no more installer to download by hand. You can also check in Settings > General, or turn the check off there.
- **A welcome tour at first launch.** Five short screens: the language, the shortcuts (you can change them right
  there), where your clips go and how long they are, then a few comfort settings and your theme. You can see it again
  in Settings > General.
- **Exclude a program from detection, from the Games page.** Right-click a game tile, or use the button on the page of
  a game, to stop Captuwured from taking that program for a game. "Undo" brings it back.
- **A larger window**, 1440 × 900 by default (it still fits smaller screens).
- **A smooth transition** when you change theme.
- **Fixes:** the drop-down lists open over their button again (they opened at the top left of the window); selecting
  a clip no longer pushes the library down.

## Install or update

If you have 0.1.0 or 0.1.1, run `Captuwured_0.1.2_x64-setup.exe` over it one last time: your settings, profiles and
library are kept. The next versions will install themselves from the app. It installs for your user only, without
administrator rights, into `%LOCALAPPDATA%\Captuwured\`.

Requirements are unchanged: Windows 10 22H2 x64 or Windows 11 x64, an **AMD graphics card** (AMF encoders), WebView2.

**The installer is not code-signed.** Windows SmartScreen may show "Windows protected your PC": click "More info",
then "Run anyway". Check your download against the SHA-256 below. The updates the app installs itself are signed with
the key of the project, and refused if the signature does not match.

## Licences and sources

Captuwured is under GPL-3.0-or-later. FFmpeg is the same reduced LGPL 9.1 build as in 0.1.0; that build and its
sources are attached to the [0.1.0 release](https://github.com/raidoudou/captuwured/releases/tag/v0.1.0).

## Checksums (SHA-256)

| File | SHA-256 |
|---|---|
| `Captuwured_0.1.2_x64-setup.exe` | `97cd8f3c99724604706d7bca99b478122a63c0670dbada68debdbce21f6584c7` |

---

## Français

### Nouveautés

- **Mises à jour automatiques.** À partir de cette version, Captuwured cherche une nouvelle version au démarrage et
  affiche une barre en haut de la fenêtre. « Installer et redémarrer » la télécharge, vérifie sa signature, l'installe
  et relance l'app : plus besoin de retélécharger l'installateur. Tu peux aussi chercher dans Réglages > Général, ou y
  désactiver la recherche.
- **Une visite d'accueil au premier lancement.** Cinq écrans courts : la langue, les raccourcis (modifiables sur
  place), où vont tes clips et leur durée, puis quelques réglages de confort et ton thème. Tu peux la revoir dans
  Réglages > Général.
- **Exclure un programme de la détection, depuis la page Jeux.** Clic droit sur la tuile d'un jeu, ou le bouton de la
  page d'un jeu, pour que Captuwured ne le prenne plus pour un jeu. « Annuler » le remet.
- **Une fenêtre plus grande**, 1440 × 900 par défaut (elle s'adapte toujours aux petits écrans).
- **Une transition douce** quand tu changes de thème.
- **Corrections :** les listes déroulantes s'ouvrent de nouveau sur leur bouton (elles s'ouvraient en haut à gauche de
  la fenêtre) ; sélectionner un clip ne décale plus la bibliothèque vers le bas.

### Installer ou mettre à jour

Si tu as la 0.1.0 ou la 0.1.1, lance `Captuwured_0.1.2_x64-setup.exe` par-dessus une dernière fois : réglages, profils
et bibliothèque sont gardés. Les versions suivantes s'installeront depuis l'app. Il installe pour ton utilisateur
seulement, sans droits administrateur, dans `%LOCALAPPDATA%\Captuwured\`.

La configuration requise ne change pas : Windows 10 22H2 x64 ou Windows 11 x64, une **carte graphique AMD**
(encodeurs AMF), WebView2.

**L'installateur n'est pas signé.** Windows SmartScreen peut afficher « Windows a protégé votre ordinateur » : clique
sur « Informations complémentaires », puis « Exécuter quand même ». Vérifie ton téléchargement avec l'empreinte
SHA-256 donnée plus haut. Les mises à jour que l'app installe elle-même sont signées avec la clé du projet, et
refusées si la signature ne correspond pas.

### Licences et sources

Captuwured est sous GPL-3.0-or-later. FFmpeg est la même version réduite 9.1 sous LGPL qu'en 0.1.0 ; elle et ses
sources sont jointes à la [release 0.1.0](https://github.com/raidoudou/captuwured/releases/tag/v0.1.0).
