# FFmpeg in Captuwured

Captuwured uses the [FFmpeg](https://ffmpeg.org/) libraries, linked **dynamically**: they are the DLLs installed next
to `captuwured.exe` (`avcodec-63.dll`, `avfilter-12.dll`, `avformat-63.dll`, `avutil-61.dll`, `swresample-7.dll`,
`swscale-10.dll`).

The project builds them itself, without modifying the FFmpeg sources, as a **reduced** build: they contain only what
the app uses. They include the encoders of the graphics cards (AMD AMF, NVIDIA NVENC, and Media
Foundation of Windows), the AAC encoder, H.264, HEVC and AV1 decoding for the thumbnails and
the editor, and the few filters of the editor (trim, crop, scaling, sound volume and mixing, blurred background of the
vertical format: `split`, `avgblur`, `overlay`, `setsar`). The blur uses `avgblur` (MIT licence, applied twice) and not
`boxblur`, which requires a GPL build. On top of that come the other export formats: the Matroska (MKV), WebM and GIF
containers next to MP4, the Opus audio encoder (libopus) for WebM, the GIF encoder and its filters (`fps`,
`palettegen`, `paletteuse`), and the WebP encoder (libwebp) for screenshots. The post-processing of the editor adds
eleven filters, all under the LGPL and without any external library: the looks (`exposure`, `colorlevels`,
`huesaturation`, `vibrance`, `colortemperature`, `cas`, `vignette`, `noise`), `fade`, `ebur128` (loudness measure) and
`atempo` (speed without a change of pitch). The `eq` filter, which requires a GPL build, is not used. The complete
recipe is in the `scripts/ffmpeg/` folder of the Captuwured sources: `Dockerfile`, `build.sh`, and `sources.txt`, which gives the
archives and their checksums. The build is reproducible: the same recipe gives bit-for-bit identical files.

## Licences

- **FFmpeg**: GNU LGPL **version 2.1 or later** (`FFmpeg-LGPL-2.1.txt`). The build enables no GPL option and no
  `--enable-version3`.
- **dav1d** (AV1 decoder, compiled into `avcodec-63.dll`): 2-clause BSD licence (`dav1d-LICENSE.txt`).
- **zlib** (PNG decoding for the thumbnails, compiled into `avcodec-63.dll`): zlib licence (`zlib-LICENSE.txt`).
- **Opus** (libopus, WebM audio encoder, compiled into `avcodec-63.dll`): 3-clause BSD licence (`opus-LICENSE.txt`).
- **libwebp** and its **libsharpyuv** library (WebP encoder for screenshots, compiled into `avcodec-63.dll`): 3-clause
  BSD licence (`libwebp-LICENSE.txt`), with Google's patent grant (`libwebp-PATENTS.txt`).
- **AMD AMF headers** (interfaces of the `*_amf` encoders, compiled into `avcodec-63.dll`): MIT licence
  (`AMF-LICENSE.txt`). The AMD driver provides the AMF runtime; the app distributes none of it.
- **NVIDIA codec headers** (interfaces of the `*_nvenc` encoders, compiled into `avcodec-63.dll`): MIT licence
  (`nv-codec-headers-LICENSE.txt`). The NVIDIA driver provides the encoder; the app distributes none of it.
- FFmpeg's **`avgblur` filter** (`libavfilter/vf_avgblur.c`, compiled into `avfilter-12.dll`): MIT licence, notice
  below.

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

The LGPL supplements the GNU GPL; the text of GPL v3, the licence of Captuwured, is in `LICENSE`.

## Exact version

| | |
|---|---|
| FFmpeg | `n9.1-34-g0cad0744d7`, commit [`0cad0744d7b8346c4100412f72cf338f814862d9`](https://github.com/FFmpeg/FFmpeg/commit/0cad0744d7b8346c4100412f72cf338f814862d9) (branch `release/9.1`) |
| dav1d | 1.5.5 |
| zlib | 1.3.2 |
| Opus | 1.5.2 |
| libwebp | 1.5.0 |
| AMF headers | v1.5.3 |
| NVIDIA codec headers | 12.1.14.0 |
| Build archive | `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2.zip` |
| SHA-256 of the archive | `39fa05c7ce7c2ba92e16fcc3c8314659b98b620d48a0fc2b40dfab43cbe2c1c3` |

The exact `configure` line and the checksum of each source are in the `BUILDINFO.txt` file of the archive.

## Sources

Each public release of Captuwured attaches
`raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2-sources.tar`. This file contains the exact source
archives (FFmpeg, dav1d, zlib, Opus, libwebp, AMF and NVIDIA headers) and the build recipe. Official sources:

- FFmpeg: <https://git.ffmpeg.org/ffmpeg.git> (mirror <https://github.com/FFmpeg/FFmpeg>);
- dav1d: <https://code.videolan.org/videolan/dav1d>;
- zlib: <https://github.com/madler/zlib>;
- Opus: <https://opus-codec.org/> (repository <https://gitlab.xiph.org/xiph/opus>);
- libwebp: <https://chromium.googlesource.com/webm/libwebp>;
- AMF headers: <https://github.com/GPUOpen-LibrariesAndSDKs/AMF>;
- NVIDIA codec headers: <https://github.com/FFmpeg/nv-codec-headers>.

The source code of Captuwured (GPL-3.0-or-later) is published with the project.

## Replacing the DLLs

You may replace the FFmpeg DLLs in the installation folder with your own FFmpeg build, compiled from the sources
above, modified or not, with the project's recipe or another one. It only has to keep the same binary interface: the
same DLL names and the same major library versions (FFmpeg 9.1: `avcodec-63`, `avformat-63`, `avutil-61`, etc.). The
application loads them at start-up from its folder; nothing else needs changing.
