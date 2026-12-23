//! The videos for YouTube in the queue: the upload itself is faked (it has
//! its own tests in `clipper-upload`), its session and its access too.

use clipper_core::config::edit::save_config;
use clipper_core::config::{KeptVisibility, load_config};
use clipper_upload::youtube::Visibility;

use super::*;
use crate::commands::youtube::{youtube_draft_impl, youtube_send_impl};

const SESSION: &str = "https://upload.example/videos?upload_id=SESSION-SECRET";

fn chosen(title: &str, sound: Option<SoundChoice>) -> YoutubePrefs {
    YoutubePrefs {
        meta: VideoMeta {
            title: title.into(),
            description: String::new(),
            visibility: Visibility::Unlisted,
            made_for_kids: false,
        },
        sound,
    }
}

fn video(id: &str) -> Video {
    Video {
        id: id.into(),
        channel: Some("My channel".into()),
        visibility: Some(Visibility::Unlisted),
    }
}

impl TestEnv {
    fn ask_video(&self, name: &str) -> i64 {
        let media = self.media(name);
        match self
            .queue()
            .request_youtube(self, media.id, chosen("Un titre", None))
        {
            Ok(ShareRequest::Queued(id)) => id,
            other => panic!("not queued: {other:?}"),
        }
    }

    /// What the next upload of a video does.
    fn next_video(
        &self,
        does: impl FnOnce(
            &mut Resume,
            &mut dyn FnMut(&Resume),
            &mut Control,
        ) -> Result<Video, UploadError>
        + Send
        + 'static,
    ) {
        lock(&self.transport.videos).push_back(Box::new(does));
    }

    /// The session and the bytes each upload of a video was given.
    fn sessions(&self) -> Vec<(Option<String>, u64)> {
        lock(&self.transport.sessions).clone()
    }

    fn set_account(&self, ready: bool) {
        self.youtube_ready.store(ready, Ordering::SeqCst);
        self.queue().account_changed();
    }
}

/// A video left at `stage` by an app that stopped, its copy in the cache.
fn video_left_at(env: &TestEnv, name: &str, stage: ShareStage) -> i64 {
    let media = env.media(name);
    let prefs = SharePrefs {
        destination: YOUTUBE.into(),
        public: false,
        strip_voice: false,
        upload_when: UploadWhen::Limited,
        exe: None,
        as_is: false,
        youtube: Some(chosen("Un titre", None)),
    };
    let settings = serde_json::to_string(&prefs).unwrap();
    env.state
        .with_library(|library| {
            let mut share = library
                .add_share(media.id, YOUTUBE, &settings, true)
                .unwrap();
            let dir = env.cache(share.id);
            std::fs::create_dir_all(&dir).unwrap();
            let copy = dir.join(name);
            std::fs::write(&copy, vec![0u8; 1000]).unwrap();
            share.stage = stage;
            share.copy_path = Some(copy);
            share.chunk_key = Some(SESSION.into());
            share.chunks_confirmed = 3;
            library.update_share(&share).unwrap();
            share.id
        })
        .unwrap()
}

