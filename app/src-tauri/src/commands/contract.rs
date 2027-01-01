//! The contract between the core and the front: one JSON example per type
//! the front receives, in `app/src/lib/fixtures/<name>.json`. This test
//! compares them with the Rust structures serialized now; `contract.test.ts`
//! checks them against `types.ts`, and the fake backend of `npm run dev`
//! serves them. `UPDATE_FIXTURES=1` writes them again.
//!
//! Every value is built from fixed inputs, never from the machine (paths,
//! dates), so that the files are the same everywhere.

use std::path::{Path, PathBuf};

use clipper_core::audio::devices::AudioDevice;
use clipper_core::config::Config;
use clipper_core::config::profile::{Bitrate, GameProfile, ProfileOverrides, Resolution};
use clipper_core::settings::Codec;
use clipper_library::{
    GameCount, MediaItem, MediaKind, Move, MoveProgress, MoveReport, RescanReport, ShareStage,
    UploadStatus,
};
use serde::Serialize;

use clipper_core::settings::Track;
use clipper_edit::{
    EditState, FormatKind, ImageEditState, ImageOutput, ImageScale, ImageStamp, LookValues,
    Overlay, OverlayContent, Rect, SourceInfo, SourceStamp, SourceTrack, builtin_looks,
    builtin_preset, builtin_presets, plan_export,
};

use clipper_addons::{AddonType, Origin};

use super::addons::{
    FileInstallPreview, InstalledItem, InstalledView, Replaced, StoreAvailability, StoreItem,
    StoreView, StyleChoice, StyleCssView, ThemeChoice, ThemeModes, ThemeTokensView,
};
use super::audio::AudioDevicesView;
use super::editor::{
    EditorView, ImageEditorView, ImageExport, LookLeftOut, LookView, LooksView, TrackView,
};
use super::engine::RunningProgram;
use super::library::{AssignResult, DeleteResult, GameTile, KeptMedia, LibraryRescan};
use super::sessions::{PeriodGame, PeriodRecap, SessionDetail, SessionGame, SessionSummary};
use super::settings::{ProfilesView, SettingsView};
use super::update::{AppUpdate, UpdateProgress};
use super::youtube::YoutubeDraft;
use super::share::{
    ShareManyResult, ShareSettingsView, ShareStartResult, SxcuPreview, UploaderView,
};
use crate::covers::Cover;
use crate::exe_icons::ExeIcon;
use crate::exports::{ExportEvent, ExportPhase};
use crate::i18n::{LanguageChoice, LanguageView};
use crate::shares::batch::{BatchView, ManyRequest};
use crate::shares::{ShareItem, ShareRequest};
use crate::state::LibraryChange;
use crate::status::{BufferStatus, EngineStatus};

const LIBRARY: &str = r"C:\Users\Exemple\Videos\Captuwured";
const SETTINGS: &str = r"C:\Users\Exemple\AppData\Roaming\Captuwured";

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
        favourite: false,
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
        favourite: true,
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

/// The evening of [`clip`] and [`screenshot`].
fn session() -> SessionSummary {
    SessionSummary {
        id: "2026-12-12 20:31:07".into(),
        start: "2026-12-12 20:31:07".into(),
        end: "2026-12-12 23:14:40".into(),
        seconds: Some(9_780),
        games: vec![SessionGame {
            game: "Star Citizen".into(),
            icon: Some(ExeIcon {
                key: "737461726369746978656e2e657865".into(),
                mtime_ms: 1_765_540_100_000,
            }),
        }],
        clips: 1,
        screenshots: 1,
        covers: vec![clip(), screenshot()],
    }
}

