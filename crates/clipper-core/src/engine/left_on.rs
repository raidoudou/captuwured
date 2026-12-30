//! Whether the user left the buffer on, remembered from one start of the app
//! to the next in `buffer.toml`, in the settings folder. Apart from
//! `config.toml`: it is a state the hotkey changes, not a setting, and the
//! app rewrites the settings from a copy of its own.

use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

use serde::Deserialize;

use crate::CoreError;
use crate::config::ConfigPaths;
use crate::config::edit::write_atomically;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(super) struct LeftOn {
    pub(super) on: bool,
    /// The monitor last recorded without a game.
    pub(super) monitor: Option<usize>,
}

fn file(paths: &ConfigPaths) -> PathBuf {
    paths.dir.join("buffer.toml")
}

impl LeftOn {
    /// What was saved; off when there is nothing, or nothing readable.
    pub(super) fn load(paths: &ConfigPaths) -> LeftOn {
        let file = file(paths);
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return LeftOn::default(),
            Err(e) => {
                tracing::warn!("{}: {e}", file.display());
                return LeftOn::default();
            }
        };
        toml::from_str(&text).unwrap_or_else(|e| {
            tracing::warn!("{}: {e}", file.display());
            LeftOn::default()
        })
    }

    pub(super) fn save(&self, paths: &ConfigPaths) -> Result<(), CoreError> {
        fs::create_dir_all(&paths.dir)?;
        let mut text = format!("on = {}\n", self.on);
        if let Some(monitor) = self.monitor {
            text.push_str(&format!("monitor = {monitor}\n"));
        }
        write_atomically(&file(paths), &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_is_read_back() {
        let temp = tempfile::tempdir().unwrap();
        let paths = ConfigPaths {
            dir: temp.path().join("config"),
        };
        assert_eq!(LeftOn::load(&paths), LeftOn::default());
        for state in [
            LeftOn {
                on: true,
                monitor: Some(1),
            },
            LeftOn {
                on: false,
                monitor: None,
            },
        ] {
            state.save(&paths).unwrap();
            assert_eq!(LeftOn::load(&paths), state);
        }
        fs::write(file(&paths), "on = perhaps").unwrap();
        assert_eq!(LeftOn::load(&paths), LeftOn::default());
    }
}
