//! Fireshare client of `clipper-upload`, against the scripted local server:
//! nothing here reaches the Internet.

#[path = "common/server.rs"]
mod server;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use clipper_upload::fireshare::{
    ChunkState, Fireshare, ID_PREFIX_BYTES, PublicError, UploadMeta, UploadOutcome, image_id,
    video_id,
};
use clipper_upload::{Control, Http, Throttle, UploadError};
use server::{Recorded, Reply, Server};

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

fn meta(game: Option<&str>) -> UploadMeta {
    UploadMeta {
        title: "Clip du soir".to_owned(),
        game: game.map(str::to_owned),
        last_modified_ms: 1_765_000_000_000,
        image: false,
    }
}

fn state(check_sum: &str, confirmed: u32) -> ChunkState {
    ChunkState {
        check_sum: check_sum.to_owned(),
        confirmed,
    }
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

/// One field of a recorded multipart body.
#[derive(Debug)]
struct Field {
    name: String,
    file_name: Option<String>,
    data: Vec<u8>,
}

/// The fields of a recorded multipart request.
fn fields(request: &Recorded) -> Vec<Field> {
    let content_type = request.header("content-type").expect("content type");
    let boundary = content_type
        .split("boundary=")
        .nth(1)
        .expect("multipart boundary");
    let delimiter = format!("--{boundary}");
    let body = &request.body;
    let mut starts = Vec::new();
    let mut at = 0;
    while let Some(pos) = find(&body[at..], delimiter.as_bytes()) {
        starts.push(at + pos);
        at += pos + delimiter.len();
    }
    let mut out = Vec::new();
    for pair in starts.windows(2) {
        let part = &body[pair[0] + delimiter.len() + 2..pair[1] - 2];
        let head_end = find(part, b"\r\n\r\n").expect("part head");
        let head = String::from_utf8_lossy(&part[..head_end]).into_owned();
        let name = between(&head, "name=\"", "\"").expect("field name");
        let file_name = between(&head, "filename=\"", "\"");
        out.push(Field {
            name,
            file_name,
            data: part[head_end + 4..].to_vec(),
        });
    }
    out
}

fn field<'a>(fields: &'a [Field], name: &str) -> Option<&'a Field> {
    fields.iter().find(|f| f.name == name)
}

fn text(fields: &[Field], name: &str) -> Option<String> {
    field(fields, name).map(|f| String::from_utf8_lossy(&f.data).into_owned())
}

fn between(text: &str, open: &str, close: &str) -> Option<String> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)? + start;
    Some(text[start..end].to_owned())
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn chunk_reply(received: u32, total: u32) -> Reply {
    Reply::new(202).json(&format!(
        r#"{{"status":"partial","received":{received},"total":{total}}}"#
    ))
}