/// The week of [`session`].
fn period_recap() -> PeriodRecap {
    PeriodRecap {
        kind: clipper_library::periods::PeriodKind::Week,
        from: "2026-12-07".into(),
        to: "2026-12-13".into(),
        previous: Some("2026-12-05".into()),
        next: None,
        seconds: Some(9_780),
        played_since: Some("2026-12-08".into()),
        days: 1,
        games: vec![PeriodGame {
            share: clipper_library::periods::GameShare {
                game: "Star Citizen".into(),
                seconds: Some(9_780),
                clips: 1,
                screenshots: 0,
                new: true,
            },
            icon: None,
        }],
        clips: 1,
        screenshots: 0,
        favourites: 0,
        hour: Some(21),
        chart: vec![clipper_library::periods::Bucket {
            start: "2026-12-12".into(),
            end: "2026-12-12".into(),
            seconds: 9_780,
            captures: 1,
            game: Some("Star Citizen".into()),
        }],
        biggest: Some(session()),
        media: vec![clip()],
    }
}

fn session_detail() -> SessionDetail {
    SessionDetail {
        summary: session(),
        stretches: vec![clipper_library::sessions::Stretch {
            game: "Star Citizen".into(),
            start: "2026-12-12 20:31:07".into(),
            end: "2026-12-12 23:14:40".into(),
            recorded: true,
        }],
        media: vec![clip(), screenshot()],
        copies: vec![44],
    }
}

/// The analysis of [`clip`]: HEVC 3440×1440 at 60 fps, one keyframe per
/// second, the tracks Mix, Jeu and Micro (no Discord).
fn clip_info() -> SourceInfo {
    SourceInfo {
        duration_us: 120_000_000,
        width: 3440,
        height: 1440,
        fps: (60, 1),
        codec: Some(Codec::Hevc),
        video_bitrate_bps: 50_000_000,
        has_b_frames: false,
        keyframes_us: (0..120).map(|second| second * 1_000_000).collect(),
        tracks: [(1, Track::Mix), (2, Track::Game), (3, Track::Mic)]
            .into_iter()
            .map(|(stream_index, track)| SourceTrack {
                stream_index,
                track,
            })
            .collect(),
        gvm_stream: None,
        audio_streams: 0,
    }
}

/// The raw [`clip`], as the editor first opens it.
fn clip_edit() -> EditState {
    let clip = clip();
    let stamp = SourceStamp {
        bytes: clip.bytes,
        mtime_ms: clip.mtime_ms,
        duration_ms: 120_000,
    };
    EditState::new(stamp, true)
}

/// What `editor_load` answers for [`clip`]; the waveforms are cut to 8
/// slices (1 000 in the app).
fn editor_view() -> EditorView {
    let info = clip_info();
    let url = |file: &str| format!("http://edit.localhost/0123456789abcdef/{file}");
    EditorView {
        item: clip(),
        duration_ms: 120_000,
        width: info.width,
        height: info.height,
        fps: info.fps,
        codec: info.codec,
        source_url: url("source"),
        filmstrip_url: url("filmstrip.jpg"),
        tracks: info
            .tracks
            .iter()
            .map(|track| TrackView {
                track: track.track,
                url: url(&format!("track-{}.m4a", track.stream_index)),
                waveform: vec![0, 12, 180, 255, 96, 40, 8, 0],
            })
            .collect(),
        // As the window gets them, in English.
        state: super::editor::edit_shown(clip_edit()),
        warning: None,
        presets: super::editor::presets_shown(builtin_presets()),
    }
}

/// What `image_editor_load` answers for [`screenshot`]: cropped, one zone
/// blurred, the look Cinema, a text, halved, as a WebP.
fn image_editor_view() -> ImageEditorView {
    let shot = screenshot();
    let stamp = ImageStamp {
        bytes: shot.bytes,
        mtime_ms: shot.mtime_ms,
        width: 2560,
        height: 1440,
    };
    let mut state = ImageEditState::new(stamp);
    state.crop = Some(Rect {
        x: 320,
        y: 0,
        w: 1920,
        h: 1080,
    });
    state.blurs = vec![Rect {
        x: 2200,
        y: 40,
        w: 300,
        h: 80,
    }];
    let cinema = &builtin_looks()[2];
    state.look = cinema.values;
    state.look_name = Some(cinema.name.clone());
    state.overlays = vec![Overlay {
        content: OverlayContent::Text {
            text: "GG".into(),
            font: "Impact".into(),
            bold: true,
            color: "#FFD400".into(),
            shadow: true,
        },
        x: 0.5,
        y: 0.9,
        width: 0.2,
        opacity: 1.0,
    }];
    state.scale = ImageScale::Half;
    state.output = ImageOutput::Webp;
    ImageEditorView {
        id: shot.id,
        name: shot.name,
        width: stamp.width,
        height: stamp.height,
        url: "http://edit.localhost/0123456789abcdef/screenshot.jpg".into(),
        state,
        looks: looks_view().looks,
        game: shot.game,
        taken_at: shot.taken_at,
        warning: None,
    }
}

