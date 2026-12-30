<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-title-dark.svg">
    <img src="docs/assets/logo-title-light.svg" alt="CaptUwUred" width="360">
  </picture>
</p>

<p align="center">
  <b>Your best moments, saved after they happen.</b><br>
  A lightweight game clip recorder for Windows.
</p>

<p align="center">
  <a href="https://github.com/raidoudou/captuwured/releases/latest"><img src="https://img.shields.io/github/v/release/raidoudou/captuwured?label=download&color=D9667A" alt="Download"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-40262A" alt="Windows 10 | 11">
  <img src="https://img.shields.io/badge/GPU-AMD%20%7C%20NVIDIA%20%7C%20Intel-40262A" alt="AMD, NVIDIA or Intel GPU">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-40262A" alt="GPL-3.0"></a>
</p>

<p align="center">
  English · <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <img src="docs/assets/captuwured-tour.gif" alt="A tour of Captuwured: the first launch, the library, your evenings, the editor, screenshots and sharing" width="720">
</p>

Captuwured keeps the last 30 seconds of your game in memory. When something worth keeping happens, press `Alt+F10`
and those 30 seconds become an MP4 in your Videos folder. You don't have to remember to hit record, and you don't end
up with an hour-long file to scrub through.

It notices when a game starts and begins buffering on its own. Encoding runs on the hardware video encoder of your
graphics card, which goes easy on your frame rate. Captuwured reads the game window through Windows' own capture API and
injects nothing into the game.

<p align="center">
  <a href="https://github.com/raidoudou/captuwured/releases/latest"><b>Download the latest version</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#shortcuts">Shortcuts</a> ·
  <a href="docs/guide.md">Full guide</a>
</p>

## First launch

Five short screens and you're ready: pick your language, learn the three shortcuts, choose where clips go and how long
they are, then a theme. You can replay the tour any time from Settings › General.

<table>
  <tr>
    <td width="33%"><img src="docs/assets/screenshots/onboarding-1-welcome.png" alt="Welcome screen"></td>
    <td width="33%"><img src="docs/assets/screenshots/onboarding-2-shortcuts.png" alt="The three shortcuts"></td>
    <td width="33%"><img src="docs/assets/screenshots/onboarding-3-library.png" alt="Library folder and clip length"></td>
  </tr>
  <tr>
    <td align="center"><sub>1 · Welcome and language</sub></td>
    <td align="center"><sub>2 · Three shortcuts to remember</sub></td>
    <td align="center"><sub>3 · Where your clips go</sub></td>
  </tr>
  <tr>
    <td><img src="docs/assets/screenshots/onboarding-4-theme.png" alt="Startup, sound and theme"></td>
    <td><img src="docs/assets/screenshots/onboarding-5-done.png" alt="You're all set"></td>
    <td></td>
  </tr>
  <tr>
    <td align="center"><sub>4 · Make yourself at home</sub></td>
    <td align="center"><sub>5 · You're all set</sub></td>
    <td></td>
  </tr>
</table>

## What you get

### Clips

Thirty seconds at 60 fps by default, at the game's native resolution, in HEVC (H.264 is there too). You
can change the length, resolution, frame rate, bitrate and codec, and give each game its own settings. When you quit a
game you still have 60 seconds to save the last moments.

<p align="center">
  <img src="docs/assets/screenshots/settings-recording.png" alt="Recording settings: buffer length, resolution, frame rate, bitrate, codec and audio tracks" width="760">
</p>

### Sound you can take apart

Each clip carries up to five audio tracks: everything you heard plus your mic, the game
alone, Discord alone, your mic alone, and game + Discord + mic without your music or notifications. A normal player
plays the first one; the editor lets you mix the others.

### Screenshots

`Alt+F1` saves a lossless PNG of the game window, without the cursor. `Alt+F2`, `Alt+F3` and `Alt+F5`
take shots two, three or four times larger than your screen (for windowed or borderless games), which makes for very
sharp wallpapers.

