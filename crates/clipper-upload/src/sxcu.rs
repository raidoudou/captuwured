//! ShareX custom uploaders (`.sxcu`): the subset Captuwured runs, the
//! split of their secrets out of the saved file, and the upload itself.
//!
//! Supported (see <https://getsharex.com/docs/custom-uploader>):
//! - `RequestMethod` `POST` (the default) or `PUT`;
//! - `RequestURL` in `http` or `https`, `Parameters` added to its query;
//! - `Headers`; `Arguments` (strings, numbers, booleans or `null`);
//! - `Body` `MultipartFormData` (the default, with `FileFormName`) or
//!   `Binary` (without `Arguments`);
//! - `URL` and `ErrorMessage`: empty, `{response}` or `{json:path}`, and
//!   the pre-13.0 forms `$response$` and `$json:path$`. A path is made of
//!   names and `[index]`, as in `files[0].url`;
//! - `{filename}` in an argument value;
//! - `Version`, `ThumbnailURL` and `DeletionURL` are read and ignored,
//!   `DestinationType` must name `ImageUploader` or `FileUploader`,
//!   `ResponseType` (pre-13.0) must be `Text`.
//!
//! Everything else (other bodies, `RegexList`, `Data`, other syntax such as
//! `{regex:…}` or `{inputbox:…}`, unknown keys) is refused by
//! [`parse_sxcu`], with a French message that names it.
//!
//! Secrets: every header value, and every argument or query parameter whose
//! name holds `key`, `token`, `auth`, `secret`, `pass` or `hash` (any case),
//! is replaced by `{secret:<field>}` in the saved uploader ([`split_secrets`])
//! and put back before sending ([`fill_secrets`]). An upload error never
//! shows one of these values. The whole `RequestURL` may be a secret
//! (`{secret:<field>}`, nothing around it: the Discord webhook add-on), and
//! a Discord webhook address written as it is gets split so.

use std::fmt;
use std::path::Path;

use serde_json::{Map, Value};

use crate::http::http_status;
use crate::{Control, Http, Part, PartValue, Problem, UploadError, classify, mime_for, redact};

/// Largest `.sxcu` file read, in bytes.
pub const MAX_SXCU_BYTES: usize = 64 * 1024;

/// catbox.moe's limit: "Uploads up to 200 MB are allowed." (catbox.moe home
/// page, read on 2026-12-13; neither the FAQ nor the tools page give one).
pub const CATBOX_MAX_BYTES: u64 = 200 * 1000 * 1000;

/// Parts of a field name that make its value a secret.
const SECRET_WORDS: [&str; 6] = ["key", "token", "auth", "secret", "pass", "hash"];

/// Names of the ShareX syntax functions, current (`{name…}`) and pre-13.0
/// (`$name…$`).
const SHAREX_FUNCTIONS: [&str; 15] = [
    "response",
    "responseurl",
    "header",
    "json",
    "xml",
    "regex",
    "input",
    "filename",
    "random",
    "select",
    "inputbox",
    "outputbox",
    "base64",
    "prompt",
    "rnd",
];

/// Keys of a `.sxcu` this module knows.
const KNOWN_KEYS: [&str; 17] = [
    "Version",
    "Name",
    "DestinationType",
    "RequestMethod",
    "RequestURL",
    "Parameters",
    "Headers",
    "Body",
    "Arguments",
    "FileFormName",
    "URL",
    "ThumbnailURL",
    "DeletionURL",
    "ErrorMessage",
    "RegexList",
    "ResponseType",
    "Data",
];

/// A custom uploader, in the supported subset of `.sxcu`.
#[derive(Clone, PartialEq, Eq)]
pub struct Uploader {
    /// Shown to the user; also the name of its file and of its secrets.
    pub name: String,
    /// `POST` or `PUT`.
    pub method: String,
    /// With the `Parameters` already in its query.
    pub url: String,
    pub body: SxcuBody,
    /// Text fields sent before the file (multipart only), sorted by name.
    pub arguments: Vec<(String, String)>,
    /// Sorted by name.
    pub headers: Vec<(String, String)>,
    /// Where the link is in a successful response.
    pub link: LinkRule,
    /// Where the error message is in a failed response.
    pub error: Option<LinkRule>,
    /// Largest file the service takes, when known: bigger ones are refused
    /// before sending.
    pub max_bytes: Option<u64>,
}

