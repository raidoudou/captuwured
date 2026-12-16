//! Captuwured uploads: everything the sharing of a clip needs that does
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
    Control, Http, IDLE_TIMEOUT, Part, PartValue, Response, classify, io_reason, mime_for, redact,
};
pub use throttle::Throttle;

/// Why an upload did not go through. The texts never hold a secret: the
/// transport masks the values of the request headers in everything it reports.
#[derive(Debug, thiserror::Error)]
pub enum UploadError {
    /// Worth trying again later: server unreachable or overloaded, timeout.
    #[error("{message}")]
    Transient {
        /// For the user, in French (the words of the server may follow).
        message: String,
        /// How long the server asked to wait (`Retry-After`), when it did.
        retry_after: Option<Duration>,
    },
    /// Trying again would fail the same way.
    #[error("{}", with_detail(title, detail))]
    Permanent {
        /// For the user, in French.
        title: String,
        /// For the user too, in French, shown as a detail: the HTTP status
        /// and the words of the server, or a reason. May be empty. The
        /// technical text (English) goes to the log, never here.
        detail: String,
    },
    /// The cancel flag of the [`Control`] was set.
    #[error("envoi annulé")]
    Cancelled,
}

/// `title (detail)`, or `title` alone when there is no detail.
fn with_detail(title: &str, detail: &str) -> String {
    if detail.is_empty() {
        title.to_owned()
    } else {
        format!("{title} ({detail})")
    }
}

impl UploadError {
    /// Whether trying again later may succeed.
    pub fn is_transient(&self) -> bool {
        matches!(self, UploadError::Transient { .. })
    }
}
