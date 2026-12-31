//! Commands of the cleaning assistant (Settings, Cleaning): what may be
//! removed ([`clipper_library::cleaning`]), and what the user chose to
//! remove, to the recycle bin.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use clipper_core::config::CleaningConfig;
use clipper_library::cleaning::{Eyes, Look, Suggestion, may_go, suggestions};
use clipper_library::{LibraryQuery, MediaItem, move_to_recycle_bin};
use tauri::{AppHandle, Manager};

use super::library::{DeleteResult, KeptMedia, Recycle, library_delete_impl};
use super::{Events, blocking, send, titled};
use crate::i18n::tr;
use crate::state::{AppState, LIBRARY_CHANGED, LibraryChange};

/// Reads the files, until the search is no longer the one asked last.
struct Disk<'a> {
    state: &'a AppState,
    asked: &'a AtomicU64,
    mine: u64,
}

impl Disk<'_> {
    fn stopped(&self) -> bool {
        self.asked.load(Ordering::SeqCst) != self.mine
    }
}

impl Eyes for Disk<'_> {
    fn same_file(&self, a: &MediaItem, b: &MediaItem) -> bool {
        same_content(&a.path, &b.path, &|| self.stopped()).unwrap_or_else(|e| {
            tracing::debug!("{} not compared: {e}", a.path.display());
            false
        })
    }

    fn look(&self, item: &MediaItem) -> Option<Look> {
        if self.stopped() {
            return None;
        }
        self.state.thumbs.look(item).ok()
    }
}

