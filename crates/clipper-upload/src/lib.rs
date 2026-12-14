//! Raidtech Clipper uploads: everything the sharing of a clip needs that does
//! not depend on Tauri: the HTTP transport ([`Http`]: streamed multipart and
//! binary bodies, [`classify`]), the rate limit ([`Throttle`]) and the
//! destinations built on them ([`fireshare`], ShareX uploaders in [`sxcu`]),
//! plus where their secrets are kept ([`secrets`]: the Windows Credential
//! Manager).

pub mod fireshare;
mod http;
pub mod secrets;
pub mod sxcu;
mod throttle;

use std::time::Duration;

pub use http::{
    Control, Http, IDLE_TIMEOUT, Part, PartValue, Response, classify, mime_for, redact,
};
pub use throttle::Throttle;

/// Why an upload did not go through. The texts never hold a secret: the
/// transport masks the values of the request headers in everything it reports.
#[derive(Debug, thiserror::Error)]
pub enum UploadError {
    /// Worth trying again later: server unreachable or overloaded, timeout.
    #[error("{message}")]
    Transient {
        /// For the user, in French; a technical tail in English may follow.
        message: String,
        /// How long the server asked to wait (`Retry-After`), when it did.
        retry_after: Option<Duration>,
    },
    /// Trying again would fail the same way.
    #[error("{title} ({detail})")]
    Permanent {
        /// For the user, in French.
        title: String,
        /// Technical, in English: shown as a detail.
        detail: String,
    },
    /// The cancel flag of the [`Control`] was set.
    #[error("envoi annulé")]
    Cancelled,
}

impl UploadError {
    /// Whether trying again later may succeed.
    pub fn is_transient(&self) -> bool {
        matches!(self, UploadError::Transient { .. })
    }
}