#[test]
fn a_video_goes_to_youtube_and_its_link_is_copied() {
    let app = app();
    let config = crate::commands::share::config_of(&app.state).unwrap();
    save_config(&app.state.paths, &config).unwrap();
    start(&app);
    let id = app.ask_video("a.mp4");
    let done = wait_stage(&app, id, ShareStage::Done);
    let url = "https://youtu.be/video-1";
    assert_eq!(done.url.as_deref(), Some(url));
    assert_eq!((done.note, done.error), (None, None));
    assert_eq!((done.chunk_key, done.chunks_confirmed), (None, 0));
    assert_eq!(
        app.stages(id),
        ["pending", "copying", "uploading", "linking", "done"]
    );
    assert_eq!(app.clipboard(), [Clip::Text(url.into())]);
    wait_until("the toast", || !app.toasts().is_empty());
    assert_eq!(
        app.toasts(),
        [Toast::info(format!(
            "Link copied: {url} — YouTube is still preparing the video"
        ))]
    );
    assert_eq!(app.media("a.mp4").upload_status, UploadStatus::Done);
    assert_eq!(app.media("a.mp4").share_url.as_deref(), Some(url));
    let kept = load_config(&app.state.paths).unwrap().share.youtube_channel;
    assert_eq!(kept.as_deref(), Some("My channel"));
    assert_eq!(last_item(&app, id).destination_label, "YouTube");
    assert!(!app.cache(id).exists());

    // Asked again, by its dialog or as any destination: the link again.
    let media = app.media("a.mp4").id;
    let again = ShareRequest::AlreadyDone {
        url: Some(url.into()),
    };
    assert_eq!(
        app.queue()
            .request_youtube(&**app, media, chosen("Autre", None)),
        Ok(again.clone())
    );
    assert_eq!(
        app.queue()
            .request(&**app, media, Some(YOUTUBE), true, false, None),
        Ok(again)
    );
    assert_eq!(app.clipboard().len(), 3);
    assert_eq!(app.count("youtube"), 1);

    // Kept private by YouTube: said.
    app.next_video(|_, _, _| {
        Ok(Video {
            visibility: Some(Visibility::Private),
            ..video("hidden")
        })
    });
    let id = app.ask_video("b.mp4");
    let done = wait_stage(&app, id, ShareStage::Done);
    assert_eq!(done.note.as_deref(), Some("the video stayed private"));
}

#[test]
fn one_track_is_sent_without_a_copy() {
    let app = app();
    start(&app);
    let media = app.media("mix.mp4");
    let before = std::fs::read(&media.path).unwrap();
    let id = app.ask_video("mix.mp4");
    wait_stage(&app, id, ShareStage::Done);
    assert_eq!(app.copies.load(Ordering::SeqCst), 0);
    assert_eq!(app.stages(id), ["pending", "uploading", "linking", "done"]);
    assert_eq!(std::fs::read(&media.path).unwrap(), before);
}

#[test]
fn the_choice_of_sound_is_frozen() {
    let app = app();
    let plans: Arc<Mutex<Vec<ExportPlan>>> = Arc::default();
    let seen = Arc::clone(&plans);
    *lock(&app.exporter) = Arc::new(
        move |source: &Path,
              _: &SourceInfo,
              plan: &ExportPlan,
              dir: &Path,
              _: &AtomicBool,
              _: &mut dyn FnMut(f32)|
              -> Result<PathBuf, EditError> {
            lock(&seen).push(plan.clone());
            let path = dir.join("copy.mp4");
            std::fs::copy(source, &path)?;
            Ok(path)
        },
    );
    let media = app.media("a.mp4");
    let info = clipper_edit::analyze(&media.path).unwrap();
    let prefs = chosen("Le jeu seul", Some(SoundChoice::Game));
    let asked = app
        .queue()
        .request_youtube(&**app, media.id, prefs.clone())
        .unwrap();
    let ShareRequest::Queued(id) = asked else {
        panic!("{asked:?}")
    };
    let kept: SharePrefs = serde_json::from_str(&app.share(id).settings).unwrap();
    assert_eq!(kept.youtube, Some(prefs.clone()));
    start(&app);
    wait_stage(&app, id, ShareStage::Done);
    let plan = lock(&plans)[0].clone();
    let game = info
        .tracks
        .iter()
        .find(|track| track.track == clipper_core::settings::Track::Game)
        .unwrap();
    assert_eq!(plan.audio.len(), 1);
    assert_eq!(plan.audio[0].sources, [(game.stream_index, 1.0)]);
    assert_eq!((plan.width, plan.height), (info.width, info.height));
    assert_eq!(*lock(&app.transport.video_metas), [prefs.meta]);
}

