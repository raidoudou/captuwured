//! The words of what the crates report: their errors and warnings carry
//! a kind and its values, never a text for the user; they are put into
//! words here, in the language in use. The technical parts (an HTTP
//! status, the words of a server, a line and a column) stay as they are.

use std::io::ErrorKind;

use clipper_edit::{EditError, LookError, MIN_KEPT_MS, PlanWarning, PresetError, ShareRefusal};
use clipper_library::AssignKept;
use clipper_upload::fireshare::PublicError;
use clipper_upload::secrets::{SecretAction, SecretError};
use clipper_upload::sxcu::SxcuError;
use clipper_upload::youtube::{MetaError, YouTubeRefusal};
use clipper_upload::{HttpStatus, Problem, UploadError};

use crate::i18n::{tr, tr_count};

/// Why YouTube would refuse a title or a description.
pub(crate) fn video_text(error: MetaError) -> String {
    let key = match error {
        MetaError::TitleEmpty => "error.youtube.title_empty",
        MetaError::TitleTooLong => "error.youtube.title_too_long",
        MetaError::TitleSign => "error.youtube.title_sign",
        MetaError::DescriptionTooLong => "error.youtube.description_too_long",
        MetaError::DescriptionSign => "error.youtube.description_sign",
    };
    tr(key, &[])
}

/// What went wrong with a file or a connection, from the kind of its I/O
/// error.
pub(crate) fn io(kind: ErrorKind) -> String {
    use ErrorKind as K;
    let key = match kind {
        K::NotFound => "error.io.not_found",
        K::PermissionDenied => "error.io.permission_denied",
        K::ConnectionRefused => "error.io.connection_refused",
        K::ConnectionReset => "error.io.connection_reset",
        K::ConnectionAborted => "error.io.connection_aborted",
        K::NotConnected | K::NetworkDown | K::NetworkUnreachable | K::HostUnreachable => {
            "error.io.no_network"
        }
        K::AddrInUse | K::AddrNotAvailable => "error.io.address_unavailable",
        K::BrokenPipe => "error.io.broken_pipe",
        K::AlreadyExists => "error.io.already_exists",
        K::WouldBlock | K::ResourceBusy => "error.io.busy",
        K::InvalidInput | K::InvalidData => "error.io.invalid_data",
        K::TimedOut => "error.io.timed_out",
        K::WriteZero | K::StorageFull | K::QuotaExceeded => "error.io.disk_full",
        K::UnexpectedEof => "error.io.unexpected_eof",
        K::OutOfMemory => "error.io.out_of_memory",
        K::Interrupted => "error.io.interrupted",
        K::ReadOnlyFilesystem => "error.io.read_only",
        K::IsADirectory | K::NotADirectory => "error.io.invalid_path",
        K::FileTooLarge => "error.io.file_too_large",
        K::Unsupported => "error.io.unsupported",
        _ => "error.io.other",
    };
    tr(key, &[])
}

/// `HTTP <code>`, with the words of the server after it when it said some
/// (`fallback` when it did not, if any).
fn http(status: &HttpStatus, fallback: Option<String>) -> String {
    let body = Some(status.body.clone())
        .filter(|body| !body.is_empty())
        .or(fallback);
    match body {
        Some(body) => tr(
            "error.upload.http_body",
            &[("status", &status.code), ("body", &body)],
        ),
        None => tr("error.upload.http", &[("status", &status.code)]),
    }
}