/// What `editor_plan` answers for a fast export of [`clip`] in MKV cut from
/// 12,5 s to 100 s, with a passage of half a second removed (too short for
/// the fast mode) and another of 17 s.
fn export_plan() -> super::editor::PlanView {
    let mut edit = clip_edit();
    edit.container = clipper_edit::Container::Mkv;
    edit.start_ms = 12_500;
    edit.end_ms = 100_000;
    edit.splits_ms = vec![30_200, 30_700, 48_000, 65_000];
    edit.removed_ms = vec![30_200, 48_000];
    plan_export(
        &edit,
        &clip_info(),
        &builtin_preset(FormatKind::Original),
        "Star Citizen 2026-12-12 21-04-33",
        "edited",
    )
    .map(super::editor::PlanView::of)
    .unwrap()
}

/// What `looks_list` answers: the built-in looks (labels in English), then
/// one of the user's.
fn looks_view() -> LooksView {
    let mut looks: Vec<LookView> = builtin_looks().into_iter().map(LookView::of).collect();
    looks.push(LookView {
        name: "Moody".into(),
        label: "Moody".into(),
        builtin: false,
        values: LookValues {
            contrast: 0.3,
            saturation: -0.2,
            vignette: 0.25,
            ..LookValues::default()
        },
    });
    LooksView {
        looks,
        left_out: vec![LookLeftOut {
            file: "broken.toml".into(),
            reason: "grain: between 0 and 1".into(),
        }],
    }
}

/// A share of [`clip`] to Fireshare, done, the video left private: a line
/// of the « Partages » panel.
fn share_done() -> ShareItem {
    ShareItem {
        id: 12,
        media_id: 42,
        media_name: clip().name,
        destination: "fireshare".into(),
        destination_label: "Fireshare".into(),
        stage: ShareStage::Done,
        progress: 1.0,
        error: None,
        note: Some("la vidéo est restée privée (double authentification activée)".into()),
        url: Some("https://clips.example.com/w/0123456789abcdef0123456789abcdef".into()),
        attempts: 1,
        next_try_ms: None,
        updated_ms: 1_765_570_500_000,
        // Asked public, it stayed private.
        public: false,
        waits_for_game: false,
        waits_for_account: false,
        can_cancel: false,
    }
}

/// A share of [`screenshot`] to catbox.moe being sent, after a failed try:
/// the payload of `share-changed`.
fn share_uploading() -> ShareItem {
    ShareItem {
        id: 13,
        media_id: 43,
        media_name: screenshot().name,
        destination: "sxcu:catbox.moe".into(),
        destination_label: "catbox.moe".into(),
        stage: ShareStage::Uploading,
        progress: 0.5,
        error: Some("Serveur injoignable : nouvel essai dans 30 s".into()),
        note: None,
        url: None,
        attempts: 2,
        next_try_ms: Some(1_765_570_530_000),
        updated_ms: 1_765_570_502_000,
        public: false,
        waits_for_game: false,
        waits_for_account: false,
        can_cancel: true,
    }
}

/// The « Partage » section of the settings: Fireshare configured, one
/// uploader imported.
fn share_settings() -> ShareSettingsView {
    let mut config = Config::default().share;
    config.fireshare_url = Some("https://clips.example.com".into());
    config.fireshare_user = Some("admin".into());
    config.public_ok = vec!["catbox.moe".into()];
    ShareSettingsView {
        config,
        fireshare_token_set: true,
        fireshare_password_set: false,
        uploaders: vec![
            UploaderView {
                name: "Zipline".into(),
                url: "https://zipline.example.com/api/upload".into(),
                secrets: vec!["Authorization".into()],
                secrets_saved: vec!["Authorization".into()],
                addon: None,
            },
            UploaderView {
                name: "Discord webhook".into(),
                url: "{secret:webhook_url}".into(),
                secrets: vec!["webhook_url".into()],
                secrets_saved: vec![],
                addon: Some("Discord webhook".into()),
            },
        ],
    }
}

