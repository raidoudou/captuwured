# Captuwured 0.1.7

English · [Français](#français)

## What's new

- **Smoother videos.** About one picture in five could be repeated in a 60 fps recording, even when the game ran faster.
  This is fixed.
- **H.264 and AV1 on AMD cards.** At high resolutions, the encoder could fall behind while a game was running and lose
  pictures. It now keeps up, for a barely visible difference in quality. HEVC recordings and exports do not change.
- **Memory of AMD cards.** Each restart of the buffer kept about 260 MB of the card's memory until the app was closed. A
  stopped recording now gives it all back.
- **Replace the original.** When you export a clip as MP4, or a screenshot as PNG, you can turn on "Replace the original":
  the original goes to the Recycle Bin and the export takes its name and its place in the library. It is off by default.

## Install or update

From 0.1.2 or later, the app offers this version by itself: click "Install and restart". From 0.1.0 or 0.1.1, or for a first
install, run `Captuwured_0.1.7_x64-setup.exe`. Your settings, profiles and library are kept. It installs for your user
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
| `Captuwured_0.1.7_x64-setup.exe` | `bf8ef1c293bc97893c173646d35ef243c6a9676a1544d06b9e2c1d0f21d4aca7` |
| `xyz.raidtech.captuwured.streamDeckPlugin` | `7e08c30ebc5758c498a153df84e7e437034433c6c3ca9812a35aafd439a99837` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2.zip` | `39fa05c7ce7c2ba92e16fcc3c8314659b98b620d48a0fc2b40dfab43cbe2c1c3` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2-sources.tar` | `779a3c29f30d7848781cf962d63f62f48fe02905264c90fdaf92a5b826aaea22` |

---

## Français

### Nouveautés

- **Des vidéos plus fluides.** Environ une image sur cinq pouvait être répétée dans un enregistrement à 60 images par
  seconde, même quand le jeu tournait plus vite. C'est corrigé.
- **H.264 et AV1 sur les cartes AMD.** En haute résolution, l'encodeur pouvait prendre du retard pendant qu'un jeu tournait
  et perdre des images. Il suit maintenant, pour une différence de qualité à peine visible. Les enregistrements en HEVC et
  les exports ne changent pas.
- **Mémoire des cartes AMD.** Chaque redémarrage du buffer gardait environ 260 Mo de la mémoire de la carte jusqu'à la
  fermeture de l'app. Un enregistrement arrêté rend maintenant tout.
- **Remplacer l'original.** Quand tu exportes un clip en MP4, ou une capture en PNG, tu peux activer « Remplacer
  l'original » : l'original va dans la Corbeille, et l'export prend son nom et sa place dans la bibliothèque. C'est
  désactivé par défaut.

### Installer ou mettre à jour

Depuis la 0.1.2 ou une version plus récente, l'app te propose cette version toute seule : clique sur « Installer et redémarrer ». Depuis la 0.1.0 ou
la 0.1.1, ou pour une première installation, lance `Captuwured_0.1.7_x64-setup.exe`. Réglages, profils et bibliothèque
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
