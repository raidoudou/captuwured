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
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::UploadError;
use crate::throttle::{BLOCK, Pacer, Throttle};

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
        self.stream(method, url, headers, &content_type, segments, ctl)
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
        self.stream(method, url, headers, content_type, segments, ctl)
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

    /// Sends a streamed body under the control of `ctl`.
    fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        content_type: &str,
        segments: VecDeque<Segment>,
        ctl: &mut Control,
    ) -> Result<Response, UploadError> {
        let total = segments.iter().map(Segment::left).sum();
        let mut body = StreamBody {
            segments,
            total,
            sent: 0,
            pacer: Pacer::new(),
            ctl,
            stop: None,
        };
        // An explicit Content-Length: ureq then sends the reader as is,
        // without chunked encoding.
        let own = [
            ("content-type", content_type.to_owned()),
            ("content-length", total.to_string()),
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
        // The query may carry a key of the uploader: it stays out of the log.
        let logged = url.split(['?', '#']).next().unwrap_or_default();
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
            UploadError::Permanent {
                title: "Adresse ou en-tête de la demande invalide".to_owned(),
                detail: String::new(),
            }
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
                    message: format!(
                        "La réponse du serveur a été interrompue ({})",
                        io_reason(e.kind())
                    ),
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
    let body = body.trim();
    let detail = if body.is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status} : {}", truncate(body, MAX_ERROR_BODY))
    };
    let title = match status {
        408 | 425 | 429 | 500..=599 => {
            return Some(UploadError::Transient {
                message: format!("Le serveur est indisponible pour le moment ({detail})"),
                retry_after: retry_after
                    .and_then(|value| value.trim().parse().ok())
                    .map(Duration::from_secs),
            });
        }
        300..=399 => {
            "Le serveur redirige vers une autre adresse (vérifier l'adresse, http ou https)"
        }
        401 | 403 => "Le serveur a refusé l'accès (jeton ou identifiants)",
        404 => "Adresse introuvable sur le serveur",
        413 => "Fichier trop volumineux pour le serveur",
        _ => "Le serveur a refusé la demande",
    };
    Some(UploadError::Permanent {
        title: title.to_owned(),
        detail,
    })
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

/// The error of a request that got no response, said in French from its
/// kind: the text of `ureq` (English, and it may echo the address) is
/// never shown. Only its kind is logged ([`error_kind`]).
fn transport_error(error: &ureq::Error) -> UploadError {
    use ureq::Error as E;
    let permanent = |title: &str, detail: &str| UploadError::Permanent {
        title: title.to_owned(),
        detail: detail.to_owned(),
    };
    let transient = |message: String| UploadError::Transient {
        message,
        retry_after: None,
    };
    match error {
        E::RequireHttpsOnly(_) => permanent("Adresse du serveur invalide", "https:// attendu"),
        E::Http(_) | E::BadUri(_) | E::InvalidProxyUrl => {
            permanent("Adresse du serveur invalide", "")
        }
        E::Tls(_) | E::NativeTls(_) | E::Pem(_) | E::Der(_) | E::TlsRequired => {
            permanent("Connexion sécurisée refusée (certificat du serveur)", "")
        }
        E::Timeout(_) => transient("Le serveur ne répond pas (délai dépassé)".to_owned()),
        E::HostNotFound => {
            transient("Serveur introuvable (nom inconnu ou pas de réseau)".to_owned())
        }
        E::ConnectionFailed => transient("Serveur injoignable (connexion refusée)".to_owned()),
        E::Io(e) => transient(format!("Serveur injoignable ({})", io_reason(e.kind()))),
        _ => transient("Serveur injoignable (erreur de connexion)".to_owned()),
    }
}

