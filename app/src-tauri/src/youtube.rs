//! The connection to the YouTube account of the user: the key built in
//! (`build.rs`), signing in through the browser, and the access the uploads
//! use.
//!
//! The refresh token is in the Windows Credential Manager and nowhere else;
//! the access token is in memory only. Neither is ever logged, nor sent to a
//! window.
//!
//! Signing in: the browser opens on Google's page, and its answer comes to a
//! port of `127.0.0.1` open for that answer only. Anything else that calls
//! that port gets a 404 and changes nothing.
//!
//! Locks: `inner` is held for a few statements, with no other lock.
//! `renewing` is held while Google is asked for an access, `inner` may be
//! taken inside.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use clipper_core::config::ShareConfig;
use clipper_core::config::edit::save_config;
use clipper_core::config::load_config;
use clipper_upload::youtube::{self, Access, Client, Endpoints, SignIn, SignInError, Tokens};
use clipper_upload::{Http, Problem, UploadError};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::commands::settings::config_stale;
use crate::commands::share::{CredentialManager, SecretStore, config_of, not_saved};
use crate::commands::{CONFIG_CHANGED, Events, send, titled};
use crate::i18n::{self, tr};
use crate::state::{AppState, lock};
use crate::words;

/// Name of the event that carries a [`YoutubeStatus`].
pub const YOUTUBE_CHANGED: &str = "youtube-changed";

/// The key of the refresh token in the Credential Manager.
const REFRESH_TOKEN: &str = "youtube/refresh_token";

/// How long the answer of the browser is waited for.
const SIGN_IN_LIMIT: Duration = Duration::from_secs(5 * 60);

/// An access with less than this left is renewed before it is used.
const LEFT: Duration = Duration::from_secs(5 * 60);

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Largest request read from the browser: the address with its code.
const MAX_REQUEST: usize = 16 * 1024;

/// How long a caller of the loopback port may take to say its request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Most callers read at once.
const MAX_CALLERS: usize = 16;

/// Where the connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Built without a key: YouTube does not exist in this app.
    Absent,
    SignedOut,
    /// The browser is open on Google's page.
    Waiting,
    Connected,
    /// Google ended the access.
    SignInAgain,
}

/// What the windows show of the connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct YoutubeStatus {
    pub phase: Phase,
    /// The name of the channel, once a video was sent.
    pub channel: Option<String>,
    /// How the last sign-in or the last disconnection failed.
    pub message: Option<String>,
}

/// The sign-in the browser is open for.
struct Waiting {
    /// The page of Google, opened again when asked again.
    url: String,
    /// Set by a cancel; also what tells one sign-in from another.
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct Inner {
    access: Option<(String, Instant)>,
    /// The refresh token Google refused.
    ended: bool,
    waiting: Option<Waiting>,
    message: Option<String>,
}

/// The connection of the app to YouTube.
pub struct Connection {
    client: Option<Client>,
    endpoints: Endpoints,
    secrets: Box<dyn SecretStore + Send + Sync>,
    limit: Duration,
    inner: Mutex<Inner>,
    renewing: Mutex<()>,
}

impl Connection {
    pub(crate) fn new(
        client: Option<Client>,
        endpoints: Endpoints,
        secrets: Box<dyn SecretStore + Send + Sync>,
    ) -> Connection {
        Connection {
            client,
            endpoints,
            secrets,
            limit: SIGN_IN_LIMIT,
            inner: Mutex::default(),
            renewing: Mutex::default(),
        }
    }

    /// The one of this build, with the key `build.rs` was given.
    pub(crate) fn built_in() -> Connection {
        let client = match (
            option_env!("YOUTUBE_CLIENT_ID"),
            option_env!("YOUTUBE_CLIENT_SECRET"),
        ) {
            (Some(id), Some(secret)) => Some(Client {
                id: id.into(),
                secret: secret.into(),
            }),
            _ => None,
        };
        // To try the app without Google: never in a release.
        #[cfg(debug_assertions)]
        if let Ok(fake) = std::env::var("CAPTUWURED_YOUTUBE_FAKE") {
            let client = Client {
                id: "fake".into(),
                secret: "fake".into(),
            };
            return Connection::new(
                Some(client),
                endpoints_at(&fake),
                Box::new(CredentialManager),
            );
        }
        Connection::new(client, Endpoints::default(), Box::new(CredentialManager))
    }

