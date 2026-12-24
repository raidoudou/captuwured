# Captuwured 0.1.4

English · [Français](#français)

## What's new

- **Enlarged screenshots from another device.** A program linked to Captuwured on your PC can now ask for a screenshot 2, 3
  or 4 times larger than the screen, as Alt+F2, Alt+F3 and Alt+F5 do. It is of the game even if touching the other screen
  took the focus away. The Captuwured Edge for Raidtech Edge has the buttons from its version 1.1.0.
- **It says when a game does not follow.** If the game cannot be enlarged, you get a normal screenshot and the other device
  tells you so. The game has to be windowed or borderless.
- **Fix:** the name of some games (Space Marine 2 for example) came with stray text after it.

## Install or update

From 0.1.2 or 0.1.3, the app offers this version by itself: click "Install and restart". From 0.1.0 or 0.1.1, or for a first
install, run `Captuwured_0.1.4_x64-setup.exe`. Your settings, profiles and library are kept. It installs for your user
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
| `Captuwured_0.1.4_x64-setup.exe` | `616e96b40b444147b43abbeb200d3e6edf882db41eedfa58605828efb7de05ba` |
| `xyz.raidtech.captuwured.streamDeckPlugin` | `9816d0831b92d9dc1d480871873033bcfd12edc17603f6a88bdc0213c875dce4` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2.zip` | `39fa05c7ce7c2ba92e16fcc3c8314659b98b620d48a0fc2b40dfab43cbe2c1c3` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2-sources.tar` | `779a3c29f30d7848781cf962d63f62f48fe02905264c90fdaf92a5b826aaea22` |

---

## Français

### Nouveautés

- **Les captures agrandies depuis un autre appareil.** Un programme relié à Captuwured sur ton PC peut maintenant demander
  une capture 2, 3 ou 4 fois plus grande que l'écran, comme le font Alt+F2, Alt+F3 et Alt+F5. C'est bien le jeu qui est
  pris, même si toucher l'autre écran lui a fait perdre le focus. L'Edge Captuwured de Raidtech Edge a les boutons à
  partir de sa version 1.1.0.
- **Il dit quand un jeu ne suit pas.** Si le jeu ne peut pas être agrandi, tu as une capture normale, et l'autre appareil
  te le signale. Le jeu doit être en fenêtre ou en plein écran sans bordure.
- **Correction :** le nom de certains jeux (Space Marine 2 par exemple) était suivi de texte parasite.

### Installer ou mettre à jour

Depuis la 0.1.2 ou la 0.1.3, l'app te propose cette version toute seule : clique sur « Installer et redémarrer ». Depuis la 0.1.0 ou
la 0.1.1, ou pour une première installation, lance `Captuwured_0.1.4_x64-setup.exe`. Réglages, profils et bibliothèque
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
