# Captuwured 0.1.3

English · [Français](#français)

## What's new

- **Your evenings, told.** Library > Sessions gives each evening of play its page: the time played, and a timeline of
  your clips and screenshots. "Share the evening" makes an image, a video or a GIF of it, in one of three looks.
- **Recap of the week, the month or the year.** Time played, favorite hour, biggest evening, games and best moments,
  to share the same way.
- **Favorites.** Star a clip or a screenshot (key F) and filter the library on them.
- **Cleaning assistant,** in Settings > Cleanup. It proposes duplicates, old, poor and large files. You choose, they go
  to the Recycle Bin, and your favorites are never proposed.
- **A vertical frame that follows the action.** In the editor, place the frame at several moments of the clip: it glides
  from one position to the next.
- **Export for Discord.** Presets that aim at your Discord limit, edits included, in one compression.
- **NVIDIA and Intel graphics cards, experimental.** Captuwured no longer needs an AMD card. It was made on one and has
  not been tried on a real NVIDIA or Intel card yet: tell us how it goes.
- **Stream Deck plugin, experimental.** Save a clip, take a screenshot, start or stop recording and see your latest
  capture from the keys. The file is attached to this release.
- **Animations** for pages, menus, lists and controls, and while the editor opens. They stay off if
  Windows is set to reduce them.
- **Fixes:** screenshot previews are much faster in the editor; the preview of a look is closer to the export; loudness
  is measured right on clips that were too loud.

The time played is recorded from this version on, on your PC only. You can turn that off, or erase it, in
Settings > General.

## Install or update

From 0.1.2, the app offers this version by itself: click "Install and restart". From 0.1.0 or 0.1.1, or for a first
install, run `Captuwured_0.1.3_x64-setup.exe`. Your settings, profiles and library are kept. It installs for your user
only, without administrator rights, into `%LOCALAPPDATA%\Captuwured\`.

You need Windows 10 22H2 x64 or Windows 11 x64, WebView2, and a graphics card from AMD, NVIDIA (experimental) or Intel
(experimental). If a card gives you trouble, open an issue with the newest file of `%LOCALAPPDATA%\Captuwured\logs\`:
it names the encoder used. Look through it first, since it also holds the names of your games and folders.

**Stream Deck:** with the Stream Deck software 7.1 or newer, double-click `xyz.raidtech.captuwured.streamDeckPlugin`.

**The installer is not code-signed.** Windows SmartScreen may show "Windows protected your PC": click "More info",
then "Run anyway". Check your download against the SHA-256 below. The updates the app installs itself are signed with
the key of the project, and refused if the signature does not match.

## Licences and sources

Captuwured is under GPL-3.0-or-later. This version comes with a new reduced LGPL build of FFmpeg 9.1, which adds the
NVIDIA and Media Foundation encoders. That build and its sources are attached to this release.

## Checksums (SHA-256)

| File | SHA-256 |
|---|---|
| `Captuwured_0.1.3_x64-setup.exe` | `e7859af6566c4d130a6d2804862c89b0227248a8be67148e29a2e62128801ae1` |
| `xyz.raidtech.captuwured.streamDeckPlugin` | `57a529dfe3dd04ad45cc003c1b6f85b2510dd049495519dc5894b1e2b2777f8a` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2.zip` | `39fa05c7ce7c2ba92e16fcc3c8314659b98b620d48a0fc2b40dfab43cbe2c1c3` |
| `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2-sources.tar` | `779a3c29f30d7848781cf962d63f62f48fe02905264c90fdaf92a5b826aaea22` |

---

## Français

### Nouveautés

- **Tes soirées, racontées.** Bibliothèque > Sessions donne à chaque soirée de jeu sa page : le temps joué, et le
  déroulé de tes clips et captures. « Partager la soirée » en fait une image, une vidéo ou un GIF, dans l'un des trois
  styles.
- **Le récap de la semaine, du mois ou de l'année.** Temps joué, heure préférée, plus grosse soirée, jeux et meilleurs
  moments, à partager de la même façon.
- **Des favoris.** Mets une étoile à un clip ou à une capture (touche F) et filtre la bibliothèque dessus.
- **Un assistant de nettoyage,** dans Réglages > Nettoyage. Il propose les doublons, les fichiers anciens, de mauvaise
  qualité ou volumineux. C'est toi qui choisis, ils vont à la Corbeille, et tes favoris ne sont jamais proposés.
- **Un cadre vertical qui suit l'action.** Dans l'éditeur, place le cadre à plusieurs moments du clip : il glisse d'une
  position à l'autre.
- **L'export pour Discord.** Des préréglages qui visent ta limite Discord, retouches comprises, en une seule
  compression.
- **Les cartes graphiques NVIDIA et Intel, expérimental.** Captuwured n'a plus besoin d'une carte AMD. Il a été fait sur
  une AMD et n'a pas encore été essayé sur une vraie carte NVIDIA ou Intel : dis-nous comment ça se passe.
- **Un plugin Stream Deck, expérimental.** Enregistre un clip, prends un screenshot, démarre ou arrête l'enregistrement
  et vois ta dernière capture depuis les touches. Le fichier est joint à cette release.
- **Des animations** pour les pages, les menus, les listes et les boutons, et pendant l'ouverture de
  l'éditeur. Elles restent coupées si Windows est réglé pour les réduire.
- **Corrections :** les aperçus de l'éditeur de screenshots sont bien plus rapides ; l'aperçu d'un look est plus proche
  de l'export ; le volume est bien mesuré sur les clips trop forts.

Le temps joué est enregistré à partir de cette version, sur ton PC seulement. Tu peux couper cet enregistrement, ou
l'effacer, dans Réglages > Général.

### Installer ou mettre à jour

Depuis la 0.1.2, l'app te propose cette version toute seule : clique sur « Installer et redémarrer ». Depuis la 0.1.0 ou
la 0.1.1, ou pour une première installation, lance `Captuwured_0.1.3_x64-setup.exe`. Réglages, profils et bibliothèque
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

Captuwured est sous GPL-3.0-or-later. Cette version embarque une nouvelle version réduite de FFmpeg 9.1 sous LGPL, qui
ajoute les encodeurs NVIDIA et Media Foundation. Elle et ses sources sont jointes à cette release.
