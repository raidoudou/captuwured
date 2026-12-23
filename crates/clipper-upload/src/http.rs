//! Blocking HTTP transport of the uploads, over `ureq` and the Windows TLS
//! stack: multipart and binary bodies streamed from disk with a known length,
//! through the [`Throttle`], and the sorting of failures into "try again" and
//! "give up".
//!
//! Secrets travel in request headers. No header value is ever logged, and
//! every text that comes back from a failure is passed through [`redact`]
//! before it can reach an error.

use std::collections::VecDeque;
use std::collections::hash_map::RandomState;
use std::fs::File;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::throttle::{BLOCK, Pacer, Throttle};
use crate::youtube::{form_encode, percent_encode};
use crate::{HttpStatus, Problem, UploadError};

/// Longest a connection may stay silent (no byte read, none written) before
/// the request fails as a timeout.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// How much of a response body is kept.
const MAX_BODY: u64 = 1024 * 1024;

/// How much of a response body an error shows, in characters.
const MAX_ERROR_BODY: usize = 300;

/// What replaces a secret in a text.
const MASK: &str = "***";

/// Shortest value [`redact`] masks, in bytes.
const MIN_SECRET: usize = 4;

const USER_AGENT: &str = concat!("Captuwured/", env!("CARGO_PKG_VERSION"));

/// What steers a body while it is sent.
pub struct Control<'a> {
    /// Set to abandon the request: it ends in [`UploadError::Cancelled`]
    /// within 100 ms while the body is going out. Once the body is sent, the
    /// wait for the response is not interrupted.
    pub cancel: &'a AtomicBool,
    /// Rate cap and pause, followed while the body is going out.
    pub throttle: &'a Throttle,
    /// Called after every block with the bytes of the body sent so far and
    /// its total length (the whole body, multipart framing included).
    pub progress: &'a mut dyn FnMut(u64, u64),
}

/// One field of a multipart form.
#[derive(Debug, Clone)]
pub struct Part {
    pub name: String,
    pub value: PartValue,
}

/// The content of a [`Part`].
#[derive(Debug, Clone)]
pub enum PartValue {
    /// A plain form field.
    Text(String),
    /// A file read from disk while the body is sent, never loaded whole.
    File {
        path: PathBuf,
        file_name: String,
        mime: &'static str,
    },
    /// A file whose content is already in memory.
    Bytes {
        data: Vec<u8>,
        file_name: String,
        mime: &'static str,
    },
}

/// A response, whatever its status: see [`classify`].
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    /// Names in lower case.
    pub headers: Vec<(String, String)>,
    /// At most 1 MiB, invalid UTF-8 replaced. Outside 2xx, the values of the
    /// request headers are masked in it ([`redact`]): it is safe in an error.
    pub body: String,
}

impl Response {
    /// First value of a header, name compared without case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// HTTP client of the uploads. Redirects are not followed: a 3xx comes back
/// as the response (an upload sent to the wrong scheme or host must not be
/// replayed elsewhere as a GET).
pub struct Http {
    agent: ureq::Agent,
}

impl Http {
    /// A client that gives up connecting after `timeout_connect` and drops a
    /// connection silent for [`IDLE_TIMEOUT`].
    pub fn new(timeout_connect: Duration) -> Http {
        Http::with_timeouts(timeout_connect, IDLE_TIMEOUT)
    }

    /// Same as [`Http::new`] with the idle timeout chosen.
    pub fn with_timeouts(timeout_connect: Duration, timeout_idle: Duration) -> Http {
        let tls = TlsConfig::builder()
            // SChannel, with the roots of the Windows certificate store.
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .tls_config(tls)
            .user_agent(USER_AGENT)
            .timeout_resolve(Some(timeout_connect))
            .timeout_connect(Some(timeout_connect))
            .timeout_per_read(Some(timeout_idle))
            .timeout_per_write(Some(timeout_idle))
            .build();
        Http {
            agent: config.new_agent(),
        }
    }