    /// A build without a key, for the tests.
    #[cfg(test)]
    pub(crate) fn absent() -> Connection {
        Connection::new(None, Endpoints::default(), Box::new(CredentialManager))
    }

    pub(crate) fn phase(&self) -> Phase {
        if self.client.is_none() {
            return Phase::Absent;
        }
        {
            let inner = lock(&self.inner);
            if inner.waiting.is_some() {
                return Phase::Waiting;
            }
            if inner.ended {
                return Phase::SignInAgain;
            }
        }
        if self.secrets.has(REFRESH_TOKEN) {
            Phase::Connected
        } else {
            Phase::SignedOut
        }
    }

    /// Whether a video could be sent now.
    pub(crate) fn connected(&self) -> bool {
        self.phase() == Phase::Connected
    }

    pub(crate) fn endpoints(&self) -> &Endpoints {
        &self.endpoints
    }

    /// YouTube refuses the access although Google renews it: the user is to
    /// sign in again.
    pub(crate) fn end_access(&self) {
        let mut inner = lock(&self.inner);
        inner.ended = true;
        inner.access = None;
    }

    pub(crate) fn client(&self) -> Result<&Client, String> {
        self.client
            .as_ref()
            .ok_or_else(|| tr("error.youtube.absent", &[]))
    }

    /// The access to use now, renewed when it has little left.
    pub(crate) fn token(&self) -> Result<String, UploadError> {
        let _renewing = lock(&self.renewing);
        let kept = {
            let inner = lock(&self.inner);
            inner
                .access
                .as_ref()
                .filter(|(_, until)| *until > Instant::now() + LEFT)
                .map(|(token, _)| token.clone())
        };
        match kept {
            Some(token) => Ok(token),
            None => self.ask(),
        }
    }

    /// Another access: YouTube refused the last.
    pub(crate) fn renew(&self) -> Result<String, UploadError> {
        let _renewing = lock(&self.renewing);
        self.ask()
    }

    /// Asks Google for an access, `renewing` held.
    fn ask(&self) -> Result<String, UploadError> {
        let sign_in_again = || UploadError::Permanent(Problem::SignInAgain);
        let client = self.client.as_ref().ok_or_else(sign_in_again)?;
        if lock(&self.inner).ended {
            return Err(sign_in_again());
        }
        let refresh = self
            .secrets
            .get(REFRESH_TOKEN)
            .filter(|token| !token.is_empty())
            .ok_or_else(sign_in_again)?;
        let asked = Instant::now();
        let renewed = youtube::renew(&http(), client, &self.endpoints, &refresh);
        // Signed out, or in again, meanwhile: nothing of it is kept.
        let same = self.secrets.get(REFRESH_TOKEN).as_deref() == Some(refresh.as_str());
        match renewed {
            Ok(tokens) => {
                if !same {
                    return Err(UploadError::Transient {
                        problem: Problem::Timeout,
                        retry_after: None,
                    });
                }
                if let Some(refresh) = &tokens.refresh
                    && let Err(e) = self.secrets.set(REFRESH_TOKEN, refresh)
                {
                    tracing::warn!("YouTube token not saved: {e}");
                }
                lock(&self.inner).access = Some((tokens.access.clone(), asked + tokens.expires_in));
                Ok(tokens.access)
            }
            Err(e) => {
                if e == sign_in_again() && same {
                    tracing::info!("YouTube: Google asks to sign in again");
                    let mut inner = lock(&self.inner);
                    inner.ended = true;
                    inner.access = None;
                }
                Err(e)
            }
        }
    }
}

/// The addresses of a server that plays Google at `base`.
#[cfg(any(test, debug_assertions))]
fn endpoints_at(base: &str) -> Endpoints {
    Endpoints {
        auth: format!("{base}/auth"),
        token: format!("{base}/token"),
        revoke: format!("{base}/revoke"),
        upload: format!("{base}/videos"),
    }
}

fn http() -> Http {
    Http::new(CONNECT_TIMEOUT)
}

/// What the connection works with: the app, or a fake in the tests.
pub(crate) trait SignInEnv: Send + Sync {
    fn app(&self) -> &AppState;
    fn windows(&self) -> &dyn Events;
    /// Opens `url` in the browser.
    fn open(&self, url: &str) -> Result<(), String>;
    /// Brings the window of the app to the front, if it is open.
    fn show(&self);
}

impl SignInEnv for AppHandle {
    fn app(&self) -> &AppState {
        self.state::<AppState>().inner()
    }

