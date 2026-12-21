# Play sessions: the page of an evening, and its picture to share

Written on 2026-12-21, waiting for the user's approval. Replaces the in-game
markers of the V1 roadmap, which the user dropped ("ça m'a pas l'air très
utile").

## Intent

The user, in their words: a timeline per session when several clips or
screenshots were taken in it, "un peu comme un wrapped spotify ou un
checkpoint discord". Asked whether it is for looking back at one's evenings
or for showing something to friends: **both**.

So the app tells the story of an evening of play (what, how long, what was
captured and when), and turns it into one picture to paste in Discord.

### Goals

- Every evening with captures has its page, old ones included.
- Finding the clip of a moment by its place in the evening.
- A picture good enough to be posted as it is, in two clicks.
- Play time is recorded from this version on, so that the later recap has
  data to work with.

### Non-goals (this version)

- The recap of a month or a year, and the video of the evening: next projects
  (see the end).
- Automatic clips, highlights or scores: nothing guesses what was good.
- Anything online: no account, no comparison with friends.

### Anti-goals

- Annoying during play: nothing is shown while a game runs.
- Surveillance: play time never leaves the PC, can be turned off and erased.

## What decides the design today

- The index knows the game, kind and local time (`taken_at`) of each media:
  enough to rebuild past sessions.
- The engine reports `GameStarted` / `GameStopped`; the app only keeps the
  current state. **Past play time does not exist and cannot be recovered.**
- `taken_at` of a clip is when it was **saved**, its end. Exports and Discord
  copies keep the date of their original in their name.
- The notifications, the clipboard for pictures and the drawing of an image by
  a canvas of the window (overlays) already exist.

## What a session is

- A stretch of play without a break of **90 minutes or more**. Its events are
  the recorded plays and the media.
- **It may hold several games**: an evening on Helldivers 2 then Counter-Strike
  is one session, its timeline showing one coloured stretch per game.
- It crosses midnight without being cut; it is dated by its start.
- It is listed when it holds **at least 2 media**. The others are not shown,
  but their play time is kept.
- Desktop media join a session that has a game; alone they make none.
- Edited, vertical and Discord copies are not events: they are not counted, and
  the page shows them with their original.
- Without recorded play (old media), it goes from the first to the last media,
  and the page says no play time instead of inventing one.

## What the user sees

### Navigation

"Sessions", under Library, after Games.

### The list

Most recent first, by month. Each session is a wide card: date, times, games
with their icon, counts, and up to four thumbnails.

### The page of a session

```
‹ Sessions
Saturday 20 December                          [ Create a picture ]
21:04 → 23:47 · 2 h 43 played · 4 clips · 7 screenshots

      Helldivers 2                            Counter-Strike 2
21:04 ━━●━━━━━━━━●●━━━━━━━━━━●━━━━━   ━━━━━━━━━━━━━━●━━━━━━ 23:47
        21:12    21:40       22:31                  23:40

[thumb 21:12] [thumb 21:40] [thumb 21:41] [thumb 22:31] …
```

- A point of the timeline is a media, with its own look for clips and
  screenshots. Hovering shows its thumbnail and time; clicking selects its card
  below and scrolls to it. Points too close merge into one with a count.
- The cards are those of the library, with the same actions.
- Points are reachable with the keyboard, and read as "Clip, 21:40".

### The notification

Two minutes after a game ended, if no game runs and the session has at least 2
media: "Your session: 2 h 43, 4 clips, 7 screenshots", with a button to its
page. The two minutes absorb a crash or a restart. Once per session, again only
if it has new media. Can be turned off.

### The picture

- 1600 × 900 PNG in the colours of the current theme: date, games, time played,
  counts, timeline, and up to four pictures.
- The app proposes the pictures, spread over the evening; the user replaces
  any of them by choosing other media of the session.
- Two buttons: **Copy** (to paste in Discord) and **Save…** (dialog, in
  Pictures by default). It is not added to the library, or it would count as a
  capture.
- It shows no file name, no folder and no Windows user name. The name of the
  app is written small in a corner.

### Settings, General

- "Keep my play time" (on by default), with "Erase the play time…".
- "Show my session when I stop playing" (on by default).

## Approaches

**Where sessions come from**

1. **Computed from media and plays when asked** (chosen): works at once on old
   captures, and follows files that are renamed, moved or deleted.
2. Stored as rows when a game ends: faster to read, but old evenings have none,
   and each deletion or renaming has to be repaired.
3. From media only, with no play recorded: smallest, but no time played, and a
   recap with nothing to tell.

**Where the picture is drawn**

1. **By a canvas of the window** (chosen): the themes, fonts and languages are
   there, as for the overlays.
2. By Rust: independent of the window, but needs its own text layout and
   fonts.

These are the builder's calls; the user left the how to us.

## How it is built

- `clipper-library`: schema 4 adds `plays` (`id`, `game`, `exe`, `started_at`
  and `ended_at` in local time like `taken_at`, `seconds` measured apart so that
  a clock change does not count). It has no link to `media`: deleting clips
  keeps the time. A module `sessions` groups both; pure, tested without a
  database.
- App: a play opens on `GameStarted` and closes on `GameStopped` or when the app
  quits. Its end is written every minute, so a crash loses one minute at most.
  The name of its game is read from its profile when shown, so a game renamed
  in the app renames its plays.
- With play time turned off, nothing is written; sessions still come from the
  media.
- Commands: `sessions_list`, `session_get`, `plays_erase`, and those that copy
  and save the picture. The id of a session is its start time.
- The page listens to the existing library events to stay up to date.
- The usual rules hold: strings in English and French, parts documented in
  `addons/STYLES.md`, fake backend and contract fixtures, guide in both
  languages.

### Risks

- A canvas that draws an image of another origin can no longer be read, and the
  thumbnails (480 px) are too small for the picture. The protocol serves larger
  ones at an address of their own, with the `Access-Control-Allow-Origin`
  header. To check in the real app: the browser preview does not show it.
- An index with the new schema cannot be opened by version 0.1.2: going back to
  it after the update would leave the library unreadable there.
- `plays` lives in `library.db`: an unreadable index is set aside, and the play
  time with it. Accepted; the file set aside stays on the disk.

## Left to the builder

The look of cards and points within the Windows 11 style, the distance under
which points merge, the layout of the picture for 1 to 4 images, exact wording.

## Next projects, each with its own design

1. **Recap** of a month and a year: cards that follow one another (most played
   game, time, biggest evening, favourite hour, new game), and their picture.
2. **Video of the evening**: the clips of a session put together, with the time
   and the game between them.
3. **Favourite** star: put forward in the recap, and kept by the future
   library auto-cleanup.
