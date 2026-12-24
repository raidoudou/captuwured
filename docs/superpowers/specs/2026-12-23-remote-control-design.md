# Remote control: an Edge for the Xeneon, then a Stream Deck plugin

Date: 2026-12-23. Status: to be approved.
The user chose the direct link, and the Edge before the Stream Deck.
"(call)" marks a choice made here, not one the user stated.

## Intent

Save a clip or take a screenshot from a touch screen or a key next to the
keyboard, and **see** that it worked, without leaving the game. A hotkey
already sends the order; what is missing is the answer: is it recording, was
the clip saved, what does it look like.

### Goals

- Clip, screenshot, start and stop of the recording, from the Xeneon.
- The live state on the Xeneon: game, recording or not, last captures.
- An Edge Island when a clip or a screenshot is saved.
- The same link serves a Stream Deck plugin later, without Raidtech Edge.

### Non-goals (this version)

- Control from a phone or another PC.
- Deleting, renaming, sharing or editing from the Xeneon.
- Playing the clips on the Xeneon; favourites (later).
- Publishing: the Edge in the Store, the plugin on Elgato's Marketplace.

### Anti-goals

- A door a website or another PC could open.
- Touching the Xeneon makes the game lose footage or its window.
- Captuwured gets slower or fails to start because of the link.

## Approaches considered

1. **A direct link: a named pipe served by Captuwured (chosen).** Orders and
   live state both ways. Browsers cannot reach a pipe, unlike a port on
   `localhost`. The Edge hub already talks to Discord and ARC Raiders this way.
2. **Orders on the command line** (`captuwured.exe --clip`). Simple, but
   nothing comes back, so no live state.
3. **Everything through Raidtech Edge.** A Stream Deck would then need
   Raidtech Edge installed.

## What the code imposes today

- **A screenshot is of the game only while it is in front**, else of the
  monitor under the cursor (`plan_screenshot`). A touch on the Xeneon can take
  both away from the game: the order as it is could photograph the Xeneon.
- **Stopping the recording throws away what it held** (`StopRecorder`). It is
  not a pause, and one wrong tap would lose the last minute.
- **Without a game, the recording is of the monitor under the cursor**: again
  possibly the Xeneon.
- A clip can still be saved for 60 s after a game ends; `EngineStatus` does
  not say so.
- `EventSink` (`host.rs`) already sees every state change and saved file.

## The link

A new module of the app, `remote`, serves `\\.\pipe\captuwured`.

- **Access:** the current Windows user only (explicit DACL), remote clients
  rejected, first instance required. Name taken: logged, the app goes on
  without the link.
- **Format:** one JSON object per line, UTF-8, 64 KiB at most per line from a
  client. A malformed line gets an error; an oversized one closes the client.
- **Clients:** 8 at most. Each has a bounded queue: a client that does not
  read is dropped, and never blocks the engine.
- **Setting:** `[remote] enabled`, on by default (call: it gives a program of
  the user nothing it could not already do). Settings has a switch, "Control
  from other devices" / « Contrôle depuis d’autres appareils ». Applied at
  once.
- **Tests:** `CAPTUWURED_REMOTE_PIPE` replaces the name, on both sides.

From a client; `id` is echoed in the answer:

| Request | Effect |
| --- | --- |
| `{"id":1,"do":"clip"}` | Saves a clip, as the hotkey does |
| `{"id":2,"do":"screenshot"}` | The game followed, wherever the focus is; without one, or minimized, the main monitor |
| `{"id":3,"do":"recording","on":true}` | Starts or stops; nothing if already so. Without a game, the main monitor |
| `{"id":4,"do":"recent","count":12}` | The last captures, 24 at most |
| `{"id":5,"do":"thumb","media":42,"large":false}` | Its JPEG thumbnail, in base64; `large`: sharp enough to fill the Xeneon |
| `{"id":6,"do":"open","media":42}` | Shows it in Captuwured, on the PC |
| `{"id":7,"do":"hotsample","factor":2}` | `screenshot`, enlarged 2, 3 or 4 times (added 2026-12-24) |

