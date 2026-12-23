//! YouTube against a scripted local server: signing in, and an upload that
//! resumes, never sends twice and tells no secret.

#[path = "common/server.rs"]
mod server;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use clipper_upload::youtube::{
    self, Access, Client, Endpoints, MetaError, Resume, SignIn, SignInError, Video, VideoMeta,
    Visibility, YouTubeRefusal,
};
use clipper_upload::{Control, Http, Problem, Throttle, UploadError};
use serde_json::{Value, json};
use server::{Recorded, Reply, Server};

const SECRET: &str = "client-secret-1234";
const CODE: &str = "4/0Ab-code/secret";
const REFRESH: &str = "refresh-secret-1234";

fn http() -> Http {
    Http::with_timeouts(Duration::from_secs(5), Duration::from_secs(5))
}

fn client() -> Client {
    Client::parse(
        &json!({"installed": {"client_id": "the-id", "client_secret": SECRET, "auth_uri": "x"}})
            .to_string(),
    )
    .unwrap()
}

fn endpoints(server: &Server) -> Endpoints {
    Endpoints {
        auth: format!("{}/auth", server.url()),
        token: format!("{}/token", server.url()),
        revoke: format!("{}/revoke", server.url()),
        upload: format!("{}/videos", server.url()),
    }
}

fn sign_in(endpoints: &Endpoints) -> SignIn {
    SignIn::new(&client(), endpoints, "http://127.0.0.1:5000".into()).unwrap()
}

/// The fields of a form or of a query, decoded.
fn fields(text: &str) -> Vec<(String, String)> {
    youtube::query_pairs(text)
}