fn accepted() -> Reply {
    Reply::new(201).json(r#"{"status":"accepted","media_type":"video"}"#)
}

#[test]
fn video_id_matches_reference() {
    // Fireshare's util.py reads `1024*1024*mb` bytes, mb = 16: MiB.
    assert_eq!(ID_PREFIX_BYTES, 16 * 1024 * 1024);
    let dir = tempfile::tempdir().unwrap();
    let (empty, _) = sample_file(dir.path(), "empty.mp4", 0);
    assert_eq!(
        video_id(&empty).unwrap(),
        "99aa06d3014798d86001c324468d497f"
    );
    assert_eq!(
        image_id(&empty).unwrap(),
        "99aa06d3014798d86001c324468d497f"
    );

    let (big, data) = sample_file(dir.path(), "big.mp4", 20 * MIB);
    let expected = format!("{:032x}", xxhash_rust::xxh3::xxh3_128(&data[..16 * MIB]));
    assert_eq!(video_id(&big).unwrap(), expected);
    assert_eq!(image_id(&big).unwrap(), expected);

    // Short files are hashed whole, and a leading zero stays.
    let (small, data) = sample_file(dir.path(), "small.mp4", 1000);
    let id = video_id(&small).unwrap();
    assert_eq!(id, format!("{:032x}", xxhash_rust::xxh3::xxh3_128(&data)));
    assert_eq!(id.len(), 32);
}

#[test]
fn a_base_url_without_a_scheme_is_refused() {
    assert!(Fireshare::new("fireshare.example.com", "t".into()).is_err());
    assert!(Fireshare::new("ftp://fireshare.example.com", "t".into()).is_err());
    assert!(Fireshare::new("https://fireshare.example.com/", "t".into()).is_ok());
    assert!(Fireshare::new("HTTP://127.0.0.1:8080", "t".into()).is_ok());
}

#[test]
fn the_token_is_not_in_the_debug_output() {
    let fireshare = Fireshare::new("https://example.com", "secret-token-123".into()).unwrap();
    assert!(!format!("{fireshare:?}").contains("secret-token-123"));
}

#[test]
fn check_reads_the_user_and_the_images_flag() {
    let server = Server::start(vec![Reply::new(200).json(
        r#"{"ok":true,"username":"raid","default_folder":"uploads","images_enabled":true}"#,
    )]);
    let fireshare = Fireshare::new(&format!("{}/", server.url()), "t".into()).unwrap();
    let info = fireshare.check(&http()).unwrap();
    assert_eq!(info.username, "raid");
    assert!(info.images_enabled);
    let requests = server.requests();
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, "/api/upload/token");
    assert_eq!(requests[0].header("authorization"), Some("Bearer t"));
}

#[test]
fn small_files_go_in_one_request() {
    let dir = tempfile::tempdir().unwrap();
    let (path, data) = sample_file(dir.path(), "clip.mp4", 100_000);
    let server = Server::start(vec![accepted()]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let mut resume = state("share-1", 0);

    let outcome =
        with_ctl(|ctl| fireshare.upload(&http(), &path, &meta(Some("Valorant")), &mut resume, ctl))
            .unwrap();

    assert_eq!(outcome, UploadOutcome::Accepted);
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].path, "/api/upload/token");
    assert_eq!(requests[0].header("authorization"), Some("Bearer t"));
    let fields = fields(&requests[0]);
    let file = field(&fields, "file").unwrap();
    assert_eq!(file.data, data);
    assert_eq!(file.file_name.as_deref(), Some("clip.mp4"));
    assert_eq!(text(&fields, "title").as_deref(), Some("Clip du soir"));
    assert_eq!(text(&fields, "game").as_deref(), Some("Valorant"));
    assert_eq!(
        text(&fields, "lastModified").as_deref(),
        Some("1765000000000")
    );
}

