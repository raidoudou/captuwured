# Captuwured 0.1.6

English · [Français](#français)

## What's new

- **A buffer that stays on.** Turn it on with `Alt+F9` and it stays on until you turn it off, even after the app or the PC
  restarts (tick "Start with Windows" for the PC). Each game is recorded into its own folder, and the screen between games.
- **Fewer lost moments.** The buffer can still be saved for 60 seconds after it is turned off, after the game window changes
  its size, or after another program takes its place. A recording that fails starts again by itself, and so does the
  buffer when the PC wakes up. A clip that cannot be written goes to `Videos\Captuwured`, or is tried again for 10
  minutes. The app warns you when the disk is almost full.
- **Better game detection.** Overlays and the tools sold on Steam are no longer taken for games. Games installed by Steam or
  Epic Games are recognized even in a window. If the app still gets it wrong, click "Not a game" in the notification.
- **The game in the notifications.** Its name and icon show when the buffer starts and when a clip or a screenshot is saved.
- **Your audio devices.** Settings › Recording lets you choose the microphone recorded and the output your clips play on.
- **Library.** Undo a deletion with "Undo" or `Ctrl+Z`, copy files with `Ctrl+C`, and show every game in one list. The search
  looks in the names of the games too, and the order you chose is remembered.
- **Editor.** The arrows move by one frame (one second with `Shift`), the timeline zooms with `Ctrl` and the wheel, and you
  can save your own export presets from the export panel.
- **Fixes.** Typing in an open drop-down no longer edits the clip, Space ticks a checkbox instead of playing the clip, and
  "Show in library" works from the page of a game or of a session.

## Install or update

From 0.1.2 or later, the app offers this version by itself: click "Install and restart". From 0.1.0 or 0.1.1, or for a first
install, run `Captuwured_0.1.6_x64-setup.exe`. Your settings, profiles and library are kept. It installs for your user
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
| `Captuwured_0.1.6_x64-setup.exe` | `8fe63278691344f2d2e0fa10ee9835bf6d1e3812929dd801073cb77014632116` |
| `xyz.raidtech.captuwured.streamDeckPlugin` | `1285a8e659320a4a21330370e62cb410ad1a83a2b395cc22a102657335e6ae09` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2.zip` | `39fa05c7ce7c2ba92e16fcc3c8314659b98b620d48a0fc2b40dfab43cbe2c1c3` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2-sources.tar` | `779a3c29f30d7848781cf962d63f62f48fe02905264c90fdaf92a5b826aaea22` |

---

## Français

### Nouveautés

- **Un buffer qui reste allumé.** Allume-le avec `Alt+F9` et il reste allumé jusqu'à ce que tu l'éteignes, même après un
  redémarrage de l'app ou du PC (coche « Démarrer avec Windows » pour le PC). Chaque jeu est enregistré dans son dossier,
  et l'écran entre deux jeux.
- **Moins de moments perdus.** Le buffer peut encore être enregistré pendant 60 secondes après son arrêt, après un
  changement de taille de la fenêtre du jeu, ou quand un autre programme prend sa place. Un enregistrement qui échoue
  repart tout seul, et le buffer aussi quand le PC sort de veille. Un clip impossible à écrire va dans
  `Vidéos\Captuwured`, ou est retenté pendant 10 minutes. L'app prévient quand le disque est presque plein.
- **Une meilleure détection des jeux.** Les overlays et les outils vendus sur Steam ne sont plus pris pour des jeux. Les
  jeux installés par Steam ou Epic Games sont reconnus même en fenêtre. Si l'app se trompe encore, clique sur
  « Ce n'est pas un jeu » dans la notification.
- **Le jeu dans les notifications.** Son nom et son icône s'affichent quand le buffer démarre et quand un clip ou une
  capture est enregistré.
- **Tes périphériques audio.** Réglages › Enregistrement permet de choisir le micro enregistré et la sortie où tes clips
  sont lus.
- **Bibliothèque.** Annule une suppression avec « Annuler » ou `Ctrl+Z`, copie des fichiers avec `Ctrl+C`, et affiche tous
  les jeux dans une seule liste. La recherche regarde aussi dans les noms des jeux, et l'ordre choisi est gardé.
- **Éditeur.** Les flèches avancent d'une image (d'une seconde avec `Maj`), la timeline se zoome avec `Ctrl` et la molette,
  et tu peux enregistrer tes propres préréglages depuis le panneau d'export.
- **Corrections.** Taper dans une liste déroulante ouverte ne modifie plus le clip, Espace coche une case au lieu de lancer
  la lecture, et « Afficher dans la bibliothèque » marche depuis la page d'un jeu ou d'une session.

### Installer ou mettre à jour

Depuis la 0.1.2 ou une version plus récente, l'app te propose cette version toute seule : clique sur « Installer et redémarrer ». Depuis la 0.1.0 ou
la 0.1.1, ou pour une première installation, lance `Captuwured_0.1.6_x64-setup.exe`. Réglages, profils et bibliothèque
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
