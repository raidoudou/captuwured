//! Fireshare client: upload by token (in one request or in chunks), wait for
//! the link, and make a video public with the account.
//!
//! Routes and fields are those of `fireshare-app/fireshare` (checked on its
//! main branch, 2026-12-13): `app/server/fireshare/api/upload_tokens.py` for
//! the token routes, `auth.py` for the login.
//!
//! The upload token travels in the `Authorization` header, which the
//! transport masks in every error. The account password and the session
//! cookie are masked here, in every error [`Fireshare::make_public`] returns.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::fs::File;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::Value;
use xxhash_rust::xxh3::Xxh3;

use crate::{Control, Http, Part, PartValue, Response, UploadError, classify, mime_for, redact};

/// How much of the start of a file its Fireshare id hashes. Fireshare's
/// `util.py` reads `1024*1024*mb` bytes with `mb=16`: MiB, not MB.
pub const ID_PREFIX_BYTES: u64 = 16 * 1024 * 1024;

/// Largest file sent in a single request; bigger ones go in chunks.
pub const SIMPLE_MAX: u64 = 64 * 1024 * 1024;

/// Size of a chunk.
pub const CHUNK: u64 = 8 * 1024 * 1024;

/// Most chunks Fireshare accepts for one file (`MAX_CHUNKS` in `upload.py`).
const MAX_CHUNKS: u64 = 20_000;

/// How much of a response body an error shows, in characters.
const MAX_ERROR_BODY: usize = 300;

/// Id of a video on Fireshare: `xxh3_128` of its first 16 MiB (the whole
/// file when shorter), 32 lower-case hex digits.
pub fn video_id(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?.take(ID_PREFIX_BYTES);
    let mut hasher = Xxh3::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:032x}", hasher.digest128()))
}

/// Id of an image on Fireshare: the same computation as [`video_id`].
pub fn image_id(path: &Path) -> io::Result<String> {
    video_id(path)
}

/// What the token check tells about the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerInfo {
    /// Owner of the token.
    pub username: String,
    /// Whether the server has a folder for images (else it refuses them).
    pub images_enabled: bool,
}

/// What goes with the file.
#[derive(Debug, Clone)]
pub struct UploadMeta {
    pub title: String,
    /// Name of the game, matched by Fireshare without case. A name it does
    /// not know makes the upload go again without it.
    pub game: Option<String>,
    /// Modification time of the original, in ms since the epoch.
    pub last_modified_ms: i64,
    /// An image (capture) rather than a video.
    pub image: bool,
}

/// Where a chunked upload stands: kept by the caller between tries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkState {
    /// Name of the chunk set on the server. Empty: one is drawn at random.
    /// Replaced when the server loses or fails to join the chunks.
    pub check_sum: String,
    /// Last chunk the server confirmed (202), counted from 1; 0 for none.
    pub confirmed: u32,
}

/// How an upload ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadOutcome {
    /// The file is on the server, which now analyses it.
    Accepted,
    /// The server already had this file (409).
    Duplicate,
}

/// Why a video stayed private. The texts are in French, for the user.
#[derive(Debug, thiserror::Error)]
pub enum PublicError {
    #[error("le compte Fireshare demande une double authentification")]
    Mfa,
    #[error("identifiant ou mot de passe Fireshare refusé")]
    BadLogin,
    #[error("{0}")]
    Other(UploadError),
}

/// A Fireshare server and its upload token.
pub struct Fireshare {
    /// `http(s)://host[:port][/prefix]`, without a trailing slash.
    base: String,
    token: String,
}

impl fmt::Debug for Fireshare {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Fireshare")
            .field("base", &self.base)
            .field("token", &"***")
            .finish()
    }
}

/// How the server answered one upload request.
enum Answer {
    Done(UploadOutcome),
    /// A chunk kept (202); the set is not complete yet.
    Partial {
        received: Option<u64>,
        assembling: bool,
    },
    /// The game is unknown to the server: send again without it.
    WithoutGame,
    /// The chunks did not join into a file of the announced size.
    SizeMismatch,
}

