# Upload to YouTube

Date: 2026-12-23. Status: to be approved.
The user chose YouTube before the Stream Deck, and signing in with Google
inside Captuwured. "(call)" marks a choice made here, not one the user stated.

## Intent

Put a clip on one's own YouTube channel from the library, without opening
YouTube: choose the title and who can see it, send, get the link.

### Goals

- Sign in once from the settings, disconnect as easily.
- Title, description and visibility chosen for each video, before it leaves.
- The existing queue: progress, retries, restart of the app, link copied.
- The best picture the clip has: not the 1080p copy of the other hosts.

### Non-goals (this version)

- Automatic uploads. YouTube is never a default destination, neither of the
  app nor of a game.
- Several clips at once; screenshots; playlists, tags, thumbnails, scheduled
  publication; changing or deleting a video already sent.
- Opening the feature to everybody: that needs Google's verification (last
  section).

### Anti-goals

- A video sent without the user having seen its title and visibility.
- A second copy of a video on the channel after a network cut.
- The voice of friends on YouTube by surprise.
- The Google key or the user's access in the code, a log or an error.

## Approaches considered

1. **Sign-in inside Captuwured, one Google project for the app (chosen).** Two
   clicks for the user. Costs a verification by Google before a wide release,
   and 100 uploads a day for all users together.
2. **Each user makes their own Google project.** No shared limit, but a dozen
   technical steps before the first video.
3. **No sign-in: open YouTube's upload page.** Nothing to verify, but nothing
   followed and no link. Kept as the way out if Google ever blocks 1.

## Established facts

Tried on 2026-12-23 with the user's account and the project "Captuwured"
(External, Testing): sign-in not blocked, access renewed without asking, an
upload cut in half and resumed, "unlisted" kept, link visible to others.

Read in Google's documentation the same day:

- `youtube.upload` is enough to send a video. It does not allow reading the
  channel or the video afterwards.
- While the project is in Testing: only the test users listed, and they sign in
  again every 7 days.
- 100 `videos.insert` a day for the whole project; reset at midnight, Pacific
  Time.
- Since 2026-11-02, videos of unverified projects are no longer forced private.
- Desktop apps: loopback address `http://127.0.0.1:<port>`, PKCE; their client
  secret is not considered confidential. Credentials must not be in an open
  source repository.
- The app must let the user choose public, unlisted or private, accept titles
  of 100 characters, add nothing of its own to the text, link YouTube's Terms
  of Service and a privacy policy, and offer a way to revoke the access.

## What the code imposes today

- A destination is `fireshare`, `discord` or `sxcu:<name>`
  (`shares::Destination`). A share is a row of the library with its settings
  frozen as JSON (`SharePrefs`): new optional fields need no new schema.
- The copy for the web hosts is re-encoded, 1080p at most
  (`share_plan(ShareCopy::Web)`).
- A clip has several sound tracks (mix, game, voice, microphone).
- A share asked by hand ignores the game: it is never slowed down.
- The same media is not sent twice to one destination: asked again, its link is
  copied again.
- `clipper_upload::Http` streams a whole file, not a part of it, and `classify`
  reads a 308 as a redirection.

## The Google key