/// The body of an upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SxcuBody {
    /// `multipart/form-data`, the file in the field `file_field`.
    Multipart { file_field: String },
    /// The file itself.
    Binary,
}

/// Where a value is in a response body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkRule {
    /// The whole body, trimmed.
    Body,
    /// A JSON value; a segment is an object key or an array index.
    Json(Vec<String>),
}

impl fmt::Debug for Uploader {
    /// Shows the uploader with its secrets replaced by their placeholders.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (public, _) = split_secrets(self);
        f.debug_struct("Uploader")
            .field("name", &public.name)
            .field("method", &public.method)
            .field("url", &public.url)
            .field("body", &public.body)
            .field("arguments", &public.arguments)
            .field("headers", &public.headers)
            .field("link", &public.link)
            .field("error", &public.error)
            .field("max_bytes", &public.max_bytes)
            .finish()
    }
}

/// The catbox.moe uploader, built in: anonymous (`userhash` empty), the link
/// is the body.
pub fn catbox() -> Uploader {
    Uploader {
        name: "catbox.moe".to_owned(),
        method: "POST".to_owned(),
        url: "https://catbox.moe/user/api.php".to_owned(),
        body: SxcuBody::Multipart {
            file_field: "fileToUpload".to_owned(),
        },
        arguments: vec![
            ("reqtype".to_owned(), "fileupload".to_owned()),
            ("userhash".to_owned(), String::new()),
        ],
        headers: Vec::new(),
        link: LinkRule::Body,
        error: None,
        max_bytes: Some(CATBOX_MAX_BYTES),
    }
}

/// Most files of a catbox.moe album: "Max 500 files per album" (catbox.moe
/// tools page, `createalbum`).
pub const CATBOX_ALBUM_MAX: usize = 500;

/// The catbox.moe file name of `link` (`https://files.catbox.moe/ab12cd.mp4`
/// gives `ab12cd.mp4`), when it is a link of catbox.moe.
pub fn catbox_file(link: &str) -> Option<&str> {
    let name = link.strip_prefix("https://files.catbox.moe/")?;
    let valid = !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-');
    valid.then_some(name)
}

/// Makes an anonymous catbox.moe album of `files` (catbox.moe file names,
/// [`catbox_file`]) titled `title`, with the API at `url` (that of
/// [`catbox`]), and returns its link. Anonymous: it can never be changed
/// nor deleted afterwards.
pub fn catbox_album(
    http: &Http,
    url: &str,
    files: &[String],
    title: &str,
    ctl: &mut Control,
) -> Result<String, UploadError> {
    let catbox = catbox();
    let text = |name: &str, value: String| Part {
        name: name.to_owned(),
        value: PartValue::Text(value),
    };
    let parts = [
        text("reqtype", "createalbum".to_owned()),
        text("userhash", String::new()),
        text("title", title.to_owned()),
        text("desc", String::new()),
        text("files", files.join(" ")),
    ];
    let response = http.multipart(&catbox.method, url, &[], &parts, ctl)?;
    if let Some(error) = classify(
        response.status,
        response.header("retry-after"),
        &response.body,
    ) {
        return Err(error);
    }
    extract_link(&LinkRule::Body, &response.body).ok_or_else(|| {
        UploadError::Permanent(Problem::NoLink {
            uploader: catbox.name.clone(),
            status: http_status(response.status, &response.body),
        })
    })
}

