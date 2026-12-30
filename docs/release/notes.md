# Captuwured 0.1.5

English · [Français](#français)

## What's new

- **Fix: clips piling up on a slow disk.** On a hard disk, a long clip takes several seconds to write and nothing told you
  so. Pressing the shortcut again wrote more clips at the same time, for minutes. Now "Saving the clip…" shows after half
  a second, clips are written one at a time, and pressing again within 10 seconds while the clip is being written does
  not save it twice.
- **Fewer cards.** The same message shown again replaces its card instead of stacking.
- **Play sessions.** A cleanup no longer hides new captures from the announcement of a session, nor announces it twice. A
  renamed copy no longer counts as one more capture, a game that starts keeps its play time, and "Back" returns to where
  the list was.
- **A copy of the library index before it changes.** When a new version has to convert the index, the old one is kept
  beside it.
- **A diagnostic to copy.** Settings › General › Diagnostic copies the version, your graphics cards and the encoders tried,
  ready to paste in a problem report. Nothing is sent.
- **An Anti-UwU mode.** Settings › General › Anti-UwU mode makes the app call itself CaptuuuRed. Off by default.

## Install or update

From 0.1.2 or later, the app offers this version by itself: click "Install and restart". From 0.1.0 or 0.1.1, or for a first
install, run `Captuwured_0.1.5_x64-setup.exe`. Your settings, profiles and library are kept. It installs for your user
only, without administrator rights, into `%LOCALAPPDATA%\Captuwured\`.

You need Windows 10 22H2 x64 or Windows 11 x64, WebView2, and a graphics card from AMD, NVIDIA (experimental) or Intel
(experimental). If a card gives you trouble, open an issue with the newest file of `%LOCALAPPDATA%\Captuwured\logs\`:
it names the encoder used. Look through it first, since it also holds the names of your games and folders.

**Stream Deck:** with the Stream Deck software 7.1 or newer, double-click `xyz.raidtech.captuwured.streamDeckPlugin`.

**The installer is not code-signed.** Windows SmartScreen may show "Windows protected your PC": click "More info",
then "Run anyway". Check your download against the SHA-256 below. The updates the app installs itself are signed with
the key of the project, and refused if the signature does not match.

## Licences and sources

Captuwured is under GPL-3.0-or-later. This version comes with the same reduced LGPL build of FFmpeg 9.1 as
0.1.3. That build and its sources are attached to the
[0.1.3 release](https://github.com/raidoudou/captuwured/releases/tag/v0.1.3).

## Checksums (SHA-256)

| File | SHA-256 |
|---|---|
| `Captuwured_0.1.5_x64-setup.exe` | `bf6ad263e7d89a2b27b76e324878a4c6fe375b597016c9e9929671614f5acc96` |
| `xyz.raidtech.captuwured.streamDeckPlugin` | `d3cf1259d2d1ffd874db789419c4658ff052b23d6aff96e12126a1f29a30b028` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2.zip` | `39fa05c7ce7c2ba92e16fcc3c8314659b98b620d48a0fc2b40dfab43cbe2c1c3` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2-sources.tar` | `779a3c29f30d7848781cf962d63f62f48fe02905264c90fdaf92a5b826aaea22` |

---

## Français

### Nouveautés

- **Correction : les clips qui s'accumulent sur un disque lent.** Sur un disque dur, un long clip met plusieurs secondes à
  s'écrire, et rien ne le disait. Rappuyer sur le raccourci écrivait d'autres clips en même temps, pendant des minutes.
  Maintenant « Enregistrement du clip… » s'affiche au bout d'une demi-seconde, les clips s'écrivent un par un, et rappuyer
  dans les 10 secondes pendant que le clip s'écrit ne l'enregistre pas deux fois.
- **Moins de cartes.** Un même message répété remplace sa carte au lieu de s'empiler.
- **Sessions de jeu.** Un nettoyage ne cache plus les nouvelles captures dans l'annonce d'une session, et ne la fait plus
  annoncer deux fois. Une copie renommée ne compte plus comme une capture de plus, un jeu qui démarre garde son temps de
  jeu, et « Retour » revient à l'endroit où était la liste.
- **Une copie de l'index de la bibliothèque avant qu'il change.** Quand une nouvelle version doit convertir l'index,
  l'ancien est gardé à côté.
- **Un diagnostic à copier.** Réglages › Général › Diagnostic copie la version, tes cartes graphiques et les encodeurs
  essayés, prêts à coller dans un signalement de problème. Rien n'est envoyé.
- **Un mode anti-UwU.** Réglages › Général › Mode anti-UwU : l'app s'appelle CaptuuuRed. Désactivé par défaut.

### Installer ou mettre à jour

Depuis la 0.1.2 ou une version plus récente, l'app te propose cette version toute seule : clique sur « Installer et redémarrer ». Depuis la 0.1.0 ou
la 0.1.1, ou pour une première installation, lance `Captuwured_0.1.5_x64-setup.exe`. Réglages, profils et bibliothèque
sont gardés. Il installe pour ton utilisateur seulement, sans droits administrateur, dans
`%LOCALAPPDATA%\Captuwured\`.

Il faut Windows 10 22H2 x64 ou Windows 11 x64, WebView2, et une carte graphique AMD, NVIDIA (expérimental) ou Intel
(expérimental). Si ta carte pose problème, ouvre une issue avec le fichier le plus récent de
`%LOCALAPPDATA%\Captuwured\logs\` : il nomme l'encodeur utilisé. Relis-le avant, car il contient aussi les noms de tes
jeux et de tes dossiers.

**Stream Deck :** avec le logiciel Stream Deck 7.1 ou plus récent, double-clique sur
`xyz.raidtech.captuwured.streamDeckPlugin`.

**L'installateur n'est pas signé.** Windows SmartScreen peut afficher « Windows a protégé votre ordinateur » : clique
sur « Informations complémentaires », puis « Exécuter quand même ». Vérifie ton téléchargement avec l'empreinte
SHA-256 donnée plus haut. Les mises à jour que l'app installe elle-même sont signées avec la clé du projet, et
refusées si la signature ne correspond pas.

### Licences et sources

Captuwured est sous GPL-3.0-or-later. Cette version embarque la même version réduite de FFmpeg 9.1 sous LGPL que la
0.1.3. Elle et ses sources sont jointes à la
[release 0.1.3](https://github.com/raidoudou/captuwured/releases/tag/v0.1.3).
