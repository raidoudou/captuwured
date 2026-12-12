//! The log of the app: the executable has no console, so `tracing` writes
//! to `%LOCALAPPDATA%\Raidtech Clipper\logs\app.<date>.log`, one file per
//! day, the last 7 kept.

use std::path::PathBuf;

use tracing_appender::rolling::{RollingFileAppender, Rotation};

/// Days of log kept.
const LOG_FILES: usize = 7;

/// `%LOCALAPPDATA%\Raidtech Clipper\logs`.
fn log_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join("Raidtech Clipper").join("logs"))
}

/// Starts logging to the file, panics included. Without a usable folder
/// the app runs without a log.
pub fn init() {
    let Some(dir) = log_dir() else { return };
    // Before the appender, which lists the folder to drop the old files.
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("app")
        .filename_suffix("log")
        .max_log_files(LOG_FILES)
        .build(&dir);
    let Ok(appender) = appender else { return };
    // Written line by line as they come: nothing is lost when the app
    // exits, and the volume is a few lines per clip.
    let started = tracing_subscriber::fmt()
        .with_writer(appender)
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .try_init();
    if started.is_ok() {
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            tracing::error!("panic: {info}");
            default_hook(info);
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_is_in_local_app_data() {
        let dir = log_dir().unwrap();
        assert!(dir.ends_with(r"Raidtech Clipper\logs"), "{}", dir.display());
        assert!(dir.starts_with(std::env::var_os("LOCALAPPDATA").unwrap()));
    }
}
