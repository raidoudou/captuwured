# Captuwured: the full guide

English · [Français](guide.fr.md) · [Back to the README](../README.md)

Game clip recorder for Windows, "replay buffer" style: it captures the screen or the game window through
Windows.Graphics.Capture (nothing is injected into the game), encodes continuously with the hardware encoder of
the graphics card (HEVC by default), keeps the last seconds in memory and writes an MP4 clip as soon as you press the shortcut (`Alt+F10`
by default).

Licence: GPL-3.0-or-later (see `LICENSE`). FFmpeg is used as a shared LGPL build (DLLs); see "Licences".

## Install

Run `Captuwured_0.1.6_x64-setup.exe` (see "Build the installer" to produce it). It installs for the current user,
without administrator rights, into `%LOCALAPPDATA%\Captuwured\`, with a Start menu shortcut. If WebView2 is missing
(Windows 11 always has it), the installer downloads its setup program from Microsoft. Requirements: Windows 10 22H2 x64
or Windows 11 x64, an AMD, NVIDIA or Intel GPU.

### Graphics cards

| Card | Encoder | State |
|---|---|---|
| AMD | AMF | the card the app is made on |
| NVIDIA | NVENC (driver 531.61 or later), else Media Foundation | experimental |
| Intel, others | Media Foundation, the encoder of Windows | experimental |

Experimental: the app has not been tried on a real NVIDIA or Intel card. The path through Media Foundation is tested on
an AMD card, which has it too; NVENC has never encoded a picture here. The encoder is picked by itself, and one that
fails gives way to the next; the log says which one is used (`encoder hevc_nvenc…`). To try only one, set the
`CAPTUWURED_ENCODER` environment variable to `amf`, `nvenc`, `mf` or `mf-memory` (Media Foundation with the pictures
read back from the card, slower) before starting the app.

To report a card that gives trouble: Settings > General > Diagnostic > Copy puts in the clipboard the version of the
app, your Windows, your graphics cards, the encoders tried in order and the last lines of the log that speak of an
encoder (your user folder is replaced by `%USERPROFILE%`). Paste it in your issue on GitHub. Nothing is sent by the
app.

The app lives in the notification area. The "Start with Windows" option (Settings, General) starts it at sign-in,
without a window.

Everything happens in **a single window**: the left column leads to the Library and its views (All, Clips,
Screenshots, Games), to the Editor and to Settings (whose sections show under the entry while you are there). The
library keeps its list, its selection and its scroll position when you change pages; "Edit" opens the Editor page,
"Close" goes back to the library. Leaving Settings with unsaved changes asks for confirmation. A click on the
notification area icon brings the window back as you left it; closing it destroys it (WebView2 is released), and the
app keeps running in the notification area.

Clips and screenshots are sorted by game (one folder per game). "Assign to a game…" (menu of a media item, selection
bar) moves the chosen media into the folder of another game, existing or new: default names
("Desktop 2026-12-14 10-00-00") take the name of the game, a name changed by the user is kept; a file open elsewhere
stays where it is and is reported. The **Games** page shows one tile per game, including games that only have a
profile: the image chosen by the user ("Change image…", PNG, JPEG or WebP of 10 MB at most), otherwise the thumbnail
of the latest clip, with the icon of the game's .exe. "Add a game…" creates the profile of a chosen .exe. A click on a
tile opens the **game page**: its icon (or its initials when Windows refuses to give it, for a game protected by an
anti-cheat for example), its name, its numbers, and two tabs, **Media** (its clips and screenshots, with the library
filters) and **Profile** (its settings, saved in its profile file). Leaving the Profile tab with unsaved changes asks
for confirmation. "Show in library" (menu of a tile) opens the library filtered on the game.

Uninstall: Windows Settings → Apps → Captuwured. The settings, the profiles and the library index stay, unless the
data removal box is ticked: then only the app's files are deleted (settings, profiles, index, thumbnails, logs), never
the clips and screenshots. Settings refuse a library folder inside `%APPDATA%\Captuwured` or
`%LOCALAPPDATA%\Captuwured`.

### Language

The app is in English by default and in French as an option: windows, notifications, the notification area menu,
dialogs and error messages. At first launch it follows Windows (French if the Windows display language is French,
English otherwise); Settings › General › Language changes it ("System", English, Français, then the language packs),
at once, without a restart.

Settings › General › Anti-UwU mode makes the app call itself CaptuuuRed everywhere it shows its name (windows,
notifications, notification area, shared recaps). The program, its folders and its shortcuts keep their names.

A **language pack** is a `<code>.json` file in `%APPDATA%\Captuwured\languages\`, read at start-up. Its name is a
BCP 47 tag (`de.json`, `pt-BR.json`); it adds a language, or overrides keys of French (`fr.json`). English is the source
and cannot be replaced (`en.json` is refused; a regional English is `en-GB.json`). The format is the one of the
built-in catalogs, `app/locales/en.json` and `app/locales/fr.json`: a flat JSON object of dotted keys
(`"tray.settings": "Settings…"`), plus `"_language"` (the language's own name, shown in the list) and `"_code"`.
Parameters are written `{name}`; a text that depends on a number has a `.one` and a `.other` key. A key missing from a
pack, or whose parameters are not the English ones, shows its English text; a broken pack (invalid JSON, over 4 MiB)
is left out. Either way the log says why, and the app starts anyway. Known gap: the texts the Rust side writes (notifications, notification area menu) use English
plural and number rules for packs other than French.

### File locations

| What | Where |
|---|---|
| Program, FFmpeg DLLs, licences | `%LOCALAPPDATA%\Captuwured\` (`licenses\`) |
| Settings | `%APPDATA%\Captuwured\config.toml` |
| Per-game profiles | `%APPDATA%\Captuwured\profiles\<exe>.toml` |
| Library index (SQLite), editor settings per clip and per screenshot | `%APPDATA%\Captuwured\library.db` |
| Copy of the index made before an update changes its format (`N`: the old format), for going back to an older version | `%APPDATA%\Captuwured\library.db.schema-<N>.bak` |
| User export presets | `%APPDATA%\Captuwured\presets\*.toml` |
| User looks (editor) | `%APPDATA%\Captuwured\looks\*.toml` |
| Logo images of the overlays (editor) | `%APPDATA%\Captuwured\overlays\` |
| Language packs | `%APPDATA%\Captuwured\languages\<code>.json` |
| Game images (Games page) | `%APPDATA%\Captuwured\covers\` |
| Icons of the games' .exe (cache, rebuildable) | `%LOCALAPPDATA%\Captuwured\exe-icons\` |
| Thumbnails (cache, rebuildable) | `%LOCALAPPDATA%\Captuwured\thumbs\` |
| Editor temporary files | `%LOCALAPPDATA%\Captuwured\editor\` (emptied when leaving the editor) |
| Imported ShareX uploaders (without their secrets) | `%APPDATA%\Captuwured\uploaders\<name>.sxcu` |
| Share copies (while uploading) | `%LOCALAPPDATA%\Captuwured\shares\<share id>\` |
| Token, password and keys of the uploaders, YouTube access | Windows Credential Manager, `Captuwured/<key>` |
| App log (7 days) | `%LOCALAPPDATA%\Captuwured\logs\` |
| Clips and screenshots | `%USERPROFILE%\Videos\Captuwured\<Game>\` (can be changed in Settings) |

## Build

Prerequisites: Windows 10/11 x64, stable Rust (≥ 1.100), [scoop](https://scoop.sh), an AMD GPU for the tests of the encoders.

Versions used: FFmpeg **9.1** (the project's reduced build, `win64-lgpl-shared`, see "Pinned FFmpeg") with the
`ffmpeg-next` crate **9.1.0** (`ffmpeg-sys-next` 9.1.1), which supports FFmpeg 9.1.

The tests also need the full `ffmpeg` and `ffprobe` tools on the `PATH` (the project's DLLs contain none):
`scoop install ffmpeg`.

1. Install LLVM (libclang, needed by bindgen for `ffmpeg-sys-next`):

   ```powershell
   scoop install llvm
   ```

2. Install FFmpeg into `third_party/ffmpeg/` (once; `-Force` to reinstall). Until the archive is published, build it
   first (Docker Desktop required, a few minutes):

   ```powershell
   .\scripts\build-ffmpeg.ps1
   .\scripts\setup-ffmpeg.ps1 -Archive third_party\ffmpeg-build\dist\raidtech-ffmpeg-n9.1-34-g0cad0744d7-win64-lgpl-shared-slim-r2.zip
   ```

   Once the archive is published, `.\scripts\setup-ffmpeg.ps1` alone downloads it. Either way, the script checks the
   pinned SHA-256 (see "Pinned FFmpeg") before extracting anything: on a mismatch it stops and `third_party/ffmpeg/`
   stays as it is.

3. In every new PowerShell session, prepare the environment (sets `LIBCLANG_PATH` and adds `third_party\ffmpeg\bin` to
   the `PATH` so that tests and binaries find the FFmpeg DLLs):

   ```powershell
   . .\scripts\dev-env.ps1
   ```

4. Build and test:

   ```powershell
   cargo build
   cargo test
   ```

`.cargo/config.toml` points `FFMPEG_DIR` to `third_party/ffmpeg`; there is nothing else to configure.

The `build.rs` of `clipper-cli` and of the app copy the FFmpeg DLLs next to the executable (`target\<profile>\`):
`target\debug\clipper-cli.exe` therefore runs directly, without `dev-env.ps1`. The tests (`cargo test`), however, need
the `PATH` set by `dev-env.ps1`.

## Build the app

The app (Tauri 2 + Svelte) is in `app/`: the Vite front end in `app/src/`, the `captuwured` Rust crate in
`app/src-tauri/`. Prerequisites on top of the ones above: Node.js ≥ 22 with npm (checked by `dev-env.ps1`) and WebView2
(present on Windows 11). The Tauri CLI needs no installation: it comes from the npm dependencies (`@tauri-apps/cli`).

```powershell
. .\scripts\dev-env.ps1
cd app
npm ci
npm run tauri dev
```

Other commands, from `app/`: `npm run dev` (front end alone in a browser, on `http://localhost:1420`), `npm run check`
(types, `svelte-check`), `npm test` (Vitest), `npm run build` (front end into `app/dist/`). `cargo build -p captuwured`
builds the app executable from the root.

