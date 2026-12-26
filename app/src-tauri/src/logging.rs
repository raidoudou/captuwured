//! The log of the app: the executable has no console, so `tracing` writes
//! to `%LOCALAPPDATA%\Captuwured\logs\app.<date>.log`, one file per
//! day, the last 7 kept. The lines carry the local time; the date of the
//! file name is the UTC day (`tracing-appender` rotates on UTC).

use std::fmt;
use std::path::PathBuf;

use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;

/// Days of log kept.
const LOG_FILES: usize = 7;

/// `%LOCALAPPDATA%\Captuwured\logs`.
fn log_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(local)
            .join(clipper_core::app_dirs::APP_DIR_NAME)
            .join("logs"),
    )
}

/// `YYYY-MM-DD HH:MM:SS.mmm`.
fn timestamp(
    year: u16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
) -> String {
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}.{ms:03}")
}

/// Local time of the lines, as in the names of the clips.
struct LocalTime;

impl FormatTime for LocalTime {
    fn format_time(&self, w: &mut Writer<'_>) -> fmt::Result {
        let t = clipper_core::library::local_now();
        w.write_str(&timestamp(
            t.wYear,
            t.wMonth,
            t.wDay,
            t.wHour,
            t.wMinute,
            t.wSecond,
            t.wMilliseconds,
        ))
    }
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
        .with_timer(LocalTime)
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

/// The last `max` lines of the log that speak of an encoder, the oldest
/// first: which one was taken, which ones were refused and why. For a
/// problem report.
pub fn encoder_lines(max: usize) -> Vec<String> {
    let home = std::env::var("USERPROFILE").ok();
    match log_dir() {
        Some(dir) => encoder_lines_in(&dir, max, home.as_deref()),
        None => Vec::new(),
    }
}

fn encoder_lines_in(dir: &std::path::Path, max: usize, home: Option<&str>) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    // `app.<date>.log`: the names sort by day.
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "log"))
        .collect();
    files.sort();
    let mut lines: Vec<String> = Vec::new();
    // From the newest day back, until there are enough.
    for file in files.iter().rev() {
        if lines.len() >= max {
            break;
        }
        let Ok(bytes) = std::fs::read(file) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut found: Vec<String> = text
            .lines()
            .filter(|l| l.to_ascii_lowercase().contains("encoder"))
            .map(|l| without_home(l, home))
            .collect();
        found.append(&mut lines);
        lines = found;
    }
    let skip = lines.len().saturating_sub(max);
    lines.split_off(skip)
}

/// `line` without the folder of the user, which carries their name.
fn without_home(line: &str, home: Option<&str>) -> String {
    match home.filter(|h| !h.is_empty()) {
        Some(home) => line.replace(home, "%USERPROFILE%"),
        None => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_encoder_lines_are_the_last_ones_oldest_first() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("app.2026-12-22.log"),
            "a INFO encoder hevc_amf (Bgra) for 1920x1080\nb INFO clip saved\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("app.2026-12-23.log"),
            "c WARN encoder hevc_nvenc (Nv12) not used: C:\\Users\\Ana\\x.dll missing\n\
             d INFO Captuwured starting\n\
             e INFO Encoder hevc_mf (Nv12) for 1920x1080\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("notes.txt"), "encoder\n").unwrap();
        let home = Some(r"C:\Users\Ana");
        assert_eq!(
            encoder_lines_in(dir.path(), 10, home),
            [
                "a INFO encoder hevc_amf (Bgra) for 1920x1080",
                "c WARN encoder hevc_nvenc (Nv12) not used: %USERPROFILE%\\x.dll missing",
                "e INFO Encoder hevc_mf (Nv12) for 1920x1080",
            ]
        );
        assert_eq!(
            encoder_lines_in(dir.path(), 1, home),
            ["e INFO Encoder hevc_mf (Nv12) for 1920x1080"]
        );
        assert!(encoder_lines_in(&dir.path().join("absent"), 10, home).is_empty());
    }

    #[test]
    fn the_log_is_in_local_app_data() {
        let dir = log_dir().unwrap();
        assert!(dir.ends_with(r"Captuwured\logs"), "{}", dir.display());
        assert!(dir.starts_with(std::env::var_os("LOCALAPPDATA").unwrap()));
    }

    #[test]
    fn the_lines_are_dated_like_this() {
        assert_eq!(
            timestamp(2026, 12, 3, 0, 5, 9, 42),
            "2026-12-03 00:05:09.042"
        );
    }
}
