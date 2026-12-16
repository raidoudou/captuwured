# Post-processing of clips and screenshots: design decisions

Decided with the user on 2026-12-16. Basis for plan 13.

## Clips (video editor)

- **Sound**: loudness normalisation (FFmpeg `loudnorm`, two passes) and
  fade in / fade out of picture and sound.
- **Speed**: slow motion or fast forward of a passage, ×0.25 to ×4.
- **Overlays**: free text, the user's image (a PNG logo), and the game name
  plus date taken from the clip. All three can be combined; each one is
  placed freely in the editor (drag on the preview), with size and opacity.
- **Look**: the same looks and sliders as screenshots (below), applied at
  export in Precise mode (re-encoding).

## Screenshots (new screenshot editor)

- **Looks + sliders ("ReShade-like")**: ready-made looks (e.g. Vivid,
  Cinema, Cold, Black and white) that can then be tuned with sliders:
  exposure, contrast, saturation / vibrance, temperature, sharpness
  (CAS-like), vignette, grain.
- **Blur a zone**: hide names, chat or personal information before sharing.
- **Crop.**
- **Upscaling**: classic ×2 (Lanczos plus sharpening, in FFmpeg). No new
  dependency. AI upscaling (Real-ESRGAN) may come later as a store add-on.
- **Reduce the size**: export an enlarged capture at ×1 or ×½.
- **Overlays**: the same text / logo / game and date as clips.

## Shared rules

- Non-destructive: the original is never changed; the result is a copy, as
  the clip editor already does ("(edited)").
- Everything runs through the slim FFmpeg already shipped. Any filter it
  lacks (`eq`, `colortemperature`, `vibrance`, `unsharp`/`cas`, `vignette`,
  `noise`, `loudnorm`, `afade`/`fade`, `setpts`/`atempo`, `drawtext` with a
  font, `overlay`, `boxblur`, `scale` lanczos) means a rebuild of that
  FFmpeg, as plan 9 did. `drawtext` needs libfreetype: check it before
  planning.
- Corrections found while planning (plan 13): `drawtext` needs freetype
  **and** harfbuzz (C++), so overlays are drawn by the editor page and
  composited with `overlay`; `eq` and `boxblur` are GPL-only, so the sliders
  use `exposure`, `colorlevels`, `huesaturation`, `vibrance`,
  `colortemperature`, `cas`, `vignette`, `noise`, and blurs use `avgblur`.
- Looks are data (a named set of slider values), so users can save their
  own and the store can sell more later.
