//! The `edit` protocol: `http://edit.localhost/<token>/<file>` (WebView2) is
//! a file of the editing session `<token>` ([`crate::editor`]): `source`
//! (the clip itself), `proxy.mp4`, `track-<stream_index>.m4a`,
//! `filmstrip.jpg`; for a screenshot, `screenshot.jpg` and the previews
//! `preview-<n>.jpg`.
//!
//! The clip is hundreds of megabytes and a `<video>` reads it piece by
//! piece (its `moov` box is at the end): the protocol serves partial
//! requests. `Range: bytes=a-b`, `a-` or `-n` is answered `206` with its
//! `Content-Range`; when the end is not asked (`a-`), at most
//! [`OPEN_RANGE_MAX`] bytes are sent and the player asks for what follows.
//! Without `Range`: `200`, with the whole file when it is small, else its
//! first [`OPEN_RANGE_MAX`] bytes. A range outside the file, or that cannot
//! be read: `416`. An unknown token or file, a closed session: `404`.
//!
//! A request from a page of the app (its `Origin`: `http://tauri.localhost`,
//! or the dev server in a debug build) is answered with that origin in
//! `Access-Control-Allow-Origin`: the page is another origin, and Web Audio
//! only gives the samples of an `<audio>` it may read
//! (`crossorigin="anonymous"`). Any other origin is not allowed to read.
//!
//! The requests are served by [`WORKERS`] threads below normal priority,
//! started with the first request, as the thumbnails are
//! ([`crate::protocol`]).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager, UriSchemeContext, UriSchemeResponder};

use crate::editor::EditFile;
use crate::state::{AppState, lock};

/// Name of the protocol.
pub const SCHEME: &str = "edit";

/// Threads that serve the files.
const WORKERS: usize = 2;

/// Requests waiting for a thread, at most.
const QUEUE: usize = 64;

/// Most bytes of an answer whose end was not asked.
pub(crate) const OPEN_RANGE_MAX: u64 = 4 * 1024 * 1024;

/// Most bytes of any answer: a range is held in memory before it is sent,
/// in the process that records. A player that asks for more gets this much
/// and asks again.
const RANGE_MAX: u64 = 32 * 1024 * 1024;

/// Length of a session token.
const TOKEN_LENGTH: usize = 16;

/// `(token, file)` of the path `/<token>/<file>`.
pub(crate) fn parse_path(path: &str) -> Option<(&str, EditFile)> {
    let (token, name) = path.strip_prefix('/')?.split_once('/')?;
    let hex = token.len() == TOKEN_LENGTH
        && token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !hex {
        return None;
    }
    Some((token, EditFile::parse(name)?))
}

/// The bytes the header `Range: <header>` asks of a file of `len` bytes,
/// brought inside the file and under the limits of the protocol. `None`
/// (`416`): not one range of bytes, or nothing of it is in the file.
pub(crate) fn parse_range(header: &str, len: u64) -> Option<RangeInclusive<u64>> {
    let (first, last) = header.trim().strip_prefix("bytes=")?.split_once('-')?;
    let number = |text: &str| -> Option<u64> {
        let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| text.parse().ok()).flatten()
    };
    let end = len.checked_sub(1)?;
    let (first, last) = match (first.trim(), last.trim()) {
        // The last `n` bytes.
        ("", n) => {
            let n = number(n)?;
            if n == 0 {
                return None;
            }
            (len.saturating_sub(n.min(RANGE_MAX)), end)
        }
        (a, "") => {
            let a = number(a)?;
            (a, end.min(a.saturating_add(OPEN_RANGE_MAX - 1)))
        }
        (a, b) => (number(a)?, number(b)?.min(end)),
    };
    if first > last {
        return None;
    }
    Some(first..=last.min(first.saturating_add(RANGE_MAX - 1)))
}

/// An empty answer with `status`.
fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