/// `share_preview_sxcu` of a `.sxcu` with a secret header.
fn sxcu_preview() -> SxcuPreview {
    SxcuPreview {
        name: "Zipline".into(),
        host: "https://zipline.example.com".into(),
        method: "POST".into(),
        body: "multipart",
        secrets: vec!["Authorization".into()],
        builtin: false,
        replaces: false,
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
        // Fixed texts, not the catalogs: they grow with every string.
        (
            "language_view",
            json(LanguageView {
                code: "fr".into(),
                system: "fr".into(),
                languages: vec![
                    LanguageChoice {
                        code: "en".into(),
                        name: "English".into(),
                    },
                    LanguageChoice {
                        code: "fr".into(),
                        name: "Français".into(),
                    },
                ],
                catalog: [
                    ("tray.quit".to_string(), "Quitter".to_string()),
                    ("common.clip_count.one".into(), "{count} clip".into()),
                ]
                .into(),
                fallback: [
                    ("tray.quit".to_string(), "Quit".to_string()),
                    ("tray.settings".into(), "Settings…".into()),
                ]
                .into(),
                anti_uwu: false,
            }),
        ),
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
            "cleaning",
            json(vec![clipper_library::cleaning::Suggestion {
                item: clip(),
                reasons: vec![
                    clipper_library::cleaning::Reason::SameMoment,
                    clipper_library::cleaning::Reason::Large,
                ],
                same_as: Some(clip()),
            }]),
        ),
        (
            "delete_result",
            json(DeleteResult {
                undo: Some(1),
                deleted: vec![42],
                kept: vec![KeptMedia {
                    id: 43,
                    reason: "the file is open in another program".into(),
                }],
            }),
        ),
        (
            "assign_result",
            json(AssignResult {
                moved: vec![clip()],
                kept: vec![KeptMedia {
                    id: 43,
                    reason: "the file is open in another program".into(),
                }],
            }),
        ),
        ("period_recap", json(period_recap())),
        ("session", json(session_detail())),
        ("sessions", json(vec![session()])),
        (
            "recap_event",
            json(crate::recap::RecapEvent {
                token: "0123456789abcdef".into(),
                phase: crate::recap::RecapPhase::Done,
                progress: 1.0,
                bytes: Some(9_800_000),
                fits: Some(true),
                error: None,
            }),
        ),
        (
            "game_tiles",
            json(vec![
                GameTile {
                    game: "Star Citizen".into(),
                    count: 12,
                    bytes: 3_200_000_000,
                    latest: Some(clip()),
                    cover: Some(Cover {
                        key: "7374617220636974697a656e".into(),
                        mtime_ms: 1_765_540_000_000,
                    }),
                    exe: Some("StarCitizen.exe".into()),
                    icon: Some(ExeIcon {
                        key: "737461726369746978656e2e657865".into(),
                        mtime_ms: 1_765_540_100_000,
                    }),
                },
                GameTile {
                    game: "Bureau".into(),
                    count: 0,
                    bytes: 0,
                    latest: None,
                    cover: None,
                    exe: None,
                    icon: None,
                },
            ]),
        ),
        (
            "audio_devices",
            json(AudioDevicesView {
                inputs: vec![AudioDevice {
                    id: "{0.0.1.00000000}.{6a1f3b52-0c7e-4d0e-9d55-1f0f8a5b7c21}".into(),
                    name: "Microphone (Yeti GX)".into(),
                }],
                outputs: vec![AudioDevice {
                    id: "{0.0.0.00000000}.{c2d9e6a4-7b13-4f58-8a60-93b1d47e5f02}".into(),
                    name: "Headphones (A50)".into(),
                }],
            }),
        ),
        (
            "running_programs",
            json(vec![
                RunningProgram {
                    exe: "StarCitizen.exe".into(),
                    title: "Star Citizen".into(),
                    current: true,
                    icon: Some(ExeIcon {
                        key: "737461726369746978656e2e657865".into(),
                        mtime_ms: 1_765_540_100_000,
                    }),
                },
                RunningProgram {
                    exe: "ShareX.exe".into(),
                    title: "ShareX".into(),
                    current: false,
                    icon: None,
                },
            ]),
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
        // The editor. `EditState` alone is `edit-state.json`, written by the
        // tests of `clipper-edit` (with `kept-ranges.json`).
        ("editor_view", json(editor_view())),
        ("export_plan", json(export_plan())),
        (
            "presets",
            json(super::editor::presets_shown(builtin_presets())),
        ),
        ("looks_view", json(looks_view())),
        // The screenshot editor.
        ("image_editor_view", json(image_editor_view())),
        (
            "image_export",
            json(ImageExport::Written(
                library(r"Bureau\Bureau 2026-12-12 21-10-02 (edited).webp")
                    .to_string_lossy()
                    .into_owned(),
            )),
        ),
        // The error of a command that tells it by a code (`editor_load`).
        (
            "command_error",
            json(super::CommandError::coded(
                super::editor::EDITOR_OVERTAKEN,
                crate::i18n::tr("error.editor.overtaken", &[]),
            )),
        ),
        // The shares.
        ("share_item", json(share_done())),
        ("share_event", json(share_uploading())),
        ("share_settings", json(share_settings())),
        (
            "youtube_status",
            json(crate::youtube::YoutubeStatus {
                phase: crate::youtube::Phase::Connected,
                channel: Some("Raidou".into()),
                message: None,
            }),
        ),
        (
            "youtube_draft",
            json(YoutubeDraft {
                title: "Star Citizen · December 12, 2026".into(),
                description: String::new(),
                visibility: clipper_upload::youtube::Visibility::Unlisted,
                sounds: vec![
                    clipper_edit::SoundChoice::Voices,
                    clipper_edit::SoundChoice::Game,
                ],
                sound: Some(clipper_edit::SoundChoice::Voices),
                sound_missing: false,
                long: false,
            }),
        ),
        ("sxcu_preview", json(sxcu_preview())),
        // « Partager » to catbox.moe before its public warning is accepted.
        (
            "share_start",
            json(ShareStartResult::from(ShareRequest::NeedsPublicOk(
                "catbox.moe".into(),
            ))),
        ),
        // « Partager (3) » to catbox.moe.
        (
            "share_start_many",
            json(ShareManyResult::from(ManyRequest::Started {
                batch: 4,
                count: 3,
            })),
        ),
        // Its end: two links, one failure, an album possible.
        (
            "share_batch",
            json(BatchView {
                batch: 4,
                done: 2,
                failed: 1,
                links: vec![
                    "https://files.catbox.moe/ab12cd.mp4".into(),
                    "https://files.catbox.moe/ef34gh.png".into(),
                ],
                files: 0,
                files_copied: 0,
                album: true,
                album_url: None,
            }),
        ),
        (
            "export_event",
            json(ExportEvent {
                media_id: 42,
                phase: ExportPhase::Done,
                progress: 1.0,
                path: Some(library(
                    r"Star Citizen\Star Citizen 2026-12-12 21-04-33 (édité).mp4",
                )),
                copy_id: Some(44),
                error: None,
                replaced: false,
            }),
        ),
        ("addons_installed", json(installed_view())),
        ("addons_store", json(store_view())),
        ("addon_file_preview", json(file_preview())),
        ("addons_themes", json(theme_choices())),
        ("addons_styles", json(style_choices())),
        ("addon_style_css", json(style_css())),
        (
            "app_update",
            json(AppUpdate {
                version: "0.1.3".into(),
                current: "0.1.2".into(),
                notes: Some("- Faster thumbnails.\n- The library opens on the last game.".into()),
            }),
        ),
        (
            "app_update_progress",
            json(UpdateProgress { downloaded: 6_291_456, total: Some(18_874_368) }),
        ),
    ]
}

