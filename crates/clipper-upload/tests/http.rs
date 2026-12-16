//! HTTP transport and throttle of `clipper-upload`, against the scripted local
//! server: nothing here reaches the Internet.

#[path = "common/server.rs"]
mod server;

use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use clipper_upload::{
    Control, Http, Part, PartValue, Problem, Response, Throttle, UploadError, classify, mime_for,
    redact,
};
use server::{Reply, Server};

const KIB: usize = 1024;
const MIB: usize = 1024 * 1024;

fn http() -> Http {
    Http::new(Duration::from_secs(10))
}

/// A file of `len` bytes that no repetition of a short pattern reproduces.
fn sample_file(dir: &Path, name: &str, len: usize) -> (PathBuf, Vec<u8>) {
    let data: Vec<u8> = (0..len).map(|i| ((i * 31 + i / 251) % 256) as u8).collect();
    let path = dir.join(name);
    std::fs::File::create(&path)
        .unwrap()
        .write_all(&data)
        .unwrap();
    (path, data)
}

fn header(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

/// The error of a non-2xx response, as a caller of the transport builds it.
fn error_of(response: &Response) -> Option<UploadError> {
    classify(
        response.status,
        response.header("retry-after"),
        &response.body,
    )
}

/// A local port nothing listens on.
fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

#[test]
fn multipart_body_is_streamed_with_the_exact_length() {
    let dir = tempfile::tempdir().unwrap();
    let (path, data) = sample_file(dir.path(), "clip.mp4", 3 * MIB);
    let server = Server::start(vec![Reply::new(201).body("ok")]);

    let cancel = AtomicBool::new(false);
    let throttle = Throttle::new();
    let mut seen: Vec<(u64, u64)> = Vec::new();
    let mut progress = |sent, total| seen.push((sent, total));
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };
    let parts = [
        Part {
            name: "title".to_owned(),
            value: PartValue::Text("Clip".to_owned()),
        },
        Part {
            name: "file".to_owned(),
            value: PartValue::File {
                path: path.clone(),
                file_name: "clip.mp4".to_owned(),
                mime: mime_for(&path),
            },
        },
    ];
    let response = http()
        .multipart(
            "POST",
            &format!("{}/api/upload/token", server.url()),
            &[header("Authorization", "Bearer abc")],
            &parts,
            &mut ctl,
        )
        .unwrap();
    assert_eq!(response.status, 201);
    assert_eq!(response.body, "ok");

    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/api/upload/token");
    assert_eq!(request.header("authorization"), Some("Bearer abc"));
    assert_eq!(request.header("transfer-encoding"), None);

    let content_type = request.header("content-type").unwrap();
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .expect("a multipart content type");
    let mut expected = Vec::new();
    expected.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nClip\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; \
             filename=\"clip.mp4\"\r\nContent-Type: video/mp4\r\n\r\n"
        )
        .as_bytes(),
    );
    expected.extend_from_slice(&data);
    expected.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let declared: usize = request.header("content-length").unwrap().parse().unwrap();
    assert_eq!(declared, expected.len());
    assert_eq!(request.body.len(), expected.len());
    // Not assert_eq: a failure would print megabytes.
    assert!(request.body == expected, "the body differs from the parts");

    // Progress: never backwards, always against the whole body, complete at the end.
    let total = expected.len() as u64;
    assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0));
    assert!(seen.iter().all(|&(_, t)| t == total));
    assert_eq!(seen.last(), Some(&(total, total)));
}

#[test]
fn multipart_sends_bytes_parts_and_escapes_names() {
    let server = Server::start(vec![Reply::new(200)]);
    let cancel = AtomicBool::new(false);
    let throttle = Throttle::new();
    let mut progress = |_, _| {};
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };
    let parts = [Part {
        name: "fileToUpload".to_owned(),
        value: PartValue::Bytes {
            data: b"\x89PNG".to_vec(),
            file_name: "a \"b\"\r\n.png".to_owned(),
            mime: "image/png",
        },
    }];
    http()
        .multipart("POST", &server.url(), &[], &parts, &mut ctl)
        .unwrap();

    let request = &server.requests()[0];
    let body = String::from_utf8_lossy(&request.body).into_owned();
    assert!(
        body.contains(
            "Content-Disposition: form-data; name=\"fileToUpload\"; \
             filename=\"a %22b%22%0D%0A.png\"\r\nContent-Type: image/png\r\n\r\n\u{fffd}PNG\r\n"
        ),
        "{body}"
    );
}

