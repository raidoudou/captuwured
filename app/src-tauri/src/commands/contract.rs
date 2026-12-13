//! The contract between the core and the front: one JSON example per type
//! the front receives, in `app/src/lib/fixtures/<name>.json`. This test
//! compares them with the Rust structures serialized now; `contract.test.ts`
//! checks them against `types.ts`, and the fake backend of `npm run dev`
//! serves them. `UPDATE_FIXTURES=1` writes them again.
//!
//! Every value is built from fixed inputs, never from the machine (paths,
//! dates), so that the files are the same everywhere.

use std::path::{Path, PathBuf};

use clipper_core::config::Config;
use clipper_core::config::profile::{Bitrate, GameProfile, ProfileOverrides, Resolution};
use clipper_core::settings::Codec;
use clipper_library::{
    GameCount, MediaItem, MediaKind, Move, MoveProgress, MoveReport, RescanReport, UploadStatus,
};
use serde::Serialize;

use super::library::{DeleteResult, KeptMedia, LibraryRescan};
use super::settings::{ProfilesView, SettingsView};
use crate::state::LibraryChange;
use crate::status::{BufferStatus, EngineStatus};

const LIBRARY: &str = r"C:\Users\Exemple\Videos\Raidtech Clipper";
const SETTINGS: &str = r"C:\Users\Exemple\AppData\Roaming\Raidtech Clipper";

fn library(path: &str) -> PathBuf {
    Path::new(LIBRARY).join(path)
}

fn clip() -> MediaItem {
    MediaItem {
        id: 42,
        path: library(r"Star Citizen\Star Citizen 2026-12-12 21-04-33.mp4"),
        name: "Star Citizen 2026-12-12 21-04-33.mp4".into(),
        game: "Star Citizen".into(),
        kind: MediaKind::Clip,
        taken_at: "2026-12-12 21:04:33".into(),
        duration_ms: Some(120_000),
        bytes: 742_000_000,
        width: Some(3440),
        height: Some(1440),
        hdr: false,
        upload_status: UploadStatus::None,
        share_url: None,
        mtime_ms: 1_765_569_873_000,
    }
}

fn screenshot() -> MediaItem {
    MediaItem {
        id: 43,
        path: library(r"Bureau\Bureau 2026-12-12 21-10-02.png"),
        name: "Bureau 2026-12-12 21-10-02.png".into(),
        game: "Bureau".into(),
        kind: MediaKind::Screenshot,
        taken_at: "2026-12-12 21:10:02".into(),
        duration_ms: None,
        bytes: 3_400_000,
        width: Some(2560),
        height: Some(1440),
        hdr: false,
        upload_status: UploadStatus::Done,
        share_url: Some("https://clips.example.com/s/abc".into()),
        mtime_ms: 1_765_570_202_000,
    }
}

fn game_profile() -> GameProfile {
    GameProfile {
        exe: "StarCitizen.exe".into(),
        name: Some("Star Citizen".into()),
        overrides: ProfileOverrides {
            fps: Some(120),
            resolution: Some(Resolution::Height(1440)),
            bitrate_mbps: Some(Bitrate::Mbps(80)),
            codec: Some(Codec::H264),
            hotsampling: Some(true),
            ..ProfileOverrides::default()
        },
        file: Path::new(SETTINGS).join(r"profiles\StarCitizen.toml"),
    }
}

fn moved(id: i64, name: &str) -> Move {
    Move {
        id,
        from: library(&format!(r"Star Citizen\{name}")),
        to: Path::new(r"D:\Clips\Star Citizen").join(name),
    }
}

