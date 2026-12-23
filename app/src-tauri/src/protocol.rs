//! The `thumb` protocol: `http://thumb.localhost/<id>-<mtime_ms>` (WebView2)
//! is the JPEG thumbnail of a media of the index, made on demand.
//!
//! [`Thumbnailer::get`](clipper_library::Thumbnailer::get) blocks (up to
//! 10 s for a generation): the requests are served by a pool of
//! [`WORKERS`] threads below normal priority, started with the first
//! request, through a queue of at most [`QUEUE`] requests (more: `503`).
//! When the library window is destroyed, the requests still queued are
//! answered `404` without any work ([`ThumbPool::cancel_pending`]).
//!
//! The URL carries the modification time: a file changed since the page
//! got its item is another URL, so the answer can be cached for good. A
//! media unknown, or whose `mtime_ms` is no longer that of the URL: `404`.
//!
//! `/cover/<key>-<mtime_ms>` is the cover of a game ([`crate::covers`]),
//! same rule.
//!
//! `/picture/<id>-<mtime_ms>` is a media [`PICTURE_WIDTH`] wide, for the
//! picture of a session (served by the pool too, not kept on the disk).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};

use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager, UriSchemeContext, UriSchemeResponder};

use crate::state::{AppState, lock};

/// Name of the protocol.
pub const SCHEME: &str = "thumb";

/// Threads that serve the thumbnails.
const WORKERS: usize = 2;

/// Width of `/picture/`: a look may fill the picture of a session with one
/// media (`PICTURE` of `picture.ts`).
pub(crate) const PICTURE_WIDTH: u32 = 1600;

/// Requests waiting for a thread, at most.
const QUEUE: usize = 512;

/// A thumbnail is never changed under its URL.
const CACHE_FOREVER: &str = "max-age=31536000, immutable";

/// `(id, mtime_ms)` of the path `/<id>-<mtime_ms>`.
pub(crate) fn parse_path(path: &str) -> Option<(i64, i64)> {
    let (id, mtime_ms) = path.strip_prefix('/')?.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let unsigned = mtime_ms.strip_prefix('-').unwrap_or(mtime_ms);
    if !digits(id) || !digits(unsigned) {
        return None;
    }
    Some((id.parse().ok()?, mtime_ms.parse().ok()?))
}

/// `(id, mtime_ms)` of the path `/picture/<id>-<mtime_ms>` (or `%2F`, see
/// [`parse_keyed_path`]).
pub(crate) fn parse_picture_path(path: &str) -> Option<(i64, i64)> {
    let rest = path.strip_prefix("/picture")?;
    let rest = rest
        .strip_prefix('/')
        .or_else(|| rest.strip_prefix("%2F"))
        .or_else(|| rest.strip_prefix("%2f"))?;
    parse_path(&format!("/{rest}"))
}

/// An empty answer with `status`.
fn empty(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

/// The answer to `/<id>-<mtime_ms>`. Blocks while the thumbnail is made.
pub(crate) fn thumb_response(state: &AppState, id: i64, mtime_ms: i64) -> Response<Vec<u8>> {
    // The library lock is released before the thumbnail is made.
    let item = match state.with_library(|library| library.get(id)) {
        Ok(Ok(item)) if item.mtime_ms == mtime_ms => item,
        _ => return empty(StatusCode::NOT_FOUND),
    };
    let jpeg = match state
        .thumbs
        .get(&item)
        .and_then(|file| Ok(std::fs::read(file)?))
    {
        Ok(jpeg) => jpeg,
        Err(e) => {
            tracing::debug!("no thumbnail for media {id}: {e}");
            return empty(StatusCode::NOT_FOUND);
        }
    };
    let mut response = Response::new(jpeg);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, "image/jpeg".parse().unwrap());
    headers.insert(header::CACHE_CONTROL, CACHE_FOREVER.parse().unwrap());
    response
}

/// The answer to `/picture/<id>-<mtime_ms>`. Blocks while it is made. The
/// page draws it in a canvas it then reads: allowed to any origin, or the
/// canvas could not be read (only the windows of the app reach this
/// protocol).
pub(crate) fn picture_response(state: &AppState, id: i64, mtime_ms: i64) -> Response<Vec<u8>> {
    let item = match state.with_library(|library| library.get(id)) {
        Ok(Ok(item)) if item.mtime_ms == mtime_ms => item,
        _ => return empty(StatusCode::NOT_FOUND),
    };
    let jpeg = match state.thumbs.picture(&item, PICTURE_WIDTH) {
        Ok(jpeg) => jpeg,
        Err(e) => {
            tracing::debug!("no picture for media {id}: {e}");
            return empty(StatusCode::NOT_FOUND);
        }
    };
    let mut response = Response::new(jpeg);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, "image/jpeg".parse().unwrap());
    headers.insert(header::CACHE_CONTROL, CACHE_FOREVER.parse().unwrap());
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".parse().unwrap());
    response
}

