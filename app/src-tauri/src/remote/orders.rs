//! What the clients of the link ask for, done. The orders are answered one
//! after the other on the thread that reads the client, but for what takes
//! time: the pictures, made on a thread of their own, and the window.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};

use clipper_core::engine::EngineAction;
use clipper_library::{LibraryError, LibraryQuery};
use tauri::{AppHandle, Manager};

use super::protocol::{Answer, Capture, Order, Request, answer, parse};
use super::server::{Handler, Reply};
use crate::commands::library::{media_gone, read_failed, show_in_library};
use crate::i18n::tr;
use crate::protocol::PICTURE_WIDTH;
use crate::state::AppState;

/// Pictures that wait at most, every client together.
const MAX_PICTURES: usize = 64;

/// What the orders act on: the app, or a fake in the tests.
pub trait OrderEnv: Send + Sync + 'static {
    fn ask(&self, action: EngineAction) -> Result<(), String>;
    /// The latest first.
    fn recent(&self, count: u32) -> Result<Vec<Capture>, String>;
    /// Its JPEG. Blocks while it is made.
    fn picture(&self, media: i64, large: bool) -> Result<Vec<u8>, String>;
    /// Shows it in the window of the app.
    fn open(&self, media: i64) -> Result<(), String>;
}

struct Job {
    id: u64,
    media: i64,
    large: bool,
    reply: Reply,
}

pub struct Orders {
    env: Arc<dyn OrderEnv>,
    /// Closed with this handler, which ends the thread of the pictures.
    pictures: SyncSender<Job>,
}

impl Orders {
    pub fn new(env: Arc<dyn OrderEnv>) -> Orders {
        let (pictures, jobs) = sync_channel(MAX_PICTURES);
        let maker = Arc::clone(&env);
        crate::spawn("clipper-remote-pictures", move || {
            make_pictures(&*maker, &jobs);
        });
        Orders { env, pictures }
    }

    fn picture(&self, job: Job) {
        let (job, why) = match self.pictures.try_send(job) {
            Ok(()) => return,
            Err(TrySendError::Full(job)) => (job, tr("remote.busy", &[])),
            Err(TrySendError::Disconnected(job)) => (job, tr("remote.no_picture", &[])),
        };
        job.reply.send(answer(Some(job.id), Err(why)));
    }

    fn open(&self, id: u64, media: i64, reply: Reply) {
        let env = Arc::clone(&self.env);
        crate::spawn("clipper-remote-open", move || {
            reply.send(answer(Some(id), env.open(media).map(|()| Answer::Done)));
        });
    }
}

impl Handler for Orders {
    fn line(&self, text: &str, reply: Reply) {
        let Request { id, order } = match parse(text) {
            Ok(request) => request,
            Err(id) => {
                reply.send(answer(id, Err(tr("remote.not_understood", &[]))));
                return;
            }
        };
        let ask = |action| self.env.ask(action).map(|()| Answer::Done);
        let result = match order {
            Order::Clip => ask(EngineAction::SaveClip),
            Order::Screenshot => ask(EngineAction::GameScreenshot),
            Order::Hotsample { factor } => ask(EngineAction::GameHotsampleScreenshot(factor)),
            Order::Recording { on } => ask(EngineAction::SetBuffer(on)),
            Order::Recent { count } => self.env.recent(count).map(Answer::Recent),
            Order::Thumb { media, large } => {
                return self.picture(Job {
                    id,
                    media,
                    large,
                    reply,
                });
            }
            Order::Open { media } => return self.open(id, media, reply),
        };
        reply.send(answer(Some(id), result));
    }
}

/// The thread of the pictures: below normal priority, so that they never
/// take the CPU from a game.
fn make_pictures(env: &dyn OrderEnv, jobs: &Receiver<Job>) {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: the pseudo-handle of the calling thread is always valid.
    if let Err(e) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) } {
        tracing::warn!("remote: picture thread at normal priority: {e}");
    }
    for job in jobs {
        let jpeg = env.picture(job.media, job.large);
        let result = jpeg.map(|jpeg| Answer::Thumb(crate::commands::editor::base64(&jpeg)));
        job.reply.send(answer(Some(job.id), result));
    }
}

/// The orders on the app itself.
pub struct AppEnv(pub AppHandle);

impl OrderEnv for AppEnv {
    fn ask(&self, action: EngineAction) -> Result<(), String> {
        self.0.state::<AppState>().host.request(action)
    }

    fn recent(&self, count: u32) -> Result<Vec<Capture>, String> {
        recent(&self.0.state::<AppState>(), count)
    }

    fn picture(&self, media: i64, large: bool) -> Result<Vec<u8>, String> {
        picture(&self.0.state::<AppState>(), media, large)
    }

    fn open(&self, media: i64) -> Result<(), String> {
        show_in_library(&self.0, media)
    }
}

fn recent(state: &AppState, count: u32) -> Result<Vec<Capture>, String> {
    let items = state
        .with_library(|library| library.list(&LibraryQuery::default()))?
        .map_err(read_failed)?;
    Ok(items
        .iter()
        .take(count as usize)
        .map(Capture::from)
        .collect())
}