#[test]
fn binary_sends_the_file_as_the_body() {
    let dir = tempfile::tempdir().unwrap();
    let (path, data) = sample_file(dir.path(), "shot.png", 200 * KIB);
    let server = Server::start(vec![Reply::new(200)]);
    let cancel = AtomicBool::new(false);
    let throttle = Throttle::new();
    let mut progress = |_, _| {};
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };
    http()
        .binary("PUT", &server.url(), &[], &path, &mut ctl)
        .unwrap();

    let request = &server.requests()[0];
    assert_eq!(request.method, "PUT");
    assert_eq!(request.header("content-type"), Some("image/png"));
    assert_eq!(request.header("transfer-encoding"), None);
    assert!(request.body == data);
}

#[test]
fn json_and_get_round_trip() {
    let server = Server::start(vec![
        Reply::new(200).json(r#"{"ok":true}"#).header("X-Seen", "1"),
        Reply::new(204),
    ]);
    let http = http();
    let response = http
        .json(
            "PUT",
            &format!("{}/api/video/details/42", server.url()),
            &[],
            &serde_json::json!({ "private": false }),
        )
        .unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body, r#"{"ok":true}"#);
    assert_eq!(response.header("X-Seen"), Some("1"));

    let response = http
        .get(&format!("{}/exists?id=1", server.url()), &[])
        .unwrap();
    assert_eq!(response.status, 204);
    assert_eq!(response.body, "");

    let requests = server.requests();
    assert_eq!(requests[0].method, "PUT");
    assert_eq!(requests[0].path, "/api/video/details/42");
    assert_eq!(requests[0].header("content-type"), Some("application/json"));
    let sent: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(sent, serde_json::json!({ "private": false }));
    assert_eq!(requests[1].method, "GET");
    assert_eq!(requests[1].path, "/exists?id=1");
    assert!(requests[1].body.is_empty());
}

#[test]
fn throttle_caps_the_rate() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 2 * MIB);
    let server = Server::start(vec![Reply::new(200)]);
    let cancel = AtomicBool::new(false);
    let throttle = Throttle::new();
    throttle.set_rate(MIB as u64);
    let mut progress = |_, _| {};
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };

    let start = Instant::now();
    http()
        .binary("POST", &server.url(), &[], &path, &mut ctl)
        .unwrap();
    let took = start.elapsed();

    assert!(
        took >= Duration::from_millis(1800) && took <= Duration::from_millis(2600),
        "2 MiB at 1 MiB/s took {took:?}"
    );
    assert_eq!(server.requests()[0].body.len(), 2 * MIB);
}

#[test]
fn throttle_rate_changes_while_sending() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 4 * MIB);
    let server = Server::start(vec![Reply::new(200)]);
    let cancel = AtomicBool::new(false);
    let throttle = Throttle::new();
    throttle.set_rate(256 * KIB as u64);
    assert_eq!(throttle.rate(), 256 * KIB as u64);
    let mut progress = |_, _| {};
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };

    let start = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(500));
            throttle.set_rate(0);
        });
        http()
            .binary("POST", &server.url(), &[], &path, &mut ctl)
            .unwrap();
    });
    let took = start.elapsed();

    // At 256 KiB/s the 4 MiB would take 16 s; unlimited from the start, a few ms.
    assert!(
        took >= Duration::from_millis(450) && took < Duration::from_secs(2),
        "took {took:?}"
    );
    assert_eq!(server.requests()[0].body.len(), 4 * MIB);
}

