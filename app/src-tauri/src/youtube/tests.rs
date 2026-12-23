//! The connection to YouTube against a local server in place of Google, the
//! Credential Manager and the browser faked.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::AtomicUsize;

use clipper_core::config::edit::save_config;
use clipper_core::config::load_config;
use clipper_upload::youtube::query_pairs;

use super::*;
use crate::commands::testing::Recorder;

type Kept = Arc<Mutex<HashMap<String, String>>>;

#[derive(Default, Clone)]
struct FakeSecrets(Kept);

impl SecretStore for FakeSecrets {
    fn get(&self, key: &str) -> Option<String> {
        lock(&self.0).get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        lock(&self.0).insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), String> {
        lock(&self.0).remove(key);
        Ok(())
    }
}

/// Google: answers each request with the next of `replies` (`(status,
/// body)`), and keeps what it was sent.
struct Google {
    addr: SocketAddr,
    got: Arc<Mutex<Vec<String>>>,
}

impl Google {
    fn start(replies: Vec<(u16, &'static str)>) -> Google {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let got = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&got);
        std::thread::spawn(move || {
            for (status, body) in replies {
                let Ok((mut stream, _)) = listener.accept() else {
                    return;
                };
                let mut text = String::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buf).unwrap_or(0);
                    text.push_str(&String::from_utf8_lossy(&buf[..n]));
                    let length = text
                        .to_lowercase()
                        .split("content-length:")
                        .nth(1)
                        .and_then(|rest| rest.split("\r\n").next()?.trim().parse().ok())
                        .unwrap_or(0usize);
                    let done = text
                        .split_once("\r\n\r\n")
                        .is_some_and(|(_, body)| body.len() >= length);
                    if n == 0 || done {
                        break;
                    }
                }
                lock(&kept).push(text);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        Google { addr, got }
    }

    fn endpoints(&self) -> Endpoints {
        endpoints_at(&format!("http://{}", self.addr))
    }

    fn got(&self) -> Vec<String> {
        lock(&self.got).clone()
    }
}

struct Env {
    state: AppState,
    events: Recorder<'static>,
    opened: Mutex<Vec<String>>,
    shown: AtomicUsize,
    secrets: Kept,
    _dir: tempfile::TempDir,
}

impl SignInEnv for Env {
    fn app(&self) -> &AppState {
        &self.state
    }
    fn windows(&self) -> &dyn Events {
        &self.events
    }
    fn open(&self, url: &str) -> Result<(), String> {
        lock(&self.opened).push(url.to_owned());
        Ok(())
    }
    fn show(&self) {
        self.shown.fetch_add(1, Ordering::SeqCst);
    }
}

fn key() -> Client {
    Client {
        id: "the-id".into(),
        secret: "client-secret".into(),
    }
}

fn env_with(client: Option<Client>, endpoints: Endpoints, limit: Duration) -> Arc<Env> {
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::for_tests(dir.path(), Err("no library".into()));
    save_config(&state.paths, &Default::default()).unwrap();
    let secrets = FakeSecrets::default();
    state.youtube = Connection::new(client, endpoints, Box::new(secrets.clone()));
    state.youtube.limit = limit;
    Arc::new(Env {
        state,
        events: Recorder::default(),
        opened: Mutex::default(),
        shown: AtomicUsize::new(0),
        secrets: secrets.0,
        _dir: dir,
    })
}

fn env(google: &Google) -> Arc<Env> {
    env_with(Some(key()), google.endpoints(), Duration::from_secs(30))
}

impl Env {
    fn phase(&self) -> Phase {
        self.state.youtube.phase()
    }

    fn message(&self) -> Option<String> {
        status(self, false).message
    }

    /// The `state` and the address of the page opened last.
    fn asked(&self) -> (String, SocketAddr) {
        let url = lock(&self.opened).last().unwrap().clone();
        let pairs = query_pairs(url.split_once('?').unwrap().1);
        let value = |name: &str| pairs.iter().find(|(key, _)| key == name).unwrap().1.clone();
        let redirect = value("redirect_uri");
        (
            value("state"),
            redirect.strip_prefix("http://").unwrap().parse().unwrap(),
        )
    }

    fn keep(&self, token: &str) {
        lock(&self.secrets).insert(REFRESH_TOKEN.into(), token.into());
    }

    fn token(&self) -> Option<String> {
        lock(&self.secrets).get(REFRESH_TOKEN).cloned()
    }
}

fn wait_until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(15), "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What the browser is answered at `path`.
fn browse(addr: SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: {addr}\r\n\r\n").unwrap();
    let mut text = String::new();
    let _ = stream.read_to_string(&mut text);
    text
}

const GIVEN: &str = r#"{"access_token": "access-1", "refresh_token": "refresh-1", "expires_in": 3599,
    "scope": "https://www.googleapis.com/auth/youtube.upload"}"#;

#[test]
fn without_the_key_there_is_no_youtube() {
    let env = env_with(None, Endpoints::default(), Duration::from_secs(1));
    assert_eq!(env.phase(), Phase::Absent);
    // Even with a token left by another build.
    env.keep("refresh-0");
    assert_eq!(env.phase(), Phase::Absent);
    for refused in [connect(&env), cancel(&*env), disconnect(&*env)] {
        assert_eq!(refused.unwrap_err(), "YouTube is not part of this version");
    }
    assert!(lock(&env.opened).is_empty());
    assert_eq!(env.token().as_deref(), Some("refresh-0"));
}

#[test]
fn a_sign_in_ends_connected() {
    let google = Google::start(vec![(200, GIVEN)]);
    let env = env(&google);
    assert_eq!(env.phase(), Phase::SignedOut);
    assert_eq!(connect(&env).unwrap().phase, Phase::Waiting);
    let (state, addr) = env.asked();
    assert!(addr.ip().is_loopback());

    // Asked again: the same page is opened, no second sign-in.
    connect(&env).unwrap();
    assert_eq!(env.asked(), (state.clone(), addr));

    // What is not the answer changes nothing, a silent connection either.
    let _silent = TcpStream::connect(addr).unwrap();
    for foreign in ["/favicon.ico", "/?state=other&code=x", "/?code=x"] {
        assert!(
            browse(addr, foreign).starts_with("HTTP/1.1 404"),
            "{foreign}"
        );
    }
    assert_eq!(env.phase(), Phase::Waiting);

    let page = browse(addr, &format!("/?state={state}&code=the-code"));
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    assert!(page.contains("You can close this tab"), "{page}");
    assert!(!page.contains("the-code") && !page.contains("access-1"));
    wait_until("connected", || env.phase() == Phase::Connected);
    assert_eq!(env.token().as_deref(), Some("refresh-1"));
    assert_eq!(env.state.youtube.token().unwrap(), "access-1");
    wait_until("shown", || env.shown.load(Ordering::SeqCst) == 1);
    let told: Vec<String> = env
        .events
        .payloads(YOUTUBE_CHANGED)
        .iter()
        .map(|status| status["phase"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(told, ["waiting", "connected"]);
    wait_until("closed", || TcpStream::connect(addr).is_err());
}

#[test]
fn a_refusal_or_a_box_left_unticked_is_told_and_nothing_is_kept() {
    let google = Google::start(vec![(
        200,
        r#"{"access_token": "access-1", "refresh_token": "refresh-1", "scope": "openid"}"#,
    )]);
    let env = env(&google);
    connect(&env).unwrap();
    let (state, addr) = env.asked();
    let page = browse(addr, &format!("/?state={state}&error=access_denied"));
    assert!(page.contains("not connected"), "{page}");
    wait_until("ended", || env.phase() == Phase::SignedOut);
    assert_eq!(
        env.message().as_deref(),
        Some("Google did not give the access")
    );

    connect(&env).unwrap();
    assert_eq!(env.message(), None);
    let (state, addr) = env.asked();
    browse(addr, &format!("/?state={state}&code=the-code"));
    wait_until("ended", || env.phase() == Phase::SignedOut);
    assert_eq!(
        env.message().as_deref(),
        Some(
            "The box that allows uploads was not ticked on Google’s page. Connect again and tick it."
        )
    );
    assert_eq!(env.token(), None);
}

#[test]
fn a_sign_in_is_cancelled_or_given_up() {
    let google = Google::start(vec![]);
    let env = env(&google);
    connect(&env).unwrap();
    let (_, addr) = env.asked();
    assert_eq!(cancel(&*env).unwrap().phase, Phase::SignedOut);
    assert_eq!(env.message(), None);
    wait_until("closed", || TcpStream::connect(addr).is_err());

    let env = env_with(Some(key()), google.endpoints(), Duration::from_millis(200));
    connect(&env).unwrap();
    wait_until("given up", || env.phase() == Phase::SignedOut);
    assert_eq!(
        env.message().as_deref(),
        Some("No answer came from Google. Try again.")
    );
}

#[test]
fn an_access_is_renewed_when_it_has_little_left() {
    let google = Google::start(vec![
        (200, r#"{"access_token": "short", "expires_in": 200}"#),
        (200, r#"{"access_token": "long", "expires_in": 3599}"#),
        (200, r#"{"access_token": "forced", "expires_in": 3599}"#),
    ]);
    let env = env(&google);
    env.keep("refresh-0");
    assert_eq!(env.phase(), Phase::Connected);
    let youtube = &env.state.youtube;
    assert_eq!(youtube.token().unwrap(), "short");
    assert_eq!(youtube.token().unwrap(), "long");
    assert_eq!(youtube.token().unwrap(), "long");
    // Refused by YouTube: another one, whatever it had left.
    assert_eq!(youtube.renew().unwrap(), "forced");
    assert_eq!(google.got().len(), 3);
}

#[test]
fn an_access_google_ended_asks_to_sign_in_again() {
    let google = Google::start(vec![
        (503, ""),
        (400, r#"{"error": "invalid_grant"}"#),
        (400, r#"{"error": "invalid_grant"}"#),
    ]);
    let env = env(&google);
    env.keep("refresh-0");
    // Google unavailable: still connected.
    assert_eq!(status(&*env, true).phase, Phase::Connected);
    assert!(env.events.names().is_empty());
    assert_eq!(status(&*env, true).phase, Phase::SignInAgain);
    let live = Live(&*env);
    assert_eq!(
        live.token().unwrap_err(),
        UploadError::Permanent(Problem::SignInAgain)
    );
    // Told once, and Google is not asked for nothing.
    assert_eq!(env.events.names(), [YOUTUBE_CHANGED]);
    assert_eq!(google.got().len(), 2);
}

#[test]
fn disconnecting_gives_the_access_back_and_forgets_it() {
    let google = Google::start(vec![(200, "{}")]);
    let env = env(&google);
    env.keep("refresh-0");
    set_channel(&env.state, &env.events, Some("Ma chaîne")).unwrap();
    assert_eq!(status(&*env, false).channel.as_deref(), Some("Ma chaîne"));
    let after = disconnect(&*env).unwrap();
    assert_eq!(
        (after.phase, after.channel, after.message),
        (Phase::SignedOut, None, None)
    );
    assert!(google.got()[0].contains("token=refresh-0"));
    assert_eq!(env.token(), None);
    assert_eq!(
        load_config(&env.state.paths).unwrap().share.youtube_channel,
        None
    );

    // Google out of reach: forgotten all the same, and said.
    env.keep("refresh-0");
    let after = disconnect(&*env).unwrap();
    assert_eq!(after.phase, Phase::SignedOut);
    assert_eq!(env.token(), None);
    assert!(
        after
            .message
            .unwrap()
            .contains("myaccount.google.com/connections")
    );
}

#[test]
fn the_share_menu_has_youtube_with_the_key_only() {
    let menu = |state: &AppState| -> Vec<(String, bool)> {
        crate::commands::share::share_destinations_impl(state, &FakeSecrets::default(), None)
            .unwrap()
            .into_iter()
            .map(|to| (to.id, to.configured))
            .collect()
    };
    let without = env_with(None, Endpoints::default(), Duration::from_secs(1));
    assert!(menu(&without.state).iter().all(|(id, _)| id != "youtube"));
    let env = env(&Google::start(vec![]));
    assert_eq!(menu(&env.state)[2], ("youtube".to_owned(), false));
    env.keep("refresh-0");
    assert_eq!(menu(&env.state)[2], ("youtube".to_owned(), true));
}

#[test]
fn the_page_speaks_the_language_in_use_and_escapes() {
    crate::i18n::set_language("fr");
    let page = page(true);
    assert!(page.contains("lang=\"fr\"") && page.contains("Vous pouvez fermer cet onglet"));
    assert_eq!(escaped("a<b>&\"c"), "a&lt;b&gt;&amp;&quot;c");
}