/// `(file name, JSON)` of every fixture.
fn fixtures() -> Vec<(&'static str, serde_json::Value)> {
    fn json(value: impl Serialize) -> serde_json::Value {
        serde_json::to_value(value).unwrap()
    }
    let mut custom = Config {
        library_dir: Some(PathBuf::from(r"D:\Clips")),
        ..Config::default()
    };
    custom.hotkeys.clip = "Ctrl+Shift+F10".into();
    custom.detection.exclude = vec!["obs64.exe".into()];
    vec![
        ("media_item", json(clip())),
        (
            "library_rescan",
            json(LibraryRescan {
                report: RescanReport {
                    added: vec![screenshot()],
                    updated: vec![clip()],
                    removed: vec![7, 8],
                    parts_deleted: 1,
                    root_missing: false,
                    kept_offline: 2,
                    incomplete: vec!["Elden Ring".into()],
                },
                skipped: false,
            }),
        ),
        (
            "library_change",
            json(LibraryChange {
                added: vec![screenshot()],
                updated: Vec::new(),
                removed: vec![7],
                reset: false,
                root_missing: Some(false),
            }),
        ),
        (
            "game_count",
            json(vec![
                GameCount {
                    game: "Bureau".into(),
                    count: 12,
                },
                GameCount {
                    game: "Star Citizen".into(),
                    count: 248,
                },
            ]),
        ),
        (
            "engine_status",
            json(EngineStatus {
                running: true,
                error: None,
                game: Some("Star Citizen".into()),
                game_exe: Some("StarCitizen.exe".into()),
                buffer: Some(BufferStatus {
                    target: "Star Citizen (monitor 1)".into(),
                    width: 3440,
                    height: 1440,
                    fps: 60,
                    codec: "hevc".into(),
                    bitrate_bps: 50_000_000,
                    seconds: 120,
                }),
                pending_settings: false,
            }),
        ),
        (
            "settings_view",
            json(SettingsView {
                config: Some(Config::default()),
                error: None,
                config_file: format!(r"{SETTINGS}\config.toml"),
                library_dir: LIBRARY.into(),
                autostart: false,
                stale: false,
            }),
        ),
        ("config", json(custom)),
        (
            "profiles_view",
            json(ProfilesView {
                profiles: vec![game_profile()],
                warnings: vec![format!(
                    r"{SETTINGS}\profiles\broken.toml: line 2, column 1: unknown field `fsp`; this profile is ignored"
                )],
            }),
        ),
        (
            "delete_result",
            json(DeleteResult {
                deleted: vec![42],
                kept: vec![KeptMedia {
                    id: 43,
                    reason: "the file is open in another program".into(),
                }],
            }),
        ),
        (
            "move_progress",
            json(MoveProgress {
                done: 1,
                total: 2,
                current: library(r"Star Citizen\a.mp4"),
                moved: Some(moved(42, "a.mp4")),
            }),
        ),
        (
            "move_report",
            json(MoveReport {
                moved: vec![moved(42, "a.mp4")],
                failed: vec![(
                    library(r"Star Citizen\b.mp4"),
                    "There is not enough space on the disk. (os error 112)".into(),
                )],
                source_kept: Vec::new(),
            }),
        ),
    ]
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\src\lib\fixtures")
}

#[test]
fn the_fixtures_of_the_front_are_the_rust_types_serialized() {
    let dir = fixtures_dir();
    let update = std::env::var_os("UPDATE_FIXTURES").is_some_and(|v| v == "1");
    let mut stale = Vec::new();
    for (name, value) in fixtures() {
        let file = dir.join(format!("{name}.json"));
        if update {
            std::fs::create_dir_all(&dir).unwrap();
            let text = serde_json::to_string_pretty(&value).unwrap() + "\n";
            std::fs::write(&file, text).unwrap();
            continue;
        }
        let written: Option<serde_json::Value> = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok());
        if written.as_ref() != Some(&value) {
            stale.push(name);
        }
    }
    assert!(
        stale.is_empty(),
        "fixtures out of date: {stale:?} (UPDATE_FIXTURES=1 cargo test -p raidtech-clipper rewrites them)"
    );
}

#[test]
fn the_values_the_front_relies_on() {
    let all: std::collections::HashMap<_, _> = fixtures().into_iter().collect();
    let profile = &all["settings_view"]["config"]["profile"];
    assert_eq!(profile["codec"], "hevc");
    assert_eq!(profile["resolution"], "native");
    assert_eq!(profile["bitrate_mbps"], "auto");
    assert_eq!(
        profile["tracks"],
        serde_json::json!(["mix", "game", "voice", "mic", "gvm"])
    );
    assert_eq!(all["settings_view"]["config"]["ui"]["theme"], "system");
    assert_eq!(all["media_item"]["kind"], "clip");
    // A tuple of Rust: an array of two in JSON.
    assert!(all["move_report"]["failed"][0][1].is_string());
}