/// Why a `.sxcu` is refused, or an uploader cannot be filled; the app
/// tells the user. The keys, values and names it carries are shown as
/// they are (never a secret: a value is never named, only its key).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SxcuError {
    /// Larger than [`MAX_SXCU_BYTES`].
    #[error(".sxcu file too large (over 64 KiB)")]
    TooLarge,
    /// Not JSON: where the reader stopped.
    #[error("invalid .sxcu file (unreadable JSON at line {line}, column {column})")]
    Json { line: usize, column: usize },
    /// JSON, but not an object.
    #[error("invalid .sxcu file (JSON: an object is expected)")]
    NotAnObject,
    /// A key this module does not know.
    #[error(".sxcu key not supported: {0}")]
    UnknownKey(String),
    /// A `DestinationType` with neither `ImageUploader` nor `FileUploader`.
    #[error("DestinationType not supported: {0} (ImageUploader or FileUploader expected)")]
    DestinationType(String),
    /// A pre-13.0 `ResponseType` other than `Text`.
    #[error("ResponseType not supported: {0}")]
    ResponseType(String),
    /// A `RegexList` that is not empty.
    #[error("RegexList not supported (regular expressions)")]
    RegexList,
    /// Neither `POST` nor `PUT`.
    #[error("RequestMethod not supported: {0} (POST or PUT expected)")]
    Method(String),
    #[error("RequestURL is missing (the upload address)")]
    NoUrl,
    /// Credentials in the address (`user:pass@`): shown without them nor
    /// its query.
    #[error(
        "invalid RequestURL: {0} (credentials in the address are not supported, put them in a header)"
    )]
    UrlCredentials(String),
    /// Not `http(s)://` with a host: shown without its query.
    #[error("invalid RequestURL: {0} (http or https expected)")]
    UrlScheme(String),
    /// A ShareX function other than `{filename}` in an argument: where, and
    /// the function alone (the value may be a secret).
    #[error("ShareX syntax not supported in {at}: {token}")]
    Syntax { at: String, token: String },
    #[error("FileFormName is missing (the field of the file)")]
    NoFileField,
    /// Neither `MultipartFormData` nor `Binary`.
    #[error("Body not supported: {0} (MultipartFormData or Binary expected)")]
    Body(String),
    /// A `Data` body (JSON or XML).
    #[error("Data not supported (JSON or XML body)")]
    Data,
    #[error("Arguments not supported with Body: Binary")]
    ArgumentsWithBinary,
    /// `URL` or `ErrorMessage` (`key`) other than `{response}` or
    /// `{json:path}`.
    #[error("{key} not supported: {text} (only {{response}} and {{json:path}} are supported)")]
    Rule { key: String, text: String },
    /// A key that should hold a text.
    #[error("invalid {0} (text expected)")]
    NotText(String),
    /// A key that should hold an object.
    #[error("invalid {0} (object expected)")]
    NotAnObjectKey(String),
    /// A `Name` that cannot be a file name.
    #[error("invalid Name: {0} (64 characters at most, without \\ / : * ? \" < > | {{ }})")]
    Name(String),
    /// A `{secret:<field>}` without a value in the Credential Manager.
    #[error("secret missing for the uploader {uploader}: {field}")]
    SecretMissing { uploader: String, field: String },
}