#[test]
fn large_files_go_chunked() {
    let dir = tempfile::tempdir().unwrap();
    let (path, data) = sample_file(dir.path(), "big clip.mp4", 20 * MIB);
    let chunk = 8 * MIB as u64;
    let server = Server::start(vec![chunk_reply(1, 3), chunk_reply(2, 3), accepted()]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let mut resume = state("share-42", 0);

    let outcome = with_ctl(|ctl| {
        fireshare.upload_with(
            &http(),
            &path,
            &meta(Some("Valorant")),
            &mut resume,
            ctl,
            chunk,
            MIB as u64,
        )
    })
    .unwrap();

    assert_eq!(outcome, UploadOutcome::Accepted);
    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    let mut joined = Vec::new();
    for (i, request) in requests.iter().enumerate() {
        assert_eq!(request.path, "/api/upload/token/chunked");
        assert_eq!(request.header("authorization"), Some("Bearer t"));
        let fields = fields(request);
        assert_eq!(text(&fields, "chunkPart"), Some((i + 1).to_string()));
        assert_eq!(text(&fields, "totalChunks").as_deref(), Some("3"));
        assert_eq!(text(&fields, "checkSum").as_deref(), Some("share-42"));
        assert_eq!(text(&fields, "fileName").as_deref(), Some("big clip.mp4"));
        assert_eq!(text(&fields, "fileSize"), Some((20 * MIB).to_string()));
        assert_eq!(text(&fields, "title").as_deref(), Some("Clip du soir"));
        assert_eq!(text(&fields, "game").as_deref(), Some("Valorant"));
        joined.extend_from_slice(&field(&fields, "blob").unwrap().data);
    }
    assert_eq!(joined, data);
    assert_eq!(resume.confirmed, 2);
}

#[test]
fn the_default_threshold_sends_a_file_over_64_mib_in_8_mib_chunks() {
    assert_eq!(clipper_upload::fireshare::SIMPLE_MAX, 64 * 1024 * 1024);
    assert_eq!(clipper_upload::fireshare::CHUNK, 8 * 1024 * 1024);
}

#[test]
fn chunked_upload_resumes_after_the_last_confirmed_chunk() {
    let dir = tempfile::tempdir().unwrap();
    let (path, data) = sample_file(dir.path(), "clip.mp4", 4 * MIB + 10);
    let chunk = MIB as u64;
    let server = Server::start(vec![chunk_reply(3, 5), chunk_reply(4, 5), accepted()]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let mut resume = state("share-7", 2);

    let outcome = with_ctl(|ctl| {
        fireshare.upload_with(&http(), &path, &meta(None), &mut resume, ctl, chunk, 1)
    })
    .unwrap();

    assert_eq!(outcome, UploadOutcome::Accepted);
    let requests = server.requests();
    let parts: Vec<String> = requests
        .iter()
        .map(|r| text(&fields(r), "chunkPart").unwrap())
        .collect();
    assert_eq!(parts, ["3", "4", "5"]);
    let first = fields(&requests[0]);
    assert_eq!(text(&first, "checkSum").as_deref(), Some("share-7"));
    assert_eq!(field(&first, "blob").unwrap().data, &data[2 * MIB..3 * MIB]);
    assert_eq!(field(&first, "game").map(|_| ()), None);
    let last = fields(&requests[2]);
    assert_eq!(field(&last, "blob").unwrap().data, &data[4 * MIB..]);
}

#[test]
fn a_chunk_failure_keeps_the_confirmed_count_for_the_next_try() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 3 * MIB);
    let server = Server::start(vec![chunk_reply(1, 3), Reply::new(502)]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let mut resume = state("share-8", 0);

    let error = with_ctl(|ctl| {
        fireshare.upload_with(&http(), &path, &meta(None), &mut resume, ctl, MIB as u64, 1)
    })
    .unwrap_err();

    assert!(error.is_transient(), "{error:?}");
    assert_eq!(resume.confirmed, 1);
    assert_eq!(resume.check_sum, "share-8");
}

#[test]
fn a_size_mismatch_restarts_from_chunk_one_with_a_new_checksum() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 3 * MIB);
    let server = Server::start(vec![
        Reply::new(500).body("File size mismatch after reassembly."),
        chunk_reply(1, 3),
        chunk_reply(2, 3),
        accepted(),
    ]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let mut resume = state("share-9", 2);

    let outcome = with_ctl(|ctl| {
        fireshare.upload_with(&http(), &path, &meta(None), &mut resume, ctl, MIB as u64, 1)
    })
    .unwrap();

    assert_eq!(outcome, UploadOutcome::Accepted);
    let requests = server.requests();
    let sent: Vec<(String, String)> = requests
        .iter()
        .map(|r| {
            let f = fields(r);
            (
                text(&f, "chunkPart").unwrap(),
                text(&f, "checkSum").unwrap(),
            )
        })
        .collect();
    assert_eq!(sent[0], ("3".to_owned(), "share-9".to_owned()));
    let new = &sent[1].1;
    assert_ne!(new, "share-9");
    assert!(!new.is_empty());
    assert_eq!(
        sent[1..],
        [
            ("1".to_owned(), new.clone()),
            ("2".to_owned(), new.clone()),
            ("3".to_owned(), new.clone()),
        ]
    );
    assert_eq!(&resume.check_sum, new);
}