The interface texts are in `app/locales/en.json` (the source) and `app/locales/fr.json`; how to add one is described
at the top of `app/src-tauri/src/i18n.rs`. A test fails if a French string literal is left in the code
(`app/src-tauri/src/french_guard.rs`).

## Build the installer

```powershell
cd app
npm ci
cd ..
.\scripts\release.ps1
```

`release.ps1` runs `setup-ffmpeg.ps1` and `dev-env.ps1`, asks for the password of the update key
(`C:\Users\raid\captuwured-keys\updater.key`, never in the repository), then `npm run tauri build`. The installer is
signed with that key for the updater (`bundle > createUpdaterArtifacts`): without the key the build stops. It writes
everything to attach to the GitHub release, tagged `v<version>`, into `target\release-files\`: the installer, its
`.sig`, the Stream Deck plugin (`.streamDeckPlugin`), and `latest.json` (version, notes taken from "What's new" of `docs/release/notes.md`, URL and signature of the
installer). The installed apps read the `latest.json` of the latest release (`plugins > updater` of
`tauri.conf.json`) and refuse an installer whose signature does not match the public key there. Losing the key or
its password means the installed apps can no longer be updated by themselves.

`setup-ffmpeg.ps1` comes first: it checks that `third_party\ffmpeg\` is the pinned build (`PIN` file) and stops
otherwise (`-Force` replaces it). The build also reports it with a cargo warning ("FFmpeg in …") when `PIN` is missing
or matches no pinned build: ship no installer from it.

### Build with YouTube

Sending to YouTube needs a key of your own: in the Google Cloud console, a project with the "YouTube Data API v3", and
an OAuth client of type "Desktop app", whose JSON file you download and keep outside the repository. Its path goes in
`CAPTUWURED_YOUTUBE_CLIENT` before the build:

```powershell
$env:CAPTUWURED_YOUTUBE_CLIENT = 'C:\path\to\client.json'
```

A path that cannot be read stops the build. Without the variable, the app has no YouTube at all. `release.ps1` ignores
it unless run with `-YouTube`: until Google has verified the app, only the test users named in the console can connect,
and they have to sign in again every 7 days.

### What the installer holds

Result: `target\release\bundle\nsis\Captuwured_0.1.6_x64-setup.exe` (NSIS installer, English and French). On the first
build, the Tauri CLI downloads NSIS and its plug-ins from Tauri's official repositories
(`github.com/tauri-apps/binary-releases`) into `%LOCALAPPDATA%\tauri\NSIS`. The installer carries the exe, the DLLs of
`third_party\ffmpeg\bin` (next to the exe) and `app\src-tauri\licenses\` (into `licenses\`); the configuration is in
`app\src-tauri\tauri.conf.json` (`bundle` section) and `app\src-tauri\installer-hooks.nsh` (FFmpeg DLLs of an older
version removed before the copy; app files deleted on uninstall if asked).

After a dependency change (Rust crates or npm packages bundled into the front end), regenerate the list of third-party
licences, then commit it:

```powershell
.\scripts\third-party-licenses.ps1
```

The logo ("Anneau tranché", sliced ring) comes from `docs\design\logo\`. `python docs\design\logo\make.py` (with
Pillow) writes its files and all the app icons: `app\src-tauri\icons\` (through `npm run tauri icon`), the small sizes
fitted to the pixel grid (`icons\sized\<theme>\`, `icon.ico`), one `.ico` per theme for the shortcuts
(`icons\themes\`) and the favicon, and `logo-title` (the logo followed by the name,
top left of the app). In the interface the logo takes the three colours of the theme (`--logo`, `--logo-arc`,
`--logo-acc`). The app has four themes: Captuwured light (palette Rose poudre) and Captuwured dark (Rose poudre nuit),
System light and System dark (the look of Windows 11, black or white logo). At its first launch it takes Captuwured
light or dark from the mode of the Windows apps, then keeps the choice. The app's icon follows its theme: the bare
mark, large, without a tile, in the colours of the theme, for the windows and their taskbar button, the notification
area and the shortcuts (Start menu, desktop, taskbar pin), which the app points to `%LOCALAPPDATA%\Captuwured\icons\<theme>.ico`
when it starts and when the theme changes (Explorer may show the new icon a little later: its cache). The icon of the
`.exe` and of the installer is fixed at build time: the Rose poudre mark on its tile (an app frame); it is also what the
list of installed apps shows.

## Pinned FFmpeg

The project builds its own FFmpeg, **reduced** to what the app uses: AMF, NVENC, Media Foundation and AAC encoders, H.264, HEVC and AV1 (dav1d)
decoding, PNG (zlib), the MP4 muxer and a few filters for the editor (including `avgblur`, under the MIT licence, for
the blurred background: `boxblur` would require a GPL build). For the other export formats come the Matroska, WebM and
GIF muxers, the Opus encoder (libopus), the GIF encoder and its palette filters, and the WebP encoder (libwebp); Opus
and libwebp are compiled statically into the DLLs. The editor's post-processing adds `exposure`, `colorlevels`,
`huesaturation`, `vibrance`, `colortemperature`, `cas`, `vignette` and `noise` (looks and sliders), `fade` (fades),
`ebur128` (loudness measurement) and `atempo` (speed without changing the pitch); the text and logo layer goes through
`overlay`, already there for the blurred background. All are LGPL and need no outside library; the GPL-only `eq`, `boxblur` and `smartblur` are not used (blur zones use
`avgblur`), and `drawtext` is not built: the editor page draws the text itself. The build stays LGPL (`--enable-gpl`
is never given). The DLLs weigh about 13 MB, against 160 MB for a full build. The recipe is in `scripts\ffmpeg\`:

- `Dockerfile`: the toolchain (Ubuntu, MinGW-w64), in a Linux container;
- `build.sh`: the exact configuration, with the reason for each component;
- `sources.txt`: the pinned source archives and their SHA-256.

`scripts\build-ffmpeg.ps1` downloads the sources into `third_party\ffmpeg-build\sources\`, checks their checksums, then
builds in Docker. It puts two files into `third_party\ffmpeg-build\dist\`:

- the archive to install (`…-slim.zip`);
- `…-slim-sources.tar`, which contains the sources and the recipe.

The build is reproducible: the same recipe gives the same archive, bit for bit.

`scripts\ffmpeg-pins.txt` pins the SHA-256 of the archive, and the URL where it is published (`-` until it is).
`scripts\setup-ffmpeg.ps1` installs the archive, downloaded from that URL or given with `-Archive`, after checking its
checksum. The installation replaces `third_party\ffmpeg\` in one go (a failure leaves the old one in place) and writes
`PIN` into it, the SHA-256 of the archive. Without `-Force`, a `third_party\ffmpeg\` whose `PIN` matches is kept;
otherwise the script stops.

To change the recipe (one more component, another version):

1. Edit `scripts\ffmpeg\`: for a new source, its name, its SHA-256 and its URL in `sources.txt`.
2. `.\scripts\build-ffmpeg.ps1`, then copy the SHA-256 shown into `scripts\ffmpeg-pins.txt` and into
   `app\src-tauri\licenses\FFMPEG.md`.
3. Do the same for the licence notices: `licenses\` of the archive to `app\src-tauri\licenses\`, and `LICENSE.txt` to
   `FFmpeg-LGPL-2.1.txt`.
4. `.\scripts\setup-ffmpeg.ps1 -Archive <archive> -Force`, then `cargo test`, the ignored tests (GPU) and a new
   installer.

The FFmpeg major version must stay the one the `ffmpeg-next` crate supports.

**On release**, the GitHub release attaches the archive (its URL then goes into `ffmpeg-pins.txt`) and
`…-slim-sources.tar`: that is how the sources are provided, as the LGPL requires.

## Licences

- Captuwured: GPL-3.0-or-later (`LICENSE`).
- FFmpeg: libraries under LGPL-2.1-or-later, built by the project without modifying the sources, linked dynamically
  and replaceable by the user. Only LGPL filters are enabled (no `--enable-gpl`; the editor's filters are listed under
  "Pinned FFmpeg"). They contain dav1d (BSD-2-Clause), zlib (zlib licence), Opus and libwebp (BSD-3-Clause)
  and the AMD AMF and NVIDIA codec headers (MIT), whose notices are included. Exact version, sources and terms:
  `app\src-tauri\licenses\FFMPEG.md`.
- Rust crates and npm packages bundled into the app: `app\src-tauri\licenses\THIRD-PARTY.txt`, generated by
  `scripts\third-party-licenses.ps1`.

The installer copies these files into `licenses\` of the installation folder.

## Usage (clipper-cli)

`clipper-cli` is the test executable of the video engine. Build it in release:

```powershell
cargo build --release -p clipper-cli
```

Examples:

```powershell
# List the monitors (index, name, size, primary monitor)
.\target\release\clipper-cli.exe --list-monitors

