//! The commands of the front (`invoke`), each a thin `#[tauri::command]`
//! around a `*_impl` function tested without a Tauri runtime.
//!
//! Every command is `async` and does its work on Tauri's blocking pool
//! ([`blocking`]): a command without `async` runs on the UI thread, and
//! most of these wait for a lock, the disk or the engine. Errors are
//! messages in the language in use ([`crate::i18n`]), ready to be shown (an
//! English detail of the engine or of Windows may follow a colon); a window
//! that must tell one error from the others gets a [`CommandError`] and
//! tests its `code`, never its text.
//!
//! The JSON forms are the Rust structures serialized; `app/src/lib/types.ts`
//! copies them, and the contract test of this module keeps the copies in
//! step (`app/src/lib/fixtures/`).

pub mod addons;
pub mod audio;
pub mod cleaning;
pub mod editor;
pub mod engine;
pub mod library;
pub mod recap;
pub mod sessions;
pub mod settings;
pub mod share;
pub mod toast;
pub mod update;
pub mod youtube;

#[cfg(test)]
mod contract;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::i18n::tr;

/// Name of the event that carries the [`clipper_core::config::Config`]
/// saved.
pub const CONFIG_CHANGED: &str = "config-changed";

/// Name of the event sent once per file while the library moves
/// ([`clipper_library::MoveProgress`]).
pub const LIBRARY_MOVE_PROGRESS: &str = "library-move-progress";

/// Name of the event sent when the library has moved
/// ([`clipper_library::MoveReport`]).
pub const LIBRARY_MOVE_DONE: &str = "library-move-done";

// The events of the editor: [`crate::editor::EDITOR_LOAD`],
// [`crate::editor::EDITOR_PROXY_PROGRESS`], [`crate::exports::EDITOR_EXPORT`];
// of the library: [`library::LIBRARY_SELECT`].

/// Where the commands send their events: the windows, or a recorder in the
/// tests.
pub(crate) trait Events {
    fn send_value(&self, event: &str, payload: Value);
}

impl Events for AppHandle {
    fn send_value(&self, event: &str, payload: Value) {
        if let Err(e) = self.emit(event, payload) {
            tracing::warn!("{event} not sent: {e}");
        }
    }
}

/// Sends `payload` as `event`.
pub(crate) fn send(events: &dyn Events, event: &str, payload: &impl Serialize) {
    match serde_json::to_value(payload) {
        Ok(value) => events.send_value(event, value),
        Err(e) => tracing::warn!("{event} not sent: {e}"),
    }
}

/// Runs `work` on Tauri's blocking pool and returns what it returns.
pub(crate) async fn blocking<T, E>(
    app: AppHandle,
    work: impl FnOnce(&AppHandle) -> Result<T, E> + Send + 'static,
) -> Result<T, E>
where
    T: Send + 'static,
    E: From<String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || work(&app))
        .await
        .map_err(|e| E::from(titled(&tr("error.command_interrupted", &[]), e)))?
}

/// `error` under `title`, both in the language in use (`Title: error`).
pub(crate) fn titled(title: &str, error: impl std::fmt::Display) -> String {
    tr(
        "error.with_detail",
        &[("title", &title), ("detail", &error)],
    )
}

/// The error of a command whose window must tell some errors apart: a
/// stable `code` (never translated, `null` for any other error) and the
/// text to show. The other commands answer the text alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandError {
    pub code: Option<&'static str>,
    pub message: String,
}

impl CommandError {
    pub(crate) fn coded(code: &'static str, message: String) -> CommandError {
        CommandError {
            code: Some(code),
            message,
        }
    }
}

impl From<String> for CommandError {
    fn from(message: String) -> CommandError {
        CommandError {
            code: None,
            message,
        }
    }
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::path::Path;
    use std::sync::Mutex;

    use clipper_core::screenshot::{BgraImage, encode_png};
    use clipper_library::{Library, LibraryQuery, MediaItem};
    use serde_json::Value;

    use super::Events;
    use crate::state::AppState;

    /// The recycle bin of the tests: a folder beside the settings.
    pub(crate) fn bin_of(state: &AppState) -> std::path::PathBuf {
        state.paths.dir.with_file_name("bin")
    }

    pub(crate) fn fake_recycle(
        state: &AppState,
        paths: &[std::path::PathBuf],
    ) -> Result<clipper_library::RecycleReport, clipper_library::LibraryError> {
        let bin = bin_of(state);
        std::fs::create_dir_all(&bin)?;
        let mut report = clipper_library::RecycleReport::default();
        for path in paths {
            let place = bin.join(path.file_name().unwrap());
            std::fs::rename(path, &place)?;
            report.places.push((path.clone(), place));
            report.recycled.push(path.clone());
        }
        Ok(report)
    }

    /// Writes a small grey PNG at `path` (folders created).
    pub(crate) fn write_png(path: &Path) {
        let image = BgraImage {
            width: 64,
            height: 36,
            data: vec![128; 64 * 36 * 4],
        };
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, encode_png(&image).unwrap()).unwrap();
    }

    /// A state whose settings are in `temp\config` and whose library is
    /// `root`, rescanned.
    pub(crate) fn state_with_library(temp: &Path, root: &Path) -> AppState {
        let library = Library::open(&temp.join("library.db"), root.to_path_buf()).unwrap();
        let state = AppState::for_tests(temp, Ok(library));
        state.rescan_and_tidy().unwrap();
        state
    }

    /// Every indexed media, by name.
    pub(crate) fn indexed(state: &AppState) -> Vec<MediaItem> {
        let mut items = state
            .with_library(|library| library.list(&LibraryQuery::default()))
            .unwrap()
            .unwrap();
        items.sort_by(|a, b| a.name.cmp(&b.name));
        items
    }

    /// Records the events sent, in order; `on_send` runs after each one.
    #[derive(Default)]
    pub(crate) struct Recorder<'a> {
        pub sent: Mutex<Vec<(String, Value)>>,
        #[allow(clippy::type_complexity)]
        pub on_send: Option<Box<dyn Fn(&str) + Send + Sync + 'a>>,
    }

    impl Recorder<'_> {
        pub(crate) fn names(&self) -> Vec<String> {
            self.sent
                .lock()
                .unwrap()
                .iter()
                .map(|(name, _)| name.clone())
                .collect()
        }

        pub(crate) fn payloads(&self, event: &str) -> Vec<Value> {
            self.sent
                .lock()
                .unwrap()
                .iter()
                .filter(|(name, _)| name == event)
                .map(|(_, value)| value.clone())
                .collect()
        }
    }

    impl Events for Recorder<'_> {
        fn send_value(&self, event: &str, payload: Value) {
            self.sent.lock().unwrap().push((event.into(), payload));
            if let Some(on_send) = &self.on_send {
                on_send(event);
            }
        }
    }
}
