# FFmpeg dans Raidtech Clipper

Raidtech Clipper utilise les bibliothèques de [FFmpeg](https://ffmpeg.org/), liées **dynamiquement** : les DLL
installées à côté de `raidtech-clipper.exe` (`avcodec-63.dll`, `avdevice-63.dll`, `avfilter-12.dll`,
`avformat-63.dll`, `avutil-61.dll`, `swresample-7.dll`, `swscale-10.dll`) viennent telles quelles d'un build
public, sans aucune modification.

## Licence

Ce build est configuré avec `--enable-version3` : les bibliothèques FFmpeg sont sous **GNU LGPL version 3 ou
ultérieure** (`libavutil license: LGPL version 3 or later`). Le texte de la licence est dans
`FFmpeg-LGPL-3.0.txt` ; la LGPL v3 complète la GNU GPL v3, dont le texte est dans `LICENSE`.

## Version exacte

| | |
|---|---|
| Version FFmpeg | `n9.1-34-g0cad0744d7` (branche `release/9.1`) |
| Commit des sources | [`0cad0744d7b8346c4100412f72cf338f814862d9`](https://github.com/FFmpeg/FFmpeg/commit/0cad0744d7b8346c4100412f72cf338f814862d9) |
| Build | BtbN FFmpeg-Builds, variante `win64-lgpl-shared-9.1`, release `autobuild-2026-12-11-12-45` |
| Archive | <https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-12-11-12-45/ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-9.1.zip> |
| SHA-256 de l'archive | `95f690395357076a306699f5b13fd20fb0323a74bc0ba7a2d453be481a215a98` |
| Scripts de build | [`FFmpeg-Builds/FFmpeg-Builds` au commit `572b5a81cf03f3b5cee8763e21d8bac1201edf0b`](https://github.com/FFmpeg-Builds/FFmpeg-Builds/tree/572b5a81cf03f3b5cee8763e21d8bac1201edf0b) (anciennement `BtbN/FFmpeg-Builds`) |

## Sources

- Sources de FFmpeg à ce commit :
  <https://github.com/FFmpeg/FFmpeg/archive/0cad0744d7b8346c4100412f72cf338f814862d9.tar.gz>
  (dépôt officiel : <https://git.ffmpeg.org/ffmpeg.git>).
- Les scripts ci-dessus décrivent la configuration exacte (`configure`) et les bibliothèques tierces compilées dans
  les DLL (dav1d, libvpx, libaom, SVT-AV1, opus, etc., chacune sous sa propre licence, compatible LGPL). Les en-têtes
  AMD AMF (licence MIT) y servent à compiler les encodeurs `*_amf` ; Raidtech Clipper n'en distribue aucun lui-même.
- Le code source de Raidtech Clipper (GPL-3.0-or-later) est publié avec le projet.

## Avant une publication

**Bloquant pour la première publication publique :** les DLL contiennent, compilées par BtbN, de nombreuses
bibliothèques tierces (voir les scripts de build) dont les notices de licence ne sont pas encore jointes à
l'installeur. Avant de publier, il faut soit rassembler ces notices, soit construire un FFmpeg plus réduit (seulement
ce que Raidtech Clipper utilise) dont les notices sont connues.

Une publication publique joint aussi à la même release l'archive des sources de FFmpeg au commit ci-dessus et une
copie des scripts de build BtbN à leur commit : les liens de ce fichier peuvent disparaître (les releases datées de
BtbN sont supprimées au bout de quelques semaines).

## Remplacer les DLL

Vous pouvez remplacer les DLL FFmpeg du dossier d'installation par votre propre build de FFmpeg (par exemple
recompilé depuis les sources ci-dessus, modifié ou non), tant qu'il garde la même interface binaire : mêmes noms de
DLL et même version majeure des bibliothèques (FFmpeg 9.1 : `avcodec-63`, `avformat-63`, `avutil-61`, etc.).
L'application les charge au démarrage depuis son dossier ; rien d'autre n'est à modifier.