/// The origin of the pages of the app (WebView2), and of the dev server
/// in a debug build. A release build serves its bundled pages from
/// `http://tauri.localhost`: on Windows, tauri 2.13 serves its `tauri`
/// protocol at `http(s)://tauri.localhost` (`protocol::origin`), `https`
/// only for a webview built with `use_https_scheme` (default `false`,
/// tauri-runtime `webview.rs`; neither the windows of the app nor
/// `tauri.conf.json` set it).
const APP_ORIGINS: &[&str] = if cfg!(debug_assertions) {
    &["http://tauri.localhost", "http://localhost:1420"]
} else {
    &["http://tauri.localhost"]
};

/// Whether `origin` may read the files; a refused one is logged, once per
/// origin.
fn allowed_origin(origin: &str) -> bool {
    if APP_ORIGINS.contains(&origin) {
        return true;
    }
    note_refused_origin(origin);
    false
}

/// Says once per process that `origin` was refused: should a page of the
/// app come from another origin than [`APP_ORIGINS`], its tracks would play
/// silent under Web Audio, and the log would say why.
fn note_refused_origin(origin: &str) -> bool {
    use std::collections::HashSet;
    use std::sync::PoisonError;
    static NOTED: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let first = NOTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashSet::new)
        .insert(origin.to_owned());
    if first {
        tracing::warn!("edit protocol: origin {origin:?} not allowed to read the files");
    }
    first
}

/// `response` for a request that came from `origin` (its `Origin` header):
/// only the pages of the app may read it from script (Web Audio).
pub(crate) fn for_origin(
    mut response: Response<Vec<u8>>,
    origin: Option<&str>,
) -> Response<Vec<u8>> {
    let headers = response.headers_mut();
    headers.insert(header::VARY, "Origin".parse().unwrap());
    if let Some(origin) = origin.filter(|origin| allowed_origin(origin))
        && let Ok(value) = origin.parse()
    {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, value);
    }
    response
}

/// At most `count` bytes of `file` from `start`.
fn read_at(file: &mut File, start: u64, count: u64) -> std::io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    file.take(count).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The answer for the file at `path`, of which `range` (the `Range` header)
/// is asked.
fn file_response(path: &Path, content_type: &str, range: Option<&str>) -> Response<Vec<u8>> {
    let opened = File::open(path).and_then(|file| {
        let len = file.metadata()?.len();
        Ok((file, len))
    });
    let (mut file, len) = match opened {
        Ok(opened) => opened,
        Err(e) => {
            tracing::debug!("edit protocol: {} not served: {e}", path.display());
            return empty(StatusCode::NOT_FOUND);
        }
    };
    let unsatisfiable = || {
        let mut response = empty(StatusCode::RANGE_NOT_SATISFIABLE);
        let total = format!("bytes */{len}");
        response
            .headers_mut()
            .insert(header::CONTENT_RANGE, total.parse().unwrap());
        response
    };
    let (status, start, count) = match range {
        None => (StatusCode::OK, 0, len.min(OPEN_RANGE_MAX)),
        Some(range) => match parse_range(range, len) {
            Some(range) => (
                StatusCode::PARTIAL_CONTENT,
                *range.start(),
                range.end() - range.start() + 1,
            ),
            None => return unsatisfiable(),
        },
    };
    let body = match read_at(&mut file, start, count) {
        Ok(body) => body,
        Err(e) => {
            tracing::warn!("edit protocol: {} not read: {e}", path.display());
            return empty(StatusCode::INTERNAL_SERVER_ERROR);
        }
    };
    // The file got shorter since its length was read.
    if status == StatusCode::PARTIAL_CONTENT && body.is_empty() {
        return unsatisfiable();
    }
    // Only a `206` has a range, and its body is not empty: an empty file
    // answered `200` has no last byte.
    let content_range = (status == StatusCode::PARTIAL_CONTENT)
        .then(|| format!("bytes {start}-{}/{len}", start + body.len() as u64 - 1));
    let mut response = empty(status);
    *response.body_mut() = body;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type.parse().unwrap());
    headers.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    if let Some(content_range) = content_range {
        headers.insert(header::CONTENT_RANGE, content_range.parse().unwrap());
    }
    response
}