/// `(key, mtime_ms)` of the path `/<route>/<key>-<mtime_ms>`, a key being
/// hexadecimal. The page builds its URLs with `convertFileSrc`, which runs
/// `encodeURIComponent` on the whole path and nothing decodes it: the
/// slash after the route arrives as `%2F` (`/cover%2F<key>-<mtime_ms>`).
/// Both spellings are taken.
fn parse_keyed_path<'a>(path: &'a str, route: &str) -> Option<(&'a str, i64)> {
    let rest = path.strip_prefix('/')?.strip_prefix(route)?;
    let rest = rest
        .strip_prefix('/')
        .or_else(|| rest.strip_prefix("%2F"))
        .or_else(|| rest.strip_prefix("%2f"))?;
    let (key, mtime_ms) = rest.rsplit_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_hexdigit()) || !digits(mtime_ms) {
        return None;
    }
    Some((key, mtime_ms.parse().ok()?))
}

/// `(key, mtime_ms)` of the path `/cover/<key>-<mtime_ms>` (a key is
/// hexadecimal, [`crate::covers::cover_key`]).
pub(crate) fn parse_cover_path(path: &str) -> Option<(&str, i64)> {
    parse_keyed_path(path, "cover")
}

/// Where the covers of the games are kept.
pub(crate) fn covers_dir(state: &AppState) -> std::path::PathBuf {
    state.paths.dir.join("covers")
}

/// The answer to `/cover/<key>-<mtime_ms>`: the image, cached for good (a
/// new image is a new URL); `404` when absent or replaced since.
pub(crate) fn cover_response(state: &AppState, key: &str, mtime_ms: i64) -> Response<Vec<u8>> {
    let Some((file, mime)) = crate::covers::cover_file(&covers_dir(state), key, mtime_ms) else {
        return empty(StatusCode::NOT_FOUND);
    };
    let Ok(bytes) = std::fs::read(file) else {
        return empty(StatusCode::NOT_FOUND);
    };
    let mut response = Response::new(bytes);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, mime.parse().unwrap());
    headers.insert(header::CACHE_CONTROL, CACHE_FOREVER.parse().unwrap());
    response
}

/// `(key, mtime_ms)` of the path `/exe-icon/<key>-<mtime_ms>` (a key is
/// hexadecimal, [`crate::exe_icons::icon_key`]).
pub(crate) fn parse_exe_icon_path(path: &str) -> Option<(&str, i64)> {
    parse_keyed_path(path, "exe-icon")
}

/// The answer to `/exe-icon/<key>-<mtime_ms>`: the PNG, cached for good;
/// `404` when absent or replaced since.
pub(crate) fn exe_icon_response(state: &AppState, key: &str, mtime_ms: i64) -> Response<Vec<u8>> {
    let dir = crate::exe_icons::icons_dir(state);
    let Some(bytes) =
        crate::exe_icons::icon_file(&dir, key, mtime_ms).and_then(|file| std::fs::read(file).ok())
    else {
        return empty(StatusCode::NOT_FOUND);
    };
    let mut response = Response::new(bytes);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, "image/png".parse().unwrap());
    headers.insert(header::CACHE_CONTROL, CACHE_FOREVER.parse().unwrap());
    response
}

/// The preview of an add-on: `/addon/<id>@<version>` (installed) or
/// `/addon-store/<id>@<version>` (of the store, read from it once). Not
/// kept by the page: an add-on updated or removed shows at once.
pub(crate) fn addon_preview_response(state: &AppState, path: &str) -> Response<Vec<u8>> {
    use crate::commands::addons::{installed_preview, parse_preview_key, store_preview};
    let found = if let Some(key) = path.strip_prefix("/addon/") {
        parse_preview_key(key).and_then(|(id, _)| installed_preview(state, id))
    } else if let Some(key) = path.strip_prefix("/addon-store/") {
        parse_preview_key(key).and_then(|(id, version)| store_preview(state, id, version))
    } else {
        None
    };
    let Some(bytes) = found else {
        return empty(StatusCode::NOT_FOUND);
    };
    let mut response = Response::new(bytes);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, "image/png".parse().unwrap());
    headers.insert(header::CACHE_CONTROL, "no-cache".parse().unwrap());
    response
}

