//! YouTube: signing in with Google (OAuth for desktop apps: loopback address
//! and PKCE), then sending a video with the resumable protocol.
//!
//! What must never be told (client secret, code, tokens, address of an
//! upload session) is masked in every error and hidden from every `Debug`.

use std::fmt;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::{http_status, unreadable};
use crate::{Control, Http, Problem, Response, UploadError, classify, mime_for, redact};

/// The one permission asked: sending videos. It reads nothing.
const SCOPE: &str = "https://www.googleapis.com/auth/youtube.upload";
/// The category of the videos: Gaming.
const CATEGORY: &str = "20";
/// Longest title, counted as YouTube does (UTF-16 units).
pub const MAX_TITLE: usize = 100;
/// Longest description, in bytes.
pub const MAX_DESCRIPTION: usize = 5000;
/// How long an access lives when Google does not say.
const DEFAULT_LIFE: Duration = Duration::from_secs(3600);

/// The addresses of Google; others in the tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub auth: String,
    pub token: String,
    pub revoke: String,
    pub upload: String,
}

impl Default for Endpoints {
    fn default() -> Endpoints {
        Endpoints {
            auth: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            upload: "https://www.googleapis.com/upload/youtube/v3/videos".into(),
        }
    }
}

/// The key of the app at Google.
#[derive(Clone, PartialEq, Eq)]
pub struct Client {
    pub id: String,
    pub secret: String,
}

impl Client {
    /// The key in the JSON file Google gives for a desktop app; `None`: it is
    /// not one.
    pub fn parse(json: &str) -> Option<Client> {
        let value: Value = serde_json::from_str(json).ok()?;
        let field = |name: &str| {
            value["installed"][name]
                .as_str()
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        Some(Client {
            id: field("client_id")?,
            secret: field("client_secret")?,
        })
    }
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

/// Why a sign-in gave no access.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignInError {
    /// Not the answer of this sign-in: another program, another page.
    #[error("not the answer of this sign-in")]
    NotOurs,
    #[error("the sign-in was refused")]
    Refused,
    /// The box of the uploads was left unticked.
    #[error("the permission to upload was not given")]
    ScopeMissing,
    #[error("{0}")]
    Failed(UploadError),
}

/// One sign-in: the page to open, and what recognizes its answer.
pub struct SignIn {
    /// The page of Google to open in the browser.
    pub url: String,
    state: String,
    verifier: String,
    redirect: String,
}

impl fmt::Debug for SignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignIn").finish_non_exhaustive()
    }
}

impl SignIn {
    /// A new sign-in, whose answer comes to `redirect`
    /// (`http://127.0.0.1:<port>`).
    pub fn new(
        client: &Client,
        endpoints: &Endpoints,
        redirect: String,
    ) -> Result<SignIn, UploadError> {
        let (state, verifier) = (random_token()?, random_token()?);
        let query = form_encode(&[
            ("client_id", &client.id),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", SCOPE),
            ("state", &state),
            ("code_challenge", &challenge(&verifier)),
            ("code_challenge_method", "S256"),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ]);
        Ok(SignIn {
            url: format!("{}?{query}", endpoints.auth),
            state,
            verifier,
            redirect,
        })
    }

    /// The code in `query`, what follows the `?` of the address the browser
    /// was sent to.
    pub fn code(&self, query: &str) -> Result<String, SignInError> {
        let pairs = query_pairs(query);
        let value = |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        if value("state") != Some(self.state.as_str()) {
            return Err(SignInError::NotOurs);
        }
        match value("code") {
            Some(code) if !code.is_empty() && value("error").is_none() => Ok(code.to_owned()),
            _ => Err(SignInError::Refused),
        }
    }
}

/// What Google gives: an access for an hour, and what renews it.
#[derive(Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: String,
    /// Only at the sign-in.
    pub refresh: Option<String>,
    pub expires_in: Duration,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tokens")
            .field("expires_in", &self.expires_in)
            .finish_non_exhaustive()
    }
}