    /// Sends `parts` as `multipart/form-data`. The body is streamed, its
    /// length announced in `Content-Length`.
    pub fn multipart(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        parts: &[Part],
        ctl: &mut Control,
    ) -> Result<Response, UploadError> {
        let boundary = boundary();
        let mut segments = VecDeque::new();
        let mut text = Vec::new();
        for part in parts {
            text.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
            let name = escape(&part.name);
            match &part.value {
                PartValue::Text(value) => {
                    text.extend_from_slice(
                        format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n")
                            .as_bytes(),
                    );
                    text.extend_from_slice(value.as_bytes());
                }
                PartValue::Bytes {
                    data,
                    file_name,
                    mime,
                } => {
                    text.extend_from_slice(file_head(&name, file_name, mime).as_bytes());
                    text.extend_from_slice(data);
                }
                PartValue::File {
                    path,
                    file_name,
                    mime,
                } => {
                    text.extend_from_slice(file_head(&name, file_name, mime).as_bytes());
                    segments.push_back(Segment::bytes(std::mem::take(&mut text)));
                    segments.push_back(Segment::file(path)?);
                }
            }
            text.extend_from_slice(b"\r\n");
        }
        text.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        segments.push_back(Segment::bytes(text));

        let content_type = format!("multipart/form-data; boundary={boundary}");
        self.stream(method, url, headers, &content_type, 0, segments, ctl)
    }

    /// Sends the file at `path` as the body. `Content-Type` is the one in
    /// `headers`, else the one of the extension ([`mime_for`]).
    pub fn binary(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        path: &Path,
        ctl: &mut Control,
    ) -> Result<Response, UploadError> {
        let content_type = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map_or(mime_for(path), |(_, value)| value.as_str());
        let segments = VecDeque::from([Segment::file(path)?]);
        self.stream(method, url, headers, content_type, 0, segments, ctl)
    }

    /// Sends the file at `path` from its byte `from` to its end as the body.
    /// `ctl.progress` counts the bytes before `from` as sent.
    pub fn part(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        path: &Path,
        from: u64,
        ctl: &mut Control,
    ) -> Result<Response, UploadError> {
        let segments = VecDeque::from([Segment::file_from(path, from)?]);
        self.stream(method, url, headers, mime_for(path), from, segments, ctl)
    }

    /// A request whose body is announced, and empty.
    pub fn empty(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
    ) -> Result<Response, UploadError> {
        let own = [("content-length", "0".to_owned())];
        self.run(method, url, headers, &own, Vec::<u8>::new())
    }

    /// Posts `fields` as a form. Outside 2xx, their values are masked in the
    /// body of the response, as they are and as they were sent.
    pub fn form(&self, url: &str, fields: &[(&str, &str)]) -> Result<Response, UploadError> {
        let own = [(
            "content-type",
            "application/x-www-form-urlencoded".to_owned(),
        )];
        let mut response = self.run("POST", url, &[], &own, form_encode(fields).into_bytes())?;
        if !(200..300).contains(&response.status) {
            let secrets: Vec<(String, String)> = fields
                .iter()
                .flat_map(|(name, value)| {
                    [(*value).to_owned(), percent_encode(value)]
                        .map(|value| ((*name).to_owned(), value))
                })
                .collect();
            response.body = redact(&response.body, &secrets);
        }
        Ok(response)
    }

    /// A request without a body.
    pub fn get(&self, url: &str, headers: &[(String, String)]) -> Result<Response, UploadError> {
        self.run("GET", url, headers, &[], ())
    }

    /// Sends `body` as JSON.
    pub fn json(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        body: &serde_json::Value,
    ) -> Result<Response, UploadError> {
        let own = [("content-type", "application/json".to_owned())];
        self.run(method, url, headers, &own, body.to_string().into_bytes())
    }