/// Add-ons › Installed: a theme from the store with an update, a language
/// hidden by a hand pack, the Discord webhook installed by hand.
fn installed_view() -> InstalledView {
    InstalledView {
        addons: vec![
            InstalledItem {
                id: "theme-sauge".into(),
                name: "Sauge".into(),
                r#type: AddonType::Theme,
                version: "1.0.0".into(),
                author: "Raidtech".into(),
                description: "A soft green theme".into(),
                origin: Origin::Store,
                update: Some("1.1.0".into()),
                in_use: true,
                note: None,
                preview: Some("http://thumb.localhost/addon/theme-sauge@1.0.0".into()),
            },
            InstalledItem {
                id: "discord-webhook".into(),
                name: "Discord webhook".into(),
                r#type: AddonType::Sharing,
                version: "1.0.0".into(),
                author: "Raidtech".into(),
                description: "Send to a Discord channel".into(),
                origin: Origin::File,
                update: None,
                in_use: false,
                note: None,
                preview: None,
            },
            InstalledItem {
                id: "language-de".into(),
                name: "Deutsch".into(),
                r#type: AddonType::Language,
                version: "1.0.0".into(),
                author: "Raidtech".into(),
                description: "German".into(),
                origin: Origin::Store,
                update: None,
                in_use: false,
                note: Some(r"Hidden by languages\de.json".into()),
                preview: None,
            },
        ],
        updates: 1,
    }
}