/// What went wrong with a file or a connection, in French, from the kind
/// of its I/O error (shown to the user; the English text goes to the log).
pub fn io_reason(kind: io::ErrorKind) -> &'static str {
    use io::ErrorKind as K;
    match kind {
        K::NotFound => "fichier introuvable",
        K::PermissionDenied => "accès refusé",
        K::ConnectionRefused => "connexion refusée",
        K::ConnectionReset => "connexion coupée par le serveur",
        K::ConnectionAborted => "connexion interrompue",
        K::NotConnected | K::NetworkDown | K::NetworkUnreachable | K::HostUnreachable => {
            "pas de réseau"
        }
        K::AddrInUse | K::AddrNotAvailable => "adresse réseau indisponible",
        K::BrokenPipe => "connexion coupée",
        K::AlreadyExists => "le fichier existe déjà",
        K::WouldBlock | K::ResourceBusy => "ressource occupée",
        K::InvalidInput | K::InvalidData => "données invalides",
        K::TimedOut => "délai dépassé",
        K::WriteZero | K::StorageFull | K::QuotaExceeded => "disque plein",
        K::UnexpectedEof => "fin de fichier inattendue",
        K::OutOfMemory => "mémoire insuffisante",
        K::Interrupted => "opération interrompue",
        K::ReadOnlyFilesystem => "disque en lecture seule",
        K::IsADirectory | K::NotADirectory => "chemin invalide",
        K::FileTooLarge => "fichier trop gros",
        K::Unsupported => "opération non prise en charge",
        _ => "erreur d'entrée-sortie",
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

/// The error of a file that cannot be read (any more): its reason in
/// French, the English text in the log.
pub(crate) fn unreadable(error: &io::Error) -> UploadError {
    tracing::warn!("file to upload unreadable: {error}");
    UploadError::Permanent {
        title: "Fichier à envoyer illisible".to_owned(),
        detail: io_reason(error.kind()).to_owned(),
    }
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
        let open = || -> io::Result<Segment> {
            let file = File::open(path)?;
            let left = file.metadata()?.len();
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
                Ok(n)
            }
            Err(error) => {
                self.stop = Some(Stop::File(io::Error::new(error.kind(), error.to_string())));
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words an English error text would bring.
    fn english(text: &str) -> bool {
        [
            "error",
            "failed",
            "refused",
            "connection",
            "os error",
            "timed out",
        ]
        .iter()
        .any(|word| text.to_lowercase().contains(word))
    }

    #[test]
    fn a_request_without_response_is_said_in_french() {
        let cases = [
            (
                ureq::Error::ConnectionFailed,
                "Serveur injoignable (connexion refusée)",
            ),
            (
                ureq::Error::Io(io::Error::new(
                    io::ErrorKind::ConnectionReset,
                    "reset by peer",
                )),
                "Serveur injoignable (connexion coupée par le serveur)",
            ),
            (
                ureq::Error::Timeout(ureq::Timeout::Global),
                "Le serveur ne répond pas (délai dépassé)",
            ),
            (
                ureq::Error::HostNotFound,
                "Serveur introuvable (nom inconnu ou pas de réseau)",
            ),
        ];
        for (error, shown) in cases {
            let error = transport_error(&error);
            assert!(error.is_transient(), "{error:?}");
            assert_eq!(error.to_string(), shown);
            assert!(!english(&error.to_string()), "{error}");
        }
    }

    #[test]
    fn a_refused_address_or_certificate_has_no_english_detail() {
        for error in [ureq::Error::TlsRequired, ureq::Error::InvalidProxyUrl] {
            let UploadError::Permanent { title, detail } = transport_error(&error) else {
                panic!("permanent");
            };
            assert!(!english(&title) && !english(&detail), "{title} ({detail})");
        }
    }

    #[test]
    fn an_unreadable_file_gives_its_reason_in_french() {
        let error = io::Error::new(
            io::ErrorKind::PermissionDenied,
            "C:\\a.mp4: Access is denied",
        );
        let UploadError::Permanent { title, detail } = unreadable(&error) else {
            panic!("permanent");
        };
        assert_eq!(title, "Fichier à envoyer illisible");
        assert_eq!(detail, "accès refusé");
    }

    #[test]
    fn every_io_kind_has_a_french_reason() {
        use io::ErrorKind as K;
        assert_eq!(io_reason(K::NotFound), "fichier introuvable");
        assert_eq!(io_reason(K::StorageFull), "disque plein");
        assert_eq!(io_reason(K::OutOfMemory), "mémoire insuffisante");
        assert_eq!(io_reason(K::Other), "erreur d'entrée-sortie");
    }

    #[test]
    fn a_permanent_error_without_detail_shows_its_title_alone() {
        let error = UploadError::Permanent {
            title: "Adresse du serveur invalide".into(),
            detail: String::new(),
        };
        assert_eq!(error.to_string(), "Adresse du serveur invalide");
    }
}