/// Changes the `code` of `sign_in` for an access.
pub fn exchange(
    http: &Http,
    client: &Client,
    endpoints: &Endpoints,
    sign_in: &SignIn,
    code: &str,
) -> Result<Tokens, SignInError> {
    let response = http
        .form(
            &endpoints.token,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("code_verifier", &sign_in.verifier),
                ("redirect_uri", &sign_in.redirect),
                ("client_id", &client.id),
                ("client_secret", &client.secret),
            ],
        )
        .map_err(SignInError::Failed)?;
    if let Some(error) = refused(&response) {
        return Err(SignInError::Failed(error));
    }
    let (tokens, scope) = tokens(&response).map_err(SignInError::Failed)?;
    // Not said: it is the one asked.
    if scope.is_some_and(|scope| !scope.split_whitespace().any(|one| one == SCOPE)) {
        return Err(SignInError::ScopeMissing);
    }
    Ok(tokens)
}

/// A new access from the `refresh` token. [`Problem::SignInAgain`]: it is
/// worth nothing any more.
pub fn renew(
    http: &Http,
    client: &Client,
    endpoints: &Endpoints,
    refresh: &str,
) -> Result<Tokens, UploadError> {
    let response = http.form(
        &endpoints.token,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh),
            ("client_id", &client.id),
            ("client_secret", &client.secret),
        ],
    )?;
    if oauth_error(&response).as_deref() == Some("invalid_grant") {
        return Err(UploadError::Permanent(Problem::SignInAgain));
    }
    if let Some(error) = refused(&response) {
        return Err(error);
    }
    tokens(&response).map(|(tokens, _)| tokens)
}

/// Gives the access of `token` back to Google; withdrawn already: done.
pub fn revoke(http: &Http, endpoints: &Endpoints, token: &str) -> Result<(), UploadError> {
    let response = http.form(&endpoints.revoke, &[("token", token)])?;
    if oauth_error(&response).as_deref() == Some("invalid_token") {
        return Ok(());
    }
    refused(&response).map_or(Ok(()), Err)
}

fn refused(response: &Response) -> Option<UploadError> {
    classify(
        response.status,
        response.header("retry-after"),
        &response.body,
    )
}

/// The `error` of a refusal of the sign-in server.
fn oauth_error(response: &Response) -> Option<String> {
    if (200..300).contains(&response.status) {
        return None;
    }
    let body: Value = serde_json::from_str(&response.body).ok()?;
    body["error"].as_str().map(str::to_owned)
}

/// The tokens of a success, and the permissions given with them.
fn tokens(response: &Response) -> Result<(Tokens, Option<String>), UploadError> {
    let body: Value = serde_json::from_str(&response.body).unwrap_or_default();
    let text = |name: &str| body[name].as_str().map(str::to_owned);
    // The body stays out of the error: it may hold a token.
    let access = text("access_token").ok_or_else(|| {
        UploadError::Permanent(Problem::Refused(http_status(response.status, "")))
    })?;
    let tokens = Tokens {
        access,
        refresh: text("refresh_token"),
        expires_in: body["expires_in"]
            .as_u64()
            .map_or(DEFAULT_LIFE, Duration::from_secs),
    };
    Ok((tokens, text("scope")))
}

// ---------------------------------------------------------------------------
// The upload.

/// Who can see a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Public,
    Unlisted,
    Private,
}

impl Visibility {
    fn as_str(self) -> &'static str {
        match self {
            Visibility::Public => "public",
            Visibility::Unlisted => "unlisted",
            Visibility::Private => "private",
        }
    }

    fn parse(text: &str) -> Option<Visibility> {
        [
            Visibility::Public,
            Visibility::Unlisted,
            Visibility::Private,
        ]
        .into_iter()
        .find(|visibility| visibility.as_str() == text)
    }
}

/// What is said of a video.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VideoMeta {
    pub title: String,
    pub description: String,
    pub visibility: Visibility,
    pub made_for_kids: bool,
}

/// Why YouTube would refuse a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MetaError {
    #[error("the title is empty")]
    TitleEmpty,
    #[error("the title is too long")]
    TitleTooLong,
    #[error("the title holds < or >")]
    TitleSign,
    #[error("the description is too long")]
    DescriptionTooLong,
    #[error("the description holds < or >")]
    DescriptionSign,
}

impl VideoMeta {
    /// Whether YouTube takes these texts.
    pub fn check(&self) -> Result<(), MetaError> {
        let title = self.title.trim();
        if title.is_empty() {
            Err(MetaError::TitleEmpty)
        } else if title.contains(['<', '>']) {
            Err(MetaError::TitleSign)
        } else if title.encode_utf16().count() > MAX_TITLE {
            Err(MetaError::TitleTooLong)
        } else if self.description.contains(['<', '>']) {
            Err(MetaError::DescriptionSign)
        } else if self.description.len() > MAX_DESCRIPTION {
            Err(MetaError::DescriptionTooLong)
        } else {
            Ok(())
        }
    }
}