# Record monitor 1 (without --monitor or --window-title: the primary monitor)
.\target\release\clipper-cli.exe --monitor 1

# Record the first visible window whose title contains this text (exact title preferred, case ignored)
.\target\release\clipper-cli.exe --window-title "Helldivers"
```

Options (all optional):

| Option | Role | Default |
|---|---|---|
| `--seconds N` | replay buffer length, 1 to 3600 s | 120 |
| `--fps N` | frames per second, 1 to 240 | 60 |
| `--codec hevc\|h264\|av1` | video codec | `hevc` |
| `--bitrate-mbps N` | bitrate in Mbps | proportional to resolution and fps (~50 Mbps at 3440×1440@60) |
| `--out DIR` | library root: clips go into `DIR\<name>\` | `%USERPROFILE%\Videos\Captuwured` |
| `--clip-key KEYS` | save shortcut | `Alt+F10` |

`--monitor` and `--window-title` are mutually exclusive. While recording, `Alt+F10` (or the key of `--clip-key`) writes
the last seconds to `<root>\<name>\<name> YYYY-MM-DD HH-MM-SS.mp4`, where `<name>` is `Desktop` for a monitor (or
`Bureau`, when the library already has a folder by that name from an earlier version) and the window title for
`--window-title` (since Plan 3: before, clips went straight into `--out`). `Ctrl+C` stops cleanly. Detailed log:
`RUST_LOG` variable (e.g. `$env:RUST_LOG = "info"`).

These options only apply without a subcommand; the subcommands (`daemon`, `screenshot`, `games`, `detect`) are
described below.

### Audio

Each clip contains, after the video, up to five AAC 48 kHz stereo audio tracks, always in this order (a missing track
moves the next ones up):

| # | Track | `--tracks` | Content |
|---|---|---|---|
| 1 | Mix | `mix` | everything you hear (the system except Captuwured) + the mic; the only track played by default |
| 2 | Game | `game` | the game process and its children |
| 3 | Voice | `voice` | Discord (`Discord.exe`, `DiscordPTB.exe` or `DiscordCanary.exe`, started before recording) |
| 4 | Mic | `mic` | the microphone chosen in the app (see "Audio input and output"), otherwise the default Windows one (reopened on the new default mic if it changes) |
| 5 | Game + Voice + Mic | `gvm` | game, voice and mic mixed, without the other PC sounds (music, notifications) |

The track titles written in the file are the English ones above; clips recorded by earlier versions, with French
titles (Jeu, Voix, Micro), are still read.

Tracks are chosen like this (default: all five):

| Option | Role |
|---|---|
| `--tracks mix,game,voice,mic,gvm` | tracks to record, comma-separated; the order given has no effect |
| `--no-mic` | does not record the mic: no Mic track, no mic in Mix and Game + Voice + Mic |
| `--no-voice` | removes the Voice track and Discord from Game + Voice + Mic (Discord stays in Mix, which holds everything you hear) |
| `--game-exe NAME.exe` | game executable, for the Game and Game + Voice + Mic tracks |
| `--no-audio` | no audio track (incompatible with the options above) |

The game process comes from the window captured with `--window-title`, or from `--game-exe` (which wins; the root of
the process tree of that executable is followed). With `--monitor` and no `--game-exe`, no game is known: the Game and
Game + Voice + Mic tracks are missing, with a warning. If the `--game-exe` executable is not running, recording starts
anyway, without it (warning). Likewise, without Discord running at start the Voice track is missing, and without a mic
the Mic track.

At start, `clipper-cli` shows the tracks actually recorded (`Audio tracks: …`), then the warnings (`Audio warning: …`);
an audio problem during recording (mic unplugged, source lost) is reported the same way, and the video always goes on.
Audio requires Windows 10 2004 (build 19041) or later; below that, the video is recorded without audio.

To listen to a separate track in VLC: Audio menu → Audio Track.

Examples:

```powershell
# Monitor 1, game sound followed by its executable
.\target\release\clipper-cli.exe --monitor 1 --game-exe StarCitizen.exe

