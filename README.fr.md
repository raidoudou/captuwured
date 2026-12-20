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

---

Captuwured garde en mémoire les derniers instants de ta partie. Il vient de se passer un truc énorme ? Appuie sur
**`Alt+F10`** et c'est un clip. Pas d'enregistrement à lancer avant, pas de fichiers géants à trier après.

Il démarre tout seul quand un jeu se lance, confie l'encodage à l'encodeur vidéo de ta carte AMD (léger pour tes FPS)
et ne touche jamais au jeu : il capture la fenêtre par Windows, rien n'est injecté.

## ✨ Ce qu'il fait

🎬 **Des clips à la demande.** Un replay buffer qui suit tes jeux : HEVC, H.264 ou AV1, avec le jeu, la voix et le
micro sur des pistes séparées.

📸 **Des screenshots.** En PNG sans perte avec `Alt+F1`, et agrandis ×2, ×3, ×4 pour les plans dignes d'un fond
d'écran.

🗂️ **Une bibliothèque rangée.** Tout est classé par jeu, avec une page par jeu, ses clips, ses screenshots et ses
propres réglages.

✂️ **Un vrai éditeur.** Couper, retirer des morceaux, recadrer, format vertical avec fond flouté, son piste par piste,
looks, fondus, vitesse, texte et logo. Export en MP4, MKV, WebM, GIF ou son seul.

🖼️ **Un éditeur de screenshots.** Recadrer, flouter les pseudos et le chat, ajouter un look ou un texte,
redimensionner, exporter en PNG, JPEG ou WebP.

🚀 **Partager en un clic.** Copier pour Discord (un fichier sous la limite de taille, il suffit de `Ctrl+V`), ton
serveur Fireshare, catbox.moe ou n'importe quel uploader ShareX. Même automatiquement, après chaque partie.

🧩 **Des add-ons.** Une petite boutique gratuite et signée. Le premier arrivé : une destination webhook Discord.

🌍 **En anglais et en français**, thèmes clair et sombre.

## ⬇️ L'installer

1. Télécharge **`Captuwured_x.y.z_x64-setup.exe`** dans la [dernière release](https://github.com/raidoudou/captuwured/releases/latest).
2. Lance-le. Il s'installe pour ton utilisateur, sans droits administrateur.
3. Lance un jeu et joue. Captuwured attend dans la zone de notification.

> **Windows SmartScreen** peut afficher « Windows a protégé votre ordinateur » : l'installateur n'est pas encore
> signé. Clique sur **Informations complémentaires**, puis **Exécuter quand même**. Chaque release donne l'empreinte
> SHA-256 de ses fichiers si tu veux vérifier ton téléchargement.

**Il te faut** Windows 10 22H2 ou Windows 11 (64 bits) et une **carte graphique AMD**. NVIDIA et Intel ne sont pas
encore pris en charge.

## ⌨️ Raccourcis

| | |
|---|---|
| `Alt+F10` | Enregistrer un clip |
| `Alt+F9` | Démarrer ou arrêter le buffer (hors jeu : enregistre l'écran sous la souris) |
| `Alt+F1` | Screenshot |
| `Alt+F2` · `Alt+F3` · `Alt+F5` | Screenshot agrandi ×2 · ×3 · ×4 |

Tous se changent dans Réglages › Raccourcis.

## 📚 Pour aller plus loin

- [Le guide complet](docs/guide.fr.md) : tous les réglages, l'éditeur, le partage, où sont rangés tes fichiers.
- [Compiler depuis les sources](docs/guide.fr.md#compiler) et [construire l'installateur](docs/guide.fr.md#compiler-linstalleur).
- [Créer un add-on](addons/README.md) (en anglais, avec un résumé en français).

## 📄 Licence

Captuwured est un logiciel libre sous [GPL-3.0-or-later](LICENSE). Il utilise une version réduite de
[FFmpeg](https://ffmpeg.org) sous LGPL ; ses sources sont jointes à chaque release. Fait par Raidtech.