    /// Sends a streamed body under the control of `ctl`; `before`: the bytes
    /// already sent by another request, for the progress.
    #[allow(clippy::too_many_arguments)]
    fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        content_type: &str,
        before: u64,
        segments: VecDeque<Segment>,
        ctl: &mut Control,
    ) -> Result<Response, UploadError> {
        let length: u64 = segments.iter().map(Segment::left).sum();
        let mut body = StreamBody {
            segments,
            total: before + length,
            sent: before,
            pacer: Pacer::new(),
            ctl,
            stop: None,
        };
        // An explicit Content-Length: ureq then sends the reader as is,
        // without chunked encoding.
        let own = [
            ("content-type", content_type.to_owned()),
            ("content-length", length.to_string()),
        ];
        let result = self.run(
            method,
            url,
            headers,
            &own,
            ureq::SendBody::from_reader(&mut body),
        );
        // What stopped the body explains the failure better than the
        // transport error it caused.
        match body.stop {
            Some(Stop::Cancelled) => Err(UploadError::Cancelled),
            Some(Stop::File(error)) => Err(unreadable(&error)),
            None => result,
        }
    }

    /// Runs one request. `own` are the headers the transport sets itself:
    /// they replace the caller's of the same name.
    fn run(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        own: &[(&str, String)],
        body: impl ureq::AsSendBody,
    ) -> Result<Response, UploadError> {
        let logged = logged_url(url);
        let mut request = ureq::http::Request::builder().method(method).uri(url);
        for (name, value) in headers {
            if !own.iter().any(|(mine, _)| name.eq_ignore_ascii_case(mine)) {
                request = request.header(name.as_str(), value.as_str());
            }
        }
        for (name, value) in own {
            request = request.header(*name, value.as_str());
        }
        let request = request.body(body).map_err(|e| {
            // Redacted of the headers; the address stays out (its query may
            // hold a key).
            tracing::warn!(
                method,
                "request not built: {}",
                redact(&e.to_string(), headers)
            );
            UploadError::Permanent(Problem::BadRequest)
        })?;

        let mut response = self.agent.run(request).map_err(|e| {
            // Its kind only: neither the address nor the text of the error,
            // which may echo a key of the query.
            tracing::debug!(method, kind = error_kind(&e), "request failed");
            transport_error(&e)
        })?;

        let status = response.status().as_u16();
        let response_headers = response
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect();
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(MAX_BODY)
            .read_to_end(&mut bytes)
            .map_err(|e| {
                tracing::debug!(method, kind = ?e.kind(), "response cut");
                UploadError::Transient {
                    problem: Problem::ResponseCut(e.kind()),
                    retry_after: None,
                }
            })?;
        tracing::debug!(method, url = logged, status, "request done");

        let mut body = String::from_utf8_lossy(&bytes).into_owned();
        if !(200..300).contains(&status) {
            body = redact(&body, headers);
        }
        Ok(Response {
            status,
            headers: response_headers,
            body,
        })
    }
}

/// Why [`download`] failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    /// No answer, or a status other than 2xx (`404`: not published).
    Unreachable(String),
    /// More than the bytes allowed.
    TooLarge,
}

/// The body of `GET url` (https only, redirects followed: a GitHub release
/// sends its files elsewhere), at most `max` bytes. For the store of
/// add-ons: nothing secret is sent.
pub fn download(url: &str, max: u64) -> Result<Vec<u8>, DownloadError> {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(5)
        .tls_config(tls)
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(IDLE_TIMEOUT))
        .build()
        .new_agent();
    let mut response = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(code) => DownloadError::Unreachable(format!("HTTP {code}")),
        other => DownloadError::Unreachable(error_kind(&other).to_owned()),
    })?;
    response
        .body_mut()
        .with_config()
        .limit(max)
        .read_to_vec()
        .map_err(|e| match e {
            ureq::Error::BodyExceedsLimit(_) => DownloadError::TooLarge,
            other => DownloadError::Unreachable(error_kind(&other).to_owned()),
        })
}