fn picture(state: &AppState, media: i64, large: bool) -> Result<Vec<u8>, String> {
    // The library lock is released before the picture is made.
    let item = state
        .with_library(|library| library.get(media))?
        .map_err(|e| match e {
            LibraryError::NotFound(_) => media_gone(),
            other => read_failed(other),
        })?;
    let made = if large {
        state.thumbs.picture(&item, PICTURE_WIDTH)
    } else {
        state
            .thumbs
            .get(&item)
            .and_then(|file| Ok(std::fs::read(file)?))
    };
    made.map_err(|e| {
        tracing::debug!("remote: no picture for media {media}: {e}");
        tr("remote.no_picture", &[])
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};

    use super::*;
    use crate::commands::testing::{indexed, state_with_library, write_png};

    #[derive(Default)]
    struct Fake {
        asked: Mutex<Vec<EngineAction>>,
        refuse: bool,
        /// Held by a test: the pictures wait for it.
        slow: Mutex<()>,
    }

    impl OrderEnv for Fake {
        fn ask(&self, action: EngineAction) -> Result<(), String> {
            if self.refuse {
                return Err("The engine isn't running".into());
            }
            self.asked.lock().unwrap().push(action);
            Ok(())
        }

        fn recent(&self, _count: u32) -> Result<Vec<Capture>, String> {
            Ok(Vec::new())
        }

        fn picture(&self, media: i64, large: bool) -> Result<Vec<u8>, String> {
            let _slow = self.slow.lock().unwrap();
            Ok(format!("{media} {large}").into_bytes())
        }

        fn open(&self, media: i64) -> Result<(), String> {
            Err(format!("no {media}"))
        }
    }

    /// The answers to `lines`, once there are as many (or `count`).
    fn answers(orders: &Orders, lines: &[&str], count: usize) -> Vec<Value> {
        let (reply, sent) = Reply::for_tests();
        for line in lines {
            orders.line(line, reply.clone());
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while sent().len() < count {
            assert!(Instant::now() < deadline, "{:?}", sent());
            std::thread::sleep(Duration::from_millis(5));
        }
        let parsed = |text: &String| serde_json::from_str(text).unwrap();
        sent().iter().map(parsed).collect()
    }

    #[test]
    fn each_order_asks_what_it_says() {
        let env = Arc::new(Fake::default());
        let orders = Orders::new(Arc::clone(&env) as Arc<dyn OrderEnv>);
        let lines = [
            r#"{"id":1,"do":"clip"}"#,
            r#"{"id":2,"do":"screenshot"}"#,
            r#"{"id":3,"do":"recording","on":false}"#,
            r#"{"id":4,"do":"hotsample","factor":3}"#,
        ];
        assert_eq!(
            answers(&orders, &lines, 4),
            [
                json!({"id": 1, "ok": true}),
                json!({"id": 2, "ok": true}),
                json!({"id": 3, "ok": true}),
                json!({"id": 4, "ok": true}),
            ]
        );
        assert_eq!(
            *env.asked.lock().unwrap(),
            [
                EngineAction::SaveClip,
                EngineAction::GameScreenshot,
                EngineAction::SetBuffer(false),
                EngineAction::GameHotsampleScreenshot(3),
            ]
        );
    }

    #[test]
    fn what_cannot_be_done_says_why() {
        let orders = Orders::new(Arc::new(Fake {
            refuse: true,
            ..Fake::default()
        }));
        let lines = [r#"{"id":1,"do":"clip"}"#, r#"{"id":2,"do":"fly"}"#, "?"];
        assert_eq!(
            answers(&orders, &lines, 3),
            [
                json!({"id": 1, "ok": false, "error": "The engine isn't running"}),
                json!({"id": 2, "ok": false, "error": "Captuwured doesn't know this order"}),
                json!({"id": null, "ok": false, "error": "Captuwured doesn't know this order"}),
            ]
        );
        assert_eq!(
            answers(&orders, &[r#"{"id":4,"do":"open","media":7}"#], 1),
            [json!({"id": 4, "ok": false, "error": "no 7"})]
        );
    }

    #[test]
    fn a_clip_does_not_wait_for_the_pictures() {
        let env = Arc::new(Fake::default());
        let orders = Orders::new(Arc::clone(&env) as Arc<dyn OrderEnv>);
        let (reply, sent) = Reply::for_tests();
        let slow = env.slow.lock().unwrap();
        for id in 1..=12 {
            let line = format!(r#"{{"id":{id},"do":"thumb","media":{id}}}"#);
            orders.line(&line, reply.clone());
        }
        orders.line(r#"{"id":13,"do":"clip"}"#, reply);
        // Answered by the time `line` returns.
        assert_eq!(sent(), [r#"{"id":13,"ok":true}"#]);
        drop(slow);
        let deadline = Instant::now() + Duration::from_secs(10);
        while sent().len() < 13 {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn too_many_pictures_are_refused_not_waited_for() {
        let env = Arc::new(Fake::default());
        let orders = Orders::new(Arc::clone(&env) as Arc<dyn OrderEnv>);
        let (reply, sent) = Reply::for_tests();
        let slow = env.slow.lock().unwrap();
        // One may be in the making.
        for id in 0..MAX_PICTURES + 2 {
            let line = format!(r#"{{"id":{id},"do":"thumb","media":1,"large":true}}"#);
            orders.line(&line, reply.clone());
        }
        assert!(!sent().is_empty());
        assert!(sent().iter().all(|text| text.contains(r#""ok":false"#)));
        drop(slow);
    }

    #[test]
    fn the_latest_captures_come_first_and_have_a_picture() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        for day in ["20", "22", "21"] {
            write_png(&root.join(format!(r"Doom\Doom 2026-12-{day} 21-00-00.png")));
        }
        let state = state_with_library(temp.path(), &root);
        let latest = recent(&state, 2).unwrap();
        let days: Vec<&str> = latest.iter().map(|c| &c.taken_at[8..10]).collect();
        assert_eq!(days, ["22", "21"]);

        let id = indexed(&state)[0].id;
        for large in [false, true] {
            let jpeg = picture(&state, id, large).unwrap();
            assert_eq!(jpeg[..2], [0xFF, 0xD8]);
        }
        assert_eq!(
            picture(&state, 9999, false),
            Err("This media is no longer in the library".to_string())
        );
    }
}
