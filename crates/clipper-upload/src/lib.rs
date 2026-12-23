//! Captuwured uploads: everything the sharing of a clip needs that does
//! not depend on Tauri: the HTTP transport ([`Http`]: streamed multipart and
//! binary bodies, [`classify`]), the rate limit ([`Throttle`]) and the
//! destinations built on them ([`fireshare`], ShareX uploaders in [`sxcu`],
//! [`youtube`]),
//! plus where their secrets are kept ([`secrets`]: the Windows Credential
//! Manager).
//!
//! No text of this crate is meant for the user: a failure is a [`Problem`]
//! (with the values it needs), which the app puts into words. The `Display`
//! of the errors is English, for the log.

pub mod fireshare;
mod http;
pub mod secrets;
pub mod sxcu;
mod throttle;
pub mod youtube;

use std::io;
use std::time::Duration;

pub use http::{
    Control, DownloadError, Http, IDLE_TIMEOUT, Part, PartValue, Response, classify, download,
    mime_for, redact,
};
pub use throttle::Throttle;

/// Why an upload did not go through. Nothing in it holds a secret: the
/// transport masks the values of the request headers in everything it
/// reports.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UploadError {
    /// Worth trying again later: server unreachable or overloaded, timeout.
    #[error("{problem} (may be retried)")]
    Transient {
        problem: Problem,
        /// How long the server asked to wait (`Retry-After`), when it did.
        retry_after: Option<Duration>,
    },
    /// Trying again would fail the same way.
    #[error("{0}")]
    Permanent(Problem),
    /// The cancel flag of the [`Control`] was set.
    #[error("upload canceled")]
    Cancelled,
}

impl UploadError {
    /// Whether trying again later may succeed.
    pub fn is_transient(&self) -> bool {
        matches!(self, UploadError::Transient { .. })
    }

    /// What went wrong; `None` for a cancel.
    pub fn problem(&self) -> Option<&Problem> {
        match self {
            UploadError::Transient { problem, .. } | UploadError::Permanent(problem) => {
                Some(problem)
            }
            UploadError::Cancelled => None,
        }
    }

    /// The same error with every secret of `pairs` masked in the texts it
    /// carries ([`redact`]).
    pub fn redacted(self, pairs: &[(String, String)]) -> UploadError {
        match self {
            UploadError::Transient {
                problem,
                retry_after,
            } => UploadError::Transient {
                problem: problem.redacted(pairs),
                retry_after,
            },
            UploadError::Permanent(problem) => UploadError::Permanent(problem.redacted(pairs)),
            UploadError::Cancelled => UploadError::Cancelled,
        }
    }
}

/// An HTTP status and what the server said with it: its body (or the
/// message an uploader points at), masked of the secrets and cut to 300
/// characters; may be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpStatus {
    pub code: u16,
    pub body: String,
}

impl std::fmt::Display for HttpStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.body.is_empty() {
            write!(f, "HTTP {}", self.code)
        } else {
            write!(f, "HTTP {}: {}", self.code, self.body)
        }
    }
}