/// Reads a `.sxcu`. The error names what is not supported.
pub fn parse_sxcu(text: &str) -> Result<Uploader, SxcuError> {
    if text.len() > MAX_SXCU_BYTES {
        return Err(SxcuError::TooLarge);
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let root: Value = serde_json::from_str(text).map_err(|e: serde_json::Error| {
        // Where, from the error itself: its text stays in the log.
        SxcuError::Json {
            line: e.line(),
            column: e.column(),
        }
    })?;
    let Value::Object(root) = root else {
        return Err(SxcuError::NotAnObject);
    };
    if let Some(key) = root.keys().find(|k| !KNOWN_KEYS.contains(&k.as_str())) {
        return Err(SxcuError::UnknownKey(key.clone()));
    }

    if let Some(kind) = string(&root, "DestinationType")? {
        let fits = kind
            .split(',')
            .map(str::trim)
            .any(|k| k == "ImageUploader" || k == "FileUploader");
        if !fits {
            return Err(SxcuError::DestinationType(kind));
        }
    }
    if let Some(kind) = string(&root, "ResponseType")?
        && kind != "Text"
    {
        return Err(SxcuError::ResponseType(kind));
    }
    if let Some(Value::Array(list)) = root.get("RegexList")
        && !list.is_empty()
    {
        return Err(SxcuError::RegexList);
    }

    let method = string(&root, "RequestMethod")?
        .unwrap_or_else(|| "POST".to_owned())
        .to_ascii_uppercase();
    if method != "POST" && method != "PUT" {
        return Err(SxcuError::Method(method));
    }

    let mut url = string(&root, "RequestURL")?
        .map(|u| u.trim().to_owned())
        .filter(|u| !u.is_empty())
        .ok_or(SxcuError::NoUrl)?;
    // A whole address kept as a secret (`{secret:<field>}`): checked once
    // filled ([`fill_secrets`]). Nothing may be added to it.
    let secret_url = is_placeholder(&url);
    if secret_url {
        if root.get("Parameters").is_some_and(|p| !p.is_null()) {
            return Err(SxcuError::UrlScheme(url));
        }
    } else {
        check_url(&url)?;
        // A secret of the query is fine (`split_secrets` writes them); one
        // inside the address itself is not.
        if url
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .contains("{secret:")
        {
            return Err(SxcuError::UrlScheme(shown_url(&url)));
        }
        refuse_syntax("RequestURL", &url, false)?;
    }
    for (name, value) in pairs(&root, "Parameters")? {
        refuse_syntax("Parameters", &name, false)?;
        refuse_syntax(&format!("Parameters.{name}"), &value, false)?;
        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str(&encode(&name));
        url.push('=');
        url.push_str(&encode(&value));
    }

    let body = match string(&root, "Body")?.as_deref() {
        None | Some("MultipartFormData") => {
            let file_field = string(&root, "FileFormName")?
                .filter(|f| !f.trim().is_empty())
                .ok_or(SxcuError::NoFileField)?;
            refuse_syntax("FileFormName", &file_field, false)?;
            SxcuBody::Multipart { file_field }
        }
        Some("Binary") => SxcuBody::Binary,
        Some(other) => return Err(SxcuError::Body(other.to_owned())),
    };
    if let Some(data) = root.get("Data")
        && !data.is_null()
        && data.as_str() != Some("")
    {
        return Err(SxcuError::Data);
    }

    let headers = pairs(&root, "Headers")?;
    for (name, value) in &headers {
        refuse_syntax("Headers", name, false)?;
        refuse_syntax(&format!("Headers.{name}"), value, false)?;
    }
    let arguments = pairs(&root, "Arguments")?;
    for (name, value) in &arguments {
        refuse_syntax("Arguments", name, false)?;
        refuse_syntax(&format!("Arguments.{name}"), value, true)?;
    }
    if body == SxcuBody::Binary && !arguments.is_empty() {
        return Err(SxcuError::ArgumentsWithBinary);
    }

    let link =
        rule("URL", string(&root, "URL")?.as_deref().unwrap_or(""))?.unwrap_or(LinkRule::Body);
    let error = rule(
        "ErrorMessage",
        string(&root, "ErrorMessage")?.as_deref().unwrap_or(""),
    )?;

    let name = match string(&root, "Name")?.map(|n| n.trim().to_owned()) {
        Some(name) if !name.is_empty() => name,
        _ if secret_url => return Err(SxcuError::UrlScheme(url)),
        _ => host(&url).to_owned(),
    };
    check_name(&name)?;

    Ok(Uploader {
        name,
        method,
        url,
        body,
        arguments,
        headers,
        link,
        error,
        max_bytes: None,
    })
}

/// The uploader with its secrets replaced by `{secret:<field>}`, and the
/// secrets as `(field, value)`. Empty values and placeholders stay as they
/// are. Two fields of the same name and different values get ` (2)`, ` (3)`…
pub fn split_secrets(u: &Uploader) -> (Uploader, Vec<(String, String)>) {
    let mut secrets: Vec<(String, String)> = Vec::new();
    let mut keep = |name: &str, value: &str| -> String {
        if value.is_empty() || is_placeholder(value) {
            return value.to_owned();
        }
        let mut field = name.to_owned();
        let mut n = 1;
        loop {
            match secrets.iter().find(|(f, _)| *f == field) {
                Some((_, v)) if v == value => break,
                Some(_) => {
                    n += 1;
                    field = format!("{name} ({n})");
                }
                None => {
                    secrets.push((field.clone(), value.to_owned()));
                    break;
                }
            }
        }
        placeholder(&field)
    };

    let mut public = u.clone();
    if is_discord_webhook(&u.url) {
        // Its token is in the path: the whole address is the secret.
        public.url = keep(DISCORD_WEBHOOK_FIELD, &u.url);
        for (name, value) in &mut public.headers {
            *value = keep(name, value);
        }
        for (name, value) in &mut public.arguments {
            if is_secret_name(name) {
                *value = keep(name, value);
            }
        }
        return (public, secrets);
    }
    for (name, value) in &mut public.headers {
        *value = keep(name, value);
    }
    for (name, value) in &mut public.arguments {
        if is_secret_name(name) {
            *value = keep(name, value);
        }
    }
    public.url = map_query(&u.url, |name, value| {
        if is_secret_name(&decode(name)) {
            keep(&decode(name), value)
        } else {
            value.to_owned()
        }
    });
    (public, secrets)
}

/// The uploader with every `{secret:<field>}` replaced by `get(field)`. The
/// error names the missing field.
pub fn fill_secrets(
    u: &Uploader,
    get: &dyn Fn(&str) -> Option<String>,
) -> Result<Uploader, SxcuError> {
    let missing = |field: &str| SxcuError::SecretMissing {
        uploader: u.name.clone(),
        field: field.to_owned(),
    };
    let fill = |value: &str| -> Result<String, SxcuError> {
        match field_of(value) {
            Some(field) => get(field).ok_or_else(|| missing(field)),
            None => Ok(value.to_owned()),
        }
    };
    let mut filled = u.clone();
    for (_, value) in filled.headers.iter_mut().chain(filled.arguments.iter_mut()) {
        *value = fill(value)?;
    }
    if let Some(field) = field_of(&u.url) {
        let url = get(field).ok_or_else(|| missing(field))?.trim().to_owned();
        // Never shown: the whole address is the secret.
        check_url(&url).map_err(|_| SxcuError::UrlScheme(placeholder(field)))?;
        filled.url = url;
        return Ok(filled);
    }
    let mut error = None;
    filled.url = map_query(&u.url, |_, value| match fill(value) {
        Ok(v) => v,
        Err(e) => {
            error.get_or_insert(e);
            value.to_owned()
        }
    });
    match error {
        Some(e) => Err(e),
        None => Ok(filled),
    }
}

/// The uploader as a `.sxcu`, to save it. Call it on the output of
/// [`split_secrets`]: it writes the values as they are.
pub fn to_sxcu(u: &Uploader) -> String {
    let object = |list: &[(String, String)]| {
        Value::Object(
            list.iter()
                .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                .collect(),
        )
    };
    let mut root = Map::new();
    root.insert("Version".into(), "18.0.2".into());
    root.insert("Name".into(), u.name.clone().into());
    root.insert(
        "DestinationType".into(),
        "ImageUploader, FileUploader".into(),
    );
    root.insert("RequestMethod".into(), u.method.clone().into());
    root.insert("RequestURL".into(), u.url.clone().into());
    if !u.headers.is_empty() {
        root.insert("Headers".into(), object(&u.headers));
    }
    match &u.body {
        SxcuBody::Multipart { file_field } => {
            root.insert("Body".into(), "MultipartFormData".into());
            root.insert("FileFormName".into(), file_field.clone().into());
        }
        SxcuBody::Binary => {
            root.insert("Body".into(), "Binary".into());
        }
    }
    if !u.arguments.is_empty() {
        root.insert("Arguments".into(), object(&u.arguments));
    }
    root.insert("URL".into(), rule_text(&u.link).into());
    if let Some(error) = &u.error {
        root.insert("ErrorMessage".into(), rule_text(error).into());
    }
    serde_json::to_string_pretty(&Value::Object(root)).expect("a JSON object serializes")
}

/// The link `rule` points at in `body`, if it is one (starts with `http`, no
/// blank inside).
pub fn extract_link(rule: &LinkRule, body: &str) -> Option<String> {
    extract(rule, body)
        .filter(|link| link.starts_with("http") && !link.chars().any(char::is_whitespace))
}

/// Sends `file` with the uploader `u`, its secrets filled
/// ([`fill_secrets`]), and returns the link.
///
/// A file over `max_bytes`, or a secret left unfilled, is refused before
/// anything is sent. No error shows a header value, nor the value of a
/// secret argument or query parameter.
pub fn upload(
    u: &Uploader,
    http: &Http,
    file: &Path,
    ctl: &mut Control,
) -> Result<String, UploadError> {
    let secrets = secret_values(u);
    run(u, http, file, ctl, &secrets).map_err(|e| redact_error(e, &secrets))
}

fn run(
    u: &Uploader,
    http: &Http,
    file: &Path,
    ctl: &mut Control,
    secrets: &[(String, String)],
) -> Result<String, UploadError> {
    let unfilled = u
        .headers
        .iter()
        .chain(&u.arguments)
        .filter_map(|(_, v)| field_of(v))
        .chain(query(&u.url).filter_map(|(_, v)| field_of(v)))
        .next();
    if let Some(field) = unfilled {
        return Err(UploadError::Permanent(Problem::SecretMissing {
            uploader: u.name.clone(),
            field: field.to_owned(),
        }));
    }

    let len = std::fs::metadata(file)
        .map_err(|e| {
            let logged = std::io::Error::new(e.kind(), format!("{}: {e}", file.display()));
            crate::http::unreadable(&logged)
        })?
        .len();
    if let Some(max) = u.max_bytes
        && len > max
    {
        return Err(UploadError::Permanent(Problem::TooLargeFor {
            uploader: u.name.clone(),
            size: len,
            max,
        }));
    }

    let file_name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let response = match &u.body {
        SxcuBody::Multipart { file_field } => {
            let mut parts: Vec<Part> = u
                .arguments
                .iter()
                .map(|(name, value)| Part {
                    name: name.clone(),
                    value: PartValue::Text(value.replace("{filename}", &file_name)),
                })
                .collect();
            parts.push(Part {
                name: file_field.clone(),
                value: PartValue::File {
                    path: file.to_path_buf(),
                    file_name: file_name.clone(),
                    mime: mime_for(file),
                },
            });
            http.multipart(&u.method, &u.url, &u.headers, &parts, ctl)?
        }
        SxcuBody::Binary => http.binary(&u.method, &u.url, &u.headers, file, ctl)?,
    };

    // Masked before any cut, so that no part of a secret is left.
    let message = || {
        let found = u
            .error
            .as_ref()
            .and_then(|rule| extract(rule, &response.body))
            .unwrap_or_else(|| response.body.clone());
        redact(&found, secrets)
    };
    if let Some(error) = classify(response.status, response.header("retry-after"), &message()) {
        return Err(error);
    }
    extract_link(&u.link, &response.body).ok_or_else(|| {
        UploadError::Permanent(Problem::NoLink {
            uploader: u.name.clone(),
            status: http_status(response.status, &message()),
        })
    })
}

/// The value `rule` points at in `body`, trimmed, if any and not empty.
fn extract(rule: &LinkRule, body: &str) -> Option<String> {
    let found = match rule {
        LinkRule::Body => body.trim().to_owned(),
        LinkRule::Json(path) => {
            let root: Value = serde_json::from_str(body).ok()?;
            let mut at = &root;
            for segment in path {
                at = match at {
                    Value::Object(map) => map.get(segment)?,
                    Value::Array(list) => list.get(segment.parse::<usize>().ok()?)?,
                    _ => return None,
                };
            }
            match at {
                Value::String(s) => s.trim().to_owned(),
                Value::Null => return None,
                other => other.to_string(),
            }
        }
    };
    (!found.is_empty()).then_some(found)
}

/// The secrets of `u` as named pairs for [`redact`]: every header, the
/// secret arguments, and the secret query parameters as sent and decoded.
fn secret_values(u: &Uploader) -> Vec<(String, String)> {
    let mut out = u.headers.clone();
    out.extend(
        u.arguments
            .iter()
            .filter(|(name, _)| is_secret_name(name))
            .cloned(),
    );
    for (name, value) in query(&u.url) {
        if is_secret_name(&decode(name)) {
            out.push((name.to_owned(), value.to_owned()));
            out.push((name.to_owned(), decode(value)));
        }
    }
    out
}

/// `error` with the `secrets` masked in every text.
fn redact_error(error: UploadError, secrets: &[(String, String)]) -> UploadError {
    error.redacted(secrets)
}

/// Reads `URL` or `ErrorMessage`: `None` when empty.
fn rule(key: &str, text: &str) -> Result<Option<LinkRule>, SxcuError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if text == "{response}" || text == "$response$" {
        return Ok(Some(LinkRule::Body));
    }
    let path = text
        .strip_prefix("{json:")
        .and_then(|p| p.strip_suffix('}'))
        .or_else(|| {
            text.strip_prefix("$json:")
                .and_then(|p| p.strip_suffix('$'))
        });
    let refused = || SxcuError::Rule {
        key: key.to_owned(),
        text: text.to_owned(),
    };
    let path = path.ok_or_else(refused)?;
    json_path(path)
        .map(|p| Some(LinkRule::Json(p)))
        .ok_or_else(refused)
}