#[test]
fn after_a_restart_the_session_goes_on() {
    let app = app();
    let uploading = video_left_at(&app, "a.mp4", ShareStage::Uploading);
    let linking = video_left_at(&app, "b.mp4", ShareStage::Linking);
    start(&app);
    for id in [uploading, linking] {
        wait_stage(&app, id, ShareStage::Done);
    }
    assert_eq!(app.copies.load(Ordering::SeqCst), 0, "no other copy");
    let kept = (Some(SESSION.to_owned()), 3 * YOUTUBE_BLOCK);
    assert_eq!(app.sessions(), [kept.clone(), kept]);

    // The copy of one that YouTube may have whole is gone: not sent anew.
    let lost = video_left_at(&app, "c.mp4", ShareStage::Linking);
    std::fs::remove_file(app.cache(lost).join("c.mp4")).unwrap();
    app.queue().wake();
    let failed = wait_stage(&app, lost, ShareStage::Failed);
    assert!(failed.error.unwrap().contains("Look at your channel"));
    assert_eq!(app.sessions().len(), 2);
}

#[test]
fn a_new_copy_forgets_the_session() {
    let app = app();
    let id = video_left_at(&app, "a.mp4", ShareStage::Uploading);
    std::fs::remove_file(app.cache(id).join("a.mp4")).unwrap();
    start(&app);
    wait_stage(&app, id, ShareStage::Done);
    assert_eq!(app.copies.load(Ordering::SeqCst), 1);
    assert_eq!(app.sessions(), [(None, 0)]);
}

#[test]
fn a_try_that_went_forward_does_not_count() {
    let app = app();
    start(&app);
    for blocks in [0, 0, 8] {
        app.next_video(move |resume, on_change, _| {
            *resume = Resume {
                session: Some(SESSION.into()),
                confirmed: blocks * YOUTUBE_BLOCK,
            };
            on_change(resume);
            Err(transient("busy", None))
        });
    }
    app.next_video(|_, _, _| Err(transient("busy", None)));
    let id = app.ask_video("a.mp4");
    // The third finds that the second went forward; the fourth does not.
    for (attempts, wait_s) in [(1, 30), (2, 120), (1, 30), (2, 120)] {
        let now = app.clock.load(Ordering::SeqCst);
        wait_until("the next try is planned", || {
            app.share(id).next_try_ms == Some(now + wait_s * 1000)
        });
        assert_eq!(app.share(id).attempts, attempts);
        app.clock.store(now + wait_s * 1000, Ordering::SeqCst);
        app.queue().wake();
    }
    wait_stage(&app, id, ShareStage::Done);
    assert_eq!(
        app.sessions().last().unwrap(),
        &(Some(SESSION.to_owned()), 8 * YOUTUBE_BLOCK)
    );
}

#[test]
fn signed_out_videos_wait_and_let_the_others_pass() {
    let app = app();
    start(&app);
    app.next_video(|resume, on_change, _| {
        resume.session = Some(SESSION.into());
        on_change(resume);
        Err(UploadError::Permanent(Problem::SignInAgain))
    });
    let first = app.ask_video("a.mp4");
    wait_until("the first waits", || {
        last_item(&app, first).waits_for_account
    });
    let second = app.ask_video("b.mp4");
    wait_until("the second waits", || {
        last_item(&app, second).waits_for_account
    });
    // Another destination goes on.
    let other = app.ask("c.mp4", Some("fireshare"), true);
    wait_stage(&app, other, ShareStage::Done);
    assert_eq!(app.count("youtube"), 1, "never tried without the account");
    let share = app.share(first);
    assert_eq!((share.stage, share.attempts), (ShareStage::Uploading, 0));
    assert_eq!(share.error, None);
    let asked = |app: &TestEnv| {
        app.toasts()
            .iter()
            .filter(|toast| format!("{toast:?}").contains("Sign in to YouTube"))
            .count()
    };
    assert_eq!(asked(&app), 1, "once for both");

    app.set_account(true);
    for id in [first, second] {
        wait_stage(&app, id, ShareStage::Done);
        assert!(!last_item(&app, id).waits_for_account);
    }
    assert_eq!(app.sessions()[1].0.as_deref(), Some(SESSION));
    assert_eq!(app.sessions()[2].0, None);
    assert_eq!(asked(&app), 1);
}