#[test]
fn pause_holds_and_cancel_wins() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 4 * MIB);
    let server = Server::start(vec![Reply::new(200)]);
    let cancel = AtomicBool::new(false);
    let throttle = Throttle::new();
    throttle.set_rate(512 * KIB as u64);
    let sent = AtomicU64::new(0);

    std::thread::scope(|scope| {
        let upload = scope.spawn(|| {
            let mut progress = |done, _| sent.store(done, Ordering::SeqCst);
            let mut ctl = Control {
                cancel: &cancel,
                throttle: &throttle,
                progress: &mut progress,
            };
            http().binary("POST", &server.url(), &[], &path, &mut ctl)
        });

        std::thread::sleep(Duration::from_millis(400));
        throttle.set_paused(true);
        assert!(throttle.paused());
        // The block being read when the pause fell may still go out.
        std::thread::sleep(Duration::from_millis(200));
        let held = sent.load(Ordering::SeqCst);
        assert!(held > 0, "nothing was sent before the pause");
        assert!(
            held < 4 * MIB as u64,
            "everything was sent before the pause"
        );
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(sent.load(Ordering::SeqCst), held, "progress during a pause");

        let cancelled_at = Instant::now();
        cancel.store(true, Ordering::SeqCst);
        let result = upload.join().unwrap();
        let took = cancelled_at.elapsed();
        assert!(matches!(result, Err(UploadError::Cancelled)), "{result:?}");
        assert!(took < Duration::from_millis(200), "cancel took {took:?}");
    });
    assert!(server.requests().is_empty());
}

#[test]
fn a_cancel_set_before_the_start_sends_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 64 * KIB);
    let server = Server::start(vec![Reply::new(200)]);
    let cancel = AtomicBool::new(true);
    let throttle = Throttle::new();
    let mut progress = |_, _| panic!("no progress once cancelled");
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };
    let result = http().binary("POST", &server.url(), &[], &path, &mut ctl);
    assert!(matches!(result, Err(UploadError::Cancelled)), "{result:?}");
    assert!(server.requests().is_empty());
}

#[test]
fn errors_are_classified() {
    let transient = [500, 502, 503];
    let permanent = [400, 401, 403, 404, 413];
    let mut script: Vec<Reply> = transient
        .iter()
        .chain(&permanent)
        .map(|&status| Reply::new(status).body("nope"))
        .collect();
    script.push(Reply::new(429).header("Retry-After", "7"));
    script.push(Reply::new(200));
    let server = Server::start(script);
    let http = http();

    for status in transient {
        let response = http.get(&server.url(), &[]).unwrap();
        assert_eq!(response.status, status);
        let error = error_of(&response).unwrap();
        assert!(error.is_transient(), "{status}: {error:?}");
        assert!(
            matches!(
                error,
                UploadError::Transient {
                    retry_after: None,
                    ..
                }
            ),
            "{status}: {error:?}"
        );
    }
    for status in permanent {
        let response = http.get(&server.url(), &[]).unwrap();
        assert_eq!(response.status, status);
        let error = error_of(&response).unwrap();
        assert!(!error.is_transient(), "{status}: {error:?}");
        let UploadError::Permanent(problem) = &error else {
            panic!("{status}: {error:?}");
        };
        assert!(
            problem
                .to_string()
                .ends_with(&format!("(HTTP {status}: nope)")),
            "{problem}"
        );
    }

    let response = http.get(&server.url(), &[]).unwrap();
    let error = error_of(&response).unwrap();
    assert!(
        matches!(
            error,
            UploadError::Transient {
                retry_after: Some(wait),
                ..
            } if wait == Duration::from_secs(7)
        ),
        "{error:?}"
    );

    let response = http.get(&server.url(), &[]).unwrap();
    assert!(error_of(&response).is_none());
    assert!(!UploadError::Cancelled.is_transient());
}

#[test]
fn a_refused_connection_is_transient() {
    let url = format!("http://127.0.0.1:{}/", closed_port());
    let error = http().get(&url, &[]).unwrap_err();
    assert!(error.is_transient(), "{error:?}");
}

#[test]
fn a_timeout_is_transient() {
    let server = Server::start(vec![Reply::new(200).delay(Duration::from_millis(1500))]);
    let http = Http::with_timeouts(Duration::from_secs(10), Duration::from_millis(300));
    let start = Instant::now();
    let error = http.get(&server.url(), &[]).unwrap_err();
    assert!(error.is_transient(), "{error:?}");
    assert!(start.elapsed() < Duration::from_millis(1400));
}