/// Sorts a response by its status: `None` for a success (2xx), else the error
/// it stands for.
///
/// - Transient: 408, 425, 429 and every 5xx. `retry_after` is the
///   `Retry-After` header when it counts seconds.
/// - Permanent: everything else, redirects included (they are not followed).
///
/// `body` goes into the error, cut to 300 characters: pass the body of a
/// [`Response`] (already redacted), or redact it first.
pub fn classify(status: u16, retry_after: Option<&str>, body: &str) -> Option<UploadError> {
    if (200..300).contains(&status) {
        return None;
    }
    let shown = http_status(status, body);
    let problem = match status {
        408 | 425 | 429 | 500..=599 => {
            return Some(UploadError::Transient {
                problem: Problem::Unavailable(shown),
                retry_after: retry_after
                    .and_then(|value| value.trim().parse().ok())
                    .map(Duration::from_secs),
            });
        }
        300..=399 => Problem::Redirected(shown),
        401 | 403 => Problem::AccessDenied(shown),
        404 => Problem::AddressNotFound(shown),
        413 => Problem::TooLargeForServer(shown),
        _ => Problem::Refused(shown),
    };
    Some(UploadError::Permanent(problem))
}

/// `status` and `body`, trimmed and cut to 300 characters.
pub(crate) fn http_status(status: u16, body: &str) -> HttpStatus {
    HttpStatus {
        code: status,
        body: truncate(body.trim(), MAX_ERROR_BODY),
    }
}

/// `text` with every secret of `pairs` replaced by `***`.
///
/// `pairs` are named secrets, typically the request headers: each value is
/// masked whole, and so is each word after its first one (the credentials of
/// `Bearer <token>`, echoed alone by some servers). Values shorter than 4
/// bytes are left alone: no secret is that short, and masking `1` or `on`
/// would shred the text.
pub fn redact(text: &str, pairs: &[(String, String)]) -> String {
    let mut secrets: Vec<&str> = Vec::new();
    for (_, value) in pairs {
        let value = value.trim();
        secrets.push(value);
        secrets.extend(value.split_whitespace().skip(1));
    }
    secrets.retain(|secret| secret.len() >= MIN_SECRET);
    // Longest first: a value goes before the words it is made of.
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
    secrets.dedup();
    secrets
        .iter()
        .fold(text.to_owned(), |text, secret| text.replace(secret, MASK))
}

/// MIME type of a media file, from its extension.
pub fn mime_for(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "mp4" => "video/mp4",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
}

/// The error of a request that got no response, from its kind: the text of
/// `ureq` (it may echo the address) is never kept. Only its kind is logged
/// ([`error_kind`]).
fn transport_error(error: &ureq::Error) -> UploadError {
    use ureq::Error as E;
    let transient = |problem| UploadError::Transient {
        problem,
        retry_after: None,
    };
    match error {
        E::RequireHttpsOnly(_) => UploadError::Permanent(Problem::BadAddress { https: true }),
        E::Http(_) | E::BadUri(_) | E::InvalidProxyUrl => {
            UploadError::Permanent(Problem::BadAddress { https: false })
        }
        E::Tls(_) | E::NativeTls(_) | E::Pem(_) | E::Der(_) | E::TlsRequired => {
            UploadError::Permanent(Problem::Tls)
        }
        E::Timeout(_) => transient(Problem::Timeout),
        E::HostNotFound => transient(Problem::HostNotFound),
        E::ConnectionFailed => transient(Problem::ConnectionRefused),
        E::Io(e) => transient(Problem::Unreachable(e.kind())),
        _ => transient(Problem::ConnectionFailed),
    }
}

/// What kind of transport error `error` is, for the log: a fixed name,
/// never its text (which may hold the address of the request).
fn error_kind(error: &ureq::Error) -> &'static str {
    use ureq::Error as E;
    match error {
        E::Http(_) | E::BadUri(_) | E::RequireHttpsOnly(_) | E::InvalidProxyUrl => "address",
        E::Tls(_) | E::NativeTls(_) | E::Pem(_) | E::Der(_) | E::TlsRequired => "tls",
        E::Timeout(_) => "timeout",
        E::HostNotFound => "host not found",
        E::ConnectionFailed => "connection failed",
        E::Io(_) => "io",
        _ => "other",
    }
}

/// The error of a file that cannot be read (any more): the kind of its
/// error, its text in the log.
pub(crate) fn unreadable(error: &io::Error) -> UploadError {
    tracing::warn!("file to upload unreadable: {error}");
    UploadError::Permanent(Problem::FileUnreadable(error.kind()))
}