#[test]
fn a_whole_video_is_not_cancelled() {
    let app = app();
    start(&app);
    // Half sent: cancelled.
    app.transport.hold.store(true, Ordering::SeqCst);
    let id = app.ask_video("mix.mp4");
    wait_until("the upload starts", || {
        app.transport.sending.load(Ordering::SeqCst)
    });
    assert!(last_item(&app, id).can_cancel);
    app.queue().cancel(id);
    let cancelled = wait_stage(&app, id, ShareStage::Cancelled);
    assert_eq!(cancelled.chunk_key, None);
    app.transport.hold.store(false, Ordering::SeqCst);

    // Whole: left alone, and its link comes.
    app.next_video(|resume, on_change, ctl| {
        resume.session = Some(SESSION.into());
        on_change(resume);
        (ctl.progress)(1000, 1000);
        Err(transient("no answer", None))
    });
    let id = app.ask_video("mix.mp4");
    wait_until("the answer is late", || app.share(id).next_try_ms.is_some());
    assert_eq!(app.share(id).stage, ShareStage::Linking);
    assert!(!last_item(&app, id).can_cancel);
    app.queue().cancel(id);
    assert_eq!(app.share(id).stage, ShareStage::Linking);
    app.queue().retry(id).unwrap();
    wait_stage(&app, id, ShareStage::Done);

    // YouTube says that it has a part only: cancelled again.
    app.next_video(|_, _, ctl| {
        (ctl.progress)(1000, 1000);
        Err(transient("cut", None))
    });
    app.next_video(|_, _, ctl| {
        (ctl.progress)(500, 1000);
        Err(transient("cut", None))
    });
    let id = app.ask_video("a.mp4");
    wait_until("the first try", || app.share(id).next_try_ms.is_some());
    app.queue().retry(id).unwrap();
    wait_until("the second try", || app.share(id).attempts == 2);
    assert!(last_item(&app, id).can_cancel);
    app.queue().cancel(id);
    wait_stage(&app, id, ShareStage::Cancelled);
}

#[test]
fn eight_tries_without_the_answer_say_to_look_first() {
    let app = app();
    start(&app);
    for _ in 0..8 {
        app.next_video(|_, _, ctl| {
            (ctl.progress)(1000, 1000);
            Err(transient("busy", None))
        });
    }
    let id = app.ask_video("mix.mp4");
    wait_until("it fails", || {
        app.clock.fetch_add(3_600_000, Ordering::SeqCst);
        app.queue().wake();
        app.share(id).stage == ShareStage::Failed
    });
    let error = app.share(id).error.unwrap();
    assert!(
        error.starts_with("YouTube did not confirm the video. Look at"),
        "{error}"
    );
    assert!(error.contains("HTTP 503"), "{error}");
    assert_eq!(app.count("youtube"), 8);

    // Taken without its id: the same.
    app.next_video(|_, _, _| Err(no_link("YouTube", "")));
    let id = app.ask_video("a.mp4");
    let failed = wait_stage(&app, id, ShareStage::Failed);
    assert!(failed.error.unwrap().contains("Look at your channel"));
}

#[test]
fn youtube_follows_the_speed_limit_of_the_game() {
    let app = app();
    start(&app);
    app.set_game(Some(("Jeu", "jeu.exe")));
    for (name, when, rate) in [
        ("a.mp4", UploadWhen::Limited, 5_000_000),
        ("b.mp4", UploadWhen::AfterGame, 5_000_000),
        ("c.mp4", UploadWhen::Now, 0),
    ] {
        lock(&app.config).profile.upload_when = Some(when);
        let from = lock(&app.transport.rates).len();
        // Never held: it is done while the game runs.
        let id = app.ask_video(name);
        wait_stage(&app, id, ShareStage::Done);
        assert_eq!(rates(&app, from), [rate], "{when:?}");
    }
}

