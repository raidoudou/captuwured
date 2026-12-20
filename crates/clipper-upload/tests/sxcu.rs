//! ShareX custom uploaders (`.sxcu`) of `clipper-upload`, against the
//! scripted local server: nothing here reaches the Internet.

#[path = "common/server.rs"]
mod server;

#[path = "common/multipart.rs"]
mod multipart;

use std::collections::HashMap;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use clipper_upload::sxcu::{
    LinkRule, SxcuBody, SxcuError, Uploader, catbox, catbox_album, catbox_file, extract_link,
    fill_secrets, parse_sxcu, split_secrets, to_sxcu, upload,
};
use clipper_upload::{Control, Http, Problem, Throttle, UploadError};
use multipart::{field, fields, text};
use server::{Reply, Server};

/// The `.sxcu` catbox.moe offers on https://catbox.moe/tools.php (ShareX
/// 11.5 and later), verbatim.
const CATBOX_SXCU: &str = r#"{
  "Version": "18.0.2",
  "DestinationType": "ImageUploader, TextUploader, FileUploader",
  "RequestMethod": "POST",
  "RequestURL": "https://catbox.moe/user/api.php",
  "Body": "MultipartFormData",
  "Arguments": {
    "userhash": null,
    "reqtype": "fileupload"
  },
  "FileFormName": "fileToUpload"
}"#;

/// A Zipline uploader as Zipline generates it.
const ZIPLINE_SXCU: &str = r#"{
  "Version": "16.1.0",
  "Name": "Zipline",
  "DestinationType": "ImageUploader, FileUploader",
  "RequestMethod": "POST",
  "RequestURL": "https://zipline.example.com/api/upload",
  "Headers": {
    "Authorization": "zipline-token-0123456789",
    "Format": "random"
  },
  "URL": "{json:files[0].url}",
  "Body": "MultipartFormData",
  "FileFormName": "file"
}"#;

fn http() -> Http {
    Http::new(Duration::from_secs(10))
}

fn sample_file(dir: &Path, name: &str, len: usize) -> (PathBuf, Vec<u8>) {
    let data: Vec<u8> = (0..len).map(|i| ((i * 31 + i / 251) % 256) as u8).collect();
    let path = dir.join(name);
    std::fs::File::create(&path)
        .unwrap()
        .write_all(&data)
        .unwrap();
    (path, data)
}

/// Runs `f` with a fresh [`Control`] (no cancel, no cap).
fn with_ctl<T>(f: impl FnOnce(&mut Control) -> T) -> T {
    let cancel = AtomicBool::new(false);
    let throttle = Throttle::new();
    let mut progress = |_: u64, _: u64| {};
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };
    f(&mut ctl)
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// An uploader sending to `url`, multipart, link in the body.
fn local(url: &str) -> Uploader {
    Uploader {
        name: "local".to_owned(),
        method: "POST".to_owned(),
        url: url.to_owned(),
        body: SxcuBody::Multipart {
            file_field: "file".to_owned(),
        },
        arguments: Vec::new(),
        headers: Vec::new(),
        link: LinkRule::Body,
        error: None,
        max_bytes: None,
    }
}

fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

#[test]
fn catbox_template_parses_and_round_trips() {
    let builtin = catbox();
    assert_eq!(builtin.name, "catbox.moe");
    assert_eq!(builtin.method, "POST");
    assert_eq!(builtin.url, "https://catbox.moe/user/api.php");
    assert_eq!(
        builtin.body,
        SxcuBody::Multipart {
            file_field: "fileToUpload".to_owned()
        }
    );
    assert_eq!(
        builtin.arguments,
        pairs(&[("reqtype", "fileupload"), ("userhash", "")])
    );
    assert!(builtin.headers.is_empty());
    assert_eq!(builtin.link, LinkRule::Body);
    assert_eq!(builtin.error, None);
    // "Uploads up to 200 MB are allowed." (catbox.moe home page).
    assert_eq!(builtin.max_bytes, Some(200 * 1000 * 1000));

    // catbox's own file gives the same uploader, but for the size limit,
    // which no .sxcu carries.
    let parsed = parse_sxcu(CATBOX_SXCU).unwrap();
    assert_eq!(
        parsed,
        Uploader {
            max_bytes: None,
            ..builtin.clone()
        }
    );

    // Written and read back, nothing changes; no secret to split.
    let (public, secrets) = split_secrets(&builtin);
    assert!(secrets.is_empty());
    assert_eq!(public, builtin);
    let text = to_sxcu(&builtin);
    assert_eq!(
        parse_sxcu(&text).unwrap(),
        Uploader {
            max_bytes: None,
            ..builtin
        }
    );
}