# Game window, only the mix and the mic
.\target\release\clipper-cli.exe --window-title "Helldivers" --tracks mix,mic
```

## Daemon, screenshots and profiles

### Commands

```powershell
# Daemon: detects the game in the foreground, starts the buffer with its profile, clips and screenshots on the shortcuts
.\target\release\clipper-cli.exe daemon

# A screenshot of the monitor under the mouse (or --monitor N, or --window-title "text")
.\target\release\clipper-cli.exe screenshot
# A 2× enlarged screenshot of a window (hotsampling, windowed or borderless game), copied to the clipboard
.\target\release\clipper-cli.exe screenshot --window-title "Star Citizen" --hotsample 2 --clipboard

# Built-in games, profiles and excluded executables; add a profile
.\target\release\clipper-cli.exe games list
.\target\release\clipper-cli.exe games add ARCRaiders.exe --name "ARC Raiders"

# What detection sees in the foreground, every second (to find out a game's executable name)
.\target\release\clipper-cli.exe detect
```

All these commands accept `--config-dir DIR` to read the settings somewhere other than `%APPDATA%\Captuwured` (tests).
`daemon` and `detect` stop with `Ctrl+C`.

At start, `daemon` shows the path of `config.toml`, the profiles folder, the library and the three shortcuts, then one
timestamped line per event: game started or stopped, buffer started (size, fps, codec, bitrate, tracks) or stopped (and
why), clip or screenshot saved (path, time), warnings (including the HDR one) and errors.

`detect` waits about 2 s before its first line (the time to measure the 3D usage of an unknown window), then shows every
second: the executable and PID of the foreground window, whether it covers its monitor, the verdict (known game, not a
game, candidate), the 3D usage, the decision and the current game.

### Detection and buffer

- A known executable (built-in game, see `games list`, or a game with a profile) is a game, even windowed.
- Another window is a game if it uses the GPU's 3D engine and either covers its whole monitor (fullscreen or
  borderless), or belongs to a game installed by Steam or Epic Games, even windowed. Overlays (see-through windows over
  everything, windows left out of the taskbar) and the tools sold on Steam are not games.
  Browsers, Discord, video players, Explorer… never are (built-in list, plus `[detection] exclude` in `config.toml`).
  An excluded executable is never a game, even if it has a profile. Settings, Detection: "Running games…" lists the
  programs that have an open window (the detected game first), a click excludes its executable; "Choose a .exe…"
  excludes a chosen file. Quicker: "Not a game" in the notification of the buffer that starts, which stops it too.
- Nothing is injected into the game. The app only asks Windows for the path of its .exe (limited query right), to know
  its store, its name and its icon; if Windows refuses, it does without.
- Game detected: a profile (`profiles\<exe>.toml`, which inherits everything) is created if it has none, named as
  in Steam or Epic Games, otherwise after the product name of its .exe ("STAR WARS Battlefront" rather than
  "starwarsbattlefront"), otherwise after its window title; then the buffer starts with the game's profile (`auto_buffer = true`). Game closed: the buffer stops, but can
  still be saved for 60 s (`Alt+F10`). The same goes for a buffer turned off with `Alt+F9`, and for what was played
  before the game window changed its size.
- Another program taken for a game replaces the one that runs only after 10 s in the foreground: a look at an overlay
  does not cut the recording. The buffer of the game left behind can still be saved for 60 s.
- A clip that cannot be written to the library (disk full or unplugged) goes to `Videos\Captuwured`; if that fails too,
  it is kept in memory and tried again for 10 minutes. The app warns when the disk of the library has room for fewer
  than three clips.
- `Alt+F9` starts or stops the buffer; without a game, it records the monitor under the mouse into the `Desktop`
  folder. Left on, it stays on until you turn it off: every game is recorded into its own folder (even with
  `auto_buffer = false`), the monitor again between games, and the buffer comes back when the app or the PC restarts
  (`buffer.toml`, beside `config.toml`; tick "Start with Windows" for the PC).
- `Alt+F1`: in game, a screenshot of the game window, at the monitor's size; outside a game, of the monitor under the
  mouse. Lossless PNG, cursor never drawn.
- `Alt+F2`, `Alt+F3`, `Alt+F5`: in game, an enlarged screenshot (hotsampling) 2, 3 or 4 times the size of the screen
  (×3 and ×4 can crash some games); windowed or borderless games only, otherwise a normal capture. Outside a game, a
  normal capture of the monitor under the mouse. `Alt+F4` is skipped: it closes windows.

Files: `%USERPROFILE%\Videos\Captuwured\<Game>\<Game> YYYY-MM-DD HH-MM-SS.mp4|png` (` (2)`… if the name is taken),
`<Game>` = `Desktop` outside a game (`Bureau` in a library that already has that folder from an earlier version). The
root is changed with `library_dir` in `config.toml`.

The PNG stays the original of a screenshot. "Export as…" (menu of a screenshot in the library) writes a **JPEG** copy
(quality ≈ 95 %) or a **WebP** copy (lossy, quality 90) next to it, same name, extension `.jpg` or `.webp` (` (2)`… if
the name is taken). The copy does not enter the library (only `.mp4` and `.png` files do): the notice
"Copy exported: <name>" offers "Open folder". To crop, blur a zone, change the look, the size or add overlays, "Edit"
opens the screenshot in the editor (see "Screenshot editor").

### Shortcuts

| Action | Default | Key in `[hotkeys]` |
|---|---|---|
| Save a clip | `Alt+F10` | `clip` |
| Screenshot | `Alt+F1` | `screenshot` |
| Enlarged screenshot ×2 (hotsampling) | `Alt+F2` | `hotsample_x2` |
| Enlarged screenshot ×3 | `Alt+F3` | `hotsample_x3` |
| Enlarged screenshot ×4 | `Alt+F5` | `hotsample_x4` |
| Start / stop the buffer | `Alt+F9` | `toggle_buffer` |

If a combination is already taken by another program, the daemon refuses to start and says so: choose another one in
`config.toml`, for example `screenshot = "Ctrl+Alt+F1"` (modifiers `Ctrl`, `Alt`, `Shift`, `Win`, keys `F1` to `F24`,
letters, digits).

`hotsample_x3 = ""`: no key for that factor (only the three enlarged screenshot keys may stay empty). An older
`config.toml` is read without error: its single `hotsample_screenshot` key goes to the factor that was set
(`hotsampling_factor` of `[profile]`, 2 by default), and each other factor gets its default key unless another action
already uses it (then none, with a warning in the log, to be chosen in Settings › Shortcuts). Both old keys are removed
the next time the settings are saved.

### Settings and profiles

- `%APPDATA%\Captuwured\config.toml`: general settings and the default profile `[profile]`. Written with its comments
  at first launch. If it is invalid, the daemon does not start and gives the line and the column.
- `%APPDATA%\Captuwured\profiles\<exe>.toml`: one file per game, which only contains what differs from `[profile]`. An
  invalid profile (misspelt key, value out of range) is ignored with a warning that names the file and the key. A
  profile added while the daemon runs is taken into account within a second.

Example, `profiles\StarCitizen.toml`:

```toml
exe = "StarCitizen.exe"
name = "Star Citizen"
fps = 120
codec = "av1"
resolution = "1440p"     # native, 720p, 900p, 1080p, 1440p, 2160p (never upscaled)
```

Profile keys: `auto_buffer`, `buffer_seconds`, `resolution`, `fps`, `bitrate_mbps` (`"auto"` or a number), `codec`,
`tracks`, `mic`, `voice` (see the comments of `config.toml`), and the sharing ones (see "Sharing"). The former keys
`hotsampling = true|false` and `hotsampling_factor` are still read without error, but ignored (one enlarged screenshot
key per factor replaces them) and removed the next time the profile is saved. `resolution = "900p"` sits between 720p and 1080p: the
image is reduced to 900 pixels high, aspect ratio kept, and never enlarged (a smaller source stays as it is).

### Audio input and output

Settings › Recording, at the bottom. Both start on "Windows default".

- **Audio input**: the microphone recorded, in the Mic, Mix and Game + Voice + Mic tracks. Another choice applies the
  next time the buffer starts, like the other recording settings.
- **Audio output**: where the app plays the sound of your clips (the editor, "Hear the sound" of a session). It applies
  at once. It does not change the recordings: they have the sound of the PC whatever output it goes to.

A chosen device that is not connected does not stop anything: the Windows default one is used, and the app says so (a
notification for the microphone while the buffer runs, a notice in the editor for the output). It goes back to the
chosen device within a few seconds of its return.

The section `[audio]` of `config.toml` keeps them by the identifier Windows gives each device (`input`, `output`), with
their names (`input_name`, `output_name`), only used to show a device that is not connected. A key left out: the
Windows default. The recordings of `clipper-cli` without a subcommand always use the default microphone; `daemon` reads
`[audio]`.

### Sessions

Library › Sessions keeps one page per evening of play that has at least two clips or screenshots, the old ones included.
A session ends when nothing was played or captured for 90 minutes: it may hold several games, and go past midnight. Its
timeline shows when each clip and screenshot was taken, in one of three looks (Film, Skyline, Polaroids) you choose at its
right; a click on a point finds it in the list below. Edited copies are
listed with the others but not counted.

"Share the evening" tells it with up to six clips and screenshots you choose, in one of three looks (Film, Skyline,
Polaroids) and in the colours of the theme:

- **Image**: a PNG of 1600 × 900.
- **Video**: an MP4 of 1280 × 720, 6 to 13 seconds, with an extract of each clip and its sound. It needs the video
  encoder of the graphics card, as the exports of the editor.
- **GIF**: the same told faster, without sound, 640 × 360. It is made smaller when it is over your Discord limit.

The extract of a clip is taken near its end; the slider moves it. The video has the sound of the game only: "With the
voices" adds your friends and your microphone. A voice chat built into a game is part of its sound: "Hear the sound"
plays what will be posted. **Copy** puts the result on the clipboard, to paste in Discord; **Save…** writes it where you
say. It shows no file name and no folder, and is not added to the library. While a game runs, only the image can be made.

The time played is recorded from this version on (older evenings show none), on this PC only. The first two are switches
in Settings › General, all are in `config.toml`:

| Key in `[sessions]` | Default | Effect |
|---|---|---|
| `play_time` | `true` | Keep the time played. "Erase the play time…" removes what was kept; the clips stay |
| `notify` | `true` | Show the session two minutes after the game, when it has at least two clips or screenshots |
| `look` | `"film"` | Look of the evening: `film`, `skyline` or `polaroids` |
| `recap_sound` | `true` | The video has the sound of the game |

A **recap** tells a week, a month or a year the same way: time played, favorite hour, biggest evening, games (the new ones
marked) and moments, your favorites first. "Share the recap" makes its picture, video or GIF. Nothing of it is stored: it
is worked out from the plays and the library each time.

### Library: list, copy, undo

The search box looks in the names and in the games. The order chosen in the bar is kept for the next start. The "View"
menu has a "Group by game" switch: off, every game is in one list, in that order, and each item says its game.

`Ctrl+C` copies the selected files, to paste in a folder or a conversation. After "Move to Recycle Bin", "Undo" (or
`Ctrl+Z`) puts the files back where they were, with their edit, their shares and their star. It works for the last
deletion, until the app quits. Later, restoring them from the Windows Recycle Bin does the same.

### Favorites and cleaning

A star on a card, or the `F` key on the selection, makes a favorite; the "Favorites" filter shows only them.

Settings › Cleanup › "Open the assistant…" proposes what could go, with the reason, the picture and the size of each:

| Key in `[cleaning]` | Default | Proposes |
|---|---|---|
| `duplicates` | `true` | the same file twice, clips of the same moment, nearly identical screenshots; the best one is kept |
| `poor` | `true` | smaller than 720p, shorter than 3 seconds, or a blank picture |
| `old_months` | `12` | older than this, in months (0: off) |
| `large_mb` | `500` | this heavy or more, in MB (0: off) |

Nothing is checked at first and nothing goes by itself. What you choose goes to the Recycle Bin, so the space is freed
once you empty it. A favorite is never proposed.

## Editor

The editor trims a clip, crops it, sets its sound track by track, gives it a look, fades, a loudness level, speeds and
overlays, and exports a copy. It also edits screenshots (see "Screenshot editor"). **The original is never modified**:
not rewritten, not renamed, not moved, unless you turn on "Replace the original" when exporting.

### Open

"Edit" in the library: menu of a card, toolbar of the selection or the `E` key on a selected clip or screenshot. There
is only one editor: "Edit" on another media reuses it. It is destroyed when closed, with its temporary files.

The video is played as it is by the window. If WebView2 cannot play HEVC (Windows HEVC extension missing), the app
makes an H.264 preview copy (1280 px wide at most), with a progress bar; it only serves the preview, the export always
starts from the original. Each audio track is played separately, with its volume, and kept in sync with the picture.

### Cut, crop, set the sound

- **Timeline**: start and end handles; "Split here" splits at the playhead; a section can be removed (hatched) then
  restored. The duration shown is the one after cuts, and playback skips the removed sections.
- **Format**:
  - **Original**: the picture as it is, or cropped with "Crop…" (free proportions, 16:9, 4:3 or 1:1);
  - **Vertical · crop**: a 9:16 frame over the full height, moved horizontally. It stays put over the
    whole clip, or follows the action: "Follow the action", then place the frame at several moments of the clip, and it
    glides from one position to the next. "Keep it still" removes the positions;
  - **Vertical · blurred background**: the whole picture, centred, on a background made of the same picture enlarged
    and blurred.
- **Sound**:
  - **Original sound**: the Mix as it is, one volume and a mute button;
  - **Separate tracks**: Game, Voice and Mic (those present in the clip), each with its volume (0 to 200 %) and its
    mute; the exported sound is their sum, without the other PC sounds. Touching a track switches to this mode.
  - Everything is heard live during playback. The Game + Voice + Mic track is not offered.
  - **Normalize loudness** (switch above the tracks): brings the copy to −14 LUFS integrated, true peak at −1 dBTP at
    most. The loudness is measured on the first track of the copy (the Mix) with FFmpeg `ebur128`, and the same gain,
    between −20 and +20 dB, goes to every track. A silent clip (under −70 LUFS) is left as it is.
- **Fade in/out** (next to the sound, or in the play bar for a clip without sound): None, 0.25 s, 0.5 s, 1 s or 2 s,
  the same length at both ends. Picture and sound fade together: the copy starts on a black picture in silence and ends
  on one. Overlays fade with the picture.
- **Speed** (play bar, for the section under the playhead): ×0.25, ×0.5, ×0.75, ×1, ×1.5, ×2, ×3 or ×4. The sound keeps
  its pitch (`atempo`). On the timeline a sped-up or slowed-down section keeps its source length and shows a "×N"
  badge; the clock and the total show the length of the copy. Splitting a section gives both halves its speed; a speed
  whose section is gone is dropped.
- **Look** (toolbar): see "Looks". **Overlays** (toolbar): see "Overlays".

The settings are **saved as you go** in `library.db`, tied to the clip: they survive renaming and moving the file, and
disappear with it. "Reset all" goes back to the raw clip. If the file's duration changed, the cuts are brought back
inside the clip, with a warning.

### Shortcuts

| Key | Action |
|---|---|
| `Space` | play / pause (everywhere except in a text field) |
| `I` / `O` | start / end at the playhead |
| `S` | split here |
| `Del` | remove or restore the chosen section |
| `Ctrl+Z` | undo |
| `Ctrl+Y` or `Ctrl+Shift+Z` | redo |
| `←` / `→` | previous / next frame (`Shift`: one second) |
| `Home` / `End` | go to the start / the end of the clip |
| `Ctrl` with `+`, `-`, `0` | zoom the timeline in, out, back to the whole clip |
| Arrows (`Shift`: big step) | move the focused handle or frame |

Over the timeline, `Ctrl` with the wheel zooms where the pointer is and the wheel alone moves along a zoomed timeline;
the waveforms follow.

### Export

"Export…" opens the panel: file, format, preset, quality (**Fast** or **Precise**, no bitrate to set) and file name.

**File** (MP4 by default):

| File | Content | Fast |
|---|---|---|
| MP4 | video according to the format and the preset (see below), AAC tracks | yes, on the conditions below |
| MKV | like MP4, in a Matroska container | yes, on the same conditions |
| WebM (AV1) | AV1 video (a recent card), Opus sound | no: always re-encoded |
| Animated GIF | 480 px high at most (width in proportion), 15 fps at most (a slower clip keeps its own), no sound, one palette per frame | no: always re-rendered |
| Audio only (M4A) | the audio tracks of the copy, in AAC, without picture | no: always re-encoded |

Beyond 30 s, a GIF is not refused, but the panel warns: "A GIF over 30 s is very heavy: prefer a shorter clip.". A
clip without any track to export is refused as audio only: "This clip has no sound.", and no file is written.

- **Fast**: the picture is copied without re-encoding. Cuts fall on keyframes (one per second in the app's clips): the
  start of a section moves back to the previous keyframe, so nothing you wanted to keep is ever lost. The timeline
  shows the adjusted cuts and the panel the gap. The sound is always re-encoded (AAC). Only possible in the Original
  format, without crop, and for a video without B-frames (the case of the app's clips); not with a look other than
  neutral, a fade, a speed on a kept section or overlays (loudness normalisation alone keeps Fast).
- **Precise**: the picture is re-encoded by the graphics card, cut to the frame. In the Original format: the original's
  codec (H.264 if unknown), the original's bitrate scaled to the area kept (4 Mbit/s at least).
- **Original** keeps a Mix first (as recorded, or recomputed in Separate tracks), then Game, Voice and Mic with their
  volumes: the copy stays editable.
- **Vertical** (both): always precise, H.264 1080×1920 (16 Mbit/s above 30 fps, 10 Mbit/s otherwise), a single audio
  track (the mix), MP4 faststart (instant playback on the web). The blurred background costs about real time on a
  1440p 60 fps clip.

The copy goes into the same game folder as the original: `<original name> (edited).mp4` (Original; `(édité)` when the
app is in French) or `<original name> (vertical).mp4`, with ` (2)`, ` (3)`… if the name is taken (the extension is the
one of the chosen file: `.mkv`, `.webm`, `.gif`, `.m4a`). It is written through a `.part` file then renamed. An MP4
copy appears in the library at once, in the same game and at the date of the original; the others do not enter it
(only `.mp4` and `.png` files are media). A canceled or failed export leaves no file.

**Replace the original** (off each time the panel opens, MP4 only) puts the exported clip in the place of the original,
once it is completely written: the original goes to the Recycle Bin, the export takes its name, and the clip keeps its
place in the library, its favourite and its shares. Its edit settings are cleared, as they are now in the file. If the
original cannot go to the Recycle Bin (open in another program, a drive without one…) or is being shared, nothing is
replaced: the copy stays beside it, and the editor says why.

The export runs in the background, at the lowest priority, and does not disturb the replay buffer: on an RX 7900 XT,
an AMF export and the recording run together without dropped frames (`docs/benchmarks/2026-12-plan-5.md`). Closing the
editor does not stop it; a "Copy exported: <name>" toast announces the end, and the editor, if open, offers "Show in
library", then "Share" (see "Sharing"); for an MKV, WebM, GIF or M4A copy, "Open folder" instead, without "Share".
One editor export at a time; it goes ahead of the waiting share copies, without interrupting the one in progress.

### Export presets

The "Export a copy" panel of the editor offers, for the chosen format, the built-in preset ("Original",
"Vertical · crop", "Vertical · blurred background"), its "· Discord" variant (see below), then yours: one `.toml`
file per preset in
`%APPDATA%\Captuwured\presets\`. The panel's "Import…" button copies a chosen file there, never overwriting another
one (` (2)`, ` (3)`… if the file name is taken). An invalid file, or one whose preset name is already taken (case
ignored, built-in ones included), is refused with the reason on import, and ignored (noted in the log) if dropped
there by hand.

"New preset…" writes such a file from the panel, starting from the preset shown: a name, the codec, a limit (file size
or bitrate) and, in the Original format, the tracks kept. A preset of yours is deleted from the panel too (its file goes
to the Recycle Bin).

Example, `presets\TikTok.toml`:

```toml
name = "TikTok 60 s"
format = "vertical_crop"   # original, vertical_crop, vertical_blur
width = 1080               # vertical formats only
height = 1920
codec = "h264"             # same, h264, hevc
video_bitrate_mbps = 12    # absent: bitrate computed
max_duration_s = 60        # absent: no limit (warning only)
# max_size_mb = 50         # largest size of the copy, in MB; in place of video_bitrate_mbps
audio = "mix"              # mix, all
```

Only `name` and `format` are required; a missing key takes the value of the format's built-in preset. `width` and
`height` go together, are even, in 9:16, from 360×640 to 1080×1920. `video_bitrate_mbps` goes from 1 to 200. Vertical
formats only have the Mix (`audio = "all"` is refused). Beyond `max_duration_s`, the export is not blocked: the panel
shows "Longer than 60 s: the platform may refuse the copy.". A preset that sets the codec (other than `same`), the size
or the bitrate always exports in Precise mode.

With `max_size_mb` (1 to 10000, without `video_bitrate_mbps`), the copy aims at 95 % of that size: the video gets the
bitrate the sound leaves it (128 kbit/s per track). If that bitrate is enough for the pictures as they are, nothing
else changes; otherwise they are brought to 1080 pixels on their short side and 60 fps, then, under 2.5 Mbit/s, to
720 pixels and 30 fps. Under 1 Mbit/s, the panel warns that the clip is too long for that size. A GIF and the sound
alone (M4A) ignore the limit. The built-in "· Discord" presets (H.264, Mix only) take the limit of Settings → Sharing,
the one of "Copy for Discord": one compression, edits included, instead of an export then a share copy.

### Looks

"Look" (toolbar) opens a side panel: ready-made looks, then eight sliders to tune them. Built-in looks: Neutral, Vivid,
Cinema, Cold, Warm, Black and white; then yours. The preview follows the sliders approximately (CSS filters, no
sharpness or grain, the blurred background of "Vertical · blurred background" not filtered); the export is exact, done
by FFmpeg in Precise mode. In a GIF the look comes before the palette; an audio-only copy (M4A) ignores the look, the
fades of the picture and the overlays, and keeps the sound settings.

| Slider | Range (neutral first) | FFmpeg filter |
|---|---|---|
| Exposure | 0, −2 to 2 stops | `exposure` |
| Contrast | 0, −1 to 1 | `colorlevels` |
| Saturation | 0, −1 to 1 (−1: grey, black and white) | `huesaturation` |
| Vibrance | 0, −1 to 1 | `vibrance` |
| Temperature | 6500, 2000 to 12000 K | `colortemperature` |
| Sharpness | 0, 0 to 1 | `cas` |
| Vignette | 0, 0 to 1 | `vignette` |
| Grain | 0, 0 to 1 | `noise` |

"Save as look…" writes the sliders under a name into `%APPDATA%\Captuwured\looks\`, one `.toml` file per look;
"Import…" copies a chosen file there (` (2)`, ` (3)`… if the file name is taken); a user look can be deleted from the
panel (its file goes to the Recycle Bin). The rules are those of the export presets: built-in looks first, then yours
by name; a file larger than 64 KiB, invalid, or whose name is already taken (case ignored, a built-in look's name in
any language included) is refused with the reason on import, and ignored (noted in the log) if dropped there by hand.

Example, `looks\Moody.toml`:

```toml
name = "Moody"
exposure = -0.2      # −2 to 2
contrast = 0.25      # −1 to 1
saturation = -0.3    # −1 to 1
vibrance = 0.1       # −1 to 1
temperature = 5600   # 2000 to 12000, 6500 neutral
sharpness = 0.2      # 0 to 1
vignette = 0.4       # 0 to 1
grain = 0.1          # 0 to 1
```

Only `name` is required; a missing slider is neutral. Any other key is refused.

### Overlays

"Overlays" (toolbar) opens a side panel to add up to 8 overlays on the copy, combined freely:

- **Text** (200 characters at most): font (Segoe UI, Segoe UI Black, Bahnschrift, Consolas, Georgia, Impact, all
  shipped with Windows), bold, shadow;
- **Logo…**: a PNG image (16 MB at most), copied into `%APPDATA%\Captuwured\overlays\` when chosen (` (2)` if the name
  is taken) and referenced by its file name;
- **Game and date**: the game of the clip and the date it was taken, in the app's language.

Each one is placed by dragging it on the preview, resized by its corner (arrow keys: 1 %, `Shift`: 10 %), with an
opacity and, for text, a colour among eight swatches (white, black, the theme accent, yellow, red, green, cyan,
magenta). The editor page draws the overlays into one transparent PNG at the exact size of the copy, and FFmpeg lays it
over the pictures (`overlay`), after the look and before the fades. If the crop, the format or the preset changed the
size in between, the layer is drawn again at the new size, never stretched. A logo whose file cannot be read refuses
the export with its name.

### Screenshot editor

"Edit" on a screenshot opens it in the same editor, with its own tools; the settings are saved as you go in
`library.db`, tied to the screenshot, and "Reset all" clears them.

- **Crop…**: free proportions, 16:9, 4:3 or 1:1.
- **Blur a zone**: drag on the image to draw a blurred zone (16 at most), to hide names, chat or personal
  information. Each zone is blurred strongly (`avgblur` twice, at least 8 px of the copy), clipped to the crop.
- **Look** and **Overlays**: the same as for clips (the logo, the game and the date included).
- **Size**: Original, ½, ⅓, ¼ (for example to bring an enlarged ×2, ×3 or ×4 capture back to the screen's size: Lanczos
  then a light `cas` sharpening), or ×2
  (upscale: Lanczos then sharpening with `cas`). A side is 16384 px at most (16383 in WebP): a larger ×2 is refused.
- **Format**: PNG, JPEG (quality ≈ 95 %) or WebP (lossy, quality 90).

The preview is computed by FFmpeg (overlays drawn over it by the page). "Export" writes `<original name>
(edited).png|jpg|webp` next to the original (`(édité)` when the app is in French; ` (2)`… if the name is taken),
through a `.part` file then renamed. A PNG copy enters the library and the editor offers "Show in library"; a JPEG or
WebP copy does not, and the editor offers "Open folder". "Replace the original" works as for a clip, for a PNG only.

## Sharing

A clip or a screenshot is shared in one gesture to three destinations: **Fireshare** (your server), **Copy for
Discord** and **ShareX uploaders** (`.sxcu`), with catbox.moe built in. **The original is never modified**: what
leaves is a copy, or the file read as it is.

### Share

- Library, menu of a card:
  - "Share" (`P` key on the selection): to the default destination of the game's profile. If it is not set up,
    Settings open (nothing is shared);
  - "Share to…": Fireshare (if set up) as "Fireshare · public" or "Fireshare · private", Copy for Discord, catbox.moe
    and your uploaders;
  - "Copy link" when the media is already shared.
- Editor: "Share" in the status bar once the export is done. The exported copy leaves as you set it, without a new copy
  if it is already H.264 with one track at most and 1080 high at most.
- The library's "Shares" panel: shares in progress and recent ones, with progress, "Cancel", "Try again" and
  "Copy link". An automatic upload held by "After the game" shows "Waiting for the game to end"; a Fireshare video made
  public, "Shared · public". The panel opens as a floating pane, like the export one. At the bottom:
  - "Remove unavailable" removes from the list the failed and canceled shares and those whose media no longer exists;
  - "Clear history" (confirmed in the panel) removes all finished shares: uploads in progress go on and stay in the
    list, and links already online stay valid.

  Removing a share only deletes its line and, if it had one, its temporary copy (only in the share copies folder);
  never the media itself.
- Success: the link is copied to the clipboard, with the notification `Link copied: <url>`, and the card shows
  "Shared". A media item already shared to a destination is never sent again: the link is copied again (for Discord,
  the copy is put back on the clipboard). A failed or canceled share can be started again.

### Share several at once

Select several clips or screenshots (Ctrl+click, Shift+click, Ctrl+A), then "Share (n)" or "Share to…" in the menu,
or `P`. Each media gets its own share in the queue, as if shared alone, but you hear about them once, when the last
one is over:

- the links are copied together, one per line, in the order of the selection;
- for Discord, the files are put on the clipboard together, 10 at most (what a Discord message takes): paste them in
  one message. With more than 10, the library offers "Copy files 11–20 of n" for the next ones;
- a single notification says how many went through and how many failed (details in the "Shares" panel).

The "fichier public" warning of a ShareX host is asked once for the whole selection.

When every link is a catbox.moe link, the library offers "Create a catbox.moe album": one link for all the files. The
album is anonymous, so nobody (you included) can change or delete it afterwards; the app asks before making it.

The copy sent (Fireshare, `.sxcu`) is an H.264 faststart MP4: 1080 high at most (aspect ratio kept), 60 fps at most,
about 12 Mbit/s at 1080p60 (4 Mbit/s at least), one AAC track. The sound is the Mix; without a Mix, the
"Game + Voice + Mic" track, otherwise the Game track, otherwise no sound. It is made in the export queue, at the lowest
priority, then deleted once the share is done. A screenshot leaves as a PNG as it is.

An interrupted share (network, PC shut down) resumes on its own, including at the next launch. Transient errors are
retried (30 s, 2 min, 10 min, then every 30 min, 8 attempts at most), the others fail with the reason, in the app's
language.

### Fireshare

Settings → Sharing: server address, **upload token** (created in Fireshare: Settings → Security → Upload Tokens),
and, to make videos public, the account's user name and password. "Test" checks the token and the account, and says
whether the server accepts images.

- The token and the password are stored in **Windows Credential Manager**, never in `config.toml` nor in the log:
  `Captuwured/fireshare/token` and `Captuwured/fireshare/password`. The window only shows "Saved".
- An `http://` address is accepted with a warning: the token and the password travel in clear text. `https` uses the
  Windows certificates: a server signed by your own authority works if it is installed in Windows.
