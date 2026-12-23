# NVIDIA and Intel cards — design

Asked for by the user on 2026-12-23 ("take care of everything"). There is no NVIDIA or Intel card to test on: the
support is **experimental**, and the design favours what can be tested here.

## Choice

| Card | First | Then |
|---|---|---|
| AMD | AMF, BGRA textures (unchanged) | Media Foundation |
| NVIDIA | NVENC, NV12 textures | Media Foundation |
| Intel, others | Media Foundation, NV12 textures | the same with pictures read back to memory |

- **Media Foundation for Intel, rather than QSV**: QSV needs oneVPL, a library to build and ship, and cannot run here.
  Media Foundation is part of Windows, every driver plugs its encoder in it, and AMD's does too: the path is tested on
  the development PC.
- **NVENC gets NV12, not BGRA**: it would convert BGRA with the BT.601 matrix, while our files say BT.709.
- **Headers 12.1.14.0**: enough for AV1, and drivers since 531.61 (2023) work.

## What Media Foundation taught (measured on an RX 7900 XT)

- An encoder may open and refuse the first picture. Each but AMF is **tried on 8 black pictures** first; a failure moves
  to the next. The error told at the end is that of the first, the one meant for the card.
- The parameter sets given before the first picture may be missing or **not whole** (HEVC of AMD: no VPS). They are
  taken from the first packet of the try.
- The stream may not say its colour matrix (HEVC of AMD): a `*_metadata` filter writes BT.709 in the key frames.
- FFmpeg ends COM and Media Foundation once too often when it finds no encoder: `mf::failed` gives them back.
- N editions of Windows have no `mfplat.dll`: it is loaded at run time.

## Not verified

- NVENC beyond "is in the build, and fails cleanly without a card".
- Any Intel or NVIDIA driver; laptops with two cards (Media Foundation may pick the encoder of the other card: the try
  then fails, and the pictures go through memory).
- `CAPTUWURED_ENCODER` (`amf`, `nvenc`, `mf`, `mf-memory`) forces one way, for the reports of the users.

## Before a release

The archive `raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2.zip` (SHA-256 in `scripts/ffmpeg-pins.txt`) and its sources must be published, and the url put
in the pins: until then a fresh clone cannot download FFmpeg.