/// `files[0].url` as `["files", "0", "url"]`; a leading `$.` is allowed.
fn json_path(path: &str) -> Option<Vec<String>> {
    let path = path.trim();
    let path = path
        .strip_prefix("$.")
        .or_else(|| path.strip_prefix('$'))
        .unwrap_or(path);
    let mut out = Vec::new();
    for part in path.split('.') {
        let (name, mut rest) = part.split_at(part.find('[').unwrap_or(part.len()));
        let mut produced = false;
        if !name.is_empty() {
            if !name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
            {
                return None;
            }
            out.push(name.to_owned());
            produced = true;
        }
        while let Some(inner) = rest.strip_prefix('[') {
            let end = inner.find(']')?;
            let index = &inner[..end];
            if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            out.push(index.to_owned());
            produced = true;
            rest = &inner[end + 1..];
        }
        if !rest.is_empty() || !produced {
            return None;
        }
    }
    Some(out)
}

/// The text of a rule, in the current syntax.
fn rule_text(rule: &LinkRule) -> String {
    match rule {
        LinkRule::Body => "{response}".to_owned(),
        LinkRule::Json(path) => {
            let mut text = String::new();
            for segment in path {
                if !segment.is_empty() && segment.chars().all(|c| c.is_ascii_digit()) {
                    text.push_str(&format!("[{segment}]"));
                } else {
                    if !text.is_empty() {
                        text.push('.');
                    }
                    text.push_str(segment);
                }
            }
            format!("{{json:{text}}}")
        }
    }
}

