# The evening to share: three looks, as an image, a video or a GIF

Written on 2026-12-22, waiting for the user's approval. Builds on
`2026-12-21-sessions-design.md` (merged): it replaces its picture and its
timeline, and is the "video of the evening" it announced.

## Intent

The user, in their words: "on peux améliorer le visuel de la timeline et faire
un truc sympa", and for the picture, "choisir image, vidéo ou vidéo exporté en
gif. Avec des animation sympa". Shown three animated mockups (Film, Skyline,
Polaroids), they answered: **let the user choose among the three**.

So the evening becomes something one is glad to look at in the app, and to
post: a short animated story made of one's own clips.

### Goals

- Three looks, for the timeline and for what is shared.
- An image, a video with real moving extracts and sound, or a GIF.
- What is previewed is what is exported.
- Ready to post on Discord without thinking about size.

### Non-goals (this version)

- A free editor: no choice of fonts, transitions, texts or music.
- Recap of a month or a year.
- Finding the best moments by itself.
- Looks as add-ons. The three are built in.

### Anti-goals

- Voices of friends posted by accident.
- An export that slows a running game.

## The three looks

| | Shared | Timeline of the page |
|---|---|---|
| **Film** (default) | The extracts fill the frame one after the other, a film strip fills below with the frames seen; at the end the last one shrinks and the numbers come | A film strip of thumbnails, each tied to its time on the line |
| **Skyline** | A curve draws itself in the colours of the games, higher where more was captured; the pictures pop up at its peaks | The same curve, a mark per media on it |
| **Polaroids** | Photos fall on the table one by one, with their time | Photos hung on a string, at their time |

French names: Pellicule, Relief, Polaroids.

- All three use the colours and fonts of the current theme. The white paper of
  the polaroids is the one fixed colour.
- All say the day, the times, the games, the time played (when known), the
  counts, and "CaptUwUred" small. Never a file name, a folder or a user name.
- The look is remembered, and is the same for the page and the dialog.
  It is changed in either: a small menu above the timeline, three choices with
  a live preview in the dialog.

### The timeline of the page

What works today stays: a click selects the card below, hover and focus show
the picture and the time, arrows move between points, close media merge with a
count, names read aloud ("Clip, 21:40"). New: it plays once, in about two
seconds, when a session opens; not when it is only refreshed. With "reduce
motion" on in Windows, it is drawn at once.

Film and Polaroids need room: when there are more media than fit, neighbours
merge into one frame with a count. Skyline shows them all.

## Sharing the evening

One button on the page, "Share the evening" (« Partager la soirée »), opens
the dialog:

```
Share the evening
[ Film ] [ Skyline ] [ Polaroids ]          ( Image | Video | GIF )

┌──────────────────────────────────────────────┐
│        animated preview, plays in a loop     │   ▶ Replay
└──────────────────────────────────────────────┘
Choose what appears (6 at most)
[thumb ✓] [thumb ✓] [thumb] [thumb ✓] …
Extract of the clip selected:  ──●────────  0:18 → 0:20
[x] Sound of the game   [ ] With the voices
                               [ Copy ] [ Save… ] [ Close ]
```

- **Image**: the last scene, PNG of 1600 × 900. Copy and Save as today.
- **Video**: MP4 (H.264), 1280 × 720, 30 images a second, about 12 s, with
  sound.
- **GIF**: the same story without sound, 640 × 360, 12.5 images a second,
  about 6 s, looping.
- Copy puts the file itself on the clipboard for the video and the GIF: it is
  pasted in Discord like a file copied in the Explorer. Save asks where, in
  Videos by default for both.
- Neither is added to the library: it would count as a capture.

### What appears

- Up to 6 media, spread over the evening, proposed as today; 4 at most for the
  image of Film, which shows the first ones chosen.
- Each has its turn, about 1.5 s; a screenshot moves slowly (zoom). The length
  follows the number: from 6 s with one to about 13 s with six.
- The **extract** of a clip is by default the 1.5 s that end 2 s before its
  end: a clip is saved just after what it is about. A slider moves it.

### Sound

- The Game track of each clip, during its turn, with short fades.
- "With the voices" is off by default: it takes the Mix, with the friends and
  the microphone. A clip recorded without separate tracks is silent unless it
  is on, and the dialog says so.
- No music: nothing free of rights is shipped.

### Size

Below the Discord limit of the settings (20 MiB by default). The video is far
under. A GIF over it is made again smaller (480 × 270, then 10 images a
second); if it is still over, it is kept and the dialog says it.

### While it is made

Progress and Cancel in the dialog. Closing the dialog cancels. A failure says
why and leaves no file. It takes its turn in the queue of the exports; while a
game runs, the buffer is treated as for any export.

## Approaches

**Who draws the frames**

1. **The canvas of the page draws each frame, the app encodes them** (chosen).
   One drawing code for the preview, the image, the video and the GIF, with
   the themes, fonts and languages already there. Each frame has to travel
   from the page to the app.
2. The app composes everything with FFmpeg filters: fast, but the animations
   would be written twice, and the preview would not be the result.
3. The page encodes by itself (WebCodecs): nothing travels, but no GIF, no use
   of our sound code, and one more encoder to support.

**How the extracts reach the page**: the app reads them first and gives their
frames as JPEG, at their exact time. Seeking in a playing `<video>` is not
exact, and could skip or repeat images.

These are the builder's calls; the user left the how to us.

## How it is built

- `sessions/looks/{film,skyline,polaroids}.ts`: each one is a pure
  `paint(g, scene, t)`, `t` in seconds, any `t` giving the same picture each
  time. No state, no clock, no random. The image is `paint` at the end. The
  current `picture.ts` keeps what they share (theme, texts, fit, load).
- The timeline of the page stays HTML (points are buttons), one component per
  look over the same data; only the curve is an SVG.
- `clipper-edit` gains a module that receives frames (JPEG or PNG) and writes
  an MP4 or a GIF, reusing `AmfSoftEncoder`, `GifEncoder`, `Writer` and the
  mixing of `audio.rs`; and one that reads the frames of an extract.
- Commands: prepare the extracts, start, add a frame, finish, cancel. A frame
  is a raw body, checked: size, order, number expected. Only one at a time. The
  page never gives a path: the clips are named by their id, the file by a
  dialog or a temporary folder emptied at start.
- `[sessions] look = "film" | "skyline" | "polaroids"`.
- The usual rules: strings in English and French, parts in
  `addons/STYLES.md`, fake backend and fixtures, both guides.

### Risks

- **Moving the frames to the app may be slow** (about 400 of 1280 × 720). To
  measure first, in the real app, before anything else is built. Goal: a
  12 s video in less than 20 s. Fallbacks: lower JPEG quality, then 24 images
  a second.
- The video encoder is the one of AMD cards, as for every export of the app. On
  another card the image and the GIF still work; Video says it cannot.
- A page that is hidden or minimised may stop drawing. The export must not
  depend on what the screen shows; to check with the window minimised.
- A GIF of game footage is heavy and has 256 colours. It is said in the dialog
  that the video is sharper.

## Left to the builder

Exact timings and easings, the layout for 1 to 6 media, how frames merge, the
shape of the curve, exact wording.

## Order of work

1. Measure the travel of the frames. 2. The three looks and the image. 3. The
timeline. 4. Extracts, video, sound. 5. GIF. Each step can be used alone.