/// Add-ons › Store: one of each availability.
fn store_view() -> StoreView {
    let item = |id: &str, r#type, availability, needs: Option<&str>| StoreItem {
        id: id.into(),
        name: id.into(),
        r#type,
        version: "1.1.0".into(),
        author: "Raidtech".into(),
        description: "An add-on".into(),
        size: 2048,
        preview: Some(format!("http://thumb.localhost/addon-store/{id}@1.1.0")),
        availability,
        needs: needs.map(str::to_owned),
    };
    StoreView {
        addons: vec![
            item(
                "theme-sauge",
                AddonType::Theme,
                StoreAvailability::Update,
                None,
            ),
            item(
                "theme-nuit",
                AddonType::Theme,
                StoreAvailability::Install,
                None,
            ),
            item(
                "discord-webhook",
                AddonType::Sharing,
                StoreAvailability::Installed,
                None,
            ),
            item(
                "language-es",
                AddonType::Language,
                StoreAvailability::NeedsApp,
                Some("0.9.0"),
            ),
        ],
    }
}

/// `addon_inspect_file` of a theme that replaces the store one.
fn file_preview() -> FileInstallPreview {
    FileInstallPreview {
        id: "theme-sauge".into(),
        name: "Sauge".into(),
        r#type: AddonType::Theme,
        version: "1.2.0".into(),
        author: "Someone".into(),
        description: "A soft green theme".into(),
        replaces: Some(Replaced {
            name: "Sauge".into(),
            version: "1.0.0".into(),
            origin: Origin::Store,
        }),
        sha256: "9f2c".repeat(16),
    }
}

/// The theme add-ons of Appearance: one in both modes, one dark only.
fn theme_choices() -> Vec<ThemeChoice> {
    // A mode: its base and the colours over it (light ones on the light
    // base, dark ones on the dark base, as a real add-on has them).
    let tokens = |dark: bool, acc: &str| ThemeTokensView {
        base: if dark { "system-dark" } else { "system-light" },
        tokens: if dark {
            [
                ("--acc", acc),
                ("--mica", "#1A211C"),
                ("--main", "#1E2620"),
                ("--tx", "#EEF2EA"),
            ]
        } else {
            [
                ("--acc", acc),
                ("--mica", "#EEF2EA"),
                ("--main", "#F4F7F2"),
                ("--tx", "#1B1F1A"),
            ]
        }
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect(),
    };
    vec![
        ThemeChoice {
            id: "theme-sauge".into(),
            name: "Sauge".into(),
            modes: ThemeModes {
                light: Some(tokens(false, "#2E7D5B")),
                dark: Some(tokens(true, "#7FC8A0")),
            },
        },
        ThemeChoice {
            id: "theme-nuit".into(),
            name: "Nuit".into(),
            modes: ThemeModes {
                light: None,
                dark: Some(tokens(true, "#8AB4F8")),
            },
        },
    ]
}

