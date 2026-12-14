//! The Fireshare client against a real server (the official Docker image),
//! ignored by default. Run with:
//!
//! ```text
//! $env:FIRESHARE_URL = "http://127.0.0.1:8080"
//! $env:FIRESHARE_TOKEN = "<upload token>"
//! $env:FIRESHARE_USER = "admin"
//! $env:FIRESHARE_PASSWORD = "<password>"
//! cargo test -p clipper-upload --test fireshare_docker -- --ignored
//! ```
//!
//! Needs `ffmpeg` on PATH to make the clip.

use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use clipper_upload::fireshare::{ChunkState, Fireshare, UploadMeta, video_id};
use clipper_upload::{Control, Http, Throttle};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name} to run this test"))
}

/// A short MP4 whose bytes (and so whose Fireshare id) are new on each run.
fn make_clip(path: &Path) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos()
        .to_string();
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-t", "3", "-i"])
        .arg("testsrc2=size=640x360:rate=30")
        .args([
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .args(["-metadata", &format!("comment={stamp}")])
        .arg(path)
        .output()
        .expect("failed to run ffmpeg (is it on PATH?)");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[ignore = "needs a Fireshare server"]
fn a_real_fireshare_takes_a_clip_and_makes_it_public() {
    let fireshare = Fireshare::new(&env("FIRESHARE_URL"), env("FIRESHARE_TOKEN")).unwrap();
    let http = Http::new(Duration::from_secs(10));

    let info = fireshare.check(&http).unwrap();
    assert!(!info.username.is_empty());

    let dir = tempfile::tempdir().unwrap();
    let clip = dir.path().join("Raidtech Clipper test.mp4");
    make_clip(&clip);
    let meta = UploadMeta {
        title: "Raidtech Clipper test".to_owned(),
        game: None,
        last_modified_ms: 1_765_000_000_000,
        image: false,
    };
    let cancel = AtomicBool::new(false);
    let throttle = Throttle::new();
    let mut progress = |_: u64, _: u64| {};
    let mut ctl = Control {
        cancel: &cancel,
        throttle: &throttle,
        progress: &mut progress,
    };
    let mut resume = ChunkState {
        check_sum: String::new(),
        confirmed: 0,
    };
    fireshare
        .upload(&http, &clip, &meta, &mut resume, &mut ctl)
        .unwrap();

    let id = video_id(&clip).unwrap();
    let schedule = [2, 4, 8, 15, 30].map(Duration::from_secs);
    let link = fireshare
        .wait_link(
            &http,
            &id,
            false,
            &cancel,
            &schedule,
            Duration::from_secs(600),
        )
        .unwrap();
    assert!(link.ends_with(&format!("/w/{id}")), "{link}");

    // The link opens without an account (a fresh client: no cookie).
    let anonymous = Http::new(Duration::from_secs(10));
    let page = anonymous.get(&link, &[]).unwrap();
    assert_eq!(page.status, 200, "{}", page.body);

    let login = Http::new(Duration::from_secs(10));
    fireshare
        .make_public(
            &login,
            &env("FIRESHARE_USER"),
            &env("FIRESHARE_PASSWORD"),
            &id,
        )
        .unwrap();
}
