//! The messages of the link: one JSON object per line, UTF-8. A client sends
//! [`Request`]s; the app answers each with its `id`, and tells [`Event`]s.
//! A media is an id of the index, never a path. `messages.json` holds one of
//! each: the programs at the other end are tested against that file.

use clipper_library::{MediaItem, MediaKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::status::EngineStatus;

/// Goes up when a client written for the version before would no longer
/// understand the app.
pub const PROTOCOL: u32 = 1;

/// The factors of an enlarged screenshot. Told in `hello`: a client knows
/// from it that the app has the order.
pub const HOTSAMPLE: [u32; 3] = [2, 3, 4];

/// Captures listed at most, and when the client does not say how many.
const MAX_RECENT: u32 = 24;
const DEFAULT_RECENT: u32 = 12;

/// What a client asks for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Order {
    Clip,
    Screenshot,
    /// A screenshot of the game, one of [`HOTSAMPLE`] times larger.
    Hotsample {
        factor: u32,
    },
    Recording {
        on: bool,
    },
    Recent {
        #[serde(default = "default_recent")]
        count: u32,
    },
    Thumb {
        media: i64,
        /// Sharp enough to fill the screen of the client.
        #[serde(default)]
        large: bool,
    },
    Open {
        media: i64,
    },
}

fn default_recent() -> u32 {
    DEFAULT_RECENT
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    pub order: Order,
}

/// The request on `line`. `Err`: not one the app knows, with its id when it
/// has one. Fields the app does not know are ignored.
pub fn parse(line: &str) -> Result<Request, Option<u64>> {
    let value: Value = serde_json::from_str(line).map_err(|_| None)?;
    let id = value.get("id").and_then(Value::as_u64).ok_or(None)?;
    let mut order = serde_json::from_value(value).map_err(|_| Some(id))?;
    match &mut order {
        Order::Recent { count } => *count = (*count).min(MAX_RECENT),
        Order::Hotsample { factor } if !HOTSAMPLE.contains(factor) => return Err(Some(id)),
        _ => {}
    }
    Ok(Request { id, order })
}

/// What an order gives back.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// Asked: how it ends is an [`Event`].
    Done,
    Recent(Vec<Capture>),
    /// A JPEG, in base64.
    Thumb(String),
}

/// The line that answers the request `id` (`None`: it had none).
pub fn answer(id: Option<u64>, result: Result<Answer, String>) -> String {
    match result {
        Ok(Answer::Done) => json!({ "id": id, "ok": true }),
        Ok(Answer::Recent(recent)) => json!({ "id": id, "ok": true, "recent": recent }),
        Ok(Answer::Thumb(jpeg)) => json!({ "id": id, "ok": true, "jpeg": jpeg }),
        Err(error) => json!({ "id": id, "ok": false, "error": error }),
    }
    .to_string()
}

/// A clip or a screenshot of the library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Capture {
    pub media: i64,
    pub kind: MediaKind,
    pub game: String,
    /// Local time, `YYYY-MM-DD HH:MM:SS`.
    pub taken_at: String,
    pub duration_ms: Option<u64>,
    pub favourite: bool,
}

impl From<&MediaItem> for Capture {
    fn from(item: &MediaItem) -> Capture {
        Capture {
            media: item.id,
            kind: item.kind,
            game: item.game.clone(),
            taken_at: item.taken_at.clone(),
            duration_ms: item.duration_ms,
            favourite: item.favourite,
        }
    }
}

/// What the app does now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RemoteStatus {
    /// The engine runs (it may be waiting for a game).
    pub running: bool,
    /// Why it does not.
    pub error: Option<String>,
    pub game: Option<String>,
    pub recording: bool,
    /// How many seconds are kept while it records.
    pub seconds: Option<u32>,
}

