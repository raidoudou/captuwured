<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-title-dark.svg">
    <img src="docs/assets/logo-title-light.svg" alt="CaptUwUred" width="360">
  </picture>
</p>

<p align="center">
  <b>Tes meilleurs moments, gardés après coup.</b><br>
  Un enregistreur de clips de jeu léger pour Windows.
</p>

<p align="center">
  <a href="https://github.com/raidoudou/captuwured/releases/latest"><img src="https://img.shields.io/github/v/release/raidoudou/captuwured?label=t%C3%A9l%C3%A9charger&color=D9667A" alt="Télécharger"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-40262A" alt="Windows 10 | 11">
  <img src="https://img.shields.io/badge/GPU-AMD-40262A" alt="GPU AMD">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-40262A" alt="GPL-3.0"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · Français
</p>

Captuwured garde en mémoire les 30 dernières secondes de ta partie. Quand il se passe quelque chose qui mérite d'être
gardé, appuie sur `Alt+F10` et ces 30 secondes deviennent un MP4 dans ton dossier Vidéos. Tu n'as pas à penser à
lancer l'enregistrement, et tu ne te retrouves pas avec un fichier d'une heure à parcourir.

Il repère tout seul le lancement d'un jeu et commence à enregistrer en mémoire. L'encodage passe par l'encodeur vidéo
matériel de ta carte AMD, ce qui ménage tes FPS. Captuwured lit la fenêtre du jeu par l'API de capture de Windows et
n'injecte rien dans le jeu.

## Ce que tu as

### Des clips

Trente secondes à 60 images par seconde par défaut, dans la définition native du jeu, en HEVC (H.264 et AV1 sont aussi
là). La durée, la définition, les images par seconde, le débit et le codec se règlent, et chaque jeu peut avoir ses
propres réglages. Quand tu quittes un jeu, tu as encore 60 secondes pour garder les derniers instants.

### Un son que tu peux démonter

Chaque clip porte jusqu'à cinq pistes audio : tout ce que tu entendais plus ton micro, le jeu seul, Discord seul, ton
micro seul, et jeu + Discord + micro sans ta musique ni tes notifications. Un lecteur classique joue la première ;
l'éditeur te laisse mélanger les autres.

### Des screenshots

`Alt+F1` enregistre un PNG sans perte de la fenêtre du jeu, sans le curseur. `Alt+F2`, `Alt+F3` et `Alt+F5` prennent
des images deux, trois ou quatre fois plus grandes que ton écran (pour les jeux en fenêtré ou sans bordure), de quoi
faire des fonds d'écran très nets.

### Une bibliothèque rangée par jeu

Chaque jeu a son dossier et sa page, avec ses clips, ses screenshots et ses réglages. Tu peux lui choisir une image,
déplacer des médias d'un jeu à l'autre, filtrer et chercher.

### Un éditeur qui ne touche pas à l'original

Couper, découper et retirer des morceaux, recadrer, passer en vertical (recadré, ou sur un fond flouté) pour les
formats téléphone, régler le volume de chaque piste, égaliser le volume, ajouter des fondus, accélérer ou ralentir un
morceau, afficher un texte, un logo ou le jeu et la date. Export en MP4, MKV, WebM (AV1), GIF animé ou son seul. Tes
retouches sont gardées avec le clip, et le fichier d'origine n'est jamais modifié.

### Un éditeur de screenshots

Recadrer, flouter jusqu'à 16 zones pour cacher des pseudos ou le chat, ajouter un look ou un texte, ramener une image
×2 à la taille de l'écran, exporter en PNG, JPEG ou WebP.

### Le partage

« Copier pour Discord » fait une copie qui tient dans la limite d'envoi de Discord (20 Mio, ou plus si tu as Nitro) et
la met dans le presse-papiers, prête pour `Ctrl+V`. Tu peux aussi envoyer vers ton propre serveur Fireshare, vers
catbox.moe ou vers n'importe quel uploader personnalisé de ShareX. Sélectionne plusieurs clips et partage-les d'un
coup : les liens arrivent ensemble dans le presse-papiers, les fichiers Discord dix par dix. L'envoi peut se faire tout
seul après chaque clip :
tout de suite, à débit limité pendant que tu joues, ou une fois le jeu fermé. Tes jetons et mots de passe restent dans
le Gestionnaire d'identification de Windows.

### Des add-ons

Une petite boutique gratuite et signée, dans l'app. Pour l'instant elle contient un seul add-on, une destination
webhook Discord.

### Langues et thèmes

Anglais ou français, selon la langue de ton Windows, avec des thèmes clairs et sombres.

## Installation

1. Télécharge `Captuwured_x.y.z_x64-setup.exe` dans la [dernière release](https://github.com/raidoudou/captuwured/releases/latest).
2. Lance-le. Il s'installe pour ton utilisateur Windows seulement et ne demande pas de droits administrateur.
3. Lance un jeu. Captuwured attend dans la zone de notification et commence à enregistrer quand il voit le jeu.

L'installateur n'est pas encore signé, donc Windows SmartScreen peut afficher « Windows a protégé votre ordinateur ».
Clique sur « Informations complémentaires », puis « Exécuter quand même ». Chaque release donne l'empreinte SHA-256 de
ses fichiers si tu veux vérifier ton téléchargement avant.

Il te faut Windows 10 22H2 ou Windows 11, en 64 bits, et une carte graphique AMD. Les cartes NVIDIA et Intel ne sont
pas encore prises en charge.

L'app ne se met pas encore à jour toute seule : les nouvelles versions arrivent sur la [page des releases](https://github.com/raidoudou/captuwured/releases).

## Raccourcis

| Touches | Effet |
|---|---|
| `Alt+F10` | Enregistrer un clip |
| `Alt+F9` | Démarrer ou arrêter le buffer (hors jeu, il enregistre l'écran sous la souris) |
| `Alt+F1` | Screenshot |
| `Alt+F2` · `Alt+F3` · `Alt+F5` | Screenshot ×2 · ×3 · ×4 |

Ils se changent dans Réglages › Raccourcis. `Alt+F4` est sauté exprès, puisqu'il ferme les fenêtres.

## Bon à savoir

- Tes clips et screenshots vont dans ton dossier Vidéos, sous `Captuwured\<nom du jeu>\`. Tu peux choisir un autre
  dossier dans les Réglages.
- Un jeu est reconnu grâce à une liste intégrée, aux profils que tu crées, ou parce qu'il remplit l'écran et utilise le
  GPU. Les navigateurs, Discord et les lecteurs vidéo ne comptent jamais. Si un programme est pris pour un jeu par
  erreur, exclus-le dans Réglages › Détection.
- Un petit son te dit qu'un clip ou un screenshot est enregistré, ou que ça a échoué. Tu peux le couper.
- La désinstallation ne supprime jamais tes clips ni tes screenshots. Cocher la case du désinstalleur efface les
  données de l'app (réglages, profils, index de la bibliothèque, miniatures et journaux), rien d'autre.

## Pour aller plus loin

- [Le guide complet](docs/guide.fr.md) détaille chaque réglage, l'éditeur, le partage et l'emplacement de chaque
  fichier.
- [Compiler depuis les sources](docs/guide.fr.md#compiler) et [construire l'installateur](docs/guide.fr.md#compiler-linstalleur).
- [Créer un add-on](addons/README.md) (en anglais, avec un résumé en français).

## Licence

Captuwured est un logiciel libre sous [GPL-3.0-or-later](LICENSE). Il utilise une version réduite de
[FFmpeg](https://ffmpeg.org) sous LGPL ; chaque release contient les sources complètes de cette version. Fait par
Raidtech.