fn value(pairs: &[(String, String)], name: &str) -> Option<String> {
    pairs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

fn asked(sign_in: &SignIn) -> Vec<(String, String)> {
    fields(sign_in.url.split_once('?').unwrap().1)
}

fn form(request: &Recorded) -> Vec<(String, String)> {
    assert_eq!(
        request.header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
    fields(std::str::from_utf8(&request.body).unwrap())
}

#[test]
fn a_key_that_is_not_one_of_a_desktop_app_is_refused() {
    assert!(Client::parse("{").is_none());
    assert!(Client::parse(r#"{"web": {"client_id": "a", "client_secret": "b"}}"#).is_none());
    assert!(Client::parse(r#"{"installed": {"client_id": "", "client_secret": "b"}}"#).is_none());
    assert!(!format!("{:?}", client()).contains(SECRET));
}

#[test]
fn the_address_asks_for_uploads_only() {
    let sign_in = sign_in(&Endpoints::default());
    assert!(
        sign_in
            .url
            .starts_with("https://accounts.google.com/o/oauth2/v2/auth?")
    );
    let asked = asked(&sign_in);
    let is = |name: &str, expected: &str| {
        assert_eq!(value(&asked, name).as_deref(), Some(expected), "{name}");
    };
    is("client_id", "the-id");
    is("redirect_uri", "http://127.0.0.1:5000");
    is("response_type", "code");
    is("scope", "https://www.googleapis.com/auth/youtube.upload");
    is("code_challenge_method", "S256");
    is("access_type", "offline");
    is("prompt", "consent");
    assert!(!sign_in.url.contains(SECRET));
    // RFC 7636, appendix B.
    assert_eq!(
        youtube::challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
}

#[test]
fn two_sign_ins_share_nothing() {
    let endpoints = Endpoints::default();
    let (one, two) = (asked(&sign_in(&endpoints)), asked(&sign_in(&endpoints)));
    for name in ["state", "code_challenge"] {
        let (one, two) = (value(&one, name).unwrap(), value(&two, name).unwrap());
        assert!(one.len() >= 43, "{name}: {one}");
        assert_ne!(one, two, "{name}");
    }
}

#[test]
fn only_the_answer_of_this_sign_in_gives_its_code() {
    let sign_in = sign_in(&Endpoints::default());
    let state = value(&asked(&sign_in), "state").unwrap();
    let code = |query: &str| sign_in.code(query);
    assert_eq!(
        code(&format!("state={state}&code=4%2F0Ab-code%2Fsecret&scope=x")).unwrap(),
        CODE
    );
    for foreign in ["", "state=other&code=abc", "code=abc", "state=&code=abc"] {
        assert_eq!(code(foreign), Err(SignInError::NotOurs), "{foreign}");
    }
    assert_eq!(
        code(&format!("error=access_denied&state={state}")),
        Err(SignInError::Refused)
    );
    assert!(!format!("{sign_in:?}").contains(&state));
}

#[test]
fn the_code_becomes_an_access() {
    let tokens = json!({"access_token": "access-1", "refresh_token": REFRESH, "expires_in": 3599,
        "scope": "openid https://www.googleapis.com/auth/youtube.upload", "token_type": "Bearer"});
    let without = json!({"access_token": "access-1", "refresh_token": REFRESH,
        "expires_in": 3599, "scope": "openid"});
    let server = Server::start(vec![
        Reply::new(200).json(&tokens.to_string()),
        Reply::new(200).json(&without.to_string()),
        Reply::new(200).body("<html>access-1"),
    ]);
    let endpoints = endpoints(&server);
    let sign_in = sign_in(&endpoints);
    let exchange = || youtube::exchange(&http(), &client(), &endpoints, &sign_in, CODE);
    let given = exchange().unwrap();
    assert_eq!(given.access, "access-1");
    assert_eq!(given.refresh.as_deref(), Some(REFRESH));
    assert_eq!(given.expires_in, Duration::from_secs(3599));
    let shown = format!("{given:?}");
    assert!(!shown.contains("access-1") && !shown.contains(REFRESH));

    let sent = form(&server.requests()[0]);
    assert_eq!(value(&sent, "code").as_deref(), Some(CODE));
    assert_eq!(value(&sent, "client_secret").as_deref(), Some(SECRET));
    assert_eq!(
        value(&sent, "redirect_uri").as_deref(),
        Some("http://127.0.0.1:5000")
    );
    let verifier = value(&sent, "code_verifier").unwrap();
    assert_eq!(
        value(&asked(&sign_in), "code_challenge"),
        Some(youtube::challenge(&verifier))
    );

    assert_eq!(exchange().unwrap_err(), SignInError::ScopeMissing);
    // Not what Google answers: said without its text.
    let error = exchange().unwrap_err();
    assert!(!format!("{error} {error:?}").contains("access-1"));
}

#[test]
fn an_access_is_renewed_until_google_wants_a_new_sign_in() {
    let server = Server::start(vec![
        Reply::new(200).json(r#"{"access_token": "access-2", "expires_in": 3599}"#),
        Reply::new(400).json(r#"{"error": "invalid_grant", "error_description": "expired"}"#),
        Reply::new(503),
        Reply::new(200),
        Reply::new(400).json(r#"{"error": "invalid_token"}"#),
        Reply::new(503),
    ]);
    let endpoints = endpoints(&server);
    let renew = || youtube::renew(&http(), &client(), &endpoints, REFRESH);
    let given = renew().unwrap();
    assert_eq!(
        (given.access.as_str(), given.refresh),
        ("access-2", None::<String>)
    );
    assert_eq!(
        renew().unwrap_err(),
        UploadError::Permanent(Problem::SignInAgain)
    );
    assert!(renew().unwrap_err().is_transient());

    let revoke = || youtube::revoke(&http(), &endpoints, REFRESH);
    revoke().unwrap();
    assert_eq!(
        value(&form(&server.requests()[3]), "token").as_deref(),
        Some(REFRESH)
    );
    // Withdrawn already: done.
    revoke().unwrap();
    revoke().unwrap_err();
}

#[test]
fn a_server_that_repeats_what_it_got_tells_no_secret() {
    let echo = format!("{SECRET} {CODE} 4%2F0Ab-code%2Fsecret {REFRESH}");
    let server = Server::start(vec![
        Reply::new(400).body(echo.clone()),
        Reply::new(400).body(echo),
    ]);
    let endpoints = endpoints(&server);
    let sign_in = sign_in(&endpoints);
    let one = youtube::exchange(&http(), &client(), &endpoints, &sign_in, CODE).unwrap_err();
    let two = youtube::renew(&http(), &client(), &endpoints, REFRESH).unwrap_err();
    let one = format!("{one} {one:?}");
    let two = format!("{two} {two:?}");
    for secret in [SECRET, CODE, "4%2F0Ab-code%2Fsecret"] {
        assert!(!one.contains(secret), "{one}");
    }
    for secret in [SECRET, REFRESH] {
        assert!(!two.contains(secret), "{two}");
    }
}

// The upload.

/// The accesses given in order: `token` the current one, `renew` the next.
struct Accesses {
    given: RefCell<Vec<&'static str>>,
    renewed: Cell<u32>,
}

impl Accesses {
    fn new(given: &[&'static str]) -> Accesses {
        Accesses {
            given: RefCell::new(given.to_vec()),
            renewed: Cell::new(0),
        }
    }
}

impl Access for Accesses {
    fn token(&self) -> Result<String, UploadError> {
        Ok(self.given.borrow()[0].to_owned())
    }

    fn renew(&self) -> Result<String, UploadError> {
        self.renewed.set(self.renewed.get() + 1);
        if self.given.borrow().len() < 2 {
            return Err(UploadError::Permanent(Problem::SignInAgain));
        }
        self.given.borrow_mut().remove(0);
        self.token()
    }
}

fn meta() -> VideoMeta {
    VideoMeta {
        title: " Une « belle » partie 🎮 \"hé\" ".into(),
        description: "Ligne 1\nLigne 2".into(),
        visibility: Visibility::Unlisted,
        made_for_kids: false,
    }
}

/// A file of 700 000 bytes, no two blocks alike.
fn film(dir: &tempfile::TempDir) -> (PathBuf, Vec<u8>) {
    let bytes: Vec<u8> = (0..700_000u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let path = dir.path().join("film.mp4");
    std::fs::write(&path, &bytes).unwrap();
    (path, bytes)
}

/// The one opening of a session, `{server}` replaced by the address.
fn session(name: &str) -> Reply {
    Reply::new(200).header("Location", &format!("{{server}}/session?upload_id={name}"))
}

fn sent_whole() -> Reply {
    Reply::new(200).json(
        r#"{"id": "vid123", "snippet": {"channelTitle": "Ma chaîne"},
            "status": {"privacyStatus": "unlisted"}}"#,
    )
}

fn whole() -> Video {
    Video {
        id: "vid123".into(),
        channel: Some("Ma chaîne".into()),
        visibility: Some(Visibility::Unlisted),
    }
}

/// An upload and what it told of itself.
struct Sent {
    result: Result<Video, UploadError>,
    changes: Vec<Resume>,
    progress: Vec<(u64, u64)>,
}

fn send(server: &Server, access: &Accesses, path: &std::path::Path, resume: &mut Resume) -> Sent {
    let (cancel, throttle) = (AtomicBool::new(false), Throttle::new());
    let (mut changes, mut progress) = (Vec::new(), Vec::new());
    let result = youtube::upload(
        &http(),
        &endpoints(server),
        access,
        path,
        &meta(),
        resume,
        &mut |resume| changes.push(resume.clone()),
        &mut Control {
            cancel: &cancel,
            throttle: &throttle,
            progress: &mut |sent, total| progress.push((sent, total)),
        },
    );
    Sent {
        result,
        changes,
        progress,
    }
}

#[test]
fn a_video_goes_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (path, bytes) = film(&dir);
    let server = Server::start(vec![session("one"), sent_whole()]);
    let mut resume = Resume::default();
    let sent = send(&server, &Accesses::new(&["access-1"]), &path, &mut resume);
    assert_eq!(sent.result.unwrap(), whole());
    assert_eq!(sent.progress.last(), Some(&(700_000, 700_000)));
    let address = format!("{}/session?upload_id=one", server.url());
    assert_eq!(sent.changes[0].session.as_deref(), Some(address.as_str()));

    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    let (open, put) = (&requests[0], &requests[1]);
    assert_eq!(open.method, "POST");
    assert_eq!(
        open.path,
        "/videos?uploadType=resumable&part=snippet%2Cstatus"
    );
    assert_eq!(open.header("authorization"), Some("Bearer access-1"));
    assert_eq!(open.header("x-upload-content-length"), Some("700000"));
    assert_eq!(open.header("x-upload-content-type"), Some("video/mp4"));
    assert_eq!(
        serde_json::from_slice::<Value>(&open.body).unwrap(),
        json!({
            "snippet": {
                "title": "Une « belle » partie 🎮 \"hé\"",
                "description": "Ligne 1\nLigne 2",
                "categoryId": "20",
            },
            "status": {"privacyStatus": "unlisted", "selfDeclaredMadeForKids": false},
        })
    );
    assert_eq!(
        (put.method.as_str(), put.path.as_str()),
        ("PUT", "/session?upload_id=one")
    );
    assert_eq!(put.header("content-range"), Some("bytes 0-699999/700000"));
    assert_eq!(put.header("content-length"), Some("700000"));
    assert!(put.body == bytes);
}

#[test]
fn a_cut_upload_goes_on_from_where_google_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let (path, bytes) = film(&dir);
    let server = Server::start(vec![
        session("one"),
        Reply::new(503),
        Reply::new(308).header("Range", "bytes=0-262143"),
        Reply::new(503),
        // Nothing kept.
        Reply::new(308),
        sent_whole(),
    ]);
    let access = Accesses::new(&["access-1"]);
    let mut resume = Resume::default();
    let first = send(&server, &access, &path, &mut resume);
    assert!(first.result.unwrap_err().is_transient());
    let session = resume.session.clone();
    assert!(session.is_some());

    let second = send(&server, &access, &path, &mut resume);
    assert!(second.result.unwrap_err().is_transient());
    assert_eq!(resume.confirmed, 262_144);
    assert_eq!(second.changes.last(), Some(&resume));
    assert!(second.progress[0].0 > 262_144);
    assert_eq!(second.progress.last(), Some(&(700_000, 700_000)));

    let third = send(&server, &access, &path, &mut resume);
    assert_eq!(third.result.unwrap(), whole());
    assert_eq!(resume.session, session);

    let requests = server.requests();
    assert_eq!(requests.len(), 6);
    let question = &requests[2];
    assert_eq!(question.method, "PUT");
    assert_eq!(question.header("content-range"), Some("bytes */700000"));
    assert_eq!(question.header("content-length"), Some("0"));
    let rest = &requests[3];
    assert_eq!(
        rest.header("content-range"),
        Some("bytes 262144-699999/700000")
    );
    assert!(rest.body == bytes[262_144..]);
    assert!(requests[5].body == bytes);
}

#[test]
fn a_lost_answer_sends_nothing_again() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = film(&dir);
    let server = Server::start(vec![sent_whole()]);
    let mut resume = Resume {
        session: Some(format!("{}/session?upload_id=one", server.url())),
        confirmed: 262_144,
        whole: true,
    };
    let sent = send(&server, &Accesses::new(&["access-1"]), &path, &mut resume);
    assert_eq!(sent.result.unwrap(), whole());
    assert!(sent.progress.is_empty());
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].body.is_empty());
}

#[test]
fn everything_kept_without_an_answer_is_asked_later() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = film(&dir);
    let server = Server::start(vec![Reply::new(308).header("Range", "bytes=0-699999")]);
    let mut resume = Resume {
        session: Some(format!("{}/session?upload_id=one", server.url())),
        ..Resume::default()
    };
    let sent = send(&server, &Accesses::new(&["access-1"]), &path, &mut resume);
    assert!(sent.result.unwrap_err().is_transient());
    assert_eq!(server.requests().len(), 1);
    assert!(resume.session.is_some());
}

#[test]
fn a_video_sent_whole_never_goes_to_another_session() {
    let dir = tempfile::tempdir().unwrap();
    let (path, bytes) = film(&dir);
    let server = Server::start(vec![
        Reply::new(404),
        // Google says that it has nothing of it after all: sent, and gone.
        Reply::new(308),
        Reply::new(404),
        session("two"),
        sent_whole(),
    ]);
    let access = Accesses::new(&["access-1"]);
    let whole_once = || Resume {
        session: Some(format!("{}/session?upload_id=one", server.url())),
        confirmed: 262_144,
        whole: true,
    };
    let mut resume = whole_once();
    let sent = send(&server, &access, &path, &mut resume);
    assert!(
        matches!(
            sent.result,
            Err(UploadError::Permanent(Problem::NoLink { .. }))
        ),
        "{:?}",
        sent.result
    );
    assert!(sent.progress.is_empty());
    assert_eq!(server.requests().len(), 1);

    let mut resume = whole_once();
    let sent = send(&server, &access, &path, &mut resume);
    assert_eq!(sent.result.unwrap(), whole());
    assert_eq!(server.requests().len(), 5);
    assert!(server.requests()[4].body == bytes);
}

#[test]
fn a_session_that_is_gone_starts_a_new_one_once() {
    let dir = tempfile::tempdir().unwrap();
    let (path, bytes) = film(&dir);
    let server = Server::start(vec![
        Reply::new(404),
        session("two"),
        sent_whole(),
        // Then one that is always gone.
        Reply::new(404),
        session("three"),
        Reply::new(404),
    ]);
    let access = Accesses::new(&["access-1"]);
    let gone = || Resume {
        session: Some(format!("{}/session?upload_id=one", server.url())),
        confirmed: 262_144,
        whole: false,
    };
    let mut resume = gone();
    let sent = send(&server, &access, &path, &mut resume);
    assert_eq!(sent.result.unwrap(), whole());
    assert!(resume.session.unwrap().ends_with("two"));
    assert!(server.requests()[2].body == bytes);

    let mut resume = gone();
    let sent = send(&server, &access, &path, &mut resume);
    assert!(sent.result.unwrap_err().is_transient());
    assert_eq!(server.requests().len(), 6);
    assert_eq!(resume, Resume::default());
    assert_eq!(sent.changes.last(), Some(&resume));
}

#[test]
fn an_expired_access_is_renewed_once_and_the_session_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = film(&dir);
    let server = Server::start(vec![
        session("one"),
        Reply::new(401),
        Reply::new(308),
        sent_whole(),
        // Refused with the new access too.
        Reply::new(401),
        Reply::new(401),
    ]);
    let mut resume = Resume::default();
    let access = Accesses::new(&["access-1", "access-2"]);
    let sent = send(&server, &access, &path, &mut resume);
    assert_eq!(sent.result.unwrap(), whole());
    assert_eq!(access.renewed.get(), 1);
    let requests = server.requests();
    assert_eq!(requests[1].header("authorization"), Some("Bearer access-1"));
    assert_eq!(requests[2].path, "/session?upload_id=one");
    assert_eq!(requests[3].header("authorization"), Some("Bearer access-2"));

    let access = Accesses::new(&["access-1", "access-2"]);
    let kept = resume.clone();
    let sent = send(&server, &access, &path, &mut resume);
    assert_eq!(
        sent.result.unwrap_err(),
        UploadError::Permanent(Problem::SignInAgain)
    );
    assert_eq!(resume, kept);
    assert_eq!(server.requests().len(), 6);
}

fn refusal(status: u16, reason: &str) -> Reply {
    Reply::new(status).json(
        &json!({"error": {"code": status, "message": format!("Because of {reason}."),
            "errors": [{"reason": reason, "domain": "youtube"}]}})
        .to_string(),
    )
}

#[test]
fn each_refusal_of_google_is_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = film(&dir);
    let refused = |status: u16, reason: &str| {
        let server = Server::start(vec![refusal(status, reason)]);
        let mut resume = Resume::default();
        let sent = send(&server, &Accesses::new(&["access-1"]), &path, &mut resume);
        assert_eq!(resume, Resume::default());
        sent.result.unwrap_err()
    };
    let youtube = |refusal| UploadError::Permanent(Problem::YouTube(refusal));
    for (status, reason, expected) in [
        (401, "youtubeSignupRequired", YouTubeRefusal::NoChannel),
        (403, "youtubeSignupRequired", YouTubeRefusal::NoChannel),
        (403, "quotaExceeded", YouTubeRefusal::AppQuota),
        (429, "quotaExceeded", YouTubeRefusal::AppQuota),
        (403, "dailyLimitExceeded", YouTubeRefusal::AppQuota),
        (400, "uploadLimitExceeded", YouTubeRefusal::ChannelLimit),
        (400, "invalidTitle", YouTubeRefusal::Text),
        (400, "invalidDescription", YouTubeRefusal::Text),
        (400, "invalidVideoMetadata", YouTubeRefusal::Text),
    ] {
        assert_eq!(refused(status, reason), youtube(expected), "{reason}");
    }
    assert!(refused(403, "rateLimitExceeded").is_transient());
    assert!(refused(403, "userRateLimitExceeded").is_transient());
    assert!(refused(503, "backendError").is_transient());
    assert_eq!(
        refused(403, "insufficientPermissions"),
        UploadError::Permanent(Problem::SignInAgain)
    );
    let UploadError::Permanent(Problem::YouTube(YouTubeRefusal::Other(status))) =
        refused(403, "forbidden")
    else {
        panic!("another refusal");
    };
    assert_eq!(
        (status.code, status.body.as_str()),
        (403, "Because of forbidden.")
    );
}

#[test]
fn the_session_and_the_access_are_never_told() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = film(&dir);
    let server = Server::start(vec![
        session("session-secret"),
        Reply::new(400).json(
            r#"{"error": {"message": "no /session?upload_id=session-secret for access-secret"}}"#,
        ),
        Reply::new(400).body("upload_id=session-secret access-secret"),
    ]);
    let access = Accesses::new(&["access-secret"]);
    let mut resume = Resume::default();
    for _ in 0..2 {
        let error = send(&server, &access, &path, &mut resume)
            .result
            .unwrap_err();
        let shown = format!("{error} {error:?}");
        assert!(shown.contains("400"), "{shown}");
        assert!(
            !shown.contains("session-secret") && !shown.contains("access-secret"),
            "{shown}"
        );
    }
    assert!(!format!("{resume:?}").contains("session-secret"));
}

#[test]
fn a_cancelled_upload_stops() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = film(&dir);
    let server = Server::start(vec![session("one"), sent_whole()]);
    let (cancel, throttle) = (AtomicBool::new(false), Throttle::new());
    let mut resume = Resume::default();
    let result = youtube::upload(
        &http(),
        &endpoints(&server),
        &Accesses::new(&["access-1"]),
        &path,
        &meta(),
        &mut resume,
        &mut |_| {},
        &mut Control {
            cancel: &cancel,
            throttle: &throttle,
            progress: &mut |_, _| cancel.store(true, Ordering::SeqCst),
        },
    );
    assert_eq!(result, Err(UploadError::Cancelled));
    // Cancelled before it starts: Google is asked nothing.
    let asked = server.requests().len();
    let result = youtube::upload(
        &http(),
        &endpoints(&server),
        &Accesses::new(&["access-1"]),
        &path,
        &meta(),
        &mut Resume::default(),
        &mut |_| {},
        &mut Control {
            cancel: &cancel,
            throttle: &throttle,
            progress: &mut |_, _| {},
        },
    );
    assert_eq!(result, Err(UploadError::Cancelled));
    assert_eq!(server.requests().len(), asked);
}

#[test]
fn a_text_youtube_refuses_is_known_before_it_leaves() {
    let titled = |title: &str| VideoMeta {
        title: title.into(),
        ..meta()
    };
    let told = |description: String| VideoMeta {
        description,
        ..meta()
    };
    assert_eq!(meta().check(), Ok(()));
    assert_eq!(titled("  \t ").check(), Err(MetaError::TitleEmpty));
    assert_eq!(titled(&"é".repeat(100)).check(), Ok(()));
    assert_eq!(
        titled(&"é".repeat(101)).check(),
        Err(MetaError::TitleTooLong)
    );
    // An emoji counts for two, as YouTube counts it.
    assert_eq!(titled(&"🎮".repeat(50)).check(), Ok(()));
    assert_eq!(
        titled(&"🎮".repeat(51)).check(),
        Err(MetaError::TitleTooLong)
    );
    assert_eq!(titled("a < b").check(), Err(MetaError::TitleSign));
    assert_eq!(titled("a > b").check(), Err(MetaError::TitleSign));
    assert_eq!(told("a".repeat(5000)).check(), Ok(()));
    assert_eq!(told("é".repeat(2500)).check(), Ok(()));
    assert_eq!(
        told("é".repeat(2501)).check(),
        Err(MetaError::DescriptionTooLong)
    );
    assert_eq!(told("<b>".into()).check(), Err(MetaError::DescriptionSign));
}