/// Whether two files hold the same bytes; `false` once `stopped`.
fn same_content(a: &Path, b: &Path, stopped: &dyn Fn() -> bool) -> io::Result<bool> {
    const PIECE: u64 = 1 << 20;
    let (mut a, mut b) = (File::open(a)?, File::open(b)?);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    while !stopped() {
        left.clear();
        right.clear();
        (&mut a).take(PIECE).read_to_end(&mut left)?;
        (&mut b).take(PIECE).read_to_end(&mut right)?;
        if left != right {
            return Ok(false);
        }
        if left.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What `rules` propose, the heaviest first; nothing once another search was
/// asked, or [`cleaning_stop`].
pub(crate) fn cleaning_find_impl(
    state: &AppState,
    rules: &CleaningConfig,
    today: &str,
) -> Result<Vec<Suggestion>, String> {
    let mine = state.cleaning.fetch_add(1, Ordering::SeqCst) + 1;
    let media = state
        .with_library(|library| library.list(&LibraryQuery::default()))?
        .map_err(|e| titled(&tr("error.library.read", &[]), e))?;
    let disk = Disk {
        state,
        asked: &state.cleaning,
        mine,
    };
    let found = suggestions(&media, rules, today, &disk);
    if disk.stopped() {
        return Ok(Vec::new());
    }
    tracing::info!("cleaning: {} of {} proposed", found.len(), media.len());
    Ok(found)
}

/// Sends the media `ids` to the recycle bin, but those that became a
/// favourite or are being sent meanwhile; the windows are told.
pub(crate) fn cleaning_remove_impl(
    state: &AppState,
    events: &dyn Events,
    ids: &[i64],
    recycle: Recycle<'_>,
) -> Result<DeleteResult, String> {
    let held: Vec<i64> = state.with_library(|library| {
        ids.iter()
            .copied()
            .filter(|&id| library.get(id).is_ok_and(|item| !may_go(&item)))
            .collect()
    })?;
    let free: Vec<i64> = ids
        .iter()
        .copied()
        .filter(|id| !held.contains(id))
        .collect();
    let mut result = library_delete_impl(state, &free, recycle)?;
    result.kept.extend(held.into_iter().map(|id| KeptMedia {
        id,
        reason: tr("error.cleaning.held", &[]),
    }));
    if !result.deleted.is_empty() {
        let change = LibraryChange {
            removed: result.deleted.clone(),
            ..LibraryChange::default()
        };
        send(events, LIBRARY_CHANGED, &change);
    }
    Ok(result)
}

#[tauri::command]
pub async fn cleaning_find(
    app: AppHandle,
    rules: CleaningConfig,
) -> Result<Vec<Suggestion>, String> {
    blocking(app, move |app| {
        cleaning_find_impl(&app.state::<AppState>(), &rules, &super::addons::today())
    })
    .await
}

/// The assistant is closed: the search in progress ends.
#[tauri::command]
pub async fn cleaning_stop(app: AppHandle) {
    app.state::<AppState>()
        .cleaning
        .fetch_add(1, Ordering::SeqCst);
}

#[tauri::command]
pub async fn cleaning_remove(app: AppHandle, ids: Vec<i64>) -> Result<DeleteResult, String> {
    blocking(app, move |app| {
        cleaning_remove_impl(&app.state::<AppState>(), app, &ids, &move_to_recycle_bin)
    })
    .await
}
#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use clipper_core::screenshot::{BgraImage, encode_png};
    use clipper_library::RecycleReport;
    use clipper_library::cleaning::Reason;

    use super::*;
    use crate::commands::testing::{Recorder, indexed, state_with_library};

    /// A 1280×720 picture: `shade` of the column, `spot` in its corner.
    fn write(path: &Path, shade: impl Fn(usize) -> u8, spot: u8) {
        let mut data = Vec::new();
        for y in 0..720 {
            for x in 0..1280 {
                let v = if x < 40 && y < 20 { spot } else { shade(x) };
                data.extend([v, v, v, 255]);
            }
        }
        let image = BgraImage {
            width: 1280,
            height: 720,
            data,
        };
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, encode_png(&image).unwrap()).unwrap();
    }

    #[test]
    fn it_finds_real_twins_and_a_black_picture() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        let at = |name: &str| root.join("A").join(format!("A 2026-12-20 {name}.png"));
        let slope = |x: usize| (x / 6) as u8;
        // The same file under another name, hours later.
        write(&at("10-00-00"), slope, 0);
        std::fs::copy(at("10-00-00"), at("18-00-00")).unwrap();
        // The same scene, 3 s later, but for a detail.
        write(&at("10-00-03"), slope, 9);
        // Another one right after.
        write(&at("10-00-05"), |x| 255 - slope(x), 0);
        write(&at("12-00-00"), |_| 3, 3);
        let state = state_with_library(temp.path(), &root);
        let rules = CleaningConfig {
            old_months: 0,
            ..CleaningConfig::default()
        };
        let found: Vec<(String, Vec<Reason>)> = cleaning_find_impl(&state, &rules, "2026-12-22")
            .unwrap()
            .into_iter()
            .map(|s| (s.item.taken_at[11..].to_owned(), s.reasons))
            .collect();
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found.contains(&("12:00:00".into(), vec![Reason::Blank])));
        assert!(found.contains(&("18:00:00".into(), vec![Reason::SameFile])));
        assert!(found.iter().any(|(_, why)| *why == [Reason::Alike]));
    }

    #[test]
    fn a_stopped_comparison_says_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let [a, b] = ["a", "b"].map(|name| temp.path().join(name));
        std::fs::write(&a, vec![1; 3 << 20]).unwrap();
        std::fs::write(&b, vec![1; 3 << 20]).unwrap();
        assert!(same_content(&a, &b, &|| false).unwrap());
        assert!(!same_content(&a, &b, &|| true).unwrap());
        let mut other = vec![1; 3 << 20];
        *other.last_mut().unwrap() = 2;
        std::fs::write(&b, other).unwrap();
        assert!(!same_content(&a, &b, &|| false).unwrap());
    }

    #[test]
    fn a_favourite_is_never_removed() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("lib");
        for name in ["a.png", "b.png"] {
            write(&root.join("A").join(name), |_| 9, 9);
        }
        let state = state_with_library(temp.path(), &root);
        let [a, b] = <[MediaItem; 2]>::try_from(indexed(&state)).unwrap();
        // Starred while the assistant was open.
        state
            .with_library(|library| library.set_favourite(&[a.id], true).unwrap())
            .unwrap();
        let recycle = |paths: &[PathBuf]| {
            assert_eq!(paths, std::slice::from_ref(&b.path));
            std::fs::remove_file(&paths[0]).unwrap();
            Ok(RecycleReport {
                recycled: paths.to_vec(),
                ..RecycleReport::default()
            })
        };
        let events = Recorder::default();
        let result = cleaning_remove_impl(&state, &events, &[a.id, b.id], &recycle).unwrap();
        assert_eq!(result.deleted, [b.id]);
        assert_eq!(result.kept.len(), 1);
        assert_eq!(result.kept[0].id, a.id);
        assert_eq!(indexed(&state).len(), 1);
        let sent = events.payloads(LIBRARY_CHANGED);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["removed"], serde_json::json!([b.id]));
    }
}
