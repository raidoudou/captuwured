# Plan 20: Upload to YouTube Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Send a clip to the user's own YouTube channel from the library, its title and visibility chosen first, its link copied at the end.

**Architecture:** `clipper-upload::youtube` speaks to Google (OAuth, resumable upload) and knows nothing of the app. The app holds the connection (`youtube.rs`: key built in, loopback listener, tokens) and gives the share queue a new destination. The front adds a settings group and a dialog.

**Tech Stack:** Rust (`ureq`, `sha2`, `getrandom`, `serde_json`), Tauri 2, Svelte 5, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-23-youtube-upload-design.md`

## Global Constraints

- No crate new to `Cargo.lock`: `sha2` is a workspace one already, `getrandom` (the app's) moves to the workspace. Base64url is a short function.
- Scope asked: `https://www.googleapis.com/auth/youtube.upload`, nothing else.
- Key read at build from the file named by `CAPTUWURED_YOUTUBE_CLIENT`. Without it: no menu entry, no settings, commands refused. Set but unreadable: the build fails.
- Never in a log, a row's error, an event or a toast: client secret, code, access and refresh tokens, session address.
- Refresh token: Credential Manager, `youtube/refresh_token`. Access token: memory only, renewed under 5 minutes left.
- Title 1 to 100 characters, no `<` or `>`; description 5,000 bytes at most; category `20`; nothing added to the text; `selfDeclaredMadeForKids` always sent.
- `youtube` stays refused as a default destination and in a profile; never automatic; one clip at a time.
- No new library schema.
- English code and comments; every shown text in English and French (fr with `’`, vouvoiement). CRLF in `app/`; no prettier; never rustfmt a `lib.rs` or `mod.rs`.
- Each new `data-part` gets its row in `addons/STYLES.md`.
- Branch `youtube` from `main`. No merge, push, install, publication, nor video sent to the user's channel without their OK. No test build while a game runs, unless the user agrees.

## Review Focus

1. Google received everything but its answer is lost, then the app restarts: the video is found, never sent again (Tasks 3 and 5).
2. The weekly sign-in runs out with two videos queued and a Fireshare share behind them: one toast, Fireshare goes on, both resume after the sign-in (Task 5).
3. "Game only" asked on a clip whose only other track is "Game + Voice + Mic": no voice leaves (Task 1).
4. Another program or a web page calls the loopback port during the sign-in: refused, and the real answer still works (Task 4).
5. A title of 100 characters with emoji and accents: counted as YouTube does, sent whole (Tasks 3 and 7).

---

### Task 1: The copy at the clip's own quality

**Files:** modify `crates/clipper-edit/src/share.rs`, `plan.rs`, `source.rs`; test `crates/clipper-edit/tests/export_formats.rs`.

**Interfaces, produces:**
- `SourceInfo.audio_streams: usize`, `#[serde(skip)]`: every audio stream of the file, recognized or not.
- `ShareCopy::Original`; `enum SoundChoice { Voices, Everything, Game }`; `fn sound_choices(info: &SourceInfo) -> Vec<SoundChoice>` (first: the default one).
- `fn original_plan(info: &SourceInfo, sound: Option<SoundChoice>, source_stem: &str) -> Result<Option<ExportPlan>, ShareRefusal>`: `None`, the file is sent untouched.
- `ShareRefusal::NoSuchSound`.
- `pub(crate) fn can_copy_video(info: &SourceInfo) -> bool`, taken out of `plan_export`'s `fast_allowed`.

- [ ] **Step 1: Failing tests** in `share.rs`:
  - `sound_choices`: Mix, Game, Voice, Mic, combined → `[Voices, Game]`; Mix and Game → `[Everything, Game]`; Mix alone → `[Everything]`; Game alone → `[Game]`; no track → `[]`.
  - `voices_take_the_combined_track_else_the_three_added`: sources `[(GVM, 1.0)]`; without it `[(GAME, 1.0), (VOICE, 1.0), (MIC, 1.0)]`; never `MIX`.
  - `one_track_is_sent_untouched`: `audio_streams == 1` and `Everything` → `None`; `audio_streams == 0` → `None`; `sound: None` (export of the editor) with one track → `None`.
  - `game_only_never_keeps_a_hidden_track`: tracks `[Game]`, `gvm_stream: Some`, `audio_streams: 2` → a plan whose only source is Game.
  - `the_picture_is_copied_when_it_can_be`: `quality == Fast`, size, fps and codec of the source, `faststart`, one `OutTrack` at 192 kbit/s; with B-frames `Precise`, same size, bitrate of the source.
  - `sound: None` with several tracks → the default choice.