/// The answer to `path` (`/<token>/<file>`), of which `range` (the `Range`
/// header) is asked. Reads the disk: not for the UI thread.
pub(crate) fn edit_response(
    state: &AppState,
    path: &str,
    range: Option<&str>,
) -> Response<Vec<u8>> {
    let Some((token, file)) = parse_path(path) else {
        return empty(StatusCode::NOT_FOUND);
    };
    // The lock of the session is released before the file is read.
    let on_disk = lock(&state.editor)
        .session
        .as_ref()
        .filter(|session| session.token == token)
        .map(|session| {
            // The source of a screenshot's session is the PNG itself.
            let png = file == EditFile::Source && session.screenshot().is_some();
            let kind = if png {
                "image/png"
            } else {
                file.content_type()
            };
            (session.path(file), kind)
        });
    match on_disk {
        Some((on_disk, kind)) => file_response(&on_disk, kind, range),
        None => empty(StatusCode::NOT_FOUND),
    }
}

/// The handler of the protocol: the request is queued for the pool, never
/// served on the thread that received it.
pub fn handle(
    ctx: UriSchemeContext<'_, tauri::Wry>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle();
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let Some(pool) = app.try_state::<EditPool>() else {
        responder.respond(for_origin(empty(StatusCode::NOT_FOUND), origin.as_deref()));
        return;
    };
    let range = match request.headers().get(header::RANGE) {
        None => Ok(None),
        // Not text: no range can be read in it.
        Some(value) => value.to_str().map(|range| Some(range.to_owned())),
    };
    let Ok(range) = range else {
        responder.respond(for_origin(
            empty(StatusCode::RANGE_NOT_SATISFIABLE),
            origin.as_deref(),
        ));
        return;
    };
    pool.submit(Job {
        path: request.uri().path().to_owned(),
        range,
        origin,
        app: app.clone(),
        responder,
    });
}

/// The threads that serve the files of the editor, and their queue.
#[derive(Default)]
pub struct EditPool {
    queue: OnceLock<SyncSender<Job>>,
}

struct Job {
    path: String,
    range: Option<String>,
    /// The `Origin` header of the request.
    origin: Option<String>,
    app: AppHandle,
    responder: UriSchemeResponder,
}

impl EditPool {
    /// Queues `job`; the threads are started with the first one. A full
    /// queue, or no thread: `503` at once.
    fn submit(&self, job: Job) {
        let queue = self.queue.get_or_init(|| {
            let (sender, receiver) = sync_channel(QUEUE);
            let receiver = Arc::new(Mutex::new(receiver));
            for i in 0..WORKERS {
                let receiver = Arc::clone(&receiver);
                crate::spawn(&format!("clipper-app-edit-{i}"), move || serve(&receiver));
            }
            sender
        });
        match queue.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(job) | TrySendError::Disconnected(job)) => {
                job.responder.respond(for_origin(
                    empty(StatusCode::SERVICE_UNAVAILABLE),
                    job.origin.as_deref(),
                ));
            }
        }
    }
}

