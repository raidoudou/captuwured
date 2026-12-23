# Privacy

Captuwured runs on your PC. It has no server, no account of its own, no advertising and no telemetry: its author
receives nothing about you, your games or your captures. Your clips and screenshots stay in the folder you chose
until you share one yourself, or turn on automatic sharing for a game.

## What leaves your PC

| When | To | What |
|---|---|---|
| You share, or automatic sharing is on | the service you chose: your Fireshare server, catbox.moe, an uploader you added, YouTube | the file and what goes with it (title, visibility…) |
| Looking for updates of the app and its add-ons | GitHub | an ordinary download, which shows your IP address as on any website |

"Copy for Discord" sends nothing: it puts a file on your clipboard.

## YouTube

Captuwured uses YouTube API Services to send the clips you choose to your own channel. This is off until you connect
an account in Settings > Sharing. By using it you agree to the
[YouTube Terms of Service](https://www.youtube.com/t/terms), and the
[Google Privacy Policy](https://policies.google.com/privacy) applies to what Google receives.

**What Captuwured asks for:** the permission to upload videos (`youtube.upload`), nothing else. It cannot read your
channel, your videos, your history or your Google profile.

**What it sends,** from your PC straight to Google: the clip, its title, its description, who can see it, whether it is
made for kids, and the category "Gaming".

**What it keeps, on your PC only:**

| What | Where |
|---|---|
| The access Google gives | Windows Credential Manager, `Captuwured/youtube/refresh_token` |
| The name of your channel, as Google gives it with the first video | `%APPDATA%\Captuwured\config.toml` |
| The last visibility chosen, unless it was "Public" | the same file |
| The title, the description, the choices and the link of each video sent | the list of shares, `%APPDATA%\Captuwured\library.db` |
| A copy of the clip made for the upload | `%LOCALAPPDATA%\Captuwured\shares\`, until it is sent |
| The address Google gives for one upload | `%APPDATA%\Captuwured\library.db`, until the upload ends |
| The names of the files sent, and what Google answers when it refuses one | the log, `%LOCALAPPDATA%\Captuwured\logs\`, 7 days |

None of it is given or sold to anyone, or used for anything else than sending your videos.

**To erase it:**

- "Disconnect" in Settings > Sharing gives the access back to Google, and deletes it and the name of the channel from
  your PC. The videos not sent yet are canceled.
- "Clear history" in the Shares panel deletes the titles, the descriptions and the choices. The link of a clip stays with
  the clip in your library, for "Copy link", until you delete the clip.
- You can also remove the access from Google's side, at
  [myaccount.google.com/connections](https://myaccount.google.com/connections).
- The videos already on your channel are yours: delete them on YouTube.

## Questions

Open an issue at [github.com/raidoudou/captuwured](https://github.com/raidoudou/captuwured/issues).