/// What the user is told of `problem`: a title and, maybe, a detail.
pub(crate) fn problem(problem: &Problem) -> (String, Option<String>) {
    let unreachable = |reason: String| tr("error.upload.unreachable", &[("reason", &reason)]);
    let alone = |key: &str| (tr(key, &[]), None);
    let with_status = |key: &str, status: &HttpStatus| (tr(key, &[]), Some(http(status, None)));
    match problem {
        Problem::BadRequest => alone("error.upload.bad_request"),
        Problem::BadAddress { https } => (
            tr("error.upload.bad_address", &[]),
            https.then(|| tr("error.upload.https_expected", &[])),
        ),
        Problem::Tls => alone("error.upload.tls"),
        Problem::Timeout => alone("error.upload.timeout"),
        Problem::HostNotFound => alone("error.upload.host_not_found"),
        Problem::ConnectionRefused => (unreachable(io(ErrorKind::ConnectionRefused)), None),
        Problem::Unreachable(kind) => (unreachable(io(*kind)), None),
        Problem::ConnectionFailed => (unreachable(tr("error.upload.connection_error", &[])), None),
        Problem::ResponseCut(kind) => (
            tr("error.upload.response_cut", &[("reason", &io(*kind))]),
            None,
        ),
        Problem::Unavailable(status) => (
            tr(
                "error.upload.unavailable",
                &[("detail", &http(status, None))],
            ),
            None,
        ),
        Problem::Redirected(status) => with_status("error.upload.redirected", status),
        Problem::AccessDenied(status) => with_status("error.upload.access_denied", status),
        Problem::AddressNotFound(status) => with_status("error.upload.address_not_found", status),
        Problem::TooLargeForServer(status) => {
            with_status("error.upload.too_large_for_server", status)
        }
        Problem::Refused(status) => with_status("error.upload.refused", status),
        Problem::FileUnreadable(kind) => (tr("error.upload.file_unreadable", &[]), Some(io(*kind))),
        Problem::FireshareAddress => alone("error.upload.fireshare_address"),
        Problem::NotFireshare(status) => (
            tr("error.upload.not_fireshare", &[]),
            Some(tr(
                "error.upload.not_fireshare_detail",
                &[("status", status)],
            )),
        ),
        Problem::TooManyChunks { chunks, max } => (
            tr("error.upload.too_many_chunks", &[]),
            Some(tr(
                "error.upload.too_many_chunks_detail",
                &[("chunks", chunks), ("max", max)],
            )),
        ),
        Problem::NotReassembled => alone("error.upload.not_reassembled"),
        Problem::NotPublished { image: true } => alone("error.upload.not_published_image"),
        Problem::NotPublished { image: false } => alone("error.upload.not_published_video"),
        Problem::NoSession(status) => (
            tr("error.upload.no_session", &[]),
            Some(tr("error.upload.no_session_detail", &[("status", status)])),
        ),
        Problem::FireshareOutdated(status) => (
            tr("error.upload.fireshare_outdated", &[]),
            Some(http(
                status,
                Some(tr("error.upload.fireshare_outdated_why", &[])),
            )),
        ),
        Problem::ImagesRefused(status) => (
            tr("error.upload.images_refused", &[]),
            Some(http(
                status,
                Some(tr("error.upload.images_refused_why", &[])),
            )),
        ),
        Problem::SecretMissing { uploader, field } => (
            tr(
                "error.upload.secret_missing",
                &[("name", uploader), ("field", field)],
            ),
            Some(tr("error.upload.secret_missing_detail", &[])),
        ),
        Problem::TooLargeFor {
            uploader,
            size,
            max,
        } => (
            tr(
                "error.upload.too_large_for",
                &[
                    ("name", uploader),
                    ("size", &size.div_ceil(1_000_000)),
                    ("max", &(max / 1_000_000)),
                ],
            ),
            Some(tr(
                "error.upload.too_large_for_detail",
                &[("size", size), ("max", max)],
            )),
        ),
        Problem::NoLink { uploader, status } => (
            tr("error.upload.no_link", &[("name", uploader)]),
            Some(http(status, Some(tr("error.upload.empty_response", &[])))),
        ),
        Problem::SignInAgain => alone("error.youtube.sign_in_again"),
        Problem::YouTube(refusal) => match refusal {
            YouTubeRefusal::NoChannel => (
                tr("error.youtube.no_channel", &[]),
                Some(tr("error.youtube.no_channel_how", &[])),
            ),
            YouTubeRefusal::AppQuota => alone("error.youtube.app_quota"),
            YouTubeRefusal::ChannelLimit => alone("error.youtube.channel_limit"),
            YouTubeRefusal::Text => alone("error.youtube.text"),
            YouTubeRefusal::Other(status) => {
                (tr("error.youtube.refused", &[]), Some(http(status, None)))
            }
        },
    }
}

/// What the user is told of `error`: a title and, maybe, a detail. A
/// failure that may go away says all in its title (`<title> (<detail>)`).
pub(crate) fn upload(error: &UploadError) -> (String, Option<String>) {
    match error {
        UploadError::Transient { problem: p, .. } => match problem(p) {
            (title, Some(detail)) => (format!("{title} ({detail})"), None),
            told => told,
        },
        UploadError::Permanent(p) => problem(p),
        UploadError::Cancelled => (tr("error.upload.canceled", &[]), None),
    }
}

/// `error` in one sentence: its title, then its detail.
pub(crate) fn upload_message(error: &UploadError) -> String {
    match upload(error) {
        (title, Some(detail)) => crate::commands::titled(&title, detail),
        (title, None) => title,
    }
}

/// Why a Fireshare video was not made public, or the account refused.
pub(crate) fn public(error: &PublicError) -> String {
    match error {
        PublicError::Mfa => tr("error.upload.fireshare_mfa", &[]),
        PublicError::BadLogin => tr("error.upload.fireshare_bad_login", &[]),
        PublicError::Other(error) => upload_message(error),
    }
}