/// First `max` characters of `text`, the last one an ellipsis when cut.
fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(max - 1).collect();
    cut.push('…');
    cut
}

/// A multipart boundary no content can hold by chance: 128 random bits.
fn boundary() -> String {
    // The keys of a `RandomState` are the randomness std offers.
    let random = || RandomState::new().build_hasher().finish();
    format!("----Captuwured{:016x}{:016x}", random(), random())
}

/// The head of a file part, down to the blank line.
fn file_head(name: &str, file_name: &str, mime: &str) -> String {
    format!(
        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{}\"\r\n\
         Content-Type: {mime}\r\n\r\n",
        escape(file_name)
    )
}

/// A field or file name as browsers write it in `Content-Disposition`.
fn escape(name: &str) -> String {
    name.replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// One run of bytes of a streamed body.
enum Segment {
    Bytes(Cursor<Vec<u8>>),
    /// A file and how many of its bytes were announced and are still to send.
    File {
        file: File,
        left: u64,
    },
}

impl Segment {
    fn bytes(data: Vec<u8>) -> Segment {
        Segment::Bytes(Cursor::new(data))
    }

    /// Opens `path`; its length now is the one announced to the server.
    fn file(path: &Path) -> Result<Segment, UploadError> {
        Segment::file_from(path, 0)
    }

    /// The same, from the byte `from` of the file.
    fn file_from(path: &Path, from: u64) -> Result<Segment, UploadError> {
        let open = || -> io::Result<Segment> {
            let mut file = File::open(path)?;
            let left = file.metadata()?.len().saturating_sub(from);
            file.seek(SeekFrom::Start(from))?;
            Ok(Segment::File { file, left })
        };
        open().map_err(|e| unreadable(&with_path(e, path)))
    }

    fn left(&self) -> u64 {
        match self {
            Segment::Bytes(cursor) => cursor.get_ref().len() as u64 - cursor.position(),
            Segment::File { left, .. } => *left,
        }
    }

    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Segment::Bytes(cursor) => cursor.read(buf),
            Segment::File { file, left } => {
                let max = buf.len().min(usize::try_from(*left).unwrap_or(usize::MAX));
                let n = file.read(&mut buf[..max])?;
                if n == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "the file shrank while it was sent",
                    ));
                }
                *left -= n as u64;
                Ok(n)
            }
        }
    }
}

fn with_path(error: io::Error, path: &Path) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// Why a streamed body ended before its last byte.
enum Stop {
    Cancelled,
    File(io::Error),
}

/// A request body read by `ureq`: the segments one after the other, in blocks
/// of at most 64 KiB, each one let through by the throttle.
struct StreamBody<'c, 'a> {
    segments: VecDeque<Segment>,
    total: u64,
    sent: u64,
    pacer: Pacer,
    ctl: &'c mut Control<'a>,
    stop: Option<Stop>,
}

impl Read for StreamBody<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.stop.is_some() {
            return Err(io::Error::other("the body was stopped"));
        }
        while self.segments.front().is_some_and(|s| s.left() == 0) {
            self.segments.pop_front();
        }
        if buf.is_empty() || self.segments.is_empty() {
            return Ok(0);
        }
        if !self.pacer.wait(self.ctl.cancel, self.ctl.throttle) {
            self.stop = Some(Stop::Cancelled);
            return Err(io::Error::other("cancelled"));
        }
        let max = buf.len().min(BLOCK);
        let segment = self.segments.front_mut().expect("checked above");
        match segment.read(&mut buf[..max]) {
            Ok(n) => {
                self.pacer.sent(n);
                self.sent += n as u64;
                (self.ctl.progress)(self.sent, self.total);
                // Cancelled by what it was just told: these bytes, maybe
                // the last ones, have not left yet.
                if self.ctl.cancel.load(std::sync::atomic::Ordering::SeqCst) {
                    self.stop = Some(Stop::Cancelled);
                    return Err(io::Error::other("cancelled"));
                }
                Ok(n)
            }
            Err(error) => {
                self.stop = Some(Stop::File(io::Error::new(error.kind(), error.to_string())));
                Err(error)
            }
        }
    }
}