    fn windows(&self) -> &dyn Events {
        self
    }

    fn open(&self, url: &str) -> Result<(), String> {
        self.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| titled(&tr("error.youtube.browser", &[]), e))
    }

    fn show(&self) {
        if let Some(window) = self.get_webview_window(crate::windows::MAIN.label) {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }
}

/// The access of the uploads: tells the windows when Google ends it.
pub(crate) struct Live<'a>(pub &'a dyn SignInEnv);

impl Live<'_> {
    fn told(
        &self,
        ask: impl FnOnce(&Connection) -> Result<String, UploadError>,
    ) -> Result<String, UploadError> {
        let youtube = &self.0.app().youtube;
        let before = youtube.phase();
        let result = ask(youtube);
        if youtube.phase() != before {
            changed(self.0);
        }
        result
    }
}

impl Access for Live<'_> {
    fn token(&self) -> Result<String, UploadError> {
        self.told(Connection::token)
    }

    fn renew(&self) -> Result<String, UploadError> {
        self.told(Connection::renew)
    }
}

/// Tells the windows where the connection is, and the videos that wait for
/// it.
pub(crate) fn changed(env: &dyn SignInEnv) {
    send(env.windows(), YOUTUBE_CHANGED, &view(env.app()));
    env.app().shares.account_changed();
}

fn view(state: &AppState) -> YoutubeStatus {
    let phase = state.youtube.phase();
    YoutubeStatus {
        channel: config_of(state)
            .ok()
            .and_then(|config| config.share.youtube_channel)
            .filter(|_| phase != Phase::Absent && phase != Phase::SignedOut),
        message: lock(&state.youtube.inner).message.clone(),
        phase,
    }
}

/// Where the connection is; `refresh`: Google is asked for an access first,
/// so that one it ended is known now.
pub(crate) fn status(env: &dyn SignInEnv, refresh: bool) -> YoutubeStatus {
    if refresh
        && env.app().youtube.connected()
        && let Err(e) = Live(env).token()
    {
        tracing::info!("YouTube access not renewed: {e}");
    }
    view(env.app())
}

/// Opens Google's page in the browser and waits for its answer on a thread
/// of its own. Asked again meanwhile: the same page is opened again.
pub(crate) fn connect<E: SignInEnv + 'static>(env: &Arc<E>) -> Result<YoutubeStatus, String> {
    let youtube = &env.app().youtube;
    let client = youtube.client()?;
    let waiting = lock(&youtube.inner)
        .waiting
        .as_ref()
        .map(|waiting| waiting.url.clone());
    if let Some(url) = waiting {
        env.open(&url)?;
        return Ok(view(env.app()));
    }
    let failed = |detail: String| titled(&tr("error.youtube.not_started", &[]), detail);
    let io = |e: std::io::Error| failed(words::io(e.kind()));
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(io)?;
    listener.set_nonblocking(true).map_err(io)?;
    let port = listener.local_addr().map_err(io)?.port();
    let sign_in = SignIn::new(
        client,
        &youtube.endpoints,
        format!("http://127.0.0.1:{port}"),
    )
    .map_err(|e| failed(words::upload(&e).0))?;
    let url = sign_in.url.clone();
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut inner = lock(&youtube.inner);
        inner.message = None;
        inner.waiting = Some(Waiting {
            url: url.clone(),
            cancel: Arc::clone(&cancel),
        });
    }
    if let Err(message) = env.open(&url) {
        lock(&youtube.inner).waiting = None;
        return Err(message);
    }
    changed(&**env);
    let thread_env = Arc::clone(env);
    let thread_cancel = Arc::clone(&cancel);
    let spawned = std::thread::Builder::new()
        .name("clipper-app-youtube".into())
        .spawn(move || wait(&*thread_env, &listener, &sign_in, &thread_cancel));
    if let Err(e) = spawned {
        lock(&youtube.inner).waiting = None;
        changed(&**env);
        return Err(io(e));
    }
    Ok(view(env.app()))
}

/// Gives up the sign-in the browser is open for.
pub(crate) fn cancel(env: &dyn SignInEnv) -> Result<YoutubeStatus, String> {
    let youtube = &env.app().youtube;
    youtube.client()?;
    let waiting = lock(&youtube.inner).waiting.take();
    if let Some(waiting) = waiting {
        waiting.cancel.store(true, Ordering::SeqCst);
        changed(env);
    }
    Ok(view(env.app()))
}