/// A file of a style add-on: `/style/<id>@<version>/<file>`, a font or a
/// picture its manifest names. The page of another origin reads the fonts:
/// allowed to anyone (they are no secret).
pub(crate) fn style_file_response(state: &AppState, path: &str) -> Response<Vec<u8>> {
    let found = path.strip_prefix("/style/").and_then(|rest| {
        let (key, file) = rest.split_once('/')?;
        // The page asks `a b.png` as `a%20b.png`.
        let file = &percent_decoded(file)?;
        let kind = match file.rsplit_once('.')?.1 {
            "woff2" => "font/woff2",
            "png" => "image/png",
            "webp" => "image/webp",
            "txt" => "text/plain; charset=utf-8",
            _ => return None,
        };
        Some((crate::commands::addons::style_file(state, key, file)?, kind))
    });
    let Some((bytes, kind)) = found else {
        return empty(StatusCode::NOT_FOUND);
    };
    let mut response = Response::new(bytes);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, kind.parse().unwrap());
    headers.insert(header::CACHE_CONTROL, "no-cache".parse().unwrap());
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".parse().unwrap());
    response
}

/// `text` with its `%XX` read back; `None` when that is not UTF-8 or a `%`
/// is not followed by two hex digits.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The handler of the protocol: the request is queued for the pool, never
/// served on the thread that received it. A cover, an exe icon or the
/// preview of an add-on is a file read: served on a thread of its own.
pub fn handle(
    ctx: UriSchemeContext<'_, tauri::Wry>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = ctx.app_handle();
    let path = request.uri().path();
    if path.starts_with("/addon/") || path.starts_with("/addon-store/") {
        let (app, path) = (app.clone(), path.to_owned());
        crate::spawn("clipper-app-addon-preview", move || {
            responder.respond(addon_preview_response(&app.state::<AppState>(), &path));
        });
        return;
    }
    if path.starts_with("/style/") {
        let (app, path) = (app.clone(), path.to_owned());
        crate::spawn("clipper-app-style-file", move || {
            responder.respond(style_file_response(&app.state::<AppState>(), &path));
        });
        return;
    }
    if let Some((key, mtime_ms)) = parse_cover_path(request.uri().path()) {
        let (app, key) = (app.clone(), key.to_owned());
        crate::spawn("clipper-app-cover", move || {
            responder.respond(cover_response(&app.state::<AppState>(), &key, mtime_ms));
        });
        return;
    }
    if let Some((key, mtime_ms)) = parse_exe_icon_path(request.uri().path()) {
        let (app, key) = (app.clone(), key.to_owned());
        crate::spawn("clipper-app-exe-icon", move || {
            responder.respond(exe_icon_response(&app.state::<AppState>(), &key, mtime_ms));
        });
        return;
    }
    let picture = parse_picture_path(request.uri().path());
    let (Some((id, mtime_ms)), Some(pool)) = (
        picture.or_else(|| parse_path(request.uri().path())),
        app.try_state::<ThumbPool>(),
    ) else {
        responder.respond(empty(StatusCode::NOT_FOUND));
        return;
    };
    pool.submit(Job {
        generation: pool.generation(),
        id,
        mtime_ms,
        picture: picture.is_some(),
        app: app.clone(),
        responder,
    });
}

/// The threads that serve the thumbnails, and their queue.
#[derive(Default)]
pub struct ThumbPool {
    /// Requests older than this belong to a window that is gone.
    generation: Arc<AtomicU64>,
    queue: OnceLock<SyncSender<Job>>,
}

struct Job {
    generation: u64,
    id: i64,
    mtime_ms: i64,
    /// `/picture/`, not the thumbnail.
    picture: bool,
    app: AppHandle,
    responder: UriSchemeResponder,
}

impl ThumbPool {
    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    fn is_current(&self, generation: u64) -> bool {
        generation == self.generation()
    }

    /// The library window is gone: the requests still queued are answered
    /// `404` without making their thumbnails. A thumbnail being made goes
    /// on (it is kept in the cache).
    pub fn cancel_pending(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// Queues `job`; the threads are started with the first one. A full
    /// queue, or no thread: `503` at once.
    fn submit(&self, job: Job) {
        let queue = self.queue.get_or_init(|| {
            let (sender, receiver) = sync_channel(QUEUE);
            let receiver = Arc::new(Mutex::new(receiver));
            for i in 0..WORKERS {
                let receiver = Arc::clone(&receiver);
                let generation = Arc::clone(&self.generation);
                crate::spawn(&format!("clipper-app-thumb-{i}"), move || {
                    serve(&receiver, &generation)
                });
            }
            sender
        });
        match queue.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(job) | TrySendError::Disconnected(job)) => {
                job.responder
                    .respond(empty(StatusCode::SERVICE_UNAVAILABLE));
            }
        }
    }
}