`app/src-tauri/build.rs` reads the environment variable
`CAPTUWURED_YOUTUBE_CLIENT`: the path of the JSON file downloaded from Google
(the user's is `C:\Users\raid\captuwured-keys\youtube-client.json`). Its
`client_id` and `client_secret` are built into the program. A path that is set
but unreadable fails the build.

**Without the variable, YouTube does not exist in the app**: no menu entry, no
settings. So a build of someone else works as today, and **public releases stay
without YouTube until Google has verified the app** (call): before that, anyone
but a test user would only meet a refusal. `scripts/release.ps1` clears the
variable unless it is run with `-YouTube`.

## Signing in

In Settings > Sharing, a group "YouTube":

- **Not connected:** "Connect a YouTube account", its button "Connect…".
- **Waiting:** "Finish in your browser", its button "Cancel". Given up after 5
  minutes.
- **Connected:** "Connected", and "Disconnect". The name of the channel is only
  known once a first video is sent (its answer holds it): shown from then on.
- **To connect again:** "Google asks you to sign in again", its button
  "Connect…".

The browser opens on Google's page; Captuwured listens on a random port of
`127.0.0.1` for the answer only, checks a random `state`, and uses PKCE (S256).
The page shown at the end says, in the app's language, that it can be closed;
the window of Captuwured comes back to the front. If the upload box was left
unticked on Google's page, it is said and nothing is saved.

The refresh token is kept in the Windows Credential Manager
(`youtube/refresh_token`), nowhere else. The access token stays in memory and
is renewed when it has less than 5 minutes left. The name of the channel goes
in `config.toml` (`[share] youtube_channel`).

**Disconnect** asks first when a video is being sent (it is cancelled), revokes
the access at Google, then deletes the token and the name of the channel. If
Google cannot be reached, the token is deleted all the same and the user is
told where to remove the access (`myaccount.google.com/connections`).

Two links under the group: YouTube's Terms of Service, and the privacy policy
of Captuwured (a new `PRIVACY.md` at the root of the repository, which says
what is kept, where, and links Google's).

## Sending a clip

"Share to…" has an entry **"YouTube…"** for one clip. It opens a dialog:

```
Send to YouTube                                   Channel name
┌──────────────┐  Title                                38/100
│  thumbnail   │  [Star Citizen · December 23, 2026        ]
│   0:42       │  Description
└──────────────┘  [                                        ]
Visibility     ( ) Public  (•) Unlisted  ( ) Private
               Only people who have the link can see it.
Sound          [ Game, voice and microphone            ▾ ]
[ ] Made for kids
YouTube's Terms of Service · Privacy
                                       [Cancel]   [Send]
```

- **Title:** the name of the clip if the user gave it one, else the game and
  the date, as the language writes it (call). 1 to 100 characters, without `<`
  or `>`: "Send" stays disabled and the reason is written under the field.
- **Description:** empty; 5,000 bytes at most.
- **Visibility:** unlisted the first time, then the last one used (call),
  except public, never kept: publishing is always a choice of the moment.
- **Sound:** "Game, voice and microphone" (the track of that name, else the
  game, voice and microphone tracks added together) or "Game only"; starts from
  the profile's "without the voices" setting. A clip that only has the Mix, which
  holds everything the PC played, offers "All the sound of the PC" instead, said
  as such. "Game only" is not offered without a game track; if the profile asks
  for it, the dialog says why it cannot and "Send" waits for another choice. An
  export of the editor keeps the sound its author chose: no choice shown.
- **Made for kids:** off. YouTube requires the answer.
- A clip over 15 minutes shows a note: YouTube refuses it on a channel whose
  phone number is not verified.
- The category is Gaming. Nothing is added to the text.

Not connected, or to connect again, the dialog shows the connection first, then
the form. It asks Google for a fresh access when it opens, so that the weekly
sign-in of the testing period comes before the title is typed, not after.

"Send" closes the dialog and the share joins the queue. A clip already sent has
its entry checked; chosen again, its link is copied, as everywhere.

An export of the editor is a clip of the library: it is sent the same way,
vertical ones included. YouTube decides alone what is a Short.

## The file that is sent

New `ShareCopy::Original`: the size, frame rate and codec of the clip, one
sound track, `moov` first. It has a plan of its own: `share_plan` always
re-encodes today.

- A file with one sound track at most, and the one chosen, is sent untouched.
  The real tracks of the file are counted: `SourceInfo.tracks` leaves out the
  combined one, and friends' voices would pass for "Game only".
- Otherwise the video is copied without re-encoding and the sound chosen is
  made into one track. It takes seconds and loses nothing.
- A clip whose video cannot be copied (`fast_allowed` is false) is re-encoded at
  its own size.

HEVC and AV1 are accepted by YouTube. HDR is kept when the video is copied; the
re-encoding turns it to 8 bits, as the other exports do.

## The queue

`Destination::YouTube` (`youtube`). `SharePrefs` gains an optional `youtube`:
title, description, visibility, made for kids. The stages are `pending`,
`copying`, `uploading`, `done`: the link (`https://youtu.be/<id>`) is in the
answer of the upload.

- **The session** (the address Google gives for one upload) is kept in
  `chunk_key`, only as long as the very same file is there. A new copy, or a
  session Google no longer knows (404), starts a new one.
- **After a cut, a restart or a retry**, Google is asked first what it has:
  the whole video (the answer was lost: its id is read, nothing is sent
  again), or a part (the rest is sent from there).
- **Signed out in the middle:** the access is renewed once inside the upload,
  which goes on. If Google refuses the renewal, the share does not fail: it stays
  open, "Waiting for you to sign in to YouTube", keeps its copy and its session,
  and goes on by itself after the sign-in. It can be cancelled. One toast, not
  one per video.
- **No second copy on the channel:** once the whole file is sent, "Cancel" no
  longer acts. If the 8 tries end without Google's last answer, the error says to
  look at the channel before trying again: a failed share forgets its session.
- A try that moved the upload forward does not count among the 8 (call).
- **While a game runs, the speed limit of its profile applies**, although it
  was asked by hand (call): these files are much larger. An upload never waits
  for the end of the game.
- The media is marked shared, the link copied, and the toast says that YouTube
  is still preparing the video.

## When it goes wrong

| What happens | What is said, and what can be done |
|---|---|
| No network, Google unavailable | As today: tried again by itself |
| Access expired or withdrawn (`invalid_grant`, or a second 401) | The video waits: "Sign in to YouTube again". It resumes by itself |
| No channel on this account | "This account has no YouTube channel", with a link to make one |
| 100 uploads of the day used up | "Captuwured has sent all its videos for today. Try again tomorrow." |
| Limit of the channel | "YouTube accepts no more videos from this channel today" |
| Title or description refused | Said as such |
| Anything else | "YouTube refused the video", and Google's reason |

No token, code, session address or client secret in a log, a row's error or a
toast: they go through `redact`.

## Parts

- `clipper-upload/src/youtube.rs`: OAuth (address, exchange, renewal,
  revocation), the resumable upload, the sorting of Google's errors. Tested
  against a local server.
- `clipper-upload/src/http.rs`: a body that is a part of a file; forms.
- `clipper-edit/src/share.rs`: `ShareCopy::Original`.
- `app/src-tauri/src/youtube.rs`: the client built in, the loopback listener,
  the state of the connection. Commands: `youtube_status`, `youtube_connect`,
  `youtube_cancel`, `youtube_disconnect`, `youtube_draft` (what the dialog
  starts with) and `youtube_send`.
- `app/src-tauri/src/shares.rs`: the destination and its stages.
- `app/src/library/YoutubeDialog.svelte`, `app/src/settings/Sharing.svelte`,
  locales in English and French.
- `config`: `youtube_channel` and `youtube_visibility`. `youtube` stays refused
  as a default or a game's destination.

## Tests

- Upload against a local server: whole; cut then resumed; answer lost, nothing
  sent twice; session gone; access expired in the middle; each refusal.
- Sign-in: wrong `state`, refusal, box unticked, given up, cancelled.
- Copies: several tracks to one without re-encoding; one track sent as it is;
  game only, with a combined track in the file; Mix alone; no game track.
- Signed out in the middle, then in again: the same session goes on.
- No secret in any error, row or log.
- A build without the key: no entry, no settings, `youtube_*` refused.
- Dialog: title rules, visibility kept but never public, keyboard and focus.
- For real: one unlisted clip of a 3440 × 1440 HEVC recording on the user's
  channel, with their agreement at that moment.

## Before everybody can use it

Not part of this plan; each needs the user.

1. A page of presentation and the privacy policy on a domain they own
   (raidtech.xyz), verified in Google Search Console.
2. A short unlisted video that shows the sign-in and an upload.
3. The request in Google's Verification Center: 10 days announced, reported to
   take longer. No fee is mentioned.
4. Then `release.ps1 -YouTube`. If 100 uploads a day become too few, a request
   for more, which goes with an audit.
