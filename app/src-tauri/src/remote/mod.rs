//! The remote control: programs of the user (the Captuwured Edge of a
//! Xeneon, a Stream Deck plugin) ask for clips and screenshots, and follow
//! what the app does, over the pipe [`PIPE`].
//!
//! Nothing here holds the app up: what the clients are told goes into their
//! queues ([`server`]), and a link that cannot open only goes to the log.

pub mod orders;
pub mod pipe;
pub mod protocol;
pub mod server;

use std::sync::{Arc, Mutex};

use clipper_core::config::Config;
use tauri::{AppHandle, Listener, Manager};

use crate::commands::CONFIG_CHANGED;
use crate::state::{AppState, LIBRARY_CHANGED, lock};
use crate::status::EngineStatus;
use orders::{AppEnv, Orders};
use protocol::{Event, RemoteStatus};
use server::{Handler, Server};

pub const PIPE: &str = r"\\.\pipe\captuwured";

/// Another name for the pipe: a test build next to the app in use. The
/// clients read it too.
const PIPE_VARIABLE: &str = "CAPTUWURED_REMOTE_PIPE";

fn pipe_name() -> String {
    std::env::var(PIPE_VARIABLE)
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| PIPE.into())
}

/// Whether the settings want the link. Settings that cannot be read are the
/// default ones.
fn wanted(config: &Result<Config, String>) -> bool {
    config
        .as_ref()
        .map_or_else(|_| Config::default().remote.enabled, |c| c.remote.enabled)
}

#[derive(Default)]
struct Link {
    server: Option<Server>,
    /// The state last told, open or not: what a link that opens begins with.
    status: RemoteStatus,
}

/// The link of the app, open or not.
#[derive(Default)]
pub struct Remote {
    /// Held for a few statements: never while a server starts or stops.
    link: Mutex<Link>,
    /// One change at a time.
    changing: Mutex<()>,
}

impl Remote {
    /// Tells the clients the state of the engine. Never waits.
    pub fn status(&self, status: &EngineStatus) {
        let mut link = lock(&self.link);
        link.status = status.into();
        if let Some(server) = &link.server {
            server.status(&link.status);
        }
    }

    /// Tells the clients there are. Never waits.
    pub fn tell(&self, event: &Event) {
        if let Some(server) = &lock(&self.link).server {
            server.tell(event);
        }
    }

    /// Closes the link; within a second.
    pub fn stop(&self) {
        let _changing = lock(&self.changing);
        self.close();
    }

    fn close(&self) {
        // Stopped once the lock is released.
        let server = lock(&self.link).server.take();
        drop(server);
    }

    /// Opens or closes the link as `wanted()` says, read once it is the turn
    /// of this change; nothing if it is already so.
    fn apply(
        &self,
        name: &str,
        version: &str,
        wanted: impl FnOnce() -> bool,
        handler: impl FnOnce() -> Arc<dyn Handler>,
    ) {
        let _changing = lock(&self.changing);
        let on = wanted();
        let (open, status) = {
            let link = lock(&self.link);
            (link.server.is_some(), link.status.clone())
        };
        if on == open {
            return;
        }
        if !on {
            self.close();
            tracing::info!("remote: closed");
            return;
        }
        match Server::start(name, version, &status, handler()) {
            Ok(server) => {
                let mut link = lock(&self.link);
                // The state may have changed since: the clients get the last.
                server.status(&link.status);
                link.server = Some(server);
                tracing::info!("remote: open on {name}");
            }
            Err(e) => tracing::warn!("remote: {name} not opened: {e}"),
        }
    }
}

/// The link follows the settings and the library, from now on.
pub fn start(app: &AppHandle) {
    follow_settings(app);
    let on_config = app.clone();
    app.listen_any(CONFIG_CHANGED, move |_| {
        // Off the thread that saves the settings: closing may take a second.
        let app = on_config.clone();
        crate::spawn("clipper-remote-settings", move || follow_settings(&app));
    });
    let on_library = app.clone();
    app.listen_any(LIBRARY_CHANGED, move |_| {
        on_library.state::<AppState>().remote.tell(&Event::Library);
    });
}

fn follow_settings(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.remote.apply(
        &pipe_name(),
        &app.package_info().version.to_string(),
        || wanted(&lock(&state.config)),
        || Arc::new(Orders::new(Arc::new(AppEnv(app.clone())))),
    );
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};

    use super::server::Reply;
    use super::*;

    struct Deaf;

    impl Handler for Deaf {
        fn line(&self, _text: &str, _reply: Reply) {}
    }

    #[test]
    fn the_link_is_open_unless_the_settings_say_no() {
        let mut config = Config::default();
        assert!(wanted(&Ok(config.clone())));
        config.remote.enabled = false;
        assert!(!wanted(&Ok(config)));
        assert!(wanted(&Err("invalid".into())));
    }

    #[test]
    fn turned_off_and_on_it_tells_the_state_of_now() {
        let name = format!(r"\\.\pipe\captuwured-link-{}", std::process::id());
        let open = || std::fs::OpenOptions::new().read(true).write(true).open(&name);
        let remote = Remote::default();
        let apply = |on: bool| remote.apply(&name, "1", || on, || Arc::new(Deaf));
        apply(false);
        assert!(open().is_err());
        apply(true);
        apply(true);
        assert!(open().is_ok());
        apply(false);
        assert!(open().is_err());
        // Told while it is closed.
        remote.status(&EngineStatus {
            running: true,
            game: Some("Doom".into()),
            ..EngineStatus::default()
        });
        apply(true);
        let mut lines = BufReader::new(open().unwrap()).lines();
        assert!(lines.next().unwrap().unwrap().contains(r#""event":"hello""#));
        assert!(lines.next().unwrap().unwrap().contains(r#""game":"Doom""#));
        remote.stop();
        assert!(open().is_err());
    }
}