- [ ] **Step 2:** `cargo test -p clipper-edit --lib share` — Expected: does not compile.
- [ ] **Step 3: Implement.** `share_plan` given `Original` calls `original_plan`; the fast segment goes through `to_keyframes`.
- [ ] **Step 4:** same command, then `cargo test -p clipper-edit --lib` — Expected: PASS.
- [ ] **Step 5: Failing GPU test** `an_original_copy_keeps_the_picture_and_one_track` (`#[ignore = "needs AMD GPU"]`): a clip of several tracks → the packets of the video stream are byte for byte those of the source, one audio stream, `moov` before `mdat`. Run with `-- --ignored an_original`; Expected: PASS after any fix.
- [ ] **Step 6: Commit** `share: a copy at the quality of the clip, with one sound track`.

### Task 2: Signing in with Google

**Files:** create `crates/clipper-upload/src/youtube.rs`, `crates/clipper-upload/tests/youtube.rs`; modify `http.rs`, `lib.rs`, both `Cargo.toml`.

**Interfaces, produces:**
- `Http::form(&self, url: &str, fields: &[(&str, &str)]) -> Result<Response, UploadError>`; the values are masked in the body of a failure.
- `struct Client { pub id: String, pub secret: String }` (its `Debug` hides the secret); `Client::parse(json: &str) -> Option<Client>` (the `installed` object).
- `struct Endpoints { auth, token, revoke, upload: String }`, `Default`: Google's.
- `struct SignIn { pub url: String, state: String, verifier: String, redirect: String }`; `SignIn::new(client, endpoints, redirect: String) -> Result<SignIn, UploadError>`; `SignIn::code(&self, query: &str) -> Result<String, SignInError>`.
- `enum SignInError { NotOurs, Refused, ScopeMissing, Failed(UploadError) }`.
- `struct Tokens { pub access: String, pub refresh: Option<String>, pub expires_in: Duration }` (`Debug` hides both).
- `fn exchange(http, client, endpoints, sign_in, code) -> Result<Tokens, SignInError>`, `fn renew(http, client, endpoints, refresh) -> Result<Tokens, UploadError>`, `fn revoke(http, endpoints, token) -> Result<(), UploadError>`.
- `Problem::SignInAgain`: `invalid_grant` from `renew`.

- [ ] **Step 1: Failing tests** (`tests/youtube.rs`, a server as in `tests/common`):
  - `the_address_asks_for_uploads_only`: scope exact, `S256`, `access_type=offline`, `prompt=consent`, `redirect_uri` as given; the challenge is the SHA-256 of the verifier (vector of RFC 7636, appendix B, on the function).
  - `two_sign_ins_share_nothing`: `state` and verifier differ, 43 characters or more.
  - `a_foreign_state_is_not_ours`; `error=access_denied` → `Refused`; percent-encoded code decoded.
  - `exchange` sends the verifier; a `scope` without `youtube.upload` → `ScopeMissing`; `invalid_grant` at `renew` → `Permanent(SignInAgain)`; a 503 → transient.
  - `no_secret_is_told`: a server that echoes its request in a 400: no error text, `Debug` included, holds the secret, the code or a token.
- [ ] **Step 2:** `cargo test -p clipper-upload --test youtube` — Expected: does not compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** same command — Expected: PASS.
- [ ] **Step 5: Commit** `youtube: signing in with Google`.

### Task 3: The upload that resumes

**Files:** modify `crates/clipper-upload/src/youtube.rs`, `http.rs`, `lib.rs`, `tests/youtube.rs`.

**Interfaces, produces:**
- `Http::part(&self, method, url, headers, path: &Path, from: u64, ctl) -> Result<Response, UploadError>`: the end of the file from `from`; `ctl.progress` counts from `from`, over the whole length.
- `enum Visibility { Public, Unlisted, Private }` (`snake_case`); `struct VideoMeta { title, description: String, visibility: Visibility, made_for_kids: bool }`; `VideoMeta::check(&self) -> Result<(), MetaError>`; `enum MetaError { TitleEmpty, TitleTooLong, TitleSign, DescriptionTooLong }`.
- `trait Access { fn token(&self) -> Result<String, UploadError>; fn renew(&self) -> Result<String, UploadError>; }`.
- `struct Resume { pub session: Option<String>, pub confirmed: u64 }`; `struct Video { pub id: String, pub channel: Option<String>, pub visibility: Option<Visibility> }`.
- `fn upload(http, endpoints, access: &dyn Access, file: &Path, meta: &VideoMeta, resume: &mut Resume, on_change: &mut dyn FnMut(&Resume), ctl: &mut Control) -> Result<Video, UploadError>`.
- `Problem::YouTube(YouTubeRefusal)`; `enum YouTubeRefusal { NoChannel, AppQuota, ChannelLimit, Text, Other(HttpStatus) }`.