#[test]
fn chunks_lost_by_the_server_restart_the_upload() {
    // Fireshare's 202 `received` counts the parts on its disk: fewer than
    // the parts sent means it dropped some (abandoned sets go after a day).
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 3 * MIB);
    let server = Server::start(vec![
        // Part 2 sent, yet only one part on the server: part 1 is gone.
        chunk_reply(1, 3),
        chunk_reply(1, 3),
        chunk_reply(2, 3),
        accepted(),
    ]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let mut resume = state("share-10", 1);

    let outcome = with_ctl(|ctl| {
        fireshare.upload_with(&http(), &path, &meta(None), &mut resume, ctl, MIB as u64, 1)
    })
    .unwrap();

    assert_eq!(outcome, UploadOutcome::Accepted);
    let parts: Vec<String> = server
        .requests()
        .iter()
        .map(|r| text(&fields(r), "chunkPart").unwrap())
        .collect();
    assert_eq!(parts, ["2", "1", "2", "3"]);
    assert_ne!(resume.check_sum, "share-10");
}

#[test]
fn a_cancelled_chunked_upload_stops_between_chunks() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 3 * MIB);
    let server = Server::start(vec![]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let cancel = AtomicBool::new(true);
    let throttle = Throttle::new();
    let mut progress = |_: u64, _: u64| {};
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };
    let error = fireshare
        .upload_with(
            &http(),
            &path,
            &meta(None),
            &mut state("s", 0),
            &mut ctl,
            MIB as u64,
            1,
        )
        .unwrap_err();
    assert!(matches!(error, UploadError::Cancelled), "{error:?}");
    assert!(server.requests().is_empty());
}

#[test]
fn a_409_is_a_success() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 1000);
    let server = Server::start(vec![Reply::new(409).json(
        r#"{"error":"duplicate","message":"This video is already in the library."}"#,
    )]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();

    let outcome =
        with_ctl(|ctl| fireshare.upload(&http(), &path, &meta(None), &mut state("s", 0), ctl))
            .unwrap();
    assert_eq!(outcome, UploadOutcome::Duplicate);
}

#[test]
fn a_409_on_the_last_chunk_is_a_success() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 2 * MIB);
    let server = Server::start(vec![chunk_reply(1, 2), Reply::new(409).json("{}")]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();

    let outcome = with_ctl(|ctl| {
        fireshare.upload_with(
            &http(),
            &path,
            &meta(None),
            &mut state("s", 0),
            ctl,
            MIB as u64,
            1,
        )
    })
    .unwrap();
    assert_eq!(outcome, UploadOutcome::Duplicate);
}

#[test]
fn an_unknown_game_is_retried_without_it() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 1000);
    let server = Server::start(vec![
        Reply::new(400).json(
            r#"{"error":"unknown_game","message":"No game named \"Valorant\" exists in this library. Add it first, or leave the game empty."}"#,
        ),
        accepted(),
    ]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();

    let outcome = with_ctl(|ctl| {
        fireshare.upload(
            &http(),
            &path,
            &meta(Some("Valorant")),
            &mut state("s", 0),
            ctl,
        )
    })
    .unwrap();

    assert_eq!(outcome, UploadOutcome::Accepted);
    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        text(&fields(&requests[0]), "game").as_deref(),
        Some("Valorant")
    );
    assert!(field(&fields(&requests[1]), "game").is_none());
    assert!(field(&fields(&requests[1]), "file").is_some());
}