/// A thread of the pool: below normal priority, so that the preview never
/// takes the CPU from a game.
fn serve(receiver: &Mutex<Receiver<Job>>) {
    crate::editor::set_priority(windows::Win32::System::Threading::THREAD_PRIORITY_BELOW_NORMAL);
    loop {
        // Released before the job is served: the other thread takes the
        // next one meanwhile.
        let job = match lock(receiver).recv() {
            Ok(job) => job,
            Err(_) => return,
        };
        let response = edit_response(
            &job.app.state::<AppState>(),
            &job.path,
            job.range.as_deref(),
        );
        job.responder
            .respond(for_origin(response, job.origin.as_deref()));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use clipper_edit::SourceInfo;

    use super::*;
    use crate::editor::{EditorSession, SessionMedia};

    const TOKEN: &str = "0123456789abcdef";

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some(0..=99));
        assert_eq!(parse_range("bytes=900-", 1000), Some(900..=999));
        assert_eq!(parse_range("bytes=-50", 1000), Some(950..=999));
        // Beyond the end: brought back to it.
        assert_eq!(parse_range("bytes=990-2000", 1000), Some(990..=999));
        assert_eq!(parse_range("bytes=-5000", 1000), Some(0..=999));
        assert_eq!(parse_range(" bytes=0-0 ", 1000), Some(0..=0));
        // 416.
        for bad in [
            "bytes=1000-",
            "bytes=5-2",
            "bytes=1000-1200",
            "bytes=-0",
            "bytes=-",
            "bytes=a-5",
            "bytes=0-1,5-6",
            "items=0-5",
            "0-5",
            "",
        ] {
            assert_eq!(parse_range(bad, 1000), None, "{bad}");
        }
        assert_eq!(parse_range("bytes=0-", 0), None, "an empty file");

        // The end is not asked: 4 MiB at most.
        const MIB: u64 = 1024 * 1024;
        assert_eq!(parse_range("bytes=0-", 100 * MIB), Some(0..=4 * MIB - 1));
        assert_eq!(
            parse_range("bytes=1000-", 100 * MIB),
            Some(1000..=1000 + 4 * MIB - 1)
        );
        // The end is asked: as asked, under the limit of an answer.
        assert_eq!(
            parse_range("bytes=0-8388607", 100 * MIB),
            Some(0..=8 * MIB - 1)
        );
        assert_eq!(
            parse_range("bytes=0-104857599", 100 * MIB),
            Some(0..=32 * MIB - 1)
        );
        assert_eq!(
            parse_range(&format!("bytes=-{}", 100 * MIB), 100 * MIB),
            Some(68 * MIB..=100 * MIB - 1)
        );
    }

    #[test]
    fn edit_paths() {
        assert_eq!(
            parse_path("/0123456789abcdef/track-2.m4a"),
            Some((TOKEN, EditFile::Track(2)))
        );
        assert_eq!(
            parse_path("/0123456789abcdef/source"),
            Some((TOKEN, EditFile::Source))
        );
        for bad in [
            "/0123456789abcdef/../x",
            "/xyz/source",
            "/0123456789abcdef/autre",
            "/0123456789ABCDEF/source",
            "/0123456789abcde/source",
            "/0123456789abcdef0/source",
            "/0123456789abcdef",
            "/0123456789abcdef/",
            "/0123456789abcdef/source/x",
            "0123456789abcdef/source",
            "/source",
            "",
        ] {
            assert_eq!(parse_path(bad), None, "{bad}");
        }
    }

    /// A state whose session `TOKEN` has `source` as its clip and
    /// `temp\editor\TOKEN` as its folder.
    fn state_with_session(temp: &Path, source: &Path) -> AppState {
        let state = AppState::for_tests(temp, Err("no index".into()));
        let dir = state.editor_dir.join(TOKEN);
        std::fs::create_dir_all(&dir).unwrap();
        lock(&state.editor).session = Some(EditorSession {
            media_id: 1,
            token: TOKEN.into(),
            dir,
            source: source.to_path_buf(),
            media: SessionMedia::Clip {
                info: SourceInfo {
                    duration_us: 1_000_000,
                    width: 640,
                    height: 360,
                    fps: (30, 1),
                    codec: None,
                    video_bitrate_bps: 0,
                    has_b_frames: false,
                    keyframes_us: vec![0],
                    tracks: Vec::new(),
                    gvm_stream: None,
                    audio_streams: 0,
                },
                stamp: clipper_edit::SourceStamp {
                    bytes: 0,
                    mtime_ms: 0,
                    duration_ms: 1_000,
                },
            },
            proxy_cancel: Arc::new(AtomicBool::new(false)),
        });
        state
    }

    fn header_of(response: &Response<Vec<u8>>, name: header::HeaderName) -> &str {
        response.headers()[name].to_str().unwrap()
    }

    #[test]
    fn a_file_of_the_session_is_served_whole_or_in_part() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("clip.mp4");
        let bytes: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&source, &bytes).unwrap();
        let state = state_with_session(temp.path(), &source);
        let url = format!("/{TOKEN}/source");

        let whole = edit_response(&state, &url, None);
        assert_eq!(whole.status(), StatusCode::OK);
        assert_eq!(header_of(&whole, header::CONTENT_TYPE), "video/mp4");
        assert_eq!(header_of(&whole, header::ACCEPT_RANGES), "bytes");
        assert!(whole.headers().get(header::CONTENT_RANGE).is_none());
        assert_eq!(whole.body(), &bytes);

        for (range, from, to) in [
            ("bytes=0-99", 0, 99),
            ("bytes=900-", 900, 999),
            ("bytes=-50", 950, 999),
            ("bytes=500-5000", 500, 999),
        ] {
            let part = edit_response(&state, &url, Some(range));
            assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT, "{range}");
            assert_eq!(
                header_of(&part, header::CONTENT_RANGE),
                format!("bytes {from}-{to}/1000")
            );
            assert_eq!(header_of(&part, header::ACCEPT_RANGES), "bytes");
            assert_eq!(header_of(&part, header::CONTENT_TYPE), "video/mp4");
            assert_eq!(part.body(), &bytes[from..=to], "{range}");
        }

        for range in ["bytes=1000-", "bytes=5-2"] {
            let refused = edit_response(&state, &url, Some(range));
            assert_eq!(
                refused.status(),
                StatusCode::RANGE_NOT_SATISFIABLE,
                "{range}"
            );
            assert_eq!(header_of(&refused, header::CONTENT_RANGE), "bytes */1000");
            assert!(refused.body().is_empty());
        }
    }

    #[test]
    fn only_the_pages_of_the_app_may_read_the_files() {
        let allowed = |origin: Option<&str>| {
            let response = for_origin(empty(StatusCode::OK), origin);
            assert_eq!(header_of(&response, header::VARY), "Origin");
            response
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .map(|value| value.to_str().unwrap().to_owned())
        };
        assert_eq!(
            allowed(Some("http://tauri.localhost")).as_deref(),
            Some("http://tauri.localhost")
        );
        // The dev server, in a debug build only.
        assert_eq!(
            allowed(Some("http://localhost:1420")).is_some(),
            cfg!(debug_assertions)
        );
        for other in [
            None,
            Some("null"),
            Some("https://tauri.localhost"),
            Some("http://tauri.localhost.example.com"),
            Some("http://localhost:1421"),
            Some("https://example.com"),
        ] {
            assert_eq!(allowed(other), None, "{other:?}");
        }
    }

    #[test]
    fn a_refused_origin_is_logged_once() {
        let origin = "https://refused-once.example";
        assert!(note_refused_origin(origin));
        assert!(!note_refused_origin(origin));
        assert!(!allowed_origin(origin));
        assert!(note_refused_origin("https://another.example"));
        // The app's own origin is never noted.
        assert!(allowed_origin("http://tauri.localhost"));
    }

    #[test]
    fn an_empty_file_is_served_without_a_range() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("clip.mp4");
        std::fs::write(&source, b"").unwrap();
        let state = state_with_session(temp.path(), &source);
        let url = format!("/{TOKEN}/source");

        let whole = edit_response(&state, &url, None);
        assert_eq!(whole.status(), StatusCode::OK);
        assert!(whole.body().is_empty());
        assert!(whole.headers().get(header::CONTENT_RANGE).is_none());
        // Nothing of it can be asked.
        let part = edit_response(&state, &url, Some("bytes=0-"));
        assert_eq!(part.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(header_of(&part, header::CONTENT_RANGE), "bytes */0");
    }

    #[test]
    fn a_large_file_is_served_4_mib_at_a_time() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("clip.mp4");
        let len = OPEN_RANGE_MAX + 1000;
        let bytes: Vec<u8> = (0..len).map(|i| (i % 253) as u8).collect();
        std::fs::write(&source, &bytes).unwrap();
        let state = state_with_session(temp.path(), &source);
        let url = format!("/{TOKEN}/source");

        // Without `Range`: the start, and the player asks for the rest.
        let start = edit_response(&state, &url, None);
        assert_eq!(start.status(), StatusCode::OK);
        assert_eq!(header_of(&start, header::ACCEPT_RANGES), "bytes");
        assert_eq!(start.body().len() as u64, OPEN_RANGE_MAX);

        let open = edit_response(&state, &url, Some("bytes=0-"));
        assert_eq!(open.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            header_of(&open, header::CONTENT_RANGE),
            format!("bytes 0-{}/{len}", OPEN_RANGE_MAX - 1)
        );
        assert_eq!(open.body().len() as u64, OPEN_RANGE_MAX);

        let rest = edit_response(&state, &url, Some(&format!("bytes={OPEN_RANGE_MAX}-")));
        assert_eq!(
            header_of(&rest, header::CONTENT_RANGE),
            format!("bytes {OPEN_RANGE_MAX}-{}/{len}", len - 1)
        );
        assert_eq!(rest.body(), &bytes[OPEN_RANGE_MAX as usize..]);
    }

    #[test]
    fn the_files_of_the_folder_have_their_types() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("clip.mp4");
        std::fs::write(&source, b"clip").unwrap();
        let state = state_with_session(temp.path(), &source);
        let dir = state.editor_dir.join(TOKEN);
        std::fs::write(dir.join("track-2.m4a"), b"track").unwrap();
        std::fs::write(dir.join("filmstrip.jpg"), b"strip").unwrap();

        let track = edit_response(&state, &format!("/{TOKEN}/track-2.m4a"), None);
        assert_eq!(track.status(), StatusCode::OK);
        assert_eq!(header_of(&track, header::CONTENT_TYPE), "audio/mp4");
        assert_eq!(track.body(), b"track");
        let strip = edit_response(&state, &format!("/{TOKEN}/filmstrip.jpg"), None);
        assert_eq!(header_of(&strip, header::CONTENT_TYPE), "image/jpeg");
        assert_eq!(strip.body(), b"strip");
    }

    #[test]
    fn what_is_not_of_the_session_is_not_found() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("clip.mp4");
        std::fs::write(&source, b"clip").unwrap();
        let state = state_with_session(temp.path(), &source);
        // A file beside the folder of the session, that no URL reaches.
        std::fs::write(state.editor_dir.join("x"), b"x").unwrap();
        for path in [
            // Another token.
            "/fedcba9876543210/source".to_string(),
            format!("/{TOKEN}/../x"),
            format!("/{TOKEN}/autre"),
            // Not made (yet).
            format!("/{TOKEN}/proxy.mp4"),
            format!("/{TOKEN}/track-7.m4a"),
            "/xyz/source".to_string(),
        ] {
            let response = edit_response(&state, &path, Some("bytes=0-"));
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
            assert!(response.body().is_empty());
        }

        // The session closed: its token is not known any more.
        crate::editor::close_session(&state);
        let closed = edit_response(&state, &format!("/{TOKEN}/source"), None);
        assert_eq!(closed.status(), StatusCode::NOT_FOUND);
        assert!(source.is_file(), "the clip itself is never deleted");
    }
}