- [ ] **Step 1: Failing tests:**
  - `a_video_goes_whole`: length and type announced, metadata exact (title with emoji and quotes, `categoryId` "20", `selfDeclaredMadeForKids`), bytes equal, id and `channelTitle` read.
  - `a_cut_upload_goes_on_from_where_google_stopped`: 308 with `Range: bytes=0-N` → sent from N+1; 308 without `Range` → from 0; `confirmed` told through `on_change`.
  - `a_lost_answer_sends_nothing_again`: the status request answers 200 with the video: no byte sent.
  - `a_session_that_is_gone_starts_a_new_one`: 404 → one new session, once.
  - `an_expired_access_is_renewed_once`: 401 then 200 → goes on in the same session; 401 twice → `Permanent(SignInAgain)`.
  - each reason: `youtubeSignupRequired`, `quotaExceeded`, `rateLimitExceeded` (transient), `uploadLimitExceeded`, `invalidTitle` and `invalidDescription`, any other 403 with Google's message.
  - `the_session_is_never_told`, in no error text; `cancel` ends in `Cancelled`; the rate is followed.
  - `VideoMeta::check`: 100 and 101 characters counted in UTF-16 units, `<`, blank title, 5,000 and 5,001 bytes.
- [ ] **Step 2:** `cargo test -p clipper-upload` — Expected: does not compile.
- [ ] **Step 3: Implement.** A known session is always asked first (`Content-Range: bytes */<length>`). The rest is one request, no chunks.
- [ ] **Step 4:** same command — Expected: PASS, the older tests included.
- [ ] **Step 5: Commit** `youtube: an upload that resumes and never sends twice`.

### Task 4: The connection in the app

**Files:** create `app/src-tauri/src/youtube.rs`, `app/src-tauri/src/commands/youtube.rs`; modify `build.rs`, `lib.rs`, `state.rs`, `commands/mod.rs`, `words.rs`, `crates/clipper-core/src/config/mod.rs`, both locales, `scripts/release.ps1`.

**Interfaces, produces:**
- `build.rs`: `rerun-if-env-changed`, then `cargo:rustc-env` `YOUTUBE_CLIENT_ID` and `YOUTUBE_CLIENT_SECRET`, read by `option_env!`.
- `ShareConfig.youtube_channel: Option<String>`, `ShareConfig.youtube_visibility: KeptVisibility` (`Unlisted` by default, `Private`; no `Public`).
- `enum Phase { Absent, SignedOut, Waiting, Connected, SignInAgain }` (`snake_case`); `struct YoutubeStatus { phase, channel: Option<String>, message: Option<String> }`; event `youtube-changed`.
- `struct Connection` in `AppState`, implements `Access`; `fn connected(&self) -> bool`; `fn forget_access(&self)`; one renewal at a time.
- Commands `youtube_status(refresh: bool)`, `youtube_connect`, `youtube_cancel`, `youtube_disconnect`.

- [ ] **Step 1: Failing tests** (fake `SecretStore`, local server as Google, a client reading the answer page):
  - `without_the_key_there_is_no_youtube`: phase `Absent`, every other command refused.
  - `the_answer_comes_back_on_the_loopback`: listens on `127.0.0.1` only, port not fixed; token saved; phase `Connected`; the page is in the language in use.
  - `a_foreign_request_changes_nothing`: wrong `state`, `/favicon.ico` and a silent connection, then the real answer still works.
  - `cancel_and_five_minutes_end_the_wait` (clock injected); the port is closed; a second `connect` while waiting returns the same wait.
  - `box_unticked`, `refused`: message, nothing saved.
  - `an_access_refused_asks_to_sign_in_again`: `renew` with `SignInAgain` → phase `SignInAgain`, `youtube-changed` sent once.
  - `disconnect_erases_even_offline`: token and channel erased; `message` names the address when Google was not reached.
  - Config: a file without the new keys reads; `youtube_visibility = "public"` refused.