/// Gives the access back to Google and forgets it, with the name of the
/// channel; the videos not sent yet are cancelled. Google out of reach:
/// forgotten all the same, and said.
pub(crate) fn disconnect(env: &dyn SignInEnv) -> Result<YoutubeStatus, String> {
    let state = env.app();
    let youtube = &state.youtube;
    youtube.client()?;
    let waiting = lock(&youtube.inner).waiting.take();
    if let Some(waiting) = waiting {
        waiting.cancel.store(true, Ordering::SeqCst);
    }
    let cancelled = state.shares.cancel_youtube();
    if cancelled > 0 {
        tracing::info!("{cancelled} videos cancelled with the YouTube connection");
    }
    let token = youtube.secrets.get(REFRESH_TOKEN);
    youtube.secrets.delete(REFRESH_TOKEN)?;
    {
        let mut inner = lock(&youtube.inner);
        inner.access = None;
        inner.ended = false;
        inner.message = None;
    }
    if let Some(token) = token.filter(|token| !token.is_empty())
        && let Err(e) = youtube::revoke(&http(), &youtube.endpoints, &token)
    {
        tracing::warn!("YouTube access not given back: {e}");
        lock(&youtube.inner).message = Some(tr("error.youtube.not_revoked", &[]));
    }
    if let Err(e) = set_channel(state, env.windows(), None) {
        tracing::warn!("YouTube channel not forgotten: {e}");
    }
    tracing::info!("YouTube disconnected");
    changed(env);
    Ok(view(state))
}

/// Keeps the name of the channel in the settings (`None`: forgotten).
pub(crate) fn set_channel(
    state: &AppState,
    events: &dyn Events,
    name: Option<&str>,
) -> Result<(), String> {
    change_share(state, events, |share| {
        share.youtube_channel = name.map(str::to_owned);
    })
}

/// Changes `[share]` of the settings and writes them, as
/// [`crate::commands::share::share_accept_public_impl`] does.
pub(crate) fn change_share(
    state: &AppState,
    events: &dyn Events,
    change: impl FnOnce(&mut ShareConfig),
) -> Result<(), String> {
    let _saving = lock(&state.saving);
    let before = config_of(state)?;
    let mut config = before.clone();
    change(&mut config.share);
    if config == before {
        return Ok(());
    }
    if load_config(&state.paths).ok().as_ref() != Some(&before) {
        return Err(config_stale());
    }
    save_config(&state.paths, &config).map_err(|e| titled(&not_saved(), e))?;
    *lock(&state.config) = Ok(config.clone());
    send(events, CONFIG_CHANGED, &config);
    Ok(())
}

/// Waits for the answer of the browser, then ends the sign-in.
fn wait(env: &dyn SignInEnv, listener: &TcpListener, sign_in: &SignIn, cancel: &AtomicBool) {
    let limit = Instant::now() + env.app().youtube.limit;
    let (told, asked) = mpsc::channel::<(String, TcpStream)>();
    let callers = Arc::new(());
    loop {
        if cancel.load(Ordering::SeqCst) {
            return;
        }
        if Instant::now() >= limit {
            end(env, cancel, Err(tr("error.youtube.no_answer", &[])));
            return;
        }
        // Each caller on its own thread: one that says nothing holds nobody.
        if let Ok((stream, _)) = listener.accept()
            && Arc::strong_count(&callers) <= MAX_CALLERS
        {
            let (told, caller) = (told.clone(), Arc::clone(&callers));
            crate::spawn("clipper-app-youtube-page", move || {
                let _caller = caller;
                if let Some(asked) = read_request(stream) {
                    let _ = told.send(asked);
                }
            });
        }
        let Ok((query, stream)) = asked.recv_timeout(Duration::from_millis(50)) else {
            continue;
        };
        let code = match sign_in.code(&query) {
            Err(SignInError::NotOurs) => {
                answer(stream, "404 Not Found", "");
                continue;
            }
            code => code,
        };
        let youtube = &env.app().youtube;
        let given = code.and_then(|code| {
            let client = youtube.client.as_ref().ok_or(SignInError::Refused)?;
            youtube::exchange(&http(), client, &youtube.endpoints, sign_in, &code)
        });
        let connected = end(env, cancel, given.map_err(|e| sign_in_failed(&e)));
        answer(stream, "200 OK", &page(connected));
        env.show();
        return;
    }
}