#[test]
fn the_session_never_reaches_events_nor_errors() {
    let app = app();
    start(&app);
    app.next_video(|resume, on_change, _| {
        resume.session = Some(SESSION.into());
        on_change(resume);
        Err(transient(&format!("at {SESSION}"), None))
    });
    app.next_video(|_, _, _| Err(no_link("x", SESSION)));
    let id = app.ask_video("mix.mp4");
    wait_until("the first try", || app.share(id).next_try_ms.is_some());
    assert!(app.share(id).error.unwrap().contains("at ***"));
    app.queue().retry(id).unwrap();
    let failed = wait_stage(&app, id, ShareStage::Failed);
    wait_until("the toast", || !app.toasts().is_empty());
    for text in [
        serde_json::to_string(&*lock(&app.events.sent)).unwrap(),
        format!("{:?}", app.toasts()),
        // Closed: the row has forgotten it too.
        format!("{failed:?}"),
    ] {
        assert!(!text.contains("SESSION-SECRET"), "{text}");
    }
}

#[test]
fn disconnecting_cancels_the_open_videos() {
    let app = app();
    app.youtube_ready.store(false, Ordering::SeqCst);
    let uploading = video_left_at(&app, "a.mp4", ShareStage::Uploading);
    let linking = video_left_at(&app, "b.mp4", ShareStage::Linking);
    start(&app);
    lock(&app.transport.uploads).push_back(Err(transient("busy", None)));
    let other = app.ask("c.mp4", Some("fireshare"), true);
    wait_until("the other waits", || app.share(other).next_try_ms.is_some());
    assert_eq!(app.queue().cancel_youtube(), 2);
    for id in [uploading, linking] {
        let share = wait_stage(&app, id, ShareStage::Cancelled);
        assert_eq!(share.chunk_key, None);
        assert!(!app.cache(id).exists());
    }
    assert_eq!(app.share(other).stage, ShareStage::Uploading);
    assert_eq!(app.queue().cancel_youtube(), 0);
}

/// The clip `from` of the library, under the name `name`.
fn named(app: &TestEnv, from: &str, name: &str) -> i64 {
    let path = app.media(from).path;
    std::fs::copy(&path, path.with_file_name(name)).unwrap();
    app.state.rescan_and_tidy().unwrap();
    app.media(name).id
}

#[test]
fn the_dialog_starts_with_a_title_youtube_takes() {
    let app = app();
    let title = |id| youtube_draft_impl(&**app, id).unwrap().title;
    let dated = named(&app, "a.mp4", "Jeu 2026-12-23 21-14-03.mp4");
    let copy = named(&app, "mix.mp4", "Jeu 2026-12-01 08-00-00 (vertical).mp4");
    assert_eq!(title(dated), "Jeu · December 23, 2026");
    assert_eq!(title(copy), "Jeu · December 1, 2026");
    assert_eq!(title(app.media("a.mp4").id), "a");
    // Cut without splitting a character (each of these counts for two).
    let long = named(&app, "mix.mp4", &format!("a{}.mp4", "🎮".repeat(60)));
    assert_eq!(title(long), format!("a{}", "🎮".repeat(49)));
    crate::i18n::set_language("fr");
    assert!(title(dated).starts_with("Jeu · 23 d"));
    assert!(title(dated).ends_with("cembre 2026"));
}