- [ ] **Step 2:** `cargo test -p captuwured --lib youtube` — Expected: does not compile.
- [ ] **Step 3: Implement.** Browser opened by `tauri_plugin_opener`; main window shown and focused after the answer. In debug builds only, `CAPTUWURED_YOUTUBE_FAKE` replaces the host of the endpoints. `release.ps1` gets `[switch]$YouTube` and removes the variable without it.
- [ ] **Step 4:** same command, then a build with a file that does not exist — Expected: PASS; the build fails and names the variable.
- [ ] **Step 5: Commit** `youtube: the connection, its key and its commands`.

### Task 5: The queue

**Files:** modify `app/src-tauri/src/shares.rs`, `shares/tests.rs`, `words.rs`, both locales.

**Interfaces, consumes:** Tasks 1, 3 and 4. **Produces:**
- `Destination::YouTube` (`"youtube"`, shown "YouTube").
- `SharePrefs.youtube: Option<YoutubePrefs>`, `#[serde(default)]`; `struct YoutubePrefs { meta: VideoMeta, sound: Option<SoundChoice> }`.
- `ShareQueue::request_youtube(&self, env, media_id: i64, prefs: YoutubePrefs) -> Result<ShareRequest, String>`; `request` and `request_many` refuse `youtube`.
- `Transport::youtube_upload(...)`, as `youtube::upload`; `ShareEnv::youtube(&self) -> &dyn Access` and `youtube_ready(&self) -> bool`.
- `ShareItem.waits_for_account: bool`; `ShareItem.can_cancel: bool`.
- `ShareQueue::account_changed(&self)`: called when the phase changes; `ShareQueue::cancel_youtube(&self) -> u32`: every open video, for "Disconnect" (one in `linking` too: its access is gone).

Row: `chunk_key` holds the session, `chunks_confirmed` the blocks of 256 KiB Google has. All bytes sent: stage `linking`.

- [ ] **Step 1: Failing tests:**
  - `a_video_goes_to_youtube_and_its_link_is_copied`: stages pending, copying, uploading, linking, done; `https://youtu.be/<id>`; media marked shared; channel kept in the settings; toast says YouTube still prepares it.
  - `one_track_is_sent_without_a_copy`; `the_choice_of_sound_is_frozen`.
  - `after_a_restart_the_session_goes_on`, from `uploading` and from `linking` (`resume` must not make a new copy while `linking` has a session).
  - `a_new_copy_forgets_the_session`.
  - `a_try_that_went_forward_does_not_count`: `chunks_confirmed` grew → `attempts` back to 0; the wait stays the first one.
  - `signed_out_videos_wait_and_let_the_others_pass`: two YouTube shares held (`waits_for_account`), one toast, a Fireshare share sent; `account_changed` with the access back → both done, same session.
  - `a_whole_video_is_not_cancelled`: in `linking`, `cancel` does nothing and `can_cancel` is false; in `uploading` it stops.
  - `eight_tries_without_the_answer_say_to_look_first`: the message of a failure in `linking`.
  - `youtube_follows_the_speed_limit_of_the_game`, never held by `after_game`; the older `manual_shares_ignore_the_game` unchanged.
  - each `YouTubeRefusal` has its words; `secrets_never_reach_events_or_errors` extended to the session and tokens.
  - `disconnecting_cancels_the_open_videos`; Fireshare shares untouched.
  - `youtube_is_never_automatic`: refused by `request`, by a profile, by several media.
- [ ] **Step 2:** `cargo test -p captuwured --lib shares` — Expected: does not compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** same command — Expected: PASS.
- [ ] **Step 5: Commit** `shares: videos to YouTube`.

### Task 6: What the screens ask

**Files:** modify `commands/youtube.rs`, `commands/share.rs`, `commands/contract.rs`, `app/src/lib/types.ts`, `api.ts`, `mock.ts`, and the fixtures.

**Interfaces, produces:**
- `youtube_draft(id: i64) -> YoutubeDraft { title, description, visibility, sounds: Vec<SoundChoice>, sound: Option<SoundChoice>, sound_missing: bool, long: bool }`; `sounds` empty for an export of the editor; `sound: None` with `sound_missing` when the profile wants no voice and there is no game track.
- `youtube_send(id: i64, meta: VideoMeta, sound: Option<SoundChoice>) -> ShareStartResult`; keeps the visibility unless public.
- `share_destinations`: `youtube` listed when the key is built in; `configured` when connected. The menu shows it either way: the dialog starts with the connection.
- Front: `youtubeStatus`, `youtubeConnect`, `youtubeCancel`, `youtubeDisconnect`, `youtubeDraft`, `youtubeSend`, `onYoutubeChanged`; the mock plays every phase (`?youtube=absent|signed_out|connected|again`).