/// What of `url` may be logged: its scheme and host. The path may carry a
/// secret (the token of a Discord webhook), the query a key.
fn logged_url(url: &str) -> &str {
    let after_scheme = url.find("://").map_or(0, |i| i + 3);
    let end = url[after_scheme..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| after_scheme + i);
    &url[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_host_of_an_address_is_logged() {
        // A Discord webhook carries its token in the path.
        assert_eq!(
            logged_url("https://discord.com/api/webhooks/1/token?wait=true"),
            "https://discord.com"
        );
        assert_eq!(logged_url("http://host:8080#x"), "http://host:8080");
        assert_eq!(logged_url("no scheme/secret"), "no scheme");
    }

    #[test]
    fn a_request_without_response_says_its_kind() {
        let cases = [
            (ureq::Error::ConnectionFailed, Problem::ConnectionRefused),
            (
                ureq::Error::Io(io::Error::new(
                    io::ErrorKind::ConnectionReset,
                    "reset by peer",
                )),
                Problem::Unreachable(io::ErrorKind::ConnectionReset),
            ),
            (
                ureq::Error::Timeout(ureq::Timeout::Global),
                Problem::Timeout,
            ),
            (ureq::Error::HostNotFound, Problem::HostNotFound),
        ];
        for (error, problem) in cases {
            let error = transport_error(&error);
            assert!(error.is_transient(), "{error:?}");
            assert_eq!(error.problem(), Some(&problem));
        }
    }

    #[test]
    fn a_refused_address_or_certificate_is_permanent() {
        assert_eq!(
            transport_error(&ureq::Error::TlsRequired),
            UploadError::Permanent(Problem::Tls)
        );
        assert_eq!(
            transport_error(&ureq::Error::InvalidProxyUrl),
            UploadError::Permanent(Problem::BadAddress { https: false })
        );
    }

    #[test]
    fn an_unreadable_file_gives_the_kind_of_its_error() {
        let error = io::Error::new(
            io::ErrorKind::PermissionDenied,
            "C:\\a.mp4: Access is denied",
        );
        assert_eq!(
            unreadable(&error),
            UploadError::Permanent(Problem::FileUnreadable(io::ErrorKind::PermissionDenied))
        );
    }

    #[test]
    fn a_status_is_sorted_and_keeps_the_words_of_the_server() {
        let status = |code, body: &str| HttpStatus {
            code,
            body: body.into(),
        };
        assert_eq!(classify(204, None, "x"), None);
        assert_eq!(
            classify(503, Some(" 30 "), " busy "),
            Some(UploadError::Transient {
                problem: Problem::Unavailable(status(503, "busy")),
                retry_after: Some(Duration::from_secs(30)),
            })
        );
        for (code, problem) in [
            (301, Problem::Redirected(status(301, ""))),
            (403, Problem::AccessDenied(status(403, ""))),
            (404, Problem::AddressNotFound(status(404, ""))),
            (413, Problem::TooLargeForServer(status(413, ""))),
            (400, Problem::Refused(status(400, ""))),
        ] {
            assert_eq!(
                classify(code, None, "  "),
                Some(UploadError::Permanent(problem))
            );
        }
        // Cut to 300 characters.
        let long = "x".repeat(400);
        let Some(UploadError::Permanent(Problem::Refused(cut))) = classify(400, None, &long) else {
            panic!("refused");
        };
        assert_eq!(cut.body.chars().count(), 300);
        assert!(cut.body.ends_with('…'));
        assert_eq!(cut.to_string(), format!("HTTP 400: {}", cut.body));
    }

    #[test]
    fn the_secrets_are_masked_in_an_error() {
        let pairs = [("token".to_owned(), "hunter22".to_owned())];
        let error = UploadError::Permanent(Problem::NoLink {
            uploader: "x".into(),
            status: HttpStatus {
                code: 500,
                body: "bad token hunter22".into(),
            },
        });
        assert!(!error.redacted(&pairs).to_string().contains("hunter22"));
    }
}