/// A string key of the root, `None` when absent or `null`.
fn string(root: &Map<String, Value>, key: &str) -> Result<Option<String>, SxcuError> {
    match root.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(SxcuError::NotText(key.to_owned())),
    }
}

/// An object of texts, sorted by name; `null` values are empty texts.
fn pairs(root: &Map<String, Value>, key: &str) -> Result<Vec<(String, String)>, SxcuError> {
    let map = match root.get(key) {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Object(map)) => map,
        Some(_) => return Err(SxcuError::NotAnObjectKey(key.to_owned())),
    };
    let mut out = Vec::new();
    for (name, value) in map {
        let value = match value {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => return Err(SxcuError::NotText(format!("{key}.{name}"))),
        };
        out.push((name.clone(), value));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Refuses the ShareX syntax in `value` (the field `at`), but `{filename}`
/// when `filename` is allowed. Only the function is named in the error: the
/// value may be a secret.
fn refuse_syntax(at: &str, value: &str, filename: bool) -> Result<(), SxcuError> {
    for (i, c) in value.char_indices() {
        if c != '{' && c != '$' {
            continue;
        }
        let rest = &value[i + 1..];
        let end = rest
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(rest.len());
        let name = rest[..end].to_ascii_lowercase();
        if !SHAREX_FUNCTIONS.contains(&name.as_str()) {
            continue;
        }
        let next = rest[end..].chars().next();
        let (close, simple) = if c == '{' { ('}', "{") } else { ('$', "$") };
        let token = match next {
            Some(n) if n == close => format!("{simple}{name}{close}"),
            Some(':') | Some('|') => format!("{simple}{name}:…{close}"),
            _ => continue,
        };
        if filename && token == "{filename}" {
            continue;
        }
        return Err(SxcuError::Syntax {
            at: at.to_owned(),
            token,
        });
    }
    Ok(())
}

/// Refuses a name that cannot be a file name or a secret target.
fn check_name(name: &str) -> Result<(), SxcuError> {
    let bad = name.chars().count() > 64
        || name.starts_with('.')
        || name.ends_with('.')
        || name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|{}".contains(c));
    if bad {
        return Err(SxcuError::Name(name.to_owned()));
    }
    Ok(())
}

/// The authority of an address (`user:pass@host:port`), scheme or not.
fn authority(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or_default()
}

/// The host of an `http(s)://` address.
fn host(url: &str) -> &str {
    let authority = authority(url).rsplit('@').next().unwrap_or_default();
    authority.split(':').next().unwrap_or_default()
}

/// The secret field of a Discord webhook address.
const DISCORD_WEBHOOK_FIELD: &str = "webhook_url";

/// Whether `url` is a Discord webhook (`https://[ptb.|canary.]discord[app].com/api/webhooks/…`).
fn is_discord_webhook(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let host = host
        .strip_prefix("ptb.")
        .or_else(|| host.strip_prefix("canary."))
        .unwrap_or(&host);
    matches!(host, "discord.com" | "discordapp.com")
        && rest[rest.find('/').unwrap_or(rest.len())..].starts_with("/api/webhooks/")
}

/// An upload address: `http(s)://` with a host and no userinfo. The
/// refusals name it without its query nor its userinfo: both may hold a
/// secret.
fn check_url(url: &str) -> Result<(), SxcuError> {
    if authority(url).contains('@') {
        return Err(SxcuError::UrlCredentials(shown_url(url)));
    }
    if !(url.starts_with("https://") || url.starts_with("http://")) || host(url).is_empty() {
        return Err(SxcuError::UrlScheme(shown_url(url)));
    }
    Ok(())
}

/// `url` safe to show: without its query, fragment and userinfo.
fn shown_url(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    let (scheme, rest) = match url.split_once("://") {
        Some((scheme, rest)) => (format!("{scheme}://"), rest),
        None => (String::new(), url),
    };
    let end = rest.find('/').unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    let authority = authority.rsplit('@').next().unwrap_or_default();
    format!("{scheme}{authority}{path}")
}

fn is_secret_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    SECRET_WORDS.iter().any(|w| name.contains(w))
}