/// A thread of the pool: below normal priority, so that the thumbnails
/// never take the CPU from a game.
fn serve(receiver: &Mutex<Receiver<Job>>, generation: &AtomicU64) {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: the pseudo-handle of the calling thread is always valid.
    if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) } {
        tracing::warn!("thumbnail thread at normal priority: {e}");
    }
    loop {
        // Released before the job is served: the other thread takes the
        // next one meanwhile.
        let job = match lock(receiver).recv() {
            Ok(job) => job,
            Err(_) => return,
        };
        let response = if job.generation == generation.load(Ordering::SeqCst) {
            let answer = if job.picture {
                picture_response
            } else {
                thumb_response
            };
            answer(&job.app.state::<AppState>(), job.id, job.mtime_ms)
        } else {
            empty(StatusCode::NOT_FOUND)
        };
        job.responder.respond(response);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::testing::{indexed, state_with_library, write_png};

    #[test]
    fn the_path_carries_the_id_and_the_modification_time() {
        assert_eq!(parse_path("/12-1765540800123"), Some((12, 1765540800123)));
        assert_eq!(parse_path("/7--5"), Some((7, -5)));
        for bad in [
            "/12", "/12-", "/-3", "/a-1", "/12-1/x", "12-1", "/12-1x", "",
        ] {
            assert_eq!(parse_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_paths_as_convert_file_src_sends_them() {
        // `convertFileSrc('cover/61626c-1', 'thumb')` is
        // `http://thumb.localhost/cover%2F61626c-1`: nothing decodes it.
        let path = |url: &str| url.parse::<tauri::http::Uri>().unwrap().path().to_owned();
        assert_eq!(
            parse_cover_path(&path("http://thumb.localhost/cover%2F61626c-1765540800123")),
            Some(("61626c", 1765540800123))
        );
        assert_eq!(
            parse_exe_icon_path(&path("http://thumb.localhost/exe-icon%2F61626c-17")),
            Some(("61626c", 17))
        );
        assert_eq!(
            parse_exe_icon_path(&path("http://thumb.localhost/exe-icon%2f61626c-17")),
            Some(("61626c", 17))
        );
        // A thumbnail has no slash: unchanged.
        assert_eq!(
            parse_path(&path("http://thumb.localhost/42-17")),
            Some((42, 17))
        );
    }

    #[test]
    fn the_path_of_a_picture() {
        assert_eq!(parse_picture_path("/picture/12-17"), Some((12, 17)));
        assert_eq!(parse_picture_path("/picture%2F12-17"), Some((12, 17)));
        for bad in ["/picture/", "/picture/12", "/pictures/12-17", "/12-17"] {
            assert_eq!(parse_picture_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn serves_a_picture_a_canvas_can_read() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Hades").join("Hades 2026-12-20 21-00-00.png"));
        let state = state_with_library(temp.path(), &root);
        let item = indexed(&state).remove(0);

        let response = picture_response(&state, item.id, item.mtime_ms);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(response.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
        assert_eq!(response.body()[..3], [0xFF, 0xD8, 0xFF]);

        let stale = picture_response(&state, item.id, item.mtime_ms - 1);
        assert_eq!(stale.status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn the_path_of_a_cover() {
        assert_eq!(
            parse_cover_path("/cover/61626c-1765540800123"),
            Some(("61626c", 1765540800123))
        );
        for bad in [
            "/cover/",
            "/cover/61-",
            "/cover/-1",
            "/covers/61-1",
            "/61-1",
            "/cover/6 1-1",
        ] {
            assert_eq!(parse_cover_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn serves_a_cover() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_library(temp.path(), &temp.path().join("lib"));
        let png = temp.path().join("cover.png");
        std::fs::write(&png, b"png").unwrap();
        let cover = crate::covers::set_cover(&covers_dir(&state), "Elden Ring", &png).unwrap();

        let response = cover_response(&state, &cover.key, cover.mtime_ms);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
        assert_eq!(response.headers()[header::CACHE_CONTROL], CACHE_FOREVER);
        assert_eq!(response.body(), b"png");
    }

    #[test]
    fn a_stale_cover_is_404() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_library(temp.path(), &temp.path().join("lib"));
        let png = temp.path().join("cover.png");
        std::fs::write(&png, b"png").unwrap();
        let cover = crate::covers::set_cover(&covers_dir(&state), "Elden Ring", &png).unwrap();
        let not_found =
            |response: Response<Vec<u8>>| assert_eq!(response.status(), StatusCode::NOT_FOUND);
        not_found(cover_response(&state, &cover.key, cover.mtime_ms - 1));
        not_found(cover_response(&state, "616263", cover.mtime_ms));
        crate::covers::clear_cover(&covers_dir(&state), "Elden Ring").unwrap();
        not_found(cover_response(&state, &cover.key, cover.mtime_ms));
    }

    #[test]
    fn the_path_of_an_exe_icon() {
        assert_eq!(
            parse_exe_icon_path("/exe-icon/61626c-1765540800123"),
            Some(("61626c", 1765540800123))
        );
        for bad in [
            "/exe-icon%2E61-1",
            "/exe-icon%2F",
            "/exe-icon61-1",
            "exe-icon/61-1",
        ] {
            assert_eq!(parse_exe_icon_path(bad), None, "{bad}");
        }
        for bad in [
            "/exe-icon/",
            "/exe-icon/61-",
            "/exe-icon/-1",
            "/exe-icons/61-1",
            "/cover/61-1",
            "/exe-icon/6 1-1",
            "/exe-icon/zz-1",
            "/exe-icon/61-1x",
        ] {
            assert_eq!(parse_exe_icon_path(bad), None, "{bad}");
        }
    }

    /// The icon of notepad, kept for `state`.
    fn notepad_icon(state: &AppState) -> crate::exe_icons::ExeIcon {
        let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        let notepad = std::path::PathBuf::from(windir).join(r"System32\notepad.exe");
        crate::exe_icons::cache_icon(&crate::exe_icons::icons_dir(state), &notepad).unwrap()
    }

    #[test]
    fn serves_an_exe_icon() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_library(temp.path(), &temp.path().join("lib"));
        let icon = notepad_icon(&state);
        let response = exe_icon_response(&state, &icon.key, icon.mtime_ms);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
        assert_eq!(response.headers()[header::CACHE_CONTROL], CACHE_FOREVER);
        assert_eq!(&response.body()[..4], b"\x89PNG");
    }

    #[test]
    fn a_stale_exe_icon_is_404() {
        let temp = tempfile::tempdir().unwrap();
        let state = state_with_library(temp.path(), &temp.path().join("lib"));
        let icon = notepad_icon(&state);
        let not_found =
            |response: Response<Vec<u8>>| assert_eq!(response.status(), StatusCode::NOT_FOUND);
        not_found(exe_icon_response(&state, &icon.key, icon.mtime_ms - 1));
        not_found(exe_icon_response(&state, "616263", icon.mtime_ms));
    }

    #[test]
    fn a_known_media_gets_its_jpeg_cached_for_good() {
        clipper_core::init().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Bureau").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        let item = indexed(&state).remove(0);

        let response = thumb_response(&state, item.id, item.mtime_ms);
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(response.headers()[header::CACHE_CONTROL], CACHE_FOREVER);
        assert_eq!(&response.body()[..2], [0xFF, 0xD8], "a JPEG");
    }

    #[test]
    fn an_unknown_or_changed_media_is_not_found() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        write_png(&root.join("Bureau").join("shot.png"));
        let state = state_with_library(temp.path(), &root);
        let item = indexed(&state).remove(0);
        let not_found = |response: Response<Vec<u8>>| {
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
            assert!(response.headers().get(header::CACHE_CONTROL).is_none());
        };
        not_found(thumb_response(&state, item.id + 1, item.mtime_ms));
        not_found(thumb_response(&state, item.id, item.mtime_ms - 1));

        // A file that cannot be decoded.
        std::fs::write(&item.path, b"not a png").unwrap();
        let broken = state.rescan_and_tidy().unwrap().updated.remove(0);
        not_found(thumb_response(&state, broken.id, broken.mtime_ms));

        let no_index = AppState::for_tests(temp.path(), Err("x".into()));
        not_found(thumb_response(&no_index, item.id, item.mtime_ms));
    }

    #[test]
    fn queued_requests_of_a_closed_window_are_dropped() {
        let pool = ThumbPool::default();
        let generation = pool.generation();
        assert!(pool.is_current(generation));
        pool.cancel_pending();
        assert!(!pool.is_current(generation));
        assert!(pool.is_current(pool.generation()));
    }
}