/// Why a `.sxcu` is refused, or an uploader cannot be filled.
pub(crate) fn sxcu(error: &SxcuError) -> String {
    let value = |key: &str, value: &str| tr(key, &[("value", &value)]);
    match error {
        SxcuError::TooLarge => tr("error.share.sxcu_too_big", &[]),
        SxcuError::Json { line, column } => {
            tr("error.sxcu.json", &[("line", line), ("column", column)])
        }
        SxcuError::NotAnObject => tr("error.sxcu.not_an_object", &[]),
        SxcuError::UnknownKey(key) => tr("error.sxcu.unknown_key", &[("key", key)]),
        SxcuError::DestinationType(kind) => value("error.sxcu.destination_type", kind),
        SxcuError::ResponseType(kind) => value("error.sxcu.response_type", kind),
        SxcuError::RegexList => tr("error.sxcu.regex_list", &[]),
        SxcuError::Method(method) => value("error.sxcu.method", method),
        SxcuError::NoUrl => tr("error.sxcu.no_url", &[]),
        SxcuError::UrlCredentials(url) => tr("error.sxcu.url_credentials", &[("url", url)]),
        SxcuError::UrlScheme(url) => tr("error.sxcu.url_scheme", &[("url", url)]),
        SxcuError::Syntax { at, token } => tr("error.sxcu.syntax", &[("at", at), ("token", token)]),
        SxcuError::NoFileField => tr("error.sxcu.no_file_field", &[]),
        SxcuError::Body(body) => value("error.sxcu.body", body),
        SxcuError::Data => tr("error.sxcu.data", &[]),
        SxcuError::ArgumentsWithBinary => tr("error.sxcu.arguments_binary", &[]),
        SxcuError::Rule { key, text } => tr(
            "error.sxcu.rule",
            &[("key", key), ("value", text), ("response", &"{response}")],
        ),
        SxcuError::NotText(key) => tr("error.sxcu.not_text", &[("key", key)]),
        SxcuError::NotAnObjectKey(key) => tr("error.sxcu.not_object", &[("key", key)]),
        SxcuError::Name(name) => tr("error.sxcu.name", &[("name", name)]),
        SxcuError::SecretMissing { uploader, field } => tr(
            "error.sxcu.secret_missing",
            &[("name", uploader), ("field", field)],
        ),
    }
}

/// Why a secret could not be saved, read or deleted.
pub(crate) fn secret(error: &SecretError) -> String {
    match error {
        SecretError::TooLong => tr("error.secret.too_long", &[]),
        SecretError::Unreadable(key) => tr("error.secret.unreadable", &[("key", key)]),
        SecretError::InvalidKey => tr("error.secret.invalid_key", &[]),
        SecretError::Refused { action, key, error } => {
            let key_of = match action {
                SecretAction::Save => "error.secret.not_saved",
                SecretAction::Read => "error.secret.not_read",
                SecretAction::Delete => "error.secret.not_deleted",
            };
            tr(key_of, &[("key", key), ("error", error)])
        }
    }
}

/// Why a preset file is refused.
pub(crate) fn preset(error: &PresetError) -> String {
    let value = |key: &str, value: &str| tr(key, &[("value", &value)]);
    match error {
        PresetError::Toml(detail) => tr("error.preset.toml", &[("detail", detail)]),
        PresetError::EmptyName => tr("error.preset.empty_name", &[]),
        PresetError::Format(format) => value("error.preset.format", format),
        PresetError::SizeNotVertical => tr("error.preset.size_not_vertical", &[]),
        PresetError::OddWidth(width) => tr("error.preset.odd_width", &[("width", width)]),
        PresetError::OddHeight(height) => tr("error.preset.odd_height", &[("height", height)]),
        PresetError::Width { width, min, max } => tr(
            "error.preset.width",
            &[("width", width), ("min", min), ("max", max)],
        ),
        PresetError::NotVertical { width, height } => tr(
            "error.preset.not_vertical",
            &[("width", width), ("height", height)],
        ),
        PresetError::SizeAlone => tr("error.preset.size_alone", &[]),
        PresetError::Codec(codec) => value("error.preset.codec", codec),
        PresetError::Bitrate { mbps, max } => {
            tr("error.preset.bitrate", &[("mbps", mbps), ("max", max)])
        }
        PresetError::NoDuration => tr("error.preset.no_duration", &[]),
        PresetError::MaxSize { mb, max } => {
            tr("error.preset.max_size", &[("mb", mb), ("max", max)])
        }
        PresetError::SizeAndBitrate => tr("error.preset.size_and_bitrate", &[]),
        PresetError::AllTracksVertical => tr("error.preset.all_tracks_vertical", &[]),
        PresetError::Audio(audio) => value("error.preset.audio", audio),
        PresetError::NameTaken(name) => tr("error.editor.preset_name_taken", &[("name", name)]),
        PresetError::TooLarge { size, max_kib } => tr(
            "error.preset.too_large",
            &[("size", size), ("max", max_kib)],
        ),
        PresetError::Unreadable(detail) => tr("error.preset.unreadable", &[("detail", detail)]),
        PresetError::NotWritten(detail) => tr("error.preset.not_written", &[("detail", detail)]),
        PresetError::NotFound(name) => tr("error.preset.not_found", &[("name", name)]),
        PresetError::NotDeleted(detail) => tr("error.preset.not_deleted", &[("detail", detail)]),
    }
}