/// What went wrong with an upload, for the app to put into words. The
/// names, statuses and words of the server it carries are shown as they
/// are.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    // No response.
    /// The request could not be built (an address or a header the HTTP
    /// library refuses).
    #[error("invalid address or request header")]
    BadRequest,
    /// The address of the server is not one the transport can use;
    /// `https`: an `https://` address was required.
    #[error("invalid server address (https:// required: {https})")]
    BadAddress { https: bool },
    /// The secure connection was refused (the server's certificate).
    #[error("secure connection refused (server certificate)")]
    Tls,
    #[error("the server does not answer (timeout)")]
    Timeout,
    /// Unknown name, or no network.
    #[error("server not found")]
    HostNotFound,
    #[error("server unreachable (connection refused)")]
    ConnectionRefused,
    /// Unreachable: the kind of the I/O error of the connection.
    #[error("server unreachable ({0:?})")]
    Unreachable(io::ErrorKind),
    #[error("server unreachable (connection error)")]
    ConnectionFailed,
    /// The response was cut: the kind of the I/O error.
    #[error("the response was cut ({0:?})")]
    ResponseCut(io::ErrorKind),

    // A status.
    /// 408, 425, 429 or 5xx.
    #[error("the server is unavailable for now ({0})")]
    Unavailable(HttpStatus),
    /// 3xx: redirects are not followed.
    #[error("the server redirects to another address ({0})")]
    Redirected(HttpStatus),
    /// 401 or 403.
    #[error("access refused ({0})")]
    AccessDenied(HttpStatus),
    /// 404.
    #[error("address not found on the server ({0})")]
    AddressNotFound(HttpStatus),
    /// 413.
    #[error("file too large for the server ({0})")]
    TooLargeForServer(HttpStatus),
    /// Any other status.
    #[error("the server refused the request ({0})")]
    Refused(HttpStatus),

    // Files.
    /// The file to send cannot be read (any more): the kind of its I/O
    /// error.
    #[error("file to upload unreadable ({0:?})")]
    FileUnreadable(io::ErrorKind),

    // Fireshare.
    /// The address given for Fireshare is no `http(s)://` address.
    #[error("invalid Fireshare address (http:// or https:// expected)")]
    FireshareAddress,
    /// The server does not answer as Fireshare does (its status).
    #[error("this server does not answer as Fireshare (HTTP {0})")]
    NotFireshare(u16),
    /// More chunks than Fireshare takes for one file.
    #[error("file too large for Fireshare ({chunks} chunks, {max} at most)")]
    TooManyChunks { chunks: u64, max: u64 },
    /// The chunks did not join, twice.
    #[error("Fireshare could not reassemble the file")]
    NotReassembled,
    /// The server does not have the media yet; `image`: a screenshot.
    #[error("Fireshare has not published the media yet (image: {image})")]
    NotPublished { image: bool },
    /// The login answered no session cookie (its status).
    #[error("Fireshare opened no session (HTTP {0}: no session cookie)")]
    NoSession(u16),
    /// A Fireshare without the token routes (404); the body may be empty.
    #[error("Fireshare must be updated ({0})")]
    FireshareOutdated(HttpStatus),
    /// A Fireshare without an image folder (503 to an image); the body may
    /// be empty.
    #[error("this Fireshare does not take images ({0})")]
    ImagesRefused(HttpStatus),

    // ShareX uploaders.
    /// A `{secret:<field>}` of the uploader has no value.
    #[error("secret missing for the uploader {uploader}: {field}")]
    SecretMissing { uploader: String, field: String },
    /// Larger than the uploader takes, in bytes.
    #[error("file too large for {uploader} ({size} bytes, {max} at most)")]
    TooLargeFor {
        uploader: String,
        size: u64,
        max: u64,
    },
    /// A success without a link in it (the body may be empty).
    #[error("{uploader} returned no link ({status})")]
    NoLink {
        uploader: String,
        status: HttpStatus,
    },

    // YouTube.
    /// Google wants the user to sign in again.
    #[error("Google asks to sign in again")]
    SignInAgain,
    #[error("YouTube refused the video ({0})")]
    YouTube(youtube::YouTubeRefusal),
}

impl Problem {
    /// The same problem with every secret of `pairs` masked in its texts.
    fn redacted(self, pairs: &[(String, String)]) -> Problem {
        let status = |s: HttpStatus| HttpStatus {
            code: s.code,
            body: redact(&s.body, pairs),
        };
        match self {
            Problem::Unavailable(s) => Problem::Unavailable(status(s)),
            Problem::Redirected(s) => Problem::Redirected(status(s)),
            Problem::AccessDenied(s) => Problem::AccessDenied(status(s)),
            Problem::AddressNotFound(s) => Problem::AddressNotFound(status(s)),
            Problem::TooLargeForServer(s) => Problem::TooLargeForServer(status(s)),
            Problem::Refused(s) => Problem::Refused(status(s)),
            Problem::FireshareOutdated(s) => Problem::FireshareOutdated(status(s)),
            Problem::ImagesRefused(s) => Problem::ImagesRefused(status(s)),
            Problem::SecretMissing { uploader, field } => Problem::SecretMissing {
                uploader: redact(&uploader, pairs),
                field: redact(&field, pairs),
            },
            Problem::TooLargeFor {
                uploader,
                size,
                max,
            } => Problem::TooLargeFor {
                uploader: redact(&uploader, pairs),
                size,
                max,
            },
            Problem::NoLink {
                uploader,
                status: s,
            } => Problem::NoLink {
                uploader: redact(&uploader, pairs),
                status: status(s),
            },
            Problem::YouTube(youtube::YouTubeRefusal::Other(s)) => {
                Problem::YouTube(youtube::YouTubeRefusal::Other(status(s)))
            }
            // Listed one by one (no `_`): a new variant that carries text
            // must be added above, or it would skip the masking.
            p @ (Problem::BadRequest
            | Problem::BadAddress { .. }
            | Problem::Tls
            | Problem::Timeout
            | Problem::HostNotFound
            | Problem::ConnectionRefused
            | Problem::Unreachable(_)
            | Problem::ConnectionFailed
            | Problem::ResponseCut(_)
            | Problem::FileUnreadable(_)
            | Problem::FireshareAddress
            | Problem::NotFireshare(_)
            | Problem::TooManyChunks { .. }
            | Problem::NotReassembled
            | Problem::NotPublished { .. }
            | Problem::NoSession(_)
            | Problem::SignInAgain
            | Problem::YouTube(
                youtube::YouTubeRefusal::NoChannel
                | youtube::YouTubeRefusal::AppQuota
                | youtube::YouTubeRefusal::ChannelLimit
                | youtube::YouTubeRefusal::Text,
            )) => p,
        }
    }
}
