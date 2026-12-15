# FFmpeg dans Raidtech Clipper

Raidtech Clipper utilise les bibliothèques de [FFmpeg](https://ffmpeg.org/), liées **dynamiquement** : ce sont les DLL
installées à côté de `raidtech-clipper.exe` (`avcodec-63.dll`, `avfilter-12.dll`, `avformat-63.dll`, `avutil-61.dll`,
`swresample-7.dll`, `swscale-10.dll`).

Le projet les compile lui-même, sans modifier les sources de FFmpeg, en version **réduite** : elles ne contiennent que
ce que l'app utilise. Elles comprennent les encodeurs AMD AMF, l'encodeur AAC, et le décodage H.264, HEVC et AV1 pour
les miniatures et l'éditeur, et les quelques filtres de l'éditeur (coupe, rognage, mise à l'échelle, volume et mixage
du son, fond flou du format vertical : `split`, `avgblur`, `overlay`, `setsar`). Le flou utilise `avgblur` (licence
MIT, appliqué deux fois) et non `boxblur`, qui exige une build GPL. S'y ajoutent les autres formats d'export : les
conteneurs Matroska (MKV), WebM et GIF à côté du MP4, l'encodeur audio Opus (libopus) pour le WebM, l'encodeur GIF et
ses filtres (`fps`, `palettegen`, `paletteuse`), et l'encodeur WebP (libwebp) pour les screenshots. La recette complète
est dans le dossier `scripts/ffmpeg/` des sources de Raidtech Clipper : `Dockerfile`, `build.sh`, et `sources.txt` qui
donne les archives et leurs empreintes. La compilation est reproductible : la même recette redonne des fichiers identiques au bit près.

## Licences

- **FFmpeg** : GNU LGPL **version 2.1 ou ultérieure** (`FFmpeg-LGPL-2.1.txt`). Le build n'active aucune option GPL ni
  `--enable-version3`.
- **dav1d** (décodeur AV1, compilé dans `avcodec-63.dll`) : licence BSD à 2 clauses (`dav1d-LICENSE.txt`).
- **zlib** (décodage PNG des miniatures, compilé dans `avcodec-63.dll`) : licence zlib (`zlib-LICENSE.txt`).
- **Opus** (libopus, encodeur audio du WebM, compilé dans `avcodec-63.dll`) : licence BSD à 3 clauses
  (`opus-LICENSE.txt`).
- **libwebp** et sa bibliothèque **libsharpyuv** (encodeur WebP des screenshots, compilés dans `avcodec-63.dll`) :
  licence BSD à 3 clauses (`libwebp-LICENSE.txt`), avec la concession de brevets de Google (`libwebp-PATENTS.txt`).
- **En-têtes AMD AMF** (interfaces des encodeurs `*_amf`, compilées dans `avcodec-63.dll`) : licence MIT
  (`AMF-LICENSE.txt`). Le pilote AMD fournit le moteur AMF ; l'app n'en distribue aucun.
- **Filtre `avgblur`** de FFmpeg (`libavfilter/vf_avgblur.c`, compilé dans `avfilter-12.dll`) : licence MIT, avis
  ci-dessous.

```
Copyright (c) 2016 Paul B Mahol

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

La LGPL complète la GNU GPL ; le texte de la GPL v3, licence de Raidtech Clipper, est dans `LICENSE`.

## Version exacte

| | |
|---|---|
| FFmpeg | `n9.1-34-g0cad0744d7`, commit [`0cad0744d7b8346c4100412f72cf338f814862d9`](https://github.com/FFmpeg/FFmpeg/commit/0cad0744d7b8346c4100412f72cf338f814862d9) (branche `release/9.1`) |
| dav1d | 1.5.5 |
| zlib | 1.3.2 |
| Opus | 1.5.2 |
| libwebp | 1.5.0 |
| En-têtes AMF | v1.5.3 |
| Archive du build | `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim.zip` |
| SHA-256 de l'archive | `eb2534eb26692bb3893bc841e8a60752eaaa3fe6bdc1fe54684f04227cbff6a3` |

La ligne `configure` exacte et l'empreinte de chaque source sont dans le fichier `BUILDINFO.txt` de l'archive.

## Sources

Chaque release publique de Raidtech Clipper joint
`raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-sources.tar`. Ce fichier contient les archives sources
exactes (FFmpeg, dav1d, zlib, Opus, libwebp, en-têtes AMF) et la recette de compilation. Sources officielles :

- FFmpeg : <https://git.ffmpeg.org/ffmpeg.git> (miroir <https://github.com/FFmpeg/FFmpeg>) ;
- dav1d : <https://code.videolan.org/videolan/dav1d> ;
- zlib : <https://github.com/madler/zlib> ;
- Opus : <https://opus-codec.org/> (dépôt <https://gitlab.xiph.org/xiph/opus>) ;
- libwebp : <https://chromium.googlesource.com/webm/libwebp> ;
- en-têtes AMF : <https://github.com/GPUOpen-LibrariesAndSDKs/AMF>.

Le code source de Raidtech Clipper (GPL-3.0-or-later) est publié avec le projet.

## Remplacer les DLL

Vous pouvez remplacer les DLL FFmpeg du dossier d'installation par votre propre build de FFmpeg, recompilé depuis les
sources ci-dessus, modifié ou non, avec la recette du projet ou une autre. Il doit seulement garder la même interface
binaire : mêmes noms de DLL et même version majeure des bibliothèques (FFmpeg 9.1 : `avcodec-63`, `avformat-63`,
`avutil-61`, etc.). L'application les charge au démarrage depuis son dossier ; rien d'autre n'est à modifier.