<p align="center">
  <img src="docs/assets/screenshots/screenshots.png" alt="Screenshots in the library" width="900">
</p>

### A library sorted by game

Each game gets its own folder and its own page with its clips, screenshots and settings.
You can pick a cover image for it, move media from one game to another, filter and search.

<table>
  <tr>
    <td width="50%"><img src="docs/assets/screenshots/games.png" alt="Every game with its cover"></td>
    <td width="50%"><img src="docs/assets/screenshots/game-page.png" alt="A game's page with its clips"></td>
  </tr>
  <tr>
    <td align="center"><sub>Every game, with its cover</sub></td>
    <td align="center"><sub>A game's own page</sub></td>
  </tr>
</table>

Each game can also override the default profile: buffer length, resolution, frame rate, codec, audio tracks, automatic
upload.

<p align="center">
  <img src="docs/assets/screenshots/game-profile.png" alt="A game profile, inheriting the default settings" width="760">
</p>

Star your best clips with `F` to find them again. When space runs short, the cleaning assistant in Settings › Cleanup
proposes duplicates, old, poor and large files; you choose, and they go to the Recycle Bin.

<p align="center">
  <img src="docs/assets/screenshots/cleaning.png" alt="The cleaning assistant with duplicates, an old clip and a very short one" width="760">
</p>

### Your evenings, told

Each evening of play gets its page: the time you played, and a timeline of what you captured. Share it as an image, a
video or a GIF, in one of three looks. The same goes for your week, your month or your year. All of it stays on your PC
until you share it.

<p align="center">
  <img src="docs/assets/screenshots/session.png" alt="An evening's page: time played, timeline and captures" width="900">
</p>

<table>
  <tr>
    <td width="33%"><img src="docs/assets/screenshots/session-share.png" alt="Sharing the evening with the Film look"></td>
    <td width="33%"><img src="docs/assets/screenshots/session-polaroids.png" alt="Sharing the evening with the Polaroids look"></td>
    <td width="33%"><img src="docs/assets/screenshots/recap-month.png" alt="The recap of a month"></td>
  </tr>
  <tr>
    <td align="center"><sub>Share the evening: Film</sub></td>
    <td align="center"><sub>Share the evening: Polaroids</sub></td>
    <td align="center"><sub>Your month</sub></td>
  </tr>
</table>

### An editor that leaves your original alone

Trim, split and drop sections, crop, go vertical (cropped, or on a
blurred background, with a frame that can follow the action) for phone-format videos, set each audio track's volume, normalise the loudness, add fades, speed up
or slow down a section, put text, a logo or the game and date on screen. Export to MP4, MKV, WebM (AV1), an animated GIF
or audio only. Your edits are kept with the clip, and the original file is never touched.

<p align="center">
  <img src="docs/assets/screenshots/editor.png" alt="The clip editor with its timeline" width="900">
</p>

<table>
  <tr>
    <td width="50%"><img src="docs/assets/screenshots/editor-vertical.png" alt="Vertical format on a blurred background"></td>
    <td width="50%"><img src="docs/assets/screenshots/editor-follow.png" alt="Vertical crop with a frame that moves along the timeline"></td>
  </tr>
  <tr>
    <td align="center"><sub>Vertical, on a blurred background</sub></td>
    <td align="center"><sub>Vertical, following the action</sub></td>
  </tr>
  <tr>
    <td><img src="docs/assets/screenshots/editor-look.png" alt="Looks: Cinema preset, contrast, vignette, grain"></td>
    <td><img src="docs/assets/screenshots/editor-export.png" alt="Export a copy with the Discord preset"></td>
  </tr>
  <tr>
    <td align="center"><sub>Looks and colour</sub></td>
    <td align="center"><sub>Export a copy</sub></td>
  </tr>
</table>

### A screenshot editor

Crop, blur up to 16 zones to hide names or chat, add a look or text, shrink a ×2 shot back to
screen size, export to PNG, JPEG or WebP.

<p align="center">
  <img src="docs/assets/screenshots/image-editor.png" alt="The screenshot editor on a ×2 shot" width="900">
