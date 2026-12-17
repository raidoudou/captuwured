# Post-processing of clips and screenshots: design decisions

Decided with the user on 2026-12-16. Basis for plan 13.

## Clips (video editor)

- **Sound**: loudness normalisation and fade in / fade out of picture and
  sound. (Built as: the Mix measured with `ebur128`, then one gain for every
  track towards −14 LUFS, true peak ≤ −1 dBTP; `loudnorm` is not used.)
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
- **Reduce the size**: export an enlarged capture at ×1 or ×½. A reduction
  (½, ⅓, ¼) gets a light sharpening after the Lanczos (`cas=strength=0.25`,
  decided 2026-12-17).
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
- Corrections found while planning (plan 13), binding:
  1. `drawtext` needs libfreetype **and** libharfbuzz (C++, no g++ in the
     FFmpeg build image): overlays are rasterised by the editor page into
     one transparent PNG at the output size and composited with `overlay`.
     No `drawtext`, no font library.
  2. `eq`, `boxblur` and `smartblur` need `--enable-gpl`; the project stays
     LGPL: the sliders use `exposure`, `colorlevels`, `huesaturation`,
     `vibrance`, `colortemperature`, `cas`, `vignette`, `noise`, and blur
     zones use `avgblur` twice (as the vertical blurred background does).
- Looks are data (a named set of slider values), so users can save their
  own and the store can sell more later.

## Decided during plan 13

- **Fades end on black**: a fade-out ends on a black picture (the last
  picture of the copy is black), as a fade-in starts on one; the sound is
  silent on those pictures. Text and logo overlays fade with the picture:
  the overlay layer is drawn before the fades, GIF included.
- **Saturation**: the slider s maps to
  `huesaturation=saturation=s:strength=100:rw=0.2126:gw=0.7152:bw=0.0722`,
  so −1 is Rec. 709 luma grey (a real black and white), the same as the
  page's CSS preview `saturate(1+s)`. Plain `huesaturation=saturation=-1`
  only removed part of the colour.
- **Blur-zone radius**: `avgblur=sizeX=r` twice with
  r = clamp(round(min(w,h)/8), 8 × shrink, 1024), where shrink is 1 for
  Original or ×2 and 2/3/4 for ½/⅓/¼: a zone is never blurred by less than
  8 px of the copy.
- **Timeline and speed**: a sped-up or slowed-down piece keeps its source
  length on the timeline (filmstrip, ruler and waveforms stay in source
  time) and shows a « ×N » badge; the clock and the total show the length
  of the copy.
- **Unreadable logo**: an image overlay whose file cannot be read refuses
  the export (`overlay_image`, with the file name) instead of being left
  out silently.