#[test]
fn the_dialog_proposes_the_sounds_of_the_clip() {
    let app = app();
    let draft = |name: &str| youtube_draft_impl(&**app, app.media(name).id).unwrap();
    let several = draft("a.mp4");
    assert_eq!(several.sound, several.sounds.first().copied());
    assert!(several.sounds.contains(&SoundChoice::Game));
    assert!(!several.sound_missing && !several.long);
    assert_eq!(draft("mix.mp4").sounds, [SoundChoice::Everything]);

    // The profile shares without the voices.
    lock(&app.config).profile.share_strip_voice = Some(true);
    assert_eq!(draft("a.mp4").sound, Some(SoundChoice::Game));
    let missing = draft("mix.mp4");
    assert_eq!((missing.sound, missing.sound_missing), (None, true));
    // A copy of the editor: the sound its author chose.
    named(&app, "mix.mp4", "Le saut (edited).mp4");
    let copy = draft("Le saut (edited).mp4");
    assert_eq!(
        (copy.sounds, copy.sound, copy.sound_missing),
        (vec![], None, false)
    );
    assert_eq!(copy.title, "Le saut");

    let refused = youtube_draft_impl(&**app, app.media("shot.png").id);
    assert_eq!(refused.unwrap_err(), "Only clips can be sent to YouTube");
    assert_eq!(
        youtube_draft_impl(&**app, -1).unwrap_err(),
        "This media is no longer in the library"
    );
}

#[test]
fn the_visibility_is_proposed_again_but_never_public() {
    let app = app();
    save_config(&app.state.paths, &Config::default()).unwrap();
    *lock(&app.state.config) = Ok(Config::default());
    let send = |name: &str, visibility| {
        let mut meta = chosen("Un titre", None).meta;
        meta.visibility = visibility;
        youtube_send_impl(&**app, app.media(name).id, meta, None).unwrap();
        let config = load_config(&app.state.paths).unwrap();
        *lock(&app.config) = config.clone();
        config.share.youtube_visibility
    };
    assert_eq!(send("a.mp4", Visibility::Unlisted), None, "nothing to keep");
    assert_eq!(
        send("b.mp4", Visibility::Private),
        Some(KeptVisibility::Private)
    );
    assert_eq!(
        send("c.mp4", Visibility::Public),
        Some(KeptVisibility::Private)
    );
    let draft = youtube_draft_impl(&**app, app.media("a.mp4").id).unwrap();
    assert_eq!(draft.visibility, Visibility::Private);
    assert_eq!(
        send("mix.mp4", Visibility::Unlisted),
        Some(KeptVisibility::Unlisted)
    );
}

#[test]
fn youtube_is_never_automatic() {
    let app = app();
    let media = app.media("a.mp4").id;
    let refused = |answer: Result<ShareRequest, String>| {
        assert!(answer.unwrap_err().contains("Choose YouTube in"));
    };
    let ask =
        |to: Option<&str>, manual| app.queue().request(&**app, media, to, manual, false, None);
    refused(ask(Some(YOUTUBE), true));
    refused(ask(Some(YOUTUBE), false));
    // Written by hand in the settings.
    lock(&app.config).share.default_destination = YOUTUBE.into();
    refused(ask(None, true));
    let many = app
        .queue()
        .request_many(&**app, &[media], Some(YOUTUBE), None);
    assert!(many.unwrap_err().contains("Choose YouTube in"));
    let mut config = Config::default();
    config.share.default_destination = YOUTUBE.into();
    config.profile.upload_auto = Some(true);
    assert_eq!(
        crate::host::auto_destination(&config, &[], None, MediaKind::Clip, false),
        None
    );

    // What YouTube would refuse is not even recorded.
    let request = |id, title: &str| app.queue().request_youtube(&**app, id, chosen(title, None));
    assert_eq!(request(media, " "), Err("The video needs a title".into()));
    assert_eq!(
        request(app.media("shot.png").id, "Un titre"),
        Err("Only clips can be sent to YouTube".into())
    );
    let shares = app.state.with_library(|library| library.recent_shares(10));
    assert!(shares.unwrap().unwrap().is_empty());
}