#[test]
fn another_400_is_not_retried() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 1000);
    let server = Server::start(vec![Reply::new(400).body("Unsupported file type.")]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();

    let error = with_ctl(|ctl| {
        fireshare.upload(
            &http(),
            &path,
            &meta(Some("Valorant")),
            &mut state("s", 0),
            ctl,
        )
    })
    .unwrap_err();
    assert!(matches!(error, UploadError::Permanent { .. }), "{error:?}");
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn wait_link_polls_until_exists() {
    let server = Server::start(vec![
        Reply::new(200).json(r#"{"exists":false}"#),
        Reply::new(200).json(r#"{"exists":false}"#),
        Reply::new(200).json(r#"{"exists":true,"video_id":"abc","url":"/w/abc"}"#),
    ]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let cancel = AtomicBool::new(false);
    let schedule = [Duration::from_millis(10), Duration::from_millis(20)];

    let url = fireshare
        .wait_link(
            &http(),
            "abc",
            false,
            &cancel,
            &schedule,
            Duration::from_secs(5),
        )
        .unwrap();

    assert_eq!(url, format!("http://127.0.0.1:{}/w/abc", server.port()));
    let requests = server.requests();
    assert_eq!(requests.len(), 3);
    for request in &requests {
        assert_eq!(request.path, "/api/upload/token/exists?video_id=abc");
        assert_eq!(request.header("authorization"), Some("Bearer t"));
    }
}

#[test]
fn wait_link_of_an_image_asks_with_image_id() {
    let server = Server::start(vec![
        Reply::new(200).json(r#"{"exists":true,"image_id":"def","url":"/i/def"}"#),
    ]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let cancel = AtomicBool::new(false);

    let url = fireshare
        .wait_link(
            &http(),
            "def",
            true,
            &cancel,
            &[Duration::from_millis(1)],
            Duration::from_secs(5),
        )
        .unwrap();
    assert_eq!(url, format!("{}/i/def", server.url()));
    assert_eq!(
        server.requests()[0].path,
        "/api/upload/token/exists?image_id=def"
    );
}

#[test]
fn wait_link_gives_up_after_max() {
    let server = Server::start(
        (0..100)
            .map(|_| Reply::new(200).json(r#"{"exists":false}"#))
            .collect(),
    );
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let cancel = AtomicBool::new(false);
    let started = Instant::now();

    let error = fireshare
        .wait_link(
            &http(),
            "abc",
            false,
            &cancel,
            &[Duration::from_millis(20)],
            Duration::from_millis(150),
        )
        .unwrap_err();

    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(error.is_transient(), "{error:?}");
    assert!(
        error
            .to_string()
            .contains("Fireshare n'a pas encore publié la vidéo"),
        "{error}"
    );
    assert!(!server.requests().is_empty());
}

#[test]
fn wait_link_stops_when_cancelled() {
    let server = Server::start(vec![]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let cancel = AtomicBool::new(true);
    let error = fireshare
        .wait_link(
            &http(),
            "abc",
            false,
            &cancel,
            &[Duration::from_secs(30)],
            Duration::from_secs(600),
        )
        .unwrap_err();
    assert!(matches!(error, UploadError::Cancelled), "{error:?}");
}

#[test]
fn an_image_uses_image_id_and_a_503_is_explained() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "capture.png", 1000);
    let server = Server::start(vec![
        Reply::new(503).body("IMAGE_DIRECTORY is not configured."),
    ]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();
    let mut image = meta(None);
    image.image = true;

    let error = with_ctl(|ctl| fireshare.upload(&http(), &path, &image, &mut state("s", 0), ctl))
        .unwrap_err();

    match error {
        UploadError::Permanent { title, .. } => {
            assert_eq!(title, "Votre Fireshare n'accepte pas les images")
        }
        other => panic!("{other:?}"),
    }
    let fields = fields(&server.requests()[0]);
    assert_eq!(
        field(&fields, "file").unwrap().file_name.as_deref(),
        Some("capture.png")
    );
    // The link of an image follows the same path, by image_id.
    assert_eq!(image_id(&path).unwrap(), video_id(&path).unwrap());
}

#[test]
fn an_old_fireshare_says_update() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 1000);
    let server = Server::start(vec![Reply::new(404).body("Not Found"), Reply::new(404)]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();

    let error =
        with_ctl(|ctl| fireshare.upload(&http(), &path, &meta(None), &mut state("s", 0), ctl))
            .unwrap_err();
    match error {
        UploadError::Permanent { title, .. } => assert_eq!(title, "Mettez Fireshare à jour"),
        other => panic!("{other:?}"),
    }

    let error = fireshare.check(&http()).unwrap_err();
    match error {
        UploadError::Permanent { title, .. } => assert_eq!(title, "Mettez Fireshare à jour"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn make_public_logs_in_then_puts_private_false() {
    let server = Server::start(vec![
        Reply::new(200)
            .header("Set-Cookie", "session=abc123session; HttpOnly; Path=/")
            .header(
                "Set-Cookie",
                "remember_token=rem456token; Expires=Wed, 01 Jan 2031 00:00:00 GMT; Path=/",
            ),
        Reply::new(200),
    ]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();

    fireshare
        .make_public(&http(), "raid", "hunter2pass", "0123abcd")
        .unwrap();

    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].path, "/api/login");
    let login: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        login,
        serde_json::json!({"username": "raid", "password": "hunter2pass"})
    );
    assert_eq!(requests[1].method, "PUT");
    assert_eq!(requests[1].path, "/api/video/details/0123abcd");
    let cookie = requests[1].header("cookie").unwrap();
    assert!(cookie.contains("session=abc123session"), "{cookie}");
    assert!(cookie.contains("remember_token=rem456token"), "{cookie}");
    assert!(!cookie.contains("Path"), "{cookie}");
    let body: serde_json::Value = serde_json::from_slice(&requests[1].body).unwrap();
    assert_eq!(body, serde_json::json!({"private": false}));
    // The upload token is not the account: it is not sent along.
    assert!(requests[1].header("authorization").is_none());
}

#[test]
fn mfa_and_bad_login_are_reported() {
    let server = Server::start(vec![
        Reply::new(200).json(r#"{"mfa_required":true}"#),
        Reply::new(401).body("Invalid username or password"),
    ]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();

    let error = fireshare
        .make_public(&http(), "raid", "hunter2pass", "id")
        .unwrap_err();
    assert!(matches!(error, PublicError::Mfa), "{error:?}");
    let error = fireshare
        .make_public(&http(), "raid", "hunter2pass", "id")
        .unwrap_err();
    assert!(matches!(error, PublicError::BadLogin), "{error:?}");
    // No PUT after a failed login.
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn the_password_and_the_cookie_never_appear_in_an_error() {
    // A login error that echoes the request.
    let server = Server::start(vec![
        Reply::new(500).body(r#"crash: {"username":"raid","password":"hunter2pass"}"#),
        Reply::new(200).header("Set-Cookie", "session=abc123session; Path=/"),
        Reply::new(500).body("bad session abc123session, password hunter2pass"),
    ]);
    let fireshare = Fireshare::new(&server.url(), "t".into()).unwrap();

    for _ in 0..2 {
        let error = fireshare
            .make_public(&http(), "raid", "hunter2pass", "id")
            .unwrap_err();
        let PublicError::Other(inner) = &error else {
            panic!("{error:?}")
        };
        assert!(inner.is_transient(), "{inner:?}");
        for shown in [format!("{error:?}"), format!("{error}"), inner.to_string()] {
            assert!(!shown.contains("hunter2pass"), "{shown}");
            assert!(!shown.contains("abc123session"), "{shown}");
        }
    }
}

#[test]
fn the_token_never_appears_in_an_upload_error() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = sample_file(dir.path(), "clip.mp4", 1000);
    let server = Server::start(vec![Reply::new(401).body("bad token tok-very-secret-99")]);
    let fireshare = Fireshare::new(&server.url(), "tok-very-secret-99".into()).unwrap();

    let error =
        with_ctl(|ctl| fireshare.upload(&http(), &path, &meta(None), &mut state("s", 0), ctl))
            .unwrap_err();
    assert!(matches!(error, UploadError::Permanent { .. }), "{error:?}");
    assert!(!format!("{error:?}").contains("tok-very-secret-99"));
}