/// Who gives the access of an upload.
pub trait Access {
    /// The access to use now.
    fn token(&self) -> Result<String, UploadError>;
    /// Another one: Google refused the last. [`Problem::SignInAgain`] when
    /// there is none.
    fn renew(&self) -> Result<String, UploadError>;
}

/// Where an upload is: kept between two tries.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Resume {
    /// The address Google gave for this file, and it alone. A secret.
    pub session: Option<String>,
    /// How many bytes Google said it has.
    pub confirmed: u64,
    /// Every byte was sent and the answer never came: Google may have the
    /// video. It is then never sent to another session.
    pub whole: bool,
}

impl fmt::Debug for Resume {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Resume")
            .field("session", &self.session.as_ref().map(|_| "***"))
            .field("confirmed", &self.confirmed)
            .field("whole", &self.whole)
            .finish()
    }
}

/// A video YouTube has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video {
    pub id: String,
    /// The name of the channel it is on.
    pub channel: Option<String>,
    pub visibility: Option<Visibility>,
}

/// Why YouTube takes no video.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum YouTubeRefusal {
    /// The account has no channel.
    #[error("the account has no channel")]
    NoChannel,
    /// Every upload of the day of the app is used.
    #[error("the uploads of the day of the app are used up")]
    AppQuota,
    /// The channel cannot receive more for now.
    #[error("the channel takes no more videos for now")]
    ChannelLimit,
    /// The title or the description.
    #[error("the title or the description is refused")]
    Text,
    /// The words of Google.
    #[error("{0}")]
    Other(crate::HttpStatus),
}

/// What Google has of a session.
enum Has {
    Whole(Video),
    /// The first bytes, this many.
    Part(u64),
    /// The session is forgotten.
    Gone,
}

/// Sends the video `file` described by `meta`.
///
/// `resume` is where an earlier try stopped, kept up to date (`on_change` is
/// told each time): with a session, Google is first asked what it has. A
/// video it has whole is given back and nothing is sent; else the rest goes,
/// in one request. A session Google forgot is replaced, once; but not when
/// every byte was sent ([`Resume::whole`]): the video may be there, which
/// ends in [`Problem::NoLink`].
///
/// An access refused is renewed once.
#[allow(clippy::too_many_arguments)]
pub fn upload(
    http: &Http,
    endpoints: &Endpoints,
    access: &dyn Access,
    file: &Path,
    meta: &VideoMeta,
    resume: &mut Resume,
    on_change: &mut dyn FnMut(&Resume),
    ctl: &mut Control,
) -> Result<Video, UploadError> {
    let total = std::fs::metadata(file).map_err(|e| unreadable(&e))?.len();
    let mut sender = Sender {
        http,
        access,
        token: access.token()?,
        renewed: false,
    };
    let mut replaced = false;
    loop {
        if ctl.cancel.load(Ordering::SeqCst) {
            return Err(UploadError::Cancelled);
        }
        let (session, has) = match resume.session.clone() {
            Some(session) => {
                let has = sender.ask(&session, total)?;
                (session, has)
            }
            None => {
                let session = sender.open(endpoints, file, total, meta)?;
                *resume = Resume {
                    session: Some(session.clone()),
                    ..Resume::default()
                };
                on_change(resume);
                (session, Has::Part(0))
            }
        };
        let has = match has {
            Has::Part(from) if from < total => {
                resume.whole = false;
                if resume.confirmed != from {
                    resume.confirmed = from;
                    on_change(resume);
                }
                match sender.put(&session, file, from, total, ctl)? {
                    Some(has) => has,
                    // The access was renewed: what it has is asked again.
                    None => continue,
                }
            }
            has => has,
        };
        match has {
            Has::Whole(video) => return Ok(video),
            // Cut before the end, or everything is there and the video is
            // not ready to be named: asked later.
            Has::Part(_) => {
                return Err(UploadError::Transient {
                    problem: Problem::Unavailable(http_status(308, "")),
                    retry_after: None,
                });
            }
            Has::Gone if resume.whole => {
                return Err(UploadError::Permanent(Problem::NoLink {
                    uploader: "YouTube".into(),
                    status: http_status(404, ""),
                }));
            }
            Has::Gone => {
                *resume = Resume::default();
                on_change(resume);
                if replaced {
                    return Err(UploadError::Transient {
                        problem: Problem::Unavailable(http_status(404, "")),
                        retry_after: None,
                    });
                }
                replaced = true;
            }
        }
    }
}