impl From<&EngineStatus> for RemoteStatus {
    fn from(status: &EngineStatus) -> RemoteStatus {
        RemoteStatus {
            running: status.running,
            error: status.error.clone(),
            game: status.game.clone(),
            recording: status.buffer.is_some(),
            seconds: status.buffer.as_ref().map(|buffer| buffer.seconds),
        }
    }
}

/// What the app tells every client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// The first line a client gets.
    Hello {
        protocol: u32,
        version: String,
        hotsample: [u32; 3],
    },
    Status(RemoteStatus),
    /// A clip or a screenshot is saved, and indexed.
    Saved(Capture),
    /// An order (from here or a hotkey) was refused, or failed.
    Failed {
        message: String,
    },
    /// The enlarged screenshot being taken will be a normal one: the game
    /// did not follow, or is not there. `Saved` comes next.
    NotEnlarged,
    /// The captures changed: `recent` is to be asked again.
    Library,
}

/// `event` as a line, without its line break.
pub fn line(event: &Event) -> String {
    serde_json::to_string(event).expect("an event is always JSON")
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use clipper_library::UploadStatus;

    use super::*;
    use crate::status::BufferStatus;

    fn item() -> MediaItem {
        MediaItem {
            id: 42,
            path: PathBuf::from(r"C:\SECRET\SECRET.mp4"),
            name: "SECRET.mp4".into(),
            game: "Star Citizen".into(),
            kind: MediaKind::Clip,
            taken_at: "2026-12-23 21:04:33".into(),
            duration_ms: Some(60_000),
            bytes: 742_000_000,
            width: Some(3440),
            height: Some(1440),
            hdr: false,
            upload_status: UploadStatus::None,
            share_url: None,
            mtime_ms: 1_766_520_273_000,
            favourite: false,
        }
    }

    fn screenshot() -> Capture {
        Capture {
            media: 43,
            kind: MediaKind::Screenshot,
            duration_ms: None,
            favourite: true,
            ..Capture::from(&item())
        }
    }

    fn recording() -> EngineStatus {
        EngineStatus {
            running: true,
            error: None,
            game: Some("Star Citizen".into()),
            game_exe: Some("StarCitizen.exe".into()),
            buffer: Some(BufferStatus {
                target: "Star Citizen".into(),
                width: 3440,
                height: 1440,
                fps: 60,
                codec: "hevc".into(),
                bitrate_bps: 50_000_000,
                seconds: 60,
            }),
            pending_settings: false,
        }
    }

    const REQUESTS: [&str; 7] = [
        r#"{"id":1,"do":"clip"}"#,
        r#"{"id":2,"do":"screenshot"}"#,
        r#"{"id":3,"do":"recording","on":true}"#,
        r#"{"id":4,"do":"recent","count":12}"#,
        r#"{"id":5,"do":"thumb","media":42,"large":false}"#,
        r#"{"id":6,"do":"open","media":42}"#,
        r#"{"id":7,"do":"hotsample","factor":2}"#,
    ];

    fn events() -> Vec<Event> {
        vec![
            Event::Hello {
                protocol: PROTOCOL,
                version: "0.1.3".into(),
                hotsample: HOTSAMPLE,
            },
            Event::Status(RemoteStatus::from(&recording())),
            Event::Status(RemoteStatus {
                error: Some("No encoder".into()),
                ..RemoteStatus::default()
            }),
            Event::Saved(Capture::from(&item())),
            Event::Saved(screenshot()),
            Event::Failed {
                message: "No buffer running".into(),
            },
            Event::NotEnlarged,
            Event::Library,
        ]
    }

    fn answers() -> Vec<String> {
        vec![
            answer(Some(1), Ok(Answer::Done)),
            answer(
                Some(4),
                Ok(Answer::Recent(vec![Capture::from(&item()), screenshot()])),
            ),
            answer(Some(5), Ok(Answer::Thumb("/9j/4AAQ".into()))),
            answer(Some(6), Err("This file is gone".into())),
            answer(None, Err("Not understood".into())),
        ]
    }

    #[test]
    fn each_request_is_understood() {
        let orders: Vec<(u64, Order)> = REQUESTS
            .iter()
            .map(|line| parse(line).unwrap())
            .map(|request| (request.id, request.order))
            .collect();
        assert_eq!(
            orders,
            [
                (1, Order::Clip),
                (2, Order::Screenshot),
                (3, Order::Recording { on: true }),
                (4, Order::Recent { count: 12 }),
                (
                    5,
                    Order::Thumb {
                        media: 42,
                        large: false
                    }
                ),
                (6, Order::Open { media: 42 }),
                (7, Order::Hotsample { factor: 2 }),
            ]
        );
    }

    #[test]
    fn what_is_left_out_has_a_default_and_the_unknown_is_ignored() {
        let order = |line: &str| parse(line).unwrap().order;
        assert_eq!(
            order(r#"{"id":1,"do":"recent"}"#),
            Order::Recent { count: 12 }
        );
        assert_eq!(
            order(r#"{"id":1,"do":"recent","count":900}"#),
            Order::Recent { count: 24 }
        );
        assert_eq!(
            order(r#"{"id":1,"do":"thumb","media":7}"#),
            Order::Thumb {
                media: 7,
                large: false
            }
        );
        assert_eq!(order(r#"{"id":1,"do":"clip","later":[1]}"#), Order::Clip);
    }

    #[test]
    fn what_is_not_understood_keeps_its_id_if_it_has_one() {
        assert_eq!(parse(r#"{"id":9,"do":"delete","media":1}"#), Err(Some(9)));
        assert_eq!(parse(r#"{"id":9,"do":"recording"}"#), Err(Some(9)));
        for factor in ["0", "1", "5", "-2", "2.5", "\"2\""] {
            let line = format!(r#"{{"id":9,"do":"hotsample","factor":{factor}}}"#);
            assert_eq!(parse(&line), Err(Some(9)), "{line}");
        }
        for line in [
            "",
            "clip",
            "[1]",
            r#"{"do":"clip"}"#,
            r#"{"id":-1,"do":"clip"}"#,
        ] {
            assert_eq!(parse(line), Err(None), "{line}");
        }
    }

    #[test]
    fn no_message_holds_a_path_a_file_name_or_a_line_break() {
        let mut lines: Vec<String> = events().iter().map(line).collect();
        lines.extend(answers());
        lines.push(line(&Event::Failed {
            message: "two\nlines".into(),
        }));
        for text in lines {
            assert!(!text.contains('\n'), "{text}");
            assert!(!text.contains("SECRET"), "{text}");
            assert!(!text.contains(".exe"), "{text}");
        }
    }

    #[test]
    fn nothing_recorded_keeps_no_seconds() {
        let idle = RemoteStatus::from(&EngineStatus {
            buffer: None,
            ..recording()
        });
        assert!(!idle.recording);
        assert_eq!(idle.seconds, None);
    }

    #[test]
    fn the_messages_are_those_of_the_fixture() {
        let parsed = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        let messages = json!({
            "requests": REQUESTS.iter().map(|text| parsed(text)).collect::<Vec<_>>(),
            "answers": answers().iter().map(|text| parsed(text)).collect::<Vec<_>>(),
            "events": events().iter().map(|event| parsed(&line(event))).collect::<Vec<_>>(),
        });
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"src\remote\messages.json");
        if std::env::var_os("UPDATE_FIXTURES").is_some_and(|v| v == "1") {
            let text = serde_json::to_string_pretty(&messages).unwrap() + "\n";
            std::fs::write(&file, text).unwrap();
            return;
        }
        let written = std::fs::read_to_string(&file).unwrap_or_default();
        assert_eq!(
            serde_json::from_str::<Value>(&written).ok(),
            Some(messages),
            "messages.json is out of date (UPDATE_FIXTURES=1 rewrites it; copy it to the Edge)"
        );
    }
}