#[test]
fn supported_fields_parse() {
    let u = parse_sxcu(ZIPLINE_SXCU).unwrap();
    assert_eq!(u.name, "Zipline");
    assert_eq!(u.method, "POST");
    assert_eq!(u.url, "https://zipline.example.com/api/upload");
    assert_eq!(
        u.body,
        SxcuBody::Multipart {
            file_field: "file".to_owned()
        }
    );
    assert_eq!(
        u.headers,
        pairs(&[
            ("Authorization", "zipline-token-0123456789"),
            ("Format", "random")
        ])
    );
    assert!(u.arguments.is_empty());
    assert_eq!(
        u.link,
        LinkRule::Json(vec!["files".into(), "0".into(), "url".into()])
    );
    assert_eq!(u.max_bytes, None);

    // A binary PUT, query parameters, the old `$json:…$` syntax, an error
    // rule, a BOM, and `{filename}` in an argument.
    let other = parse_sxcu(
        "\u{feff}{
          \"RequestMethod\": \"put\",
          \"RequestURL\": \"https://files.example.org/up\",
          \"Parameters\": { \"dir\": \"clips & more\" },
          \"Body\": \"Binary\",
          \"URL\": \"$json:data.link$\",
          \"ErrorMessage\": \"{json:error.message}\",
          \"ResponseType\": \"Text\"
        }",
    )
    .unwrap();
    // Without a name, the host of the address.
    assert_eq!(other.name, "files.example.org");
    assert_eq!(other.method, "PUT");
    assert_eq!(
        other.url,
        "https://files.example.org/up?dir=clips%20%26%20more"
    );
    assert_eq!(other.body, SxcuBody::Binary);
    assert_eq!(
        other.link,
        LinkRule::Json(vec!["data".into(), "link".into()])
    );
    assert_eq!(
        other.error,
        Some(LinkRule::Json(vec!["error".into(), "message".into()]))
    );

    let named = parse_sxcu(
        r#"{"RequestURL": "https://x.example/api", "FileFormName": "f",
            "Arguments": {"name": "{filename}"}, "URL": "$response$"}"#,
    )
    .unwrap();
    assert_eq!(named.method, "POST");
    assert_eq!(named.arguments, pairs(&[("name", "{filename}")]));
    assert_eq!(named.link, LinkRule::Body);

    // Written and read back, nothing changes.
    for u in [u, other, named] {
        assert_eq!(parse_sxcu(&to_sxcu(&u)).unwrap(), u);
    }
}

