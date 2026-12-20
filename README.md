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
  <img src="https://img.shields.io/badge/GPU-AMD-40262A" alt="AMD GPU">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-40262A" alt="GPL-3.0"></a>
</p>

<p align="center">
  English · <a href="README.fr.md">Français</a>
</p>

---

Captuwured keeps the last moments of your game in memory. Something great just happened? Press **`Alt+F10`** and it's
a clip. No recording to start beforehand, no giant files to sort through afterwards.

It starts on its own when a game launches, lets your AMD graphics card's video encoder do the work (light on your
frame rate), and never touches the game itself: it captures the window through Windows, nothing is injected.

## ✨ What it does

🎬 **Clips on demand.** A replay buffer that follows your games: HEVC, H.264 or AV1, with game, voice and mic on
separate tracks.

📸 **Screenshots.** Lossless PNG with `Alt+F1`, and enlarged screenshots ×2, ×3, ×4 for those wallpaper-worthy shots.

🗂️ **A tidy library.** Everything sorted by game, with a page per game, its clips, its screenshots and its own settings.

✂️ **A real editor.** Trim, cut, crop, vertical format with a blurred background, sound track by track, looks, fades,
speed, text and logo. Export to MP4, MKV, WebM, GIF or audio only.

🖼️ **A screenshot editor.** Crop, blur names and chat, add a look or a caption, resize, export to PNG, JPEG or WebP.

🚀 **Share in one click.** Copy for Discord (a file that fits under the size limit, just `Ctrl+V`), your Fireshare
server, catbox.moe or any ShareX uploader. Even automatically, after each game.

🧩 **Add-ons.** A small, free and signed store. First one in: a Discord webhook destination.

🌍 **English and French**, light and dark themes.

## ⬇️ Get it

1. Download **`Captuwured_x.y.z_x64-setup.exe`** from the [latest release](https://github.com/raidoudou/captuwured/releases/latest).
2. Run it. It installs for your user, no admin rights needed.
3. Launch a game and play. Captuwured waits in the notification area.

> **Windows SmartScreen** may say "Windows protected your PC": the installer is not code-signed yet. Click
> **More info**, then **Run anyway**. Each release lists the SHA-256 of its files if you want to check your download.

**You'll need** Windows 10 22H2 or Windows 11 (64-bit) and an **AMD graphics card**. NVIDIA and Intel are not
supported yet.

## ⌨️ Shortcuts

| | |
|---|---|
| `Alt+F10` | Save a clip |
| `Alt+F9` | Start or stop the buffer (outside a game: records the screen under the mouse) |
| `Alt+F1` | Screenshot |
| `Alt+F2` · `Alt+F3` · `Alt+F5` | Enlarged screenshot ×2 · ×3 · ×4 |

All of them can be changed in Settings › Shortcuts.

## 📚 Learn more

- [The full guide](docs/guide.md): every setting, the editor, sharing, where your files live.
- [Build from source](docs/guide.md#build) and [build the installer](docs/guide.md#build-the-installer).
- [Make an add-on](addons/README.md).

## 📄 Licence

Captuwured is free software under the [GPL-3.0-or-later](LICENSE). It uses a reduced build of [FFmpeg](https://ffmpeg.org)
under the LGPL; its sources are attached to every release. Made by Raidtech.