/// The requests of one upload, and its access.
struct Sender<'a> {
    http: &'a Http,
    access: &'a dyn Access,
    token: String,
    renewed: bool,
}

impl Sender<'_> {
    fn headers(&self, more: &[(&str, String)]) -> Vec<(String, String)> {
        let mut headers = vec![("authorization".to_owned(), format!("Bearer {}", self.token))];
        headers.extend(
            more.iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone())),
        );
        headers
    }

    /// Another access, once.
    fn renew(&mut self) -> Result<(), UploadError> {
        if self.renewed {
            return Err(UploadError::Permanent(Problem::SignInAgain));
        }
        self.renewed = true;
        self.token = self.access.renew()?;
        Ok(())
    }

    /// Opens a session for the file and gives its address.
    fn open(
        &mut self,
        endpoints: &Endpoints,
        file: &Path,
        total: u64,
        meta: &VideoMeta,
    ) -> Result<String, UploadError> {
        let query = form_encode(&[("uploadType", "resumable"), ("part", "snippet,status")]);
        let url = format!("{}?{query}", endpoints.upload);
        let body = json!({
            "snippet": {
                "title": meta.title.trim(),
                "description": meta.description,
                "categoryId": CATEGORY,
            },
            "status": {
                "privacyStatus": meta.visibility.as_str(),
                "selfDeclaredMadeForKids": meta.made_for_kids,
            },
        });
        loop {
            let headers = self.headers(&[
                ("x-upload-content-length", total.to_string()),
                ("x-upload-content-type", mime_for(file).to_owned()),
            ]);
            let response = self.http.json("POST", &url, &headers, &body)?;
            match sort(&response, "") {
                Sorted::Success => {
                    return response
                        .header("location")
                        .filter(|session| !session.is_empty())
                        .map(str::to_owned)
                        .ok_or_else(|| {
                            let status = http_status(response.status, "");
                            UploadError::Permanent(Problem::YouTube(YouTubeRefusal::Other(status)))
                        });
                }
                Sorted::Access => self.renew()?,
                Sorted::Failure(error) => return Err(error),
            }
        }
    }

    /// Asks what Google has of a session, sending nothing.
    fn ask(&mut self, session: &str, total: u64) -> Result<Has, UploadError> {
        loop {
            let headers = self.headers(&[("content-range", format!("bytes */{total}"))]);
            let response = self.http.empty("PUT", session, &headers)?;
            if let Some(has) = self.has(&response, session, total)? {
                return Ok(has);
            }
        }
    }

    /// Sends the file from the byte `from`; `None`: the access was renewed.
    fn put(
        &mut self,
        session: &str,
        file: &Path,
        from: u64,
        total: u64,
        ctl: &mut Control,
    ) -> Result<Option<Has>, UploadError> {
        let headers = self.headers(&[(
            "content-range",
            format!("bytes {from}-{}/{total}", total - 1),
        )]);
        let response = self.http.part("PUT", session, &headers, file, from, ctl)?;
        self.has(&response, session, total)
    }

    /// What an answer of a session says; `None`: the access was renewed.
    fn has(
        &mut self,
        response: &Response,
        session: &str,
        total: u64,
    ) -> Result<Option<Has>, UploadError> {
        match response.status {
            308 => {
                let kept = kept(response.header("range"));
                // More than the file: not the session of this file.
                return Ok(Some(if kept > total {
                    Has::Gone
                } else {
                    Has::Part(kept)
                }));
            }
            404 | 410 => return Ok(Some(Has::Gone)),
            _ => {}
        }
        match sort(response, session) {
            Sorted::Success => video(response).map(|video| Some(Has::Whole(video))),
            Sorted::Access => self.renew().map(|()| None),
            Sorted::Failure(error) => Err(error),
        }
    }
}

/// How many bytes a `Range: bytes=0-N` says are kept; without one, none.
fn kept(range: Option<&str>) -> u64 {
    range
        .and_then(|range| range.rsplit('-').next())
        .and_then(|last| last.trim().parse::<u64>().ok())
        .map_or(0, |last| last.saturating_add(1))
}