An answer is `{"id":1,"ok":true,…}` or `{"id":1,"ok":false,"error":"…"}`, in
the app's language. `ok` for a clip or a screenshot means **asked**: the
result is an event.

From Captuwured:

| Event | Content |
| --- | --- |
| `hello` | `protocol: 1`, version of the app, `hotsample`: the factors it takes (absent: no such order); first line |
| `status` | running, error, game, recording or not, seconds kept; after `hello`, then at each change |
| `saved` | clip or screenshot, media id, game, length, time |
| `failed` | an order refused or failed (nothing recorded, one already running…): the text the app shows |
| `not_enlarged` | the enlarged screenshot asked will be a normal one (the game did not follow, or is not there); `saved` comes next |
| `library` | the captures changed: ask `recent` again |

A media is an **id** of the index, never a path: the link gives no path and
takes none. `saved` is sent once the file is indexed, so its thumbnail works.
Unknown fields are ignored; an unknown `do` gets an error.

## The Edge

Source in the Raidtech Edge repository, `modules/captuwured`, built like
EdgeStart: `hub.ts` (pipe client), a view, an island. English and French.
Requires hub 0.16 or newer. It follows that repository's `DESIGN.md`.

- **`hub.ts`** connects, retries every 5 s (call), keeps the last status and
  passes on ids only. Thumbnails are served under a random token, new at each
  start (the hub lets any web page read its routes, and ids can be guessed), and
  kept in memory, 48 at most.
- **View:**

```
● Star Citizen · keeps the last 60 seconds

[  CLIP  ]   [ SCREENSHOT ]   [ STOP (hold) ]

Latest   [img] [img] [img] [img]
```

- **Clip** and **Screenshot** act on a tap. The button shows that it works,
  then "Saved" or the reason of the failure; after 15 s without an event, "No
  answer".
- **Stop needs a hold**, since it loses what is kept. **Start** is a tap.
- **Clip stays active without a recording** (the 60 s above): the refusal is
  shown if there is nothing to save.
- **A capture tapped** grows on the Xeneon, with "Open on the PC". This second
  step keeps a stray tap from covering the game.
- **Captuwured closed:** "Captuwured is not running", and the buttons are off.
  Too old or link off: the same screen says how to turn it on. No launch from
  the Xeneon (call).
- **Island:** "Clip saved" with its thumbnail for 5 s, or the failure in
  `danger`; a tap opens the Edge. No permanent island while recording (call:
  EdgeStart already shows the game). The hub's own settings can mute it.

## The Stream Deck plugin (second step, its own plan)

- A Node plugin on the same pipe, for Stream Deck 7.1 or newer, handed out as
  a `.streamDeckPlugin` file with Captuwured's releases: no account, no cost.
- Three keys: Clip, Screenshot, Recording (long press to stop). Each shows its
  state, a check when saved, an alert on failure.
- Needs a real device to be called done. None was connected on 2026-12-23.

## Checks

- **Captuwured:** protocol parsing, limits, slow and lost clients, setting
  turned off and on, name taken, a real pipe round trip; the choice of what a
  remote screenshot shows, as a pure function next to `screenshot_subject`.
- **Contract:** one JSON fixture of every message, written by the Rust tests
  and read by the Edge's, copied into the Raidtech Edge repository.
- **Edge:** a fake pipe for every state (closed, no game, recording, stopped,
  saving, saved, failed, no capture), in both languages and orientations, on a
  second hub with its own port and data; the case added to `tools/island-lab`.
- **For real, with no game running or with the user's OK:** a touch during a
  game captures the game, not the Xeneon, and the game keeps its place.

## Order

1. The link and its setting, in Captuwured, on the branch `remote-control`.
2. The Edge, on a branch of Raidtech Edge in its own worktree (its main folder
   holds unfinished work of the user's), installed on the user's PC only.
3. After the user's trial: the Stream Deck plugin.

Nothing is merged, pushed or published without the user's OK.

## Left to the builder

Threads and structures of `remote`, how the main monitor is passed to the
engine for a recording without a game, exact layout of the view, wording.