impl Fireshare {
    /// A client of the server at `base_url`, which must start with `http://`
    /// or `https://`.
    pub fn new(base_url: &str, token: String) -> Result<Fireshare, UploadError> {
        let base = base_url.trim().trim_end_matches('/');
        let scheme = base.split("://").next().unwrap_or_default();
        let valid = base.contains("://")
            && (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
            && base.len() > scheme.len() + 3;
        if !valid {
            return Err(UploadError::Permanent {
                title: "Adresse du serveur Fireshare invalide (http:// ou https:// attendu)"
                    .to_owned(),
                detail: "the address must start with http:// or https://".to_owned(),
            });
        }
        Ok(Fireshare {
            base: base.to_owned(),
            token,
        })
    }

    /// Checks the token: `GET /api/upload/token`.
    pub fn check(&self, http: &Http) -> Result<ServerInfo, UploadError> {
        let response = http.get(&self.url("/api/upload/token"), &self.auth())?;
        if response.status == 404 {
            return Err(outdated(&response));
        }
        if let Some(error) = error_of(&response) {
            return Err(error);
        }
        let json: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
        let Some(username) = json.get("username").and_then(Value::as_str) else {
            return Err(UploadError::Permanent {
                title: "Ce serveur ne répond pas comme Fireshare (vérifier l'adresse)".to_owned(),
                detail: format!(
                    "HTTP {}: the token check did not answer Fireshare's JSON",
                    response.status
                ),
            });
        };
        Ok(ServerInfo {
            username: username.to_owned(),
            images_enabled: json
                .get("images_enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    }

    /// Uploads `file`: in one request up to [`SIMPLE_MAX`], else in chunks of
    /// [`CHUNK`], resuming after `resume.confirmed`.
    ///
    /// On an error, `resume` holds what the server confirmed: pass it again
    /// to the next try.
    pub fn upload(
        &self,
        http: &Http,
        file: &Path,
        meta: &UploadMeta,
        resume: &mut ChunkState,
        ctl: &mut Control,
    ) -> Result<UploadOutcome, UploadError> {
        self.upload_with(http, file, meta, resume, ctl, CHUNK, SIMPLE_MAX)
    }

    /// [`Fireshare::upload`] with the chunk size and the single-request
    /// threshold chosen (tests).
    #[allow(clippy::too_many_arguments)]
    pub fn upload_with(
        &self,
        http: &Http,
        file: &Path,
        meta: &UploadMeta,
        resume: &mut ChunkState,
        ctl: &mut Control,
        chunk: u64,
        simple_max: u64,
    ) -> Result<UploadOutcome, UploadError> {
        let len = std::fs::metadata(file)
            .map_err(|e| unreadable(file, &e))?
            .len();
        let file_name = file
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "clip".to_owned());
        let mut game = meta.game.clone().filter(|g| !g.trim().is_empty());
        if len <= simple_max {
            self.upload_simple(http, file, &file_name, meta, &mut game, ctl)
        } else {
            self.upload_chunked(
                http,
                file,
                &file_name,
                len,
                meta,
                &mut game,
                resume,
                ctl,
                chunk.max(1),
            )
        }
    }

    fn upload_simple(
        &self,
        http: &Http,
        file: &Path,
        file_name: &str,
        meta: &UploadMeta,
        game: &mut Option<String>,
        ctl: &mut Control,
    ) -> Result<UploadOutcome, UploadError> {
        let url = self.url("/api/upload/token");
        loop {
            let mut parts = vec![Part {
                name: "file".to_owned(),
                value: PartValue::File {
                    path: file.to_path_buf(),
                    file_name: file_name.to_owned(),
                    mime: mime_for(file),
                },
            }];
            parts.extend(meta_parts(meta, game.as_deref()));
            let response = http.multipart("POST", &url, &self.auth(), &parts, ctl)?;
            match answer(&response, meta, game.as_deref(), false)? {
                Answer::Done(outcome) => return Ok(outcome),
                Answer::WithoutGame => *game = None,
                // Only the chunked route answers these.
                Answer::Partial { .. } | Answer::SizeMismatch => {
                    return Ok(UploadOutcome::Accepted);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_chunked(
        &self,
        http: &Http,
        file: &Path,
        file_name: &str,
        len: u64,
        meta: &UploadMeta,
        game: &mut Option<String>,
        resume: &mut ChunkState,
        ctl: &mut Control,
        chunk: u64,
    ) -> Result<UploadOutcome, UploadError> {
        let total = len.div_ceil(chunk);
        if total > MAX_CHUNKS {
            return Err(UploadError::Permanent {
                title: "Fichier trop volumineux pour Fireshare".to_owned(),
                detail: format!("{total} chunks, Fireshare accepts at most {MAX_CHUNKS}"),
            });
        }
        if resume.check_sum.is_empty() {
            resume.check_sum = random_hex();
        }
        let url = self.url("/api/upload/token/chunked");
        let mut restarted = false;
        // Past the end (the last answer was lost): the last chunk again.
        let mut part = (u64::from(resume.confirmed) + 1).min(total);
        loop {
            if ctl.cancel.load(Ordering::Relaxed) {
                return Err(UploadError::Cancelled);
            }
            let offset = (part - 1) * chunk;
            let size = chunk.min(len - offset);
            let data = read_range(file, offset, size)?;
            let mut parts = vec![
                Part {
                    name: "blob".to_owned(),
                    value: PartValue::Bytes {
                        data,
                        file_name: file_name.to_owned(),
                        mime: mime_for(file),
                    },
                },
                text("chunkPart", part.to_string()),
                text("totalChunks", total.to_string()),
                text("checkSum", resume.check_sum.clone()),
                text("fileName", file_name.to_owned()),
                text("fileSize", len.to_string()),
            ];
            parts.extend(meta_parts(meta, game.as_deref()));

            let response = {
                let outer = &mut *ctl.progress;
                let mut progress = |sent: u64, body: u64| {
                    outer(offset + size * sent / body.max(1), len);
                };
                let mut inner = Control {
                    cancel: ctl.cancel,
                    throttle: ctl.throttle,
                    progress: &mut progress,
                };
                http.multipart("POST", &url, &self.auth(), &parts, &mut inner)?
            };

            let lost = match answer(&response, meta, game.as_deref(), true)? {
                Answer::Done(outcome) => return Ok(outcome),
                Answer::WithoutGame => {
                    *game = None;
                    continue;
                }
                Answer::SizeMismatch => true,
                // Another request of this set is joining it: our earlier
                // try, whose answer was lost.
                Answer::Partial {
                    assembling: true, ..
                } if part == total => return Ok(UploadOutcome::Accepted),
                // The last chunk did not complete the set: the server lost
                // some (they are dropped after a day).
                Answer::Partial { .. } if part == total => true,
                Answer::Partial { received, .. } => received.is_some_and(|n| n < part),
            };
            if lost {
                if restarted {
                    return Err(UploadError::Transient {
                        message: "Fireshare n'a pas pu réassembler le fichier envoyé".to_owned(),
                        retry_after: None,
                    });
                }
                restarted = true;
                tracing::debug!(part, total, "chunk set lost or broken: restarting");
                resume.check_sum = random_hex();
                resume.confirmed = 0;
                part = 1;
                continue;
            }
            resume.confirmed = u32::try_from(part).expect("at most MAX_CHUNKS");
            part += 1;
        }
    }

    /// Asks `exists` until the server has the media, after each delay of
    /// `schedule` (the last one repeats), for `max` at most. Returns the full
    /// link.
    pub fn wait_link(
        &self,
        http: &Http,
        id: &str,
        image: bool,
        cancel: &AtomicBool,
        schedule: &[Duration],
        max: Duration,
    ) -> Result<String, UploadError> {
        let kind = if image { "image_id" } else { "video_id" };
        let url = self.url(&format!("/api/upload/token/exists?{kind}={id}"));
        let started = Instant::now();
        for i in 0.. {
            let delay = schedule
                .get(i)
                .or(schedule.last())
                .copied()
                .unwrap_or(Duration::from_secs(1));
            if started.elapsed() + delay > max {
                break;
            }
            if !sleep(delay, cancel) {
                return Err(UploadError::Cancelled);
            }
            match self.exists(http, &url, id, image) {
                Ok(Some(link)) => return Ok(link),
                Ok(None) => {}
                // A server briefly away: ask again at the next turn.
                Err(error) if error.is_transient() => {
                    tracing::debug!(%error, "exists failed, polling on");
                }
                Err(error) => return Err(error),
            }
        }
        let what = if image { "l'image" } else { "la vidéo" };
        Err(UploadError::Transient {
            message: format!("Fireshare n'a pas encore publié {what}"),
            retry_after: None,
        })
    }

    /// One `exists` request: the link once the server has the media.
    fn exists(
        &self,
        http: &Http,
        url: &str,
        id: &str,
        image: bool,
    ) -> Result<Option<String>, UploadError> {
        let response = http.get(url, &self.auth())?;
        if response.status == 404 {
            return Err(outdated(&response));
        }
        if response.status == 503 && image {
            return Err(images_refused(&response));
        }
        if let Some(error) = error_of(&response) {
            return Err(error);
        }
        let json: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
        if json.get("exists").and_then(Value::as_bool) != Some(true) {
            return Ok(None);
        }
        let link = match json.get("url").and_then(Value::as_str) {
            Some(url) if url.starts_with("http://") || url.starts_with("https://") => {
                url.to_owned()
            }
            Some(url) if url.starts_with('/') => format!("{}{url}", self.base),
            Some(url) if !url.is_empty() => format!("{}/{url}", self.base),
            _ => format!("{}/{}/{id}", self.base, if image { "i" } else { "w" }),
        };
        Ok(Some(link))
    }

    /// Makes video `id` public: opens a session with the account
    /// (`POST /api/login`) and sends `PUT /api/video/details/<id>`
    /// `{"private": false}` with its cookies. `http_login` should be a client
    /// of its own: the session lives only in this call.
    pub fn make_public(
        &self,
        http_login: &Http,
        user: &str,
        password: &str,
        id: &str,
    ) -> Result<(), PublicError> {
        let (cookie, secrets) = self.open_session(http_login, user, password)?;
        // The session goes by hand into the PUT: ureq keeps no cookie.
        let other = |error: UploadError| PublicError::Other(scrub(error, &secrets));
        let headers = [("Cookie".to_owned(), cookie)];
        let put = http_login
            .json(
                "PUT",
                &self.url(&format!("/api/video/details/{id}")),
                &headers,
                &serde_json::json!({ "private": false }),
            )
            .map_err(other)?;
        match error_of(&put) {
            Some(error) => Err(other(error)),
            None => Ok(()),
        }
    }

    /// Checks the account `user` (`POST /api/login`) and drops the session:
    /// the connection test of the settings. Same errors as
    /// [`Fireshare::make_public`].
    pub fn login(&self, http_login: &Http, user: &str, password: &str) -> Result<(), PublicError> {
        self.open_session(http_login, user, password).map(drop)
    }

    /// Opens a session with the account: its `Cookie` header, and the
    /// secrets every later error is masked with (the password, the cookies).
    fn open_session(
        &self,
        http_login: &Http,
        user: &str,
        password: &str,
    ) -> Result<(String, Vec<(String, String)>), PublicError> {
        let mut secrets = vec![("password".to_owned(), password.to_owned())];
        let other = |error: UploadError, secrets: &[(String, String)]| {
            PublicError::Other(scrub(error, secrets))
        };

        let body = serde_json::json!({ "username": user, "password": password });
        let login = http_login
            .json("POST", &self.url("/api/login"), &[], &body)
            .map_err(|e| other(e, &secrets))?;
        if login.status == 401 {
            return Err(PublicError::BadLogin);
        }
        if let Some(error) = error_of(&login) {
            return Err(other(error, &secrets));
        }
        let json: Value = serde_json::from_str(&login.body).unwrap_or(Value::Null);
        if json.get("mfa_required").and_then(Value::as_bool) == Some(true) {
            return Err(PublicError::Mfa);
        }

        let pairs: Vec<&str> = login
            .headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
            .filter_map(|(_, value)| value.split(';').next())
            .map(str::trim)
            .filter(|pair| pair.contains('='))
            .collect();
        if pairs.is_empty() {
            return Err(PublicError::Other(UploadError::Permanent {
                title: "Fireshare n'a pas ouvert de session".to_owned(),
                detail: format!(
                    "HTTP {}: the login answered without a session cookie",
                    login.status
                ),
            }));
        }
        let cookie = pairs.join("; ");
        for pair in &pairs {
            if let Some((_, value)) = pair.split_once('=') {
                secrets.push(("cookie".to_owned(), value.to_owned()));
            }
        }
        secrets.push(("cookie".to_owned(), cookie.clone()));
        Ok((cookie, secrets))
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    fn auth(&self) -> Vec<(String, String)> {
        vec![("Authorization".to_owned(), format!("Bearer {}", self.token))]
    }
}

/// Sorts the answer to an upload request.
fn answer(
    response: &Response,
    meta: &UploadMeta,
    game: Option<&str>,
    chunked: bool,
) -> Result<Answer, UploadError> {
    match response.status {
        409 => Ok(Answer::Done(UploadOutcome::Duplicate)),
        202 if chunked => {
            let json: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
            Ok(Answer::Partial {
                received: json.get("received").and_then(Value::as_u64),
                assembling: json.get("status").and_then(Value::as_str) == Some("assembling"),
            })
        }
        200..=299 => Ok(Answer::Done(UploadOutcome::Accepted)),
        404 => Err(outdated(response)),
        503 if meta.image => Err(images_refused(response)),
        400 if game.is_some_and(|game| unknown_game(&response.body, game)) => {
            tracing::debug!("game unknown to Fireshare: sending without it");
            Ok(Answer::WithoutGame)
        }
        500 if chunked && response.body.contains("File size mismatch") => Ok(Answer::SizeMismatch),
        _ => Err(error_of(response).expect("not a success")),
    }
}

/// Whether a 400 says the game is unknown.
fn unknown_game(body: &str, game: &str) -> bool {
    body.contains("unknown_game") || body.to_lowercase().contains(&game.to_lowercase())
}

/// The title, game and date fields.
fn meta_parts(meta: &UploadMeta, game: Option<&str>) -> Vec<Part> {
    let mut parts = vec![text("title", meta.title.clone())];
    if let Some(game) = game {
        parts.push(text("game", game.to_owned()));
    }
    parts.push(text("lastModified", meta.last_modified_ms.to_string()));
    parts
}

fn text(name: &str, value: String) -> Part {
    Part {
        name: name.to_owned(),
        value: PartValue::Text(value),
    }
}

fn error_of(response: &Response) -> Option<UploadError> {
    classify(
        response.status,
        response.header("retry-after"),
        &response.body,
    )
}

fn outdated(response: &Response) -> UploadError {
    UploadError::Permanent {
        title: "Mettez Fireshare à jour".to_owned(),
        detail: detail(response, "the upload-token routes are missing"),
    }
}

fn images_refused(response: &Response) -> UploadError {
    UploadError::Permanent {
        title: "Votre Fireshare n'accepte pas les images".to_owned(),
        detail: detail(response, "the server has no image folder"),
    }
}

/// `HTTP <status>: <body or explanation>`, cut to 300 characters.
fn detail(response: &Response, fallback: &str) -> String {
    let body = response.body.trim();
    let body = if body.is_empty() { fallback } else { body };
    let mut cut: String = body.chars().take(MAX_ERROR_BODY).collect();
    if cut.len() < body.len() {
        cut.pop();
        cut.push('…');
    }
    format!("HTTP {}: {cut}", response.status)
}

/// `error` with every secret of `secrets` masked.
fn scrub(error: UploadError, secrets: &[(String, String)]) -> UploadError {
    match error {
        UploadError::Transient {
            message,
            retry_after,
        } => UploadError::Transient {
            message: redact(&message, secrets),
            retry_after,
        },
        UploadError::Permanent { title, detail } => UploadError::Permanent {
            title: redact(&title, secrets),
            detail: redact(&detail, secrets),
        },
        UploadError::Cancelled => UploadError::Cancelled,
    }
}

/// `size` bytes of `path` from `offset`.
fn read_range(path: &Path, offset: u64, size: u64) -> Result<Vec<u8>, UploadError> {
    let read = || -> io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut data = vec![0u8; usize::try_from(size).map_err(io::Error::other)?];
        file.read_exact(&mut data)?;
        Ok(data)
    };
    read().map_err(|e| unreadable(path, &e))
}

fn unreadable(path: &Path, error: &io::Error) -> UploadError {
    UploadError::Permanent {
        title: "Fichier à envoyer illisible".to_owned(),
        detail: format!("{}: {error}", path.display()),
    }
}

/// Waits `delay`, looking at `cancel` every 100 ms at most. `false` when
/// cancelled.
fn sleep(delay: Duration, cancel: &AtomicBool) -> bool {
    let end = Instant::now() + delay;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let now = Instant::now();
        if now >= end {
            return true;
        }
        std::thread::sleep((end - now).min(Duration::from_millis(100)));
    }
}

/// 128 random bits in hex: a fresh name for a chunk set.
fn random_hex() -> String {
    // The keys of a `RandomState` are the randomness std offers.
    let random = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", random(), random())
}