- Above 64 MiB, the upload goes in 8 MiB chunks and resumes at the last chunk received.
- The link is only copied once Fireshare has the video (polled for 10 min at most).
- Visibility: **private** by default (the video is hidden from the lists, the link works anyway without an account),
  to be changed per profile (`fireshare_public`) or when sharing ("Fireshare · public" / "Fireshare · private" in
  "Share to…"). In "public", the app signs in with the account and makes the video public. With two-step
  verification on, it stays private and the notification says so.
- A game unknown to Fireshare is sent without the `game` field. A Fireshare too old gives "Update Fireshare". A server
  without an image folder refuses screenshots (a single notification).

### Copy for Discord

"Copy for Discord" encodes a copy that fits under Discord's limit and puts it on the clipboard as a file: paste it with
`Ctrl+V` in a channel or a direct message. Nothing is sent over the network.

- Limit: `discord_limit_mib`, **20 MiB** by default (free limit, docs.discord.com, December 2026). Settings also offer
  50 (Nitro Basic, boost level 2), 100 (boost level 3) and 500 MiB (Nitro).
- The copy aims at 95 % of the limit. It goes down to 720p at 30 fps when the bitrate is too low for 1080p at 60 fps;
  too long even then, it is refused before any encoding ("Too long for Discord: cut it in the Editor or share to
  Fireshare"). If it still goes over, a second attempt runs at 85 % of the bitrate.
- It stays next to the original, `<name> (Discord).mp4` (` (2)`… if the name is taken), and appears in the library. A
  screenshot is copied as an image (as JPEG only if the PNG is over the limit).

### YouTube

Only in a build made with a key of YouTube (see "Build with YouTube"): the public releases have none for now, and show
nothing of it. What is kept and sent: `PRIVACY.md`.

- **Connect:** Settings → Sharing → YouTube → "Connect…". Google's page opens in your browser: leave the box that
  allows uploads ticked. Captuwured gets the permission to send videos and nothing else. The access is kept in
  Credential Manager (`Captuwured/youtube/refresh_token`). "Disconnect" gives it back to Google and deletes it.
- **Send:** "Share to…" → "YouTube…", for one clip at a time. The dialog asks for the title, the description, who can
  see the video (public, unlisted or private) and its sound: "Game, voice and microphone" or "Game only"; a clip that
  only has the Mix offers "All the sound of the PC". The last visibility comes back, but never "Public".
- **Quality:** the video leaves at its own size and quality, without re-encoding; only its sound is put together in one
  track. An export of the editor leaves as it is.
- A video never leaves on its own: YouTube is neither a default destination nor one for automatic sharing. While a game
  runs, the upload rate is the one of the game's profile.
- After a cut or a restart, the upload goes on from where YouTube had it, never twice. Signed out meanwhile, the video
  waits ("Waiting for your sign-in") and goes on once you are connected again. Once YouTube has the whole file, the
  share can no longer be canceled: delete the video on YouTube. When YouTube never confirms a video, Captuwured does not
  send it again by itself: it tells you to look at your channel first.
- YouTube refuses a video over 15 minutes on a channel whose phone number is not verified.

### ShareX uploaders (`.sxcu`) and catbox.moe

- **catbox.moe** is built in: anonymous upload, no account, files of 200 MB at most.
- "Import a .sxcu…" (Settings → Sharing) first shows the service, the address and the fields sent. The uploader is
  kept in `%APPDATA%\Captuwured\uploaders\<name>.sxcu` **without its secrets**: every header value, and every argument
  whose name contains `key`, `token`, `auth`, `secret`, `pass` or `hash`, goes into Credential Manager
  (`Captuwured/uploader/<name>/<field>`).
- Supported subset: `POST` or `PUT`, `MultipartFormData` or `Binary` body, `Headers`, `Arguments`, `Parameters`, `URL`
  and `ErrorMessage` as `{response}` or `{json:…}` (and `$json:…$`). The rest (regex, XML, other bodies…) is refused
  on import with the reason, like a file over 64 KiB, an address that contains credentials or the name `catbox.moe`.
- **Public file**: before the first upload to an uploader, the app warns once that the file becomes public at a third
  party host (consent kept in `share.public_ok`). A profile can only choose that uploader for automatic upload once the
  warning is accepted. Removing an uploader, or importing one under the same name, clears its consent: the warning
  comes back. A failed import leaves the old uploader and its secrets untouched.

### Profile settings and automatic upload

`[share]` section of `config.toml`: `default_destination` (`fireshare`, `discord` or `sxcu:<name>`), `fireshare_url`,
`fireshare_user`, `discord_limit_mib`, `upload_limit_mbps` (upload rate in game, 5 MB/s by default), `public_ok`.

Profile keys (Settings window, game profile, "Sharing" group):

| Key | Default | Effect |
|---|---|---|
| `upload_auto` | `false` | share every saved clip |
| `upload_screenshots` | `false` | also share every screenshot |
| `share_destination` | the one of `[share]` | the profile's destination |
| `upload_when` | `limited` | while playing: `limited` (capped rate), `after_game` (upload at the end of the game), `now` (full rate) |
| `fireshare_public` | `false` | public Fireshare videos |
| `share_strip_voice` | `false` | copies without voice or mic: the Game track alone; without a Game track, the share is refused |

The profile of a media item is the one of the game in progress, otherwise the one whose name matches the media's
folder, otherwise the default profile. Automatic upload only applies to clips and screenshots taken in game, never to
a rescan or an export. `upload_when` only applies to automatic uploads while a game is detected: outside a game, and
for every share started by hand, the upload goes at full rate. `after_game` is the one of the share, at the time of the
request: the upload only starts once the game is closed. The rate of an upload under way follows the profile of the
**game in progress**, at every game change: capped for `limited`, and for `after_game` (an upload under way is never
paused), full rate for `now`. "Remove my voice and mic" (`share_strip_voice`) does not apply to an editor export shared from the editor.

## Stream Deck (experimental)

A plugin for the Stream Deck software, 7.1 or newer, puts Captuwured on the keys of a Stream Deck plugged into the same
PC. **Experimental: it was written without a Stream Deck at hand**, and tested against a stand-in for its software only.
Tell us what works and what does not in an issue.

| Key | Effect |
|---|---|
| Save a clip | saves the last moments; shows how long it keeps while it records |
| Take a screenshot | takes a screenshot of the game |
| Start or stop recording | a red dot: the last moments are kept; hold the key for one second to stop (a tap would lose them) |
| Latest capture | shows it, and opens it in Captuwured; several keys show the ones before, row by row |

A check mark tells that the clip or screenshot is saved, a warning sign that it failed. "App closed": Captuwured is not
running, is too old, or "Control from other devices" is off (Settings > General). The plugin talks to the app over a
pipe of your Windows user: nothing goes on the network.

To install it, double-click `xyz.raidtech.captuwured.streamDeckPlugin`. To build that file, with Node 24 or newer:

```powershell
npm --prefix streamdeck ci
npm --prefix streamdeck run pack    # in streamdeck\dist\
```