/// The video of a success.
fn video(response: &Response) -> Result<Video, UploadError> {
    let body: Value = serde_json::from_str(&response.body).unwrap_or_default();
    let text = |value: &Value| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
    };
    let id = text(&body["id"]).ok_or_else(|| {
        UploadError::Permanent(Problem::NoLink {
            uploader: "YouTube".into(),
            status: http_status(response.status, ""),
        })
    })?;
    Ok(Video {
        id,
        channel: text(&body["snippet"]["channelTitle"]),
        visibility: body["status"]["privacyStatus"]
            .as_str()
            .and_then(Visibility::parse),
    })
}

/// An answer of YouTube, sorted.
enum Sorted {
    Success,
    /// The access is refused: another one may do.
    Access,
    Failure(UploadError),
}

/// Sorts `response`; `session` (may be empty) is masked in what is told.
fn sort(response: &Response, session: &str) -> Sorted {
    let status = response.status;
    if (200..300).contains(&status) {
        return Sorted::Success;
    }
    let body: Value = serde_json::from_str(&response.body).unwrap_or_default();
    let error = &body["error"];
    let youtube = |refusal| Sorted::Failure(UploadError::Permanent(Problem::YouTube(refusal)));
    match error["errors"][0]["reason"].as_str().unwrap_or_default() {
        "youtubeSignupRequired" => return youtube(YouTubeRefusal::NoChannel),
        "quotaExceeded" | "dailyLimitExceeded" => return youtube(YouTubeRefusal::AppQuota),
        "uploadLimitExceeded" => return youtube(YouTubeRefusal::ChannelLimit),
        "invalidTitle" | "invalidDescription" | "invalidVideoMetadata" => {
            return youtube(YouTubeRefusal::Text);
        }
        "insufficientPermissions" => {
            return Sorted::Failure(UploadError::Permanent(Problem::SignInAgain));
        }
        "rateLimitExceeded" | "userRateLimitExceeded" => {
            return Sorted::Failure(UploadError::Transient {
                problem: Problem::Unavailable(http_status(status, "")),
                retry_after: None,
            });
        }
        _ => {}
    }
    if status == 401 {
        return Sorted::Access;
    }
    let said = error["message"].as_str().unwrap_or(&response.body);
    let mut secrets = vec![(String::new(), session.to_owned())];
    if let Some((_, query)) = session.split_once('?') {
        secrets.extend(
            query_pairs(query)
                .into_iter()
                .filter(|(name, _)| name == "upload_id"),
        );
        secrets.push((String::new(), query.to_owned()));
    }
    let said = redact(said, &secrets);
    Sorted::Failure(
        match classify(status, response.header("retry-after"), &said) {
            Some(error) if error.is_transient() => error,
            _ => UploadError::Permanent(Problem::YouTube(YouTubeRefusal::Other(http_status(
                status, &said,
            )))),
        },
    )
}

// ---------------------------------------------------------------------------
// Encodings.

/// 32 random bytes of the system, as text: 43 characters.
fn random_token() -> Result<String, UploadError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| {
        tracing::error!("no random numbers: {e}");
        UploadError::Permanent(Problem::BadRequest)
    })?;
    Ok(base64url(&bytes))
}

/// The PKCE challenge (S256) of `verifier`.
pub fn challenge(verifier: &str) -> String {
    base64url(&Sha256::digest(verifier.as_bytes()))
}

/// Base64 for addresses, without padding (RFC 4648, section 5).
fn base64url(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().enumerate().fold(0u32, |bits, (i, &byte)| {
            bits | u32::from(byte) << (16 - 8 * i)
        });
        for i in 0..=chunk.len() {
            out.push(char::from(DIGITS[(bits >> (18 - 6 * i) & 63) as usize]));
        }
    }
    out
}

/// `fields` as a form or a query (`application/x-www-form-urlencoded`).
pub(crate) fn form_encode(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(name, value)| format!("{}={}", percent_encode(name), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `text` with everything but the unreserved characters as `%XX`.
pub(crate) fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The names and values of a form or of a query, decoded.
pub fn query_pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (percent_decode(name), percent_decode(value))
        })
        .collect()
}

/// `text` with its `%XX` and `+` decoded; what is not one is left as it is.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let hex = |at: usize| {
        bytes
            .get(at)
            .and_then(|&digit| char::from(digit).to_digit(16))
    };
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match (bytes[at], hex(at + 1), hex(at + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                at += 3;
                continue;
            }
            (b'+', ..) => out.push(b' '),
            (byte, ..) => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