/// The style add-ons of Appearance: one from the store with its matching
/// theme, one by hand made for another contract.
fn style_choices() -> Vec<StyleChoice> {
    vec![
        StyleChoice {
            id: "style-retro95".into(),
            name: "Rétro 95".into(),
            version: "1.0.0".into(),
            contract_ok: true,
            preview: Some("http://thumb.localhost/addon/style-retro95@1.0.0".into()),
            has_theme: true,
            origin: Origin::Store,
        },
        StyleChoice {
            id: "style-old".into(),
            name: "Old".into(),
            version: "0.3.0".into(),
            contract_ok: false,
            preview: None,
            has_theme: false,
            origin: Origin::File,
        },
    ]
}

/// ddon_style_css of a style with a font.
fn style_css() -> StyleCssView {
    StyleCssView {
        id: "style-retro95".into(),
        version: "1.0.0".into(),
        css: clipper_addons::rewrite_style_css(
            "@font-face { font-family: W95; src: url(\"w95.woff2\"); }",
            "http://thumb.localhost/style/style-retro95@1.0.0",
        ),
    }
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
        "fixtures out of date: {stale:?} (UPDATE_FIXTURES=1 cargo test -p captuwured rewrites them)"
    );
}

#[test]
fn an_edit_state_with_every_new_field_round_trips() {
    // Written by the tests of `clipper-edit`.
    let text = std::fs::read_to_string(fixtures_dir().join("edit-state.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    for field in [
        "look",
        "look_name",
        "fade_in_ms",
        "fade_out_ms",
        "normalize",
        "speeds",
        "overlays",
        "frame_keys",
    ] {
        assert!(
            json.get(field).is_some(),
            "{field} missing from the fixture"
        );
    }
    let state: EditState = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(serde_json::to_value(&state).unwrap(), json);
    assert!(!state.look.is_neutral());
    assert_eq!(state.look_name.as_deref(), Some("Vivid"));
    assert_eq!((state.fade_in_ms, state.fade_out_ms), (500, 1000));
    assert!(state.normalize);
    assert_eq!(state.speeds.len(), 1);
    assert_eq!(state.overlays.len(), 3);
    assert_eq!(state.frame_keys.len(), 2);
    // As the window sends it back: the same once made consistent.
    assert_eq!(state.clone().validate().unwrap(), state);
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
    // One enlarged screenshot hotkey per factor: no profile setting.
    assert!(profile.get("hotsampling").is_none(), "{profile}");
    assert!(profile.get("hotsampling_factor").is_none(), "{profile}");
    assert_eq!(
        all["settings_view"]["config"]["hotkeys"],
        serde_json::json!({
            "clip": "Alt+F10",
            "screenshot": "Alt+F1",
            "toggle_buffer": "Alt+F9",
            "hotsample_x2": "Alt+F2",
            "hotsample_x3": "Alt+F3",
            "hotsample_x4": "Alt+F5"
        })
    );
    assert!(
        all["profiles_view"]["profiles"][0]["overrides"]
            .get("hotsampling_factor")
            .is_none()
    );
    assert_eq!(all["settings_view"]["config"]["ui"]["theme"], "auto");
    assert_eq!(all["settings_view"]["config"]["ui"]["language"], "system");
    assert_eq!(all["media_item"]["kind"], "clip");
    // A tuple of Rust: an array of two in JSON.
    assert!(all["move_report"]["failed"][0][1].is_string());

    let view = &all["editor_view"];
    assert_eq!(view["fps"], serde_json::json!([60, 1]));
    assert_eq!(view["codec"], "hevc");
    assert_eq!(
        view["source_url"],
        "http://edit.localhost/0123456789abcdef/source"
    );
    assert_eq!(
        view["tracks"][1],
        serde_json::json!({
            "track": "game",
            "url": "http://edit.localhost/0123456789abcdef/track-2.m4a",
            "waveform": [0, 12, 180, 255, 96, 40, 8, 0]
        })
    );
    assert_eq!(view["state"]["format"]["kind"], "original");
    assert!(view["state"]["format"]["crop"].is_null());
    assert_eq!(view["state"]["audio"]["mode"], "original");
    assert!(view["warning"].is_null());
    assert_eq!(view["presets"], all["presets"]);
    assert_eq!(all["presets"][1]["format"], "vertical_crop");
    assert_eq!(all["presets"][0]["codec"], "same");
    assert_eq!(all["presets"][0]["audio"], "all_tracks");

    let image = &all["image_editor_view"];
    assert_eq!(
        (image["width"].as_u64(), image["height"].as_u64()),
        (Some(2560), Some(1440))
    );
    assert_eq!(
        image["state"]["crop"],
        serde_json::json!({ "x": 320, "y": 0, "w": 1920, "h": 1080 })
    );
    assert_eq!(image["state"]["source"]["width"], 2560);
    assert_eq!(image["state"]["scale"], "half");
    assert_eq!(image["state"]["output"], "webp");
    assert_eq!(image["state"]["look_name"], "Cinema");
    assert_eq!(image["looks"], all["looks_view"]["looks"]);
    assert!(image["warning"].is_null());
    assert!(all["image_export"].is_string());

    let plan = &all["export_plan"];
    assert_eq!(plan["quality"], "fast");
    assert_eq!(plan["fast_allowed"], true);
    assert_eq!(plan["codec"], "hevc");
    // Starts moved back to keyframes; the short removal is kept.
    assert_eq!(
        plan["segments_us"],
        serde_json::json!([[12_000_000, 48_000_000], [65_000_000, 100_000_000i64]])
    );
    assert_eq!(plan["start_extra_ms"], 500);
    assert_eq!(plan["removals_dropped"], 1);
    assert_eq!(plan["warnings"].as_array().unwrap().len(), 1);
    assert_eq!(
        plan["warnings"][0],
        "1 removed passage is too short for the fast export: it will be kept. Choose Precise to remove it."
    );
    assert_eq!(
        plan["file_stem"],
        "Star Citizen 2026-12-12 21-04-33 (edited)"
    );
    assert_eq!(plan["audio"][0]["sources"], serde_json::json!([[1, 1.0]]));
    assert_eq!(plan["audio"][0]["default"], true);

    assert_eq!(all["share_item"]["stage"], "done");
    assert_eq!(all["share_event"]["stage"], "uploading");
    assert_eq!(all["share_event"]["destination"], "sxcu:catbox.moe");
    assert_eq!(all["share_start"]["kind"], "needs_public_ok");
    assert_eq!(all["share_start"]["name"], "catbox.moe");
    let sharing = &all["share_settings"];
    assert_eq!(sharing["fireshare_token_set"], true);
    let keys = |value: &serde_json::Value| {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    // The `[share]` of the settings, as `config-changed` carries it.
    assert_eq!(keys(&sharing["config"]), keys(&all["config"]["share"]));
    assert_eq!(
        sharing["uploaders"][0]["secrets"],
        serde_json::json!(["Authorization"])
    );

    let looks = all["looks_view"]["looks"].as_array().unwrap();
    assert_eq!(looks.len(), 7);
    assert_eq!(
        looks[5],
        serde_json::json!({
            "name": "Black and white",
            "label": "Black and white",
            "builtin": true,
            "values": {
                "exposure": 0.0, "contrast": 0.2, "saturation": -1.0, "vibrance": 0.0,
                "temperature": 6500.0, "sharpness": 0.0, "vignette": 0.0, "grain": 0.1
            }
        })
    );
    assert_eq!(looks[6]["builtin"], false);
    assert_eq!(super::editor::OVERLAY_SIZE, "overlay_size");

    let event = &all["export_event"];
    assert_eq!(event["phase"], "done");
    assert_eq!(event["copy_id"], 44);
    assert!(event["error"].is_null());
}