</p>

### Sharing

"Copy for Discord" makes a copy that fits Discord's upload limit (20 MiB, or more if you have Nitro) and
puts it on the clipboard, ready for `Ctrl+V`. You can also send to your own Fireshare server, to
catbox.moe, or to any ShareX custom uploader. Select several clips and share them in one go: the links land on
the clipboard together, Discord files ten at a time. Uploads can run on their own after each clip, either right away,
at a capped rate while you play, or once the game is closed. Your tokens and passwords stay in the Windows Credential
Manager.

<p align="center">
  <img src="docs/assets/screenshots/share-menu.png" alt="The Share to menu: Fireshare, Copy for Discord, catbox.moe" width="900">
</p>

### Stream Deck

An experimental plugin puts Captuwured on the keys: save a clip, take a screenshot, start or stop recording, see your
latest capture. It comes with each [release](https://github.com/raidoudou/captuwured/releases/latest).

<p align="center">
  <img src="docs/assets/screenshots/stream-deck.png" alt="Illustration of the four keys: save a clip, take a screenshot, start or stop recording, latest capture" width="760">
</p>

### Add-ons

A small store, free and signed, inside the app. For now it holds one add-on, a Discord webhook
destination.

<p align="center">
  <img src="docs/assets/screenshots/store.png" alt="The add-on store" width="760">
</p>

### Languages and themes

English or French, following your Windows language, with light and dark themes.

## Install

1. Download `Captuwured_x.y.z_x64-setup.exe` from the [latest release](https://github.com/raidoudou/captuwured/releases/latest).
2. Run it. It installs for your Windows user only and doesn't ask for admin rights.
3. Start a game. Captuwured sits in the notification area and starts buffering when it sees the game.

The installer isn't code-signed yet, so Windows SmartScreen may show "Windows protected your PC". Click "More info",
then "Run anyway". Each release lists the SHA-256 of its files if you'd like to check your download first.

You need Windows 10 22H2 or Windows 11, 64-bit, and a graphics card from AMD, NVIDIA or Intel. NVIDIA and
Intel are **experimental**: the app was made on an AMD card and hasn't been tried on theirs. If yours gives you
trouble, please open an issue.

Since 0.1.2, Captuwured looks for a new version when it starts and offers it to you; nothing is downloaded before you
click Install. You can turn that check off in Settings › General.

## Shortcuts

| Keys | What they do |
|---|---|
| `Alt+F10` | Save a clip |
| `Alt+F9` | Start or stop the buffer (outside a game, it records the screen under the mouse); left on, it stays on after a restart |
| `Alt+F1` | Screenshot |
| `Alt+F2` · `Alt+F3` · `Alt+F5` | Screenshot ×2 · ×3 · ×4 |

You can change them in Settings › Shortcuts (the first-launch screenshots above show customised ones). `Alt+F4` is skipped on
purpose, since it closes windows.

## Good to know

- Your clips and screenshots go to `Videos\Captuwured\<game name>\`. You can pick another folder in Settings.
- A game is recognised from a built-in list, from the profiles you create, or because it fills the screen and uses
  the GPU. Browsers, Discord and video players never count. If a program is taken for a game by mistake, exclude it in
  Settings › Detection.
- A short sound tells you a clip or a screenshot was saved, or that it failed. You can turn it off.
- Uninstalling never deletes your clips or screenshots. Ticking the box in the uninstaller removes the app's own data
  (settings, profiles, library index, thumbnails and logs), nothing else.

## More

- [The full guide](docs/guide.md) covers every setting, the editor in detail, sharing, and where each file lives.
- [Build from source](docs/guide.md#build) and [build the installer](docs/guide.md#build-the-installer).
- [Make an add-on](addons/README.md).

## Licence

Captuwured is free software under the [GPL-3.0-or-later](LICENSE). It uses a reduced build of [FFmpeg](https://ffmpeg.org)
under the LGPL; each release includes that build's full sources. Made by Raidtech.