/// Why a look is refused, or could not be saved, imported or deleted.
pub(crate) fn look(error: &LookError) -> String {
    match error {
        LookError::TooLarge { size, max_kib } => {
            tr("error.look.too_large", &[("size", size), ("max", max_kib)])
        }
        LookError::Toml(detail) => tr("error.look.toml", &[("detail", detail)]),
        LookError::OutOfRange { field, min, max } => tr(
            "error.look.out_of_range",
            &[("field", field), ("min", min), ("max", max)],
        ),
        LookError::EmptyName => tr("error.look.empty_name", &[]),
        LookError::NameTooLong { max } => tr("error.look.name_too_long", &[("max", max)]),
        LookError::NameTaken(name) => tr("error.look.name_taken", &[("name", name)]),
        LookError::NameBuiltin(name) => tr("error.look.name_builtin", &[("name", name)]),
        LookError::NotFound(name) => tr("error.look.not_found", &[("name", name)]),
        LookError::FileNotFound(file) => tr("error.look.file_not_found", &[("file", file)]),
        LookError::Io(detail) => tr("error.look.io", &[("detail", detail)]),
    }
}

/// A warning of an export plan.
pub(crate) fn plan_warning(warning: &PlanWarning) -> String {
    match warning {
        PlanWarning::RemovalsKept(n) => {
            tr_count("export.warning.removals_kept", u64::from(*n), &[])
        }
        PlanWarning::LongerThan(max) => tr("export.warning.longer_than", &[("max", max)]),
        PlanWarning::LongGif => tr("export.warning.long_gif", &[]),
        PlanWarning::TooLongForSize(mb) => tr("export.warning.too_long_for_size", &[("max", mb)]),
    }
}

/// Why an edit cannot be saved or exported: the kinds the user can act on
/// in words, the others (technical, English) as they are.
pub(crate) fn edit(error: &EditError) -> String {
    match error {
        EditError::TooShort => tr("error.editor.too_short", &[("ms", &MIN_KEPT_MS)]),
        EditError::Silent => tr("error.editor.silent", &[]),
        EditError::OverlaySize { .. } | EditError::OverlayMissing { .. } => {
            tr("error.overlay.size", &[])
        }
        EditError::TooLarge { width, height, max } => tr(
            "error.image_editor.too_large",
            &[("width", width), ("height", height), ("max", max)],
        ),
        other => other.to_string(),
    }
}

/// Why a clip cannot be shared as asked.
pub(crate) fn share_refusal(refusal: &ShareRefusal) -> String {
    match refusal {
        ShareRefusal::NoDuration => tr("share.refusal.no_duration", &[]),
        ShareRefusal::TooLongForDiscord => tr("share.refusal.too_long_for_discord", &[]),
        ShareRefusal::NoGameTrack => tr("share.refusal.no_game_track", &[]),
        ShareRefusal::NoSuchSound => tr("share.refusal.no_such_sound", &[]),
    }
}