#[test]
fn a_bad_address_is_permanent() {
    let error = http().get("not an address", &[]).unwrap_err();
    assert!(
        matches!(
            error,
            UploadError::Permanent(Problem::BadRequest | Problem::BadAddress { .. })
        ),
        "{error:?}"
    );
}

#[test]
fn a_redirect_is_not_followed() {
    let server = Server::start(vec![
        Reply::new(301).header("Location", "https://elsewhere.invalid/"),
    ]);
    let response = http().get(&server.url(), &[]).unwrap();
    assert_eq!(response.status, 301);
    assert_eq!(
        response.header("location"),
        Some("https://elsewhere.invalid/")
    );
    let error = error_of(&response).unwrap();
    assert!(!error.is_transient(), "{error:?}");
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_missing_file_is_permanent_and_sends_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let server = Server::start(vec![Reply::new(200)]);
    let cancel = AtomicBool::new(false);
    let throttle = Throttle::new();
    let mut progress = |_, _| {};
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };
    let error = http()
        .binary(
            "POST",
            &server.url(),
            &[],
            &dir.path().join("gone.mp4"),
            &mut ctl,
        )
        .unwrap_err();
    assert_eq!(
        error,
        UploadError::Permanent(Problem::FileUnreadable(std::io::ErrorKind::NotFound))
    );
    assert!(server.requests().is_empty());
}

#[test]
fn the_token_never_appears_in_an_error() {
    let echo = format!(
        "bad header Authorization: Bearer fsk_SECRET (token fsk_SECRET) {}",
        "x".repeat(1000)
    );
    let server = Server::start(vec![Reply::new(401).body(echo)]);
    let headers = [header("Authorization", "Bearer fsk_SECRET")];
    let http = http();

    let response = http.get(&server.url(), &headers).unwrap();
    // The server did get the real token.
    assert_eq!(
        server.requests()[0].header("authorization"),
        Some("Bearer fsk_SECRET")
    );
    assert!(!response.body.contains("fsk_SECRET"));

    let error = error_of(&response).unwrap();
    let shown = error.to_string();
    assert!(!shown.contains("fsk_SECRET"), "{shown}");
    assert!(!format!("{error:?}").contains("fsk_SECRET"));
    assert!(shown.contains("Authorization: ***"), "{shown}");
    let UploadError::Permanent(Problem::AccessDenied(status)) = &error else {
        panic!("{error:?}");
    };
    // 300 characters of body, ellipsis included.
    assert_eq!(status.body.chars().count(), 300);

    // A short value is not a secret: masking it would shred the text.
    assert_eq!(
        redact(
            "status 1 on host",
            &[header("X-Mode", "on"), header("X-Key", "host")]
        ),
        "status 1 on ***"
    );

    // Transport errors do not carry it either.
    let url = format!("http://127.0.0.1:{}/?fsk_SECRET", closed_port());
    let error = http.get(&url, &headers).unwrap_err();
    assert!(!error.to_string().contains("fsk_SECRET"), "{error}");
    assert!(!format!("{error:?}").contains("fsk_SECRET"));
}

#[test]
fn https_goes_through_the_native_tls_stack() {
    // A plain HTTP server never answers the TLS hello: the call must end in an
    // error (handshake or timeout), which proves a TLS provider is configured.
    let server = Server::start(vec![Reply::new(200)]);
    let http = Http::with_timeouts(Duration::from_secs(10), Duration::from_millis(500));
    let url = format!("https://127.0.0.1:{}/", server.port());
    assert!(http.get(&url, &[]).is_err());
    assert!(server.requests().is_empty());
}

#[test]
fn mime_follows_the_extension() {
    assert_eq!(mime_for(Path::new("a.mp4")), "video/mp4");
    assert_eq!(mime_for(Path::new("a.PNG")), "image/png");
    assert_eq!(mime_for(Path::new("a.jpg")), "image/jpeg");
    assert_eq!(mime_for(Path::new("a.jpeg")), "image/jpeg");
    assert_eq!(mime_for(Path::new("a.webp")), "image/webp");
    assert_eq!(mime_for(Path::new("a.gif")), "image/gif");
    assert_eq!(mime_for(Path::new("a.bin")), "application/octet-stream");
    assert_eq!(mime_for(Path::new("a")), "application/octet-stream");
}