#[test]
fn unsupported_features_are_refused_with_the_reason() {
    let with = |extra: &str| {
        format!(r#"{{"RequestURL": "https://x.example/api", "FileFormName": "file", {extra}}}"#)
    };
    let cases: Vec<(String, &str)> = vec![
        (with(r#""Body": "JSON", "Data": "{}""#), "JSON"),
        (with(r#""Body": "FormURLEncoded""#), "FormURLEncoded"),
        (
            with(r#""RegexList": ["url\":\"(.+?)\""], "URL": "$regex:1,1$""#),
            "RegexList",
        ),
        (with(r#""URL": "{regex:href=\"(.+)\"|1}""#), "{regex:"),
        (
            with(r#""URL": "https://x.example/{response}""#),
            "https://x.example/{response}",
        ),
        (with(r#""RequestMethod": "GET""#), "GET"),
        (
            with(r#""Headers": {"X-Name": "{inputbox:Nom}"}"#),
            "{inputbox:",
        ),
        (with(r#""Arguments": {"n": "$filename$"}"#), "$filename$"),
        (
            with(r#""ResponseType": "RedirectionURL""#),
            "RedirectionURL",
        ),
        (with(r#""DestinationType": "URLShortener""#), "URLShortener"),
        (with(r#""Surprise": 1"#), "Surprise"),
        (
            r#"{"RequestURL": "ftp://x.example/api", "FileFormName": "file"}"#.to_owned(),
            "ftp://x.example/api",
        ),
        (
            r#"{"RequestURL": "https://x.example/api"}"#.to_owned(),
            "FileFormName",
        ),
        (r#"{"FileFormName": "file"}"#.to_owned(), "RequestURL"),
        ("not json".to_owned(), "JSON"),
        (
            with(&format!(
                r#""Name": "big", "Version": "{}""#,
                "1".repeat(64 * 1024)
            )),
            "64 KiB",
        ),
        (with(r#""Name": "a/b""#), "a/b"),
    ];
    for (text, named) in cases {
        let error = parse_sxcu(&text)
            .expect_err(&text[..text.len().min(120)])
            .to_string();
        assert!(
            error.contains(named),
            "the refusal of {named} must name it: {error}"
        );
    }
}

#[test]
fn secrets_are_split_and_filled() {
    let u = parse_sxcu(
        r#"{
          "Name": "Mine",
          "RequestURL": "https://up.example.com/api?apikey=QUERYSECRET1&folder=clips",
          "Headers": { "Authorization": "Bearer HEADERSECRET1" },
          "Arguments": { "token": "ARGSECRET1", "reqtype": "fileupload", "userhash": "" },
          "FileFormName": "file"
        }"#,
    )
    .unwrap();

    let (public, secrets) = split_secrets(&u);
    let secrets: HashMap<String, String> = secrets.into_iter().collect();
    assert_eq!(secrets.len(), 3, "{secrets:?}");
    assert_eq!(secrets["Authorization"], "Bearer HEADERSECRET1");
    assert_eq!(secrets["token"], "ARGSECRET1");
    assert_eq!(secrets["apikey"], "QUERYSECRET1");

    assert_eq!(
        public.headers,
        pairs(&[("Authorization", "{secret:Authorization}")])
    );
    assert_eq!(
        public.arguments,
        pairs(&[
            ("reqtype", "fileupload"),
            ("token", "{secret:token}"),
            ("userhash", ""),
        ])
    );
    assert_eq!(
        public.url,
        "https://up.example.com/api?apikey={secret:apikey}&folder=clips"
    );

    // Nothing secret is left in the saved text, nor in the debug output.
    let saved = to_sxcu(&public);
    let debug = format!("{u:?}");
    for value in ["QUERYSECRET1", "HEADERSECRET1", "ARGSECRET1"] {
        assert!(!saved.contains(value), "{saved}");
        assert!(!debug.contains(value), "{debug}");
    }
    // The saved text loads back; splitting it again finds nothing new.
    let reloaded = parse_sxcu(&saved).unwrap();
    assert_eq!(reloaded, public);
    assert!(split_secrets(&reloaded).1.is_empty());

    let filled = fill_secrets(&reloaded, &|field| secrets.get(field).cloned()).unwrap();
    assert_eq!(filled, u);

    let error = fill_secrets(&reloaded, &|field| {
        (field != "token").then(|| secrets[field].clone())
    })
    .unwrap_err();
    assert_eq!(
        error,
        SxcuError::SecretMissing {
            uploader: "Mine".into(),
            field: "token".into()
        }
    );
}

#[test]
fn extract_link_variants() {
    let json = r#"{"files":[{"url":"https://cdn.example/a.mp4"}],
                   "data":{"link":"https://i.example/b"},"n":3,"rel":"/x"}"#;
    let path = |p: &[&str]| LinkRule::Json(p.iter().map(|s| (*s).to_owned()).collect());
    assert_eq!(
        extract_link(&path(&["files", "0", "url"]), json).as_deref(),
        Some("https://cdn.example/a.mp4")
    );
    assert_eq!(
        extract_link(&path(&["data", "link"]), json).as_deref(),
        Some("https://i.example/b")
    );
    // Missing, out of range, not a string, not a link, not JSON.
    assert_eq!(extract_link(&path(&["files", "1", "url"]), json), None);
    assert_eq!(extract_link(&path(&["nope"]), json), None);
    assert_eq!(extract_link(&path(&["n"]), json), None);
    assert_eq!(extract_link(&path(&["rel"]), json), None);
    assert_eq!(extract_link(&path(&["a"]), "<html>"), None);

    assert_eq!(
        extract_link(&LinkRule::Body, "  https://files.catbox.moe/abc123.mp4\n").as_deref(),
        Some("https://files.catbox.moe/abc123.mp4")
    );
    assert_eq!(extract_link(&LinkRule::Body, "Internal error"), None);
    assert_eq!(
        extract_link(&LinkRule::Body, "https://a.example/x and more"),
        None
    );
    assert_eq!(extract_link(&LinkRule::Body, ""), None);

    // Each syntax ShareX knows for these two rules.
    for (url, rule) in [
        ("{json:a.b}", path(&["a", "b"])),
        ("{json:files[0].url}", path(&["files", "0", "url"])),
        ("$json:a.b$", path(&["a", "b"])),
        ("{response}", LinkRule::Body),
        ("$response$", LinkRule::Body),
    ] {
        let text = format!(
            r#"{{"RequestURL": "https://x.example/", "FileFormName": "f", "URL": "{url}"}}"#
        );
        assert_eq!(parse_sxcu(&text).unwrap().link, rule, "{url}");
    }
}

#[test]
fn a_file_over_the_known_limit_is_refused_before_sending() {
    let server = Server::start(vec![Reply::new(200).body("https://x.example/f")]);
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 1001);
    let u = Uploader {
        max_bytes: Some(1000),
        ..local(&server.url())
    };
    let error = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap_err();
    assert_eq!(
        error,
        UploadError::Permanent(Problem::TooLargeFor {
            uploader: u.name.clone(),
            size: 1001,
            max: 1000
        })
    );
    assert!(server.requests().is_empty());

    // At the limit, it goes.
    let (path, _) = sample_file(dir.path(), "ok.mp4", 1000);
    let link = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap();
    assert_eq!(link, "https://x.example/f");
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn catbox_links_give_their_file_names() {
    assert_eq!(
        catbox_file("https://files.catbox.moe/ab12cd.mp4"),
        Some("ab12cd.mp4")
    );
    assert_eq!(catbox_file("https://files.catbox.moe/"), None);
    assert_eq!(catbox_file("https://files.catbox.moe/a b.mp4"), None);
    assert_eq!(catbox_file("https://files.catbox.moe/a/b.mp4"), None);
    assert_eq!(catbox_file("https://files.catbox.moe/.."), None);
    assert_eq!(catbox_file("https://litter.catbox.moe/ab12cd.mp4"), None);
    assert_eq!(catbox_file("https://example.com/ab12cd.mp4"), None);
}

#[test]
fn a_catbox_album_is_made_of_file_names() {
    let server = Server::start(vec![Reply::new(200).body("https://catbox.moe/c/xyz789\n")]);
    let url = format!("{}/user/api.php", server.url());
    let files = ["a1.mp4".to_owned(), "b2.png".to_owned()];
    let link = with_ctl(|ctl| catbox_album(&http(), &url, &files, "My clips", ctl)).unwrap();
    assert_eq!(link, "https://catbox.moe/c/xyz789");
    let request = &server.requests()[0];
    assert_eq!(request.method, "POST");
    let f = fields(request);
    assert_eq!(text(&f, "reqtype").as_deref(), Some("createalbum"));
    assert_eq!(text(&f, "userhash").as_deref(), Some(""));
    assert_eq!(text(&f, "title").as_deref(), Some("My clips"));
    assert_eq!(text(&f, "files").as_deref(), Some("a1.mp4 b2.png"));

    // An answer that is no link is an error that shows it.
    let server = Server::start(vec![Reply::new(200).body("No files given.")]);
    let url = format!("{}/user/api.php", server.url());
    let error = with_ctl(|ctl| catbox_album(&http(), &url, &files, "x", ctl)).unwrap_err();
    assert!(!error.is_transient());
    assert!(error.to_string().contains("No files given."), "{error}");
}

#[test]
fn upload_multipart_and_binary() {
    let dir = tempfile::tempdir().unwrap();
    let (path, data) = sample_file(dir.path(), "My clip.mp4", 3000);

    // Multipart, catbox style: arguments, then the file; link = body.
    let server = Server::start(vec![
        Reply::new(200).body("https://files.catbox.moe/abc123.mp4"),
    ]);
    let u = Uploader {
        url: format!("{}/user/api.php", server.url()),
        ..catbox()
    };
    let link = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap();
    assert_eq!(link, "https://files.catbox.moe/abc123.mp4");
    let request = &server.requests()[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/user/api.php");
    let f = fields(request);
    assert_eq!(text(&f, "reqtype").as_deref(), Some("fileupload"));
    assert_eq!(text(&f, "userhash").as_deref(), Some(""));
    let file = field(&f, "fileToUpload").unwrap();
    assert_eq!(file.file_name.as_deref(), Some("My clip.mp4"));
    assert_eq!(file.data, data);
    assert_eq!(f.last().unwrap().name, "fileToUpload");

    // Multipart with headers, a JSON link and `{filename}`.
    let server = Server::start(vec![
        Reply::new(200).json(r#"{"files":[{"url":"https://z.example/u/x.mp4"}]}"#),
    ]);
    let u = Uploader {
        headers: pairs(&[("Authorization", "zipline-token")]),
        arguments: pairs(&[("title", "{filename}")]),
        link: LinkRule::Json(vec!["files".into(), "0".into(), "url".into()]),
        ..local(&format!("{}/api/upload?folder=a", server.url()))
    };
    let link = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap();
    assert_eq!(link, "https://z.example/u/x.mp4");
    let request = &server.requests()[0];
    assert_eq!(request.path, "/api/upload?folder=a");
    assert_eq!(request.header("authorization"), Some("zipline-token"));
    assert_eq!(
        text(&fields(request), "title").as_deref(),
        Some("My clip.mp4")
    );

    // Binary PUT: the file is the body.
    let server = Server::start(vec![
        Reply::new(201).json(r#"{"data":{"link":"https://b.example/1"}}"#),
    ]);
    let u = Uploader {
        method: "PUT".to_owned(),
        body: SxcuBody::Binary,
        link: LinkRule::Json(vec!["data".into(), "link".into()]),
        ..local(&format!("{}/put", server.url()))
    };
    let link = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap();
    assert_eq!(link, "https://b.example/1");
    let request = &server.requests()[0];
    assert_eq!(request.method, "PUT");
    assert_eq!(request.header("content-type"), Some("video/mp4"));
    assert_eq!(request.body, data);

    // A success without a link is an error that shows the body.
    let server = Server::start(vec![Reply::new(200).body("Done!")]);
    let error = with_ctl(|ctl| upload(&local(&server.url()), &http(), &path, ctl)).unwrap_err();
    assert!(!error.is_transient());
    assert!(error.to_string().contains("Done!"), "{error}");

    // A placeholder left unfilled is refused before sending.
    let server = Server::start(vec![]);
    let u = Uploader {
        headers: pairs(&[("Authorization", "{secret:Authorization}")]),
        ..local(&server.url())
    };
    let error = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap_err();
    assert!(error.to_string().contains("Authorization"), "{error}");
    assert!(server.requests().is_empty());
}

#[test]
fn an_error_message_is_read_from_the_response() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "a.png", 10);

    let server = Server::start(vec![
        Reply::new(400).json(r#"{"error":{"message":"Quota dépassé pour ce compte"}}"#),
        Reply::new(503).json(r#"{"error":{"message":"Maintenance en cours"}}"#),
        Reply::new(400).body("plain failure"),
    ]);
    let u = Uploader {
        error: Some(LinkRule::Json(vec!["error".into(), "message".into()])),
        ..local(&server.url())
    };
    let error = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap_err();
    assert!(!error.is_transient());
    assert!(
        error.to_string().contains("Quota dépassé pour ce compte"),
        "{error}"
    );
    assert!(!error.to_string().contains("{\"error\""), "{error}");

    let error = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap_err();
    assert!(error.is_transient());
    assert!(
        error.to_string().contains("Maintenance en cours"),
        "{error}"
    );

    // No message where the rule points: the body itself.
    let error = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap_err();
    assert!(error.to_string().contains("plain failure"), "{error}");
}

#[test]
fn no_secret_appears_in_an_upload_error() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "a.mp4", 10);
    let secret_uploader = |url: &str| Uploader {
        headers: pairs(&[("X-Api-Key", "HEADERSECRET2")]),
        arguments: pairs(&[("token", "ARGSECRET2"), ("reqtype", "fileupload")]),
        error: Some(LinkRule::Json(vec!["error".into()])),
        ..local(&format!("{url}/up?apikey=QUERYSECRET2"))
    };
    let check = |error: &UploadError| {
        let shown = format!("{error} {error:?}");
        for value in ["HEADERSECRET2", "ARGSECRET2", "QUERYSECRET2"] {
            assert!(!shown.contains(value), "{value} leaked: {shown}");
        }
    };

    // A 401 whose body echoes every secret, in the error rule and around it.
    let server = Server::start(vec![
        Reply::new(401)
            .json(r#"{"error":"bad token ARGSECRET2 / key QUERYSECRET2 / HEADERSECRET2"}"#),
        Reply::new(401).body("bad token ARGSECRET2 key QUERYSECRET2 HEADERSECRET2"),
        Reply::new(200).body("ok ARGSECRET2 QUERYSECRET2"),
    ]);
    let u = secret_uploader(&server.url());
    for _ in 0..3 {
        let error = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap_err();
        check(&error);
    }

    // A URL with a secret query that cannot connect.
    let u = secret_uploader(&format!("http://127.0.0.1:{}", closed_port()));
    let error = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap_err();
    assert!(error.is_transient(), "{error:?}");
    check(&error);

    // An address the transport refuses outright.
    let u = Uploader {
        url: "http://bad host/up?apikey=QUERYSECRET2".to_owned(),
        ..secret_uploader("http://x")
    };
    let error = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap_err();
    check(&error);
}

#[test]
fn a_refused_request_url_never_shows_its_secrets() {
    let cases = [
        // Bad scheme, no host, no scheme: refused, query secret hidden.
        (
            "htps://host.example/api?apikey=URLSECRET1",
            "htps://host.example/api",
        ),
        ("https:///api?token=URLSECRET1#URLSECRET1", "https:///api"),
        ("host.example/api?key=URLSECRET1", "host.example/api"),
        // Credentials in the address: refused, never echoed.
        (
            "https://user:URLSECRET1@host.example/api",
            "https://host.example/api",
        ),
        (
            "https://URLSECRET1@host.example/api?k=URLSECRET1",
            "https://host.example/api",
        ),
        ("ftp://user:URLSECRET1@host.example/", "ftp://host.example/"),
    ];
    for (url, shown) in cases {
        let text = format!(r#"{{"RequestURL": "{url}", "FileFormName": "file"}}"#);
        let error = parse_sxcu(&text).expect_err(url);
        assert!(
            matches!(
                &error,
                SxcuError::UrlScheme(s) | SxcuError::UrlCredentials(s) if s == shown
            ),
            "{url}: {error:?}"
        );
        assert!(
            !format!("{error} {error:?}").contains("URLSECRET1"),
            "{url}: {error}"
        );
    }
    let error = parse_sxcu(
        r#"{"RequestURL": "https://user:pass1234@host.example/api", "FileFormName": "file"}"#,
    )
    .unwrap_err();
    assert_eq!(
        error,
        SxcuError::UrlCredentials("https://host.example/api".into())
    );

    // An `@` in the query is not userinfo.
    let u = parse_sxcu(
        r#"{"RequestURL": "https://host.example/api?mail=a@b.example", "FileFormName": "file"}"#,
    )
    .unwrap();
    assert_eq!(u.name, "host.example");
}

#[test]
fn an_unreachable_server_and_a_broken_sxcu_say_their_kind() {
    let temp = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(temp.path(), "clip.mp4", 64);
    let u = local(&format!("http://127.0.0.1:{}/up", closed_port()));
    let error = with_ctl(|ctl| upload(&u, &http(), &path, ctl)).unwrap_err();
    // From the kind of the error, never the text of the transport.
    assert!(
        matches!(
            error,
            UploadError::Transient {
                problem: Problem::ConnectionRefused | Problem::Unreachable(_),
                ..
            }
        ),
        "{error:?}"
    );

    let broken = parse_sxcu("{\n  \"RequestURL\": ,\n}").unwrap_err();
    assert_eq!(
        broken,
        SxcuError::Json {
            line: 2,
            column: 17
        }
    );
}

// The whole address as a secret (plan 14: the Discord webhook add-on).

const DISCORD_ADDON_SXCU: &str =
    include_str!("../../../addons/sharing/discord-webhook/Discord webhook.sxcu");

const WEBHOOK: &str = "https://discord.com/api/webhooks/123456/AbCdEf-token";

fn secret_url_sxcu(url: &str) -> String {
    format!(
        r#"{{"Name": "Hook", "RequestURL": "{url}", "Body": "MultipartFormData", "FileFormName": "file", "URL": "{{json:url}}"}}"#
    )
}

#[test]
fn secret_request_url_round_trips() {
    let u = parse_sxcu(&secret_url_sxcu("{secret:webhook_url}")).unwrap();
    assert_eq!(u.url, "{secret:webhook_url}");
    let (public, secrets) = split_secrets(&u);
    assert_eq!(public.url, "{secret:webhook_url}");
    assert!(secrets.is_empty());
    let filled = fill_secrets(&u, &|f| (f == "webhook_url").then(|| WEBHOOK.to_owned())).unwrap();
    assert_eq!(filled.url, WEBHOOK);
    assert!(parse_sxcu(&to_sxcu(&public)).is_ok());
}

#[test]
fn secret_request_url_must_be_whole() {
    assert!(parse_sxcu(&secret_url_sxcu("https://x.example/{secret:a}")).is_err());
    assert!(parse_sxcu(&secret_url_sxcu("{secret:a}/x")).is_err());
}

#[test]
fn filled_url_must_be_http() {
    let u = parse_sxcu(&secret_url_sxcu("{secret:webhook_url}")).unwrap();
    let err = fill_secrets(&u, &|_| Some("ftp://x/secret-token".to_owned())).unwrap_err();
    assert!(matches!(err, SxcuError::UrlScheme(_)));
    assert!(!err.to_string().contains("secret-token"), "{err}");
    let err = fill_secrets(&u, &|_| Some("https://user:pw@x/y".to_owned())).unwrap_err();
    assert!(!err.to_string().contains("pw"), "{err}");
}

#[test]
fn literal_discord_webhook_is_split() {
    for url in [
        WEBHOOK,
        "https://discordapp.com/api/webhooks/1/t",
        "https://ptb.discord.com/api/webhooks/1/t",
    ] {
        let u = parse_sxcu(&secret_url_sxcu(url)).unwrap();
        let (public, secrets) = split_secrets(&u);
        assert_eq!(public.url, "{secret:webhook_url}", "{url}");
        assert_eq!(secrets, vec![("webhook_url".to_owned(), url.to_owned())]);
    }
    let other = parse_sxcu(&secret_url_sxcu("https://discord.com/other/path")).unwrap();
    assert_eq!(
        split_secrets(&other).0.url,
        "https://discord.com/other/path"
    );
}

#[test]
fn discord_addon_sxcu_parses() {
    let u = parse_sxcu(DISCORD_ADDON_SXCU).unwrap();
    assert_eq!(u.name, "Discord webhook");
    assert_eq!(u.url, "{secret:webhook_url}");
    assert_eq!(
        u.body,
        SxcuBody::Multipart {
            file_field: "file".into()
        }
    );
    assert_eq!(
        u.link,
        LinkRule::Json(vec!["attachments".into(), "0".into(), "url".into()])
    );
}