- [ ] **Step 1: Failing tests:** title of a clip named by the app (`<Game> · December 23, 2026`, `<Jeu> · 23 décembre 2026`), of a renamed one, cut to 100 without splitting a character, `<` and `>` taken out; `long` over 15 minutes; screenshot refused; visibility kept, public not; destinations with and without the key; contract examples.
- [ ] **Step 2:** `cargo test -p captuwured --lib commands` — Expected: does not compile.
- [ ] **Step 3: Implement;** fixtures written with `UPDATE_FIXTURES=1`, then read.
- [ ] **Step 4:** same command, then `npm --prefix app exec -- vitest run --root app` and `npm --prefix app run check` — Expected: PASS, 0 error.
- [ ] **Step 5: Commit** `youtube: what the screens ask and send`.

### Task 7: The screens

**Files:** create `app/src/library/YoutubeDialog.svelte`, `app/src/library/youtube.ts`, `youtube.test.ts`; modify `library/App.svelte`, `library/share.ts`, `SharesPanel.svelte`, `settings/Sharing.svelte`, both locales, `addons/STYLES.md`.

**Interfaces, consumes:** Task 6. **Produces:** `titleProblem(title: string): 'empty' | 'long' | 'sign' | null`, `descriptionProblem(text: string): 'long' | null`, `canSend(form: YoutubeForm): boolean`; `menuFor(destinations, defaultId, defaultPublic, only: MediaKind | null)`.

- [ ] **Step 1: Failing tests:** the problems (100 and 101 UTF-16 units, emoji, blank, `<`; 5,000 and 5,001 bytes); `canSend` false with `sound_missing` until a sound is chosen; "YouTube…" in the menu for one clip only, never for a screenshot or several, absent without the key, there when signed out, never "default"; the status lines "Waiting for you to sign in to YouTube" and `linking`; no Cancel button without `can_cancel`.
- [ ] **Step 2:** Vitest — Expected: FAIL.
- [ ] **Step 3: Implement** as drawn in the spec. A clip shared there already copies its link, no dialog. Existing `Select`, dialog and `Row` parts; labels bound to fields; Escape closes; focus on the title, back to the card at the end; `Ctrl+Enter` sends. Opened, it asks `youtube_status(refresh: true)` before the form can be typed in. "Disconnect" asks first when a video is open. "No channel" gives the address to make one (`https://www.youtube.com/create_channel`). The choice of visibility says who can see. Links to `https://www.youtube.com/t/terms` and `PRIVACY.md` on GitHub.
- [ ] **Step 4:** Vitest and `npm run check` — Expected: PASS.
- [ ] **Step 5: Look** in the Browser pane, English and French, light and dark, narrow window: each phase in the settings; the dialog (connected, to connect, sound missing, long clip, errors); the panel.
- [ ] **Step 6: Commit** `youtube: the settings and the dialog`.

### Task 8: Documents, review and the real try

**Files:** create `PRIVACY.md`, `docs/benchmarks/2026-12-plan-20.md`, `docs/superpowers/plans/2026-12-23-plan-20-suivi.md`; modify `docs/guide.md`, `docs/guide.fr.md`.

- [ ] **Step 1:** `PRIVACY.md`: what is kept (token, channel name, text of the videos in the list of shares), where, what is sent and to whom, how to erase it, links to Google's policy and permissions page. The guides: sending to YouTube, and building with a key of one's own. The README stays silent until YouTube is in a public release.
- [ ] **Step 2:** all checks: `cargo test --workspace`; `cargo clippy --workspace --all-targets -- -D warnings`; Vitest; `npm run check`; the ignored tests of `clipper-edit`. Built once without the key: nothing of YouTube shows. `git grep` finds no client id or secret.
- [ ] **Step 3:** one independent review of the whole branch; Critical and Important fixed with a failing test first.
- [ ] **Step 4:** test build in isolated folders (`auto_buffer = false`) with the real key, no game running. Ask the user before sending: one unlisted video of a 3440 × 1440 HEVC clip; network cut in the middle (the app stopped, then started); link opened; disconnected.
- [ ] **Step 5: Commit**, report, then ask before merging or installing anything.