/// Ends the sign-in of `cancel` with what Google gave; whether it is
/// connected. One cancelled meanwhile changes nothing, and what it was given
/// goes back.
fn end(env: &dyn SignInEnv, cancel: &AtomicBool, given: Result<Tokens, String>) -> bool {
    let state = env.app();
    let youtube = &state.youtube;
    let given = given.and_then(|tokens| match tokens.refresh.clone() {
        Some(refresh) => Ok((tokens, refresh)),
        None => Err(tr("error.youtube.not_given", &[])),
    });
    let mut returned = None;
    let connected = {
        let _renewing = lock(&youtube.renewing);
        let mut inner = lock(&youtube.inner);
        if cancel.load(Ordering::SeqCst) {
            returned = given.ok().map(|(_, refresh)| refresh);
            false
        } else {
            inner.waiting = None;
            let saved = given.and_then(|(tokens, refresh)| {
                youtube.secrets.set(REFRESH_TOKEN, &refresh)?;
                Ok(tokens)
            });
            match saved {
                Ok(tokens) => {
                    inner.access = Some((tokens.access, Instant::now() + tokens.expires_in));
                    inner.ended = false;
                    true
                }
                Err(message) => {
                    inner.message = Some(message);
                    false
                }
            }
        }
    };
    if let Some(refresh) = returned {
        if let Err(e) = youtube::revoke(&http(), &youtube.endpoints, &refresh) {
            tracing::warn!("access of a cancelled sign-in not given back: {e}");
        }
        return false;
    }
    if connected {
        tracing::info!("YouTube connected");
        // Maybe another account: its channel is known with its first video.
        if let Err(e) = set_channel(state, env.windows(), None) {
            tracing::warn!("YouTube channel not forgotten: {e}");
        }
    }
    if !cancel.load(Ordering::SeqCst) {
        changed(env);
    }
    connected
}

fn sign_in_failed(error: &SignInError) -> String {
    match error {
        SignInError::ScopeMissing => tr("error.youtube.box", &[]),
        SignInError::Failed(error) => {
            let (title, detail) = words::upload(error);
            let why = match detail {
                Some(detail) => titled(&title, detail),
                None => title,
            };
            titled(&tr("error.youtube.not_connected", &[]), why)
        }
        SignInError::NotOurs | SignInError::Refused => tr("error.youtube.not_given", &[]),
    }
}

/// Reads the request of a caller: what follows the `?` of its address.
/// `None`: it is not a request of a browser.
fn read_request(mut stream: TcpStream) -> Option<(String, TcpStream)> {
    // It may have taken the non-blocking mode of the listener.
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(REQUEST_TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(REQUEST_TIMEOUT)).ok()?;
    let limit = Instant::now() + REQUEST_TIMEOUT;
    let mut head = Vec::new();
    let mut buf = [0u8; 2048];
    while !head.windows(4).any(|end| end == b"\r\n\r\n") {
        if head.len() > MAX_REQUEST || Instant::now() > limit {
            return None;
        }
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        head.extend_from_slice(&buf[..n]);
    }
    let head = String::from_utf8_lossy(&head);
    let target = head.strip_prefix("GET ")?.split(' ').next()?;
    let query = target.split_once('?').map_or("", |(_, query)| query);
    Some((query.to_owned(), stream))
}

fn answer(mut stream: TcpStream, status: &str, body: &str) {
    let text = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    // The browser may be gone: nothing to do then.
    let _ = stream.write_all(text.as_bytes());
    let _ = stream.shutdown(Shutdown::Write);
}

/// The page the browser ends on, in the language in use.
fn page(connected: bool) -> String {
    let (title, text) = if connected {
        ("youtube.page.connected", "youtube.page.close")
    } else {
        ("youtube.page.not_connected", "youtube.page.see_app")
    };
    format!(
        "<!doctype html><html lang=\"{}\"><meta charset=\"utf-8\"><title>{}</title>\
         <style>:root{{color-scheme:light dark}}body{{font:16px/1.5 'Segoe UI Variable','Segoe UI',\
         sans-serif;display:grid;place-content:center;min-height:90vh;margin:0;padding:24px;\
         text-align:center}}h1{{font-size:22px;font-weight:600;margin:0 0 8px}}p{{margin:0}}</style>\
         <h1>{}</h1><p>{}</p></html>",
        escaped(&i18n::language()),
        i18n::app_name(),
        escaped(&tr(title, &[])),
        escaped(&tr(text, &[])),
    )
}

/// `text` for a page: a language pack may hold anything.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests;