/// Why a media was left where it was by « Attribuer à un jeu ».
pub(crate) fn assign_kept(kept: &AssignKept) -> String {
    match kept {
        AssignKept::NotFound => tr("error.library.kept_gone", &[]),
        AssignKept::NoFolder => tr("error.library.no_folder", &[]),
        AssignKept::Failed(detail) => detail.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::set_language;

    fn status(code: u16, body: &str) -> HttpStatus {
        HttpStatus {
            code,
            body: body.into(),
        }
    }

    fn told(p: Problem) -> (String, Option<String>) {
        problem(&p)
    }

    #[test]
    fn every_upload_problem_is_told_in_english() {
        let cases: Vec<(Problem, &str, Option<&str>)> = vec![
            (
                Problem::BadRequest,
                "Invalid address or request header",
                None,
            ),
            (
                Problem::BadAddress { https: true },
                "Invalid server address",
                Some("https:// expected"),
            ),
            (
                Problem::BadAddress { https: false },
                "Invalid server address",
                None,
            ),
            (
                Problem::Tls,
                "Secure connection refused (server certificate)",
                None,
            ),
            (
                Problem::Timeout,
                "The server doesn't answer (timed out)",
                None,
            ),
            (
                Problem::HostNotFound,
                "Server not found (unknown name or no network)",
                None,
            ),
            (
                Problem::ConnectionRefused,
                "Server unreachable (connection refused)",
                None,
            ),
            (
                Problem::Unreachable(ErrorKind::ConnectionReset),
                "Server unreachable (connection reset by the server)",
                None,
            ),
            (
                Problem::ConnectionFailed,
                "Server unreachable (connection error)",
                None,
            ),
            (
                Problem::ResponseCut(ErrorKind::UnexpectedEof),
                "The server's response was cut off (unexpected end of file)",
                None,
            ),
            (
                Problem::Unavailable(status(503, "busy")),
                "The server is unavailable for now (HTTP 503: busy)",
                None,
            ),
            (
                Problem::Redirected(status(301, "")),
                "The server redirects to another address (check the address, http or https)",
                Some("HTTP 301"),
            ),
            (
                Problem::AccessDenied(status(401, "bad token")),
                "The server refused access (token or credentials)",
                Some("HTTP 401: bad token"),
            ),
            (
                Problem::AddressNotFound(status(404, "")),
                "Address not found on the server",
                Some("HTTP 404"),
            ),
            (
                Problem::TooLargeForServer(status(413, "")),
                "File too large for the server",
                Some("HTTP 413"),
            ),
            (
                Problem::Refused(status(400, "no")),
                "The server refused the request",
                Some("HTTP 400: no"),
            ),
            (
                Problem::FileUnreadable(ErrorKind::PermissionDenied),
                "The file to upload can't be read",
                Some("access denied"),
            ),
            (
                Problem::FireshareAddress,
                "Invalid Fireshare server address (http:// or https:// expected)",
                None,
            ),
            (
                Problem::NotFireshare(200),
                "This server doesn't answer like Fireshare (check the address)",
                Some("HTTP 200: the response isn't Fireshare's"),
            ),
            (
                Problem::TooManyChunks {
                    chunks: 20_001,
                    max: 20_000,
                },
                "File too large for Fireshare",
                Some("20001 chunks, 20000 at most"),
            ),
            (
                Problem::NotReassembled,
                "Fireshare couldn't reassemble the uploaded file",
                None,
            ),
            (
                Problem::NotPublished { image: false },
                "Fireshare hasn't published the video yet",
                None,
            ),
            (
                Problem::NotPublished { image: true },
                "Fireshare hasn't published the image yet",
                None,
            ),
            (
                Problem::NoSession(200),
                "Fireshare didn't open a session",
                Some("HTTP 200: the login returned no session cookie"),
            ),
            (
                Problem::FireshareOutdated(status(404, "")),
                "Update Fireshare",
                Some("HTTP 404: it doesn't have the token upload routes"),
            ),
            (
                Problem::ImagesRefused(status(503, "IMAGE_DIRECTORY is not configured.")),
                "Your Fireshare doesn't accept images",
                Some("HTTP 503: IMAGE_DIRECTORY is not configured."),
            ),
            (
                Problem::ImagesRefused(status(503, "")),
                "Your Fireshare doesn't accept images",
                Some("HTTP 503: the server has no image folder"),
            ),
            (
                Problem::SecretMissing {
                    uploader: "zipline".into(),
                    field: "Authorization".into(),
                },
                "Secret missing for the uploader zipline: Authorization",
                Some("enter it in the share settings"),
            ),
            (
                Problem::TooLargeFor {
                    uploader: "catbox.moe".into(),
                    size: 250_000_001,
                    max: 200_000_000,
                },
                "File too large for catbox.moe (251 MB, 200 MB at most)",
                Some("250000001 bytes, 200000000 at most"),
            ),
            (
                Problem::NoLink {
                    uploader: "zipline".into(),
                    status: status(200, ""),
                },
                "zipline returned no link",
                Some("HTTP 200: empty response"),
            ),
            (Problem::SignInAgain, "Sign in to YouTube again", None),
            (
                Problem::YouTube(YouTubeRefusal::NoChannel),
                "This account has no YouTube channel",
                Some("Create one at youtube.com/create_channel, then try again"),
            ),
            (
                Problem::YouTube(YouTubeRefusal::AppQuota),
                "Captuwured has sent all its videos for today. Try again tomorrow.",
                None,
            ),
            (
                Problem::YouTube(YouTubeRefusal::ChannelLimit),
                "YouTube accepts no more videos from this channel today",
                None,
            ),
            (
                Problem::YouTube(YouTubeRefusal::Text),
                "YouTube refused the title or the description",
                None,
            ),
            (
                Problem::YouTube(YouTubeRefusal::Other(status(403, "Forbidden."))),
                "YouTube refused the video",
                Some("HTTP 403: Forbidden."),
            ),
        ];
        for (p, title, detail) in cases {
            let label = format!("{p:?}");
            assert_eq!(
                told(p),
                (title.to_owned(), detail.map(str::to_owned)),
                "{label}"
            );
        }
        assert_eq!(
            upload(&UploadError::Cancelled),
            ("upload canceled".to_owned(), None)
        );
        // What may go away says all in its title.
        assert_eq!(
            upload(&UploadError::Transient {
                problem: Problem::Redirected(status(302, "")),
                retry_after: None,
            }),
            (
                "The server redirects to another address (check the address, http or https) (HTTP 302)"
                    .to_owned(),
                None
            )
        );
        assert_eq!(
            upload_message(&UploadError::Permanent(Problem::Refused(status(400, "no")))),
            "The server refused the request: HTTP 400: no"
        );
    }

    #[test]
    fn an_upload_problem_is_told_in_french() {
        set_language("fr");
        assert_eq!(
            told(Problem::AccessDenied(status(401, "bad token"))),
            (
                "Le serveur a refusé l'accès (jeton ou identifiants)".to_owned(),
                Some("HTTP 401 : bad token".to_owned())
            )
        );
        assert_eq!(
            told(Problem::Unreachable(ErrorKind::ConnectionReset)).0,
            "Serveur injoignable (connexion coupée par le serveur)"
        );
        assert_eq!(
            told(Problem::TooLargeFor {
                uploader: "catbox.moe".into(),
                size: 250_000_001,
                max: 200_000_000,
            }),
            (
                "Fichier trop volumineux pour catbox.moe (251 Mo, 200 Mo au plus)".to_owned(),
                Some("250000001 octets, 200000000 au plus".to_owned())
            )
        );
        assert_eq!(
            public(&PublicError::Mfa),
            "le compte Fireshare demande une double authentification"
        );
        assert_eq!(upload(&UploadError::Cancelled).0, "envoi annulé");
        set_language("en");
    }

    #[test]
    fn every_io_kind_has_words() {
        use ErrorKind as K;
        for kind in [
            K::NotFound,
            K::PermissionDenied,
            K::ConnectionRefused,
            K::ConnectionReset,
            K::ConnectionAborted,
            K::NetworkDown,
            K::AddrInUse,
            K::BrokenPipe,
            K::AlreadyExists,
            K::ResourceBusy,
            K::InvalidData,
            K::TimedOut,
            K::StorageFull,
            K::UnexpectedEof,
            K::OutOfMemory,
            K::Interrupted,
            K::ReadOnlyFilesystem,
            K::IsADirectory,
            K::FileTooLarge,
            K::Unsupported,
            K::Other,
        ] {
            let words = io(kind);
            assert!(!words.starts_with("error.io."), "{kind:?}: {words}");
        }
        assert_eq!(io(ErrorKind::NotFound), "file not found");
        set_language("fr");
        assert_eq!(io(ErrorKind::NotFound), "fichier introuvable");
        set_language("en");
    }

    #[test]
    fn a_refused_sxcu_says_why() {
        let cases = [
            (SxcuError::TooLarge, ".sxcu file too big (over 64 KiB)"),
            (
                SxcuError::Json {
                    line: 2,
                    column: 17,
                },
                "Invalid .sxcu file (unreadable JSON at line 2, column 17)",
            ),
            (
                SxcuError::NotAnObject,
                "Invalid .sxcu file (JSON: an object is expected)",
            ),
            (
                SxcuError::UnknownKey("Surprise".into()),
                ".sxcu key not supported: Surprise",
            ),
            (
                SxcuError::DestinationType("URLShortener".into()),
                "DestinationType not supported: URLShortener (ImageUploader or FileUploader expected)",
            ),
            (
                SxcuError::ResponseType("Redirection".into()),
                "ResponseType not supported: Redirection",
            ),
            (
                SxcuError::RegexList,
                "RegexList not supported (regular expressions)",
            ),
            (
                SxcuError::Method("GET".into()),
                "RequestMethod not supported: GET (POST or PUT expected)",
            ),
            (
                SxcuError::NoUrl,
                "RequestURL is missing (the upload address)",
            ),
            (
                SxcuError::UrlCredentials("https://host.example/api".into()),
                "Invalid RequestURL: https://host.example/api (credentials in the address aren't supported, put them in a header)",
            ),
            (
                SxcuError::UrlScheme("ftp://x.example/api".into()),
                "Invalid RequestURL: ftp://x.example/api (http or https expected)",
            ),
            (
                SxcuError::Syntax {
                    at: "Headers.X".into(),
                    token: "{random:a|b}".into(),
                },
                "ShareX syntax not supported in Headers.X: {random:a|b}",
            ),
            (
                SxcuError::NoFileField,
                "FileFormName is missing (the field of the file)",
            ),
            (
                SxcuError::Body("JSON".into()),
                "Body not supported: JSON (MultipartFormData or Binary expected)",
            ),
            (SxcuError::Data, "Data not supported (JSON or XML body)"),
            (
                SxcuError::ArgumentsWithBinary,
                "Arguments not supported with Body: Binary",
            ),
            (
                SxcuError::Rule {
                    key: "URL".into(),
                    text: "{xml:a}".into(),
                },
                "URL not supported: {xml:a} (only {response} and {json:path} are supported)",
            ),
            (
                SxcuError::NotText("Name".into()),
                "Invalid Name (text expected)",
            ),
            (
                SxcuError::NotAnObjectKey("Headers".into()),
                "Invalid Headers (object expected)",
            ),
            (
                SxcuError::Name("a/b".into()),
                "Invalid Name: a/b (64 characters at most, without \\ / : * ? \" < > | { })",
            ),
            (
                SxcuError::SecretMissing {
                    uploader: "Mine".into(),
                    field: "token".into(),
                },
                "Secret missing for the uploader Mine: token (enter it again)",
            ),
        ];
        for (error, text) in cases {
            assert_eq!(sxcu(&error), text);
        }
        set_language("fr");
        assert_eq!(
            sxcu(&SxcuError::Json {
                line: 2,
                column: 17
            }),
            "Fichier .sxcu invalide (JSON illisible ligne 2, colonne 17)"
        );
        assert_eq!(
            sxcu(&SxcuError::Rule {
                key: "URL".into(),
                text: "{xml:a}".into(),
            }),
            "URL non géré : {xml:a} (seuls {response} et {json:chemin} sont gérés)"
        );
        set_language("en");
    }

    #[test]
    fn a_secret_error_names_the_key() {
        assert_eq!(
            secret(&SecretError::TooLong),
            "Secret too long: 2,560 bytes at most (in UTF-16)"
        );
        assert_eq!(
            secret(&SecretError::Unreadable("fireshare/token".into())),
            "The secret “fireshare/token” of the Windows Credential Manager can't be read"
        );
        assert_eq!(secret(&SecretError::InvalidKey), "Invalid secret name");
        let refused = |action| SecretError::Refused {
            action,
            key: "fireshare/token".into(),
            error: "Access is denied. (0x80070005)".into(),
        };
        assert_eq!(
            secret(&refused(SecretAction::Save)),
            "The secret “fireshare/token” couldn't be saved in the Windows Credential Manager (Access is denied. (0x80070005))"
        );
        assert!(secret(&refused(SecretAction::Read)).contains("couldn't be read from"));
        assert!(secret(&refused(SecretAction::Delete)).contains("couldn't be deleted from"));
        set_language("fr");
        assert_eq!(
            secret(&refused(SecretAction::Save)),
            "Impossible d'enregistrer le secret « fireshare/token » dans le Gestionnaire d'identification Windows (Access is denied. (0x80070005))"
        );
        set_language("en");
    }

    #[test]
    fn a_refused_preset_says_why() {
        let cases = [
            (
                PresetError::Toml("expected `=`, line 1, column 6".into()),
                "invalid TOML: expected `=`, line 1, column 6",
            ),
            (PresetError::EmptyName, "name: the name is empty"),
            (
                PresetError::Format("carré".into()),
                "format = \"carré\": choose original, vertical_crop or vertical_blur",
            ),
            (
                PresetError::SizeNotVertical,
                "width and height: vertical formats only",
            ),
            (
                PresetError::OddWidth(1081),
                "width = 1081: the width must be even",
            ),
            (
                PresetError::OddHeight(1921),
                "height = 1921: the height must be even",
            ),
            (
                PresetError::Width {
                    width: 2160,
                    min: 360,
                    max: 1080,
                },
                "width = 2160: between 360 and 1080",
            ),
            (
                PresetError::NotVertical {
                    width: 1080,
                    height: 1350,
                },
                "1080×1350: 9:16 is needed (1080×1920, 720×1280…)",
            ),
            (PresetError::SizeAlone, "width and height go together"),
            (
                PresetError::Codec("av1".into()),
                "codec = \"av1\": choose same, h264 or hevc",
            ),
            (
                PresetError::Bitrate { mbps: 0, max: 200 },
                "video_bitrate_mbps = 0: between 1 and 200",
            ),
            (PresetError::NoDuration, "max_duration_s = 0: at least 1"),
            (
                PresetError::MaxSize { mb: 0, max: 10_000 },
                "max_size_mb = 0: between 1 and 10000",
            ),
            (
                PresetError::SizeAndBitrate,
                "max_size_mb and video_bitrate_mbps: one or the other",
            ),
            (
                PresetError::AllTracksVertical,
                "audio = \"all\": vertical formats only have the Mix",
            ),
            (
                PresetError::Audio("5.1".into()),
                "audio = \"5.1\": choose mix or all",
            ),
            (
                PresetError::NameTaken("TikTok".into()),
                "the name “TikTok” is already taken",
            ),
            (
                PresetError::TooLarge {
                    size: 70_000,
                    max_kib: 64,
                },
                "file too big (70000 bytes): a preset is 64 KiB at most",
            ),
            (
                PresetError::Unreadable("Access is denied.".into()),
                "file not readable: Access is denied.",
            ),
            (
                PresetError::NotFound("TikTok".into()),
                "no preset is named “TikTok”",
            ),
            (
                PresetError::NotDeleted("access denied".into()),
                "the file wasn't deleted: access denied",
            ),
            (
                PresetError::NotWritten("Access is denied.".into()),
                "file not written: Access is denied.",
            ),
        ];
        for (error, text) in cases {
            assert_eq!(preset(&error), text);
        }
        set_language("fr");
        assert_eq!(
            preset(&PresetError::OddWidth(1081)),
            "width = 1081 : la largeur doit être paire"
        );
        assert_eq!(
            preset(&PresetError::Toml("expected `=`, line 1, column 6".into())),
            "TOML invalide : expected `=`, line 1, column 6"
        );
        set_language("en");
    }

    #[test]
    fn a_refused_look_says_why() {
        let cases = [
            (
                LookError::TooLarge {
                    size: 70_000,
                    max_kib: 64,
                },
                "file too big (70000 bytes): a look is 64 KiB at most",
            ),
            (
                LookError::Toml("expected `=`, line 1, column 6".into()),
                "invalid TOML: expected `=`, line 1, column 6",
            ),
            (
                LookError::OutOfRange {
                    field: "exposure",
                    min: -2.0,
                    max: 2.0,
                },
                "exposure: between -2 and 2",
            ),
            (LookError::EmptyName, "the name is empty"),
            (
                LookError::NameTaken("Moody".into()),
                "the name “Moody” is already taken",
            ),
            (
                LookError::NameBuiltin("Vif".into()),
                "the name “Vif” is that of a built-in look",
            ),
            (
                LookError::NotFound("Moody".into()),
                "no look is named “Moody”",
            ),
            (
                LookError::FileNotFound("bad.toml".into()),
                "the looks folder has no file “bad.toml”",
            ),
            (
                LookError::Io("Access is denied.".into()),
                "file error: Access is denied.",
            ),
        ];
        for (error, text) in cases {
            assert_eq!(look(&error), text);
        }
        set_language("fr");
        assert_eq!(
            look(&LookError::OutOfRange {
                field: "temperature",
                min: 2000.0,
                max: 12000.0,
            }),
            "temperature : entre 2000 et 12000"
        );
        assert_eq!(
            look(&LookError::NameTaken("Moody".into())),
            "le nom « Moody » est déjà pris"
        );
        set_language("en");
    }

    #[test]
    fn the_warnings_of_a_plan_and_the_refusals_of_an_edit_are_told() {
        assert_eq!(
            plan_warning(&PlanWarning::RemovalsKept(1)),
            "1 removed passage is too short for the fast export: it will be kept. Choose Precise to remove it."
        );
        assert_eq!(
            plan_warning(&PlanWarning::RemovalsKept(2)),
            "2 removed passages are too short for the fast export: they will be kept. Choose Precise to remove them."
        );
        assert_eq!(
            plan_warning(&PlanWarning::LongerThan(60)),
            "Longer than 60 s: the platform may refuse the copy."
        );
        assert_eq!(
            plan_warning(&PlanWarning::TooLongForSize(10)),
            "Too long for 10 MB: the copy will look rough, and may be larger. Shorten the clip."
        );
        assert_eq!(
            plan_warning(&PlanWarning::LongGif),
            "A GIF over 30 s is very heavy: prefer a shorter clip."
        );
        assert_eq!(
            edit(&EditError::TooShort),
            "At least 100 ms of the clip must be kept"
        );
        assert_eq!(edit(&EditError::Silent), "This clip has no sound.");
        let stale = EditError::OverlaySize {
            layer_width: 64,
            layer_height: 36,
            width: 32,
            height: 18,
        };
        assert_eq!(
            edit(&stale),
            "The overlay layer doesn't fit the size of the copy any more"
        );
        assert_eq!(
            edit(&EditError::OverlayMissing {
                width: 32,
                height: 18
            }),
            edit(&stale)
        );
        let too_large = EditError::TooLarge {
            width: 27_520,
            height: 11_520,
            max: 16_384,
        };
        assert_eq!(
            edit(&too_large),
            "The copy would be 27520 × 11520 pixels: at most 16384 a side"
        );
        assert_eq!(
            edit(&EditError::Invalid("preset x".into())),
            EditError::Invalid("preset x".into()).to_string()
        );
        set_language("fr");
        assert_eq!(
            plan_warning(&PlanWarning::RemovalsKept(2)),
            "2 passages retirés sont trop courts pour l'export rapide : ils seront gardés. Choisissez Précis pour les retirer."
        );
        assert_eq!(edit(&EditError::Silent), "Ce clip n'a pas de son.");
        assert_eq!(
            edit(&too_large),
            "La copie ferait 27520 × 11520 pixels : 16384 au plus par côté"
        );
        set_language("en");
    }

    #[test]
    fn a_refused_share_and_a_kept_media_are_told() {
        assert_eq!(
            share_refusal(&ShareRefusal::NoDuration),
            "This clip has no readable duration: it can't be shared."
        );
        assert_eq!(
            share_refusal(&ShareRefusal::TooLongForDiscord),
            "Too long for Discord: cut it in the Editor or share to Fireshare"
        );
        assert_eq!(
            share_refusal(&ShareRefusal::NoGameTrack),
            "The voice and the mic can't be removed: this clip has no Game track. Share it from the Editor to choose the sound."
        );
        assert_eq!(
            assign_kept(&AssignKept::NotFound),
            "this media is no longer in the library"
        );
        assert_eq!(assign_kept(&AssignKept::NoFolder), "not in a game folder");
        assert_eq!(
            assign_kept(&AssignKept::Failed("Access is denied.".into())),
            "Access is denied."
        );
        set_language("fr");
        assert_eq!(
            share_refusal(&ShareRefusal::TooLongForDiscord),
            "Trop long pour Discord, coupez-le dans l'éditeur ou partagez vers Fireshare"
        );
        assert_eq!(
            assign_kept(&AssignKept::NoFolder),
            "pas dans un dossier de jeu"
        );
        set_language("en");
    }
}