fn placeholder(field: &str) -> String {
    format!("{{secret:{field}}}")
}

fn is_placeholder(value: &str) -> bool {
    field_of(value).is_some()
}

/// The field of a `{secret:<field>}` placeholder.
fn field_of(value: &str) -> Option<&str> {
    value.strip_prefix("{secret:")?.strip_suffix('}')
}

/// The `name=value` pairs of the query of `url`, as written.
fn query(url: &str) -> impl Iterator<Item = (&str, &str)> {
    let query = url
        .split('#')
        .next()
        .unwrap_or_default()
        .split_once('?')
        .map_or("", |(_, q)| q);
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| p.split_once('=').unwrap_or((p, "")))
}

/// `url` with each query value replaced by `f(name, value)`, as written.
fn map_query(url: &str, mut f: impl FnMut(&str, &str) -> String) -> String {
    let (head, fragment) = match url.split_once('#') {
        Some((h, frag)) => (h, Some(frag)),
        None => (url, None),
    };
    let Some((base, query)) = head.split_once('?') else {
        return url.to_owned();
    };
    let query: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => format!("{name}={}", f(name, value)),
            None => pair.to_owned(),
        })
        .collect();
    let mut out = format!("{base}?{}", query.join("&"));
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

/// Percent-encoding of a query component: all but the unreserved bytes.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `%XX` and `+` decoded; invalid sequences kept as they are.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = |b: u8| (b as char).to_digit(16);
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        i += 3;
                        continue;
                    }
                    _ => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
