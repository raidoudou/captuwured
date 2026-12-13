mod common;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use clipper_library::{Library, LibraryError, LibraryQuery, MediaKind, UploadStatus};
use common::{write_mp4, write_png};

/// A library root with `Jeu A\a.mp4` (2 s, 320×180), `Jeu A\b.png` and two
/// files that are not media of the library: `c.mp4` at the root and
/// `Jeu A\sous\d.mp4`.
fn sample_root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Lib");
    write_mp4(&root.join("Jeu A").join("a.mp4"), 2.0, 320, 180, &[]);
    write_png(&root.join("Jeu A").join("b.png"), 64, 48, [10, 20, 30]);
    write_mp4(&root.join("c.mp4"), 1.0, 160, 90, &[]);
    write_mp4(
        &root.join("Jeu A").join("sous").join("d.mp4"),
        1.0,
        160,
        90,
        &[],
    );
    (dir, root)
}

fn open(dir: &Path, root: &Path) -> Library {
    Library::open(&dir.join("library.db"), root.to_path_buf()).unwrap()
}

fn all(lib: &Library) -> Vec<clipper_library::MediaItem> {
    lib.list(&LibraryQuery::default()).unwrap()
}

fn set_mtime(path: &Path, t: SystemTime) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(t)
        .unwrap();
}

#[test]
fn a_rescan_indexes_the_media_of_the_game_folders_only() {
    let (dir, root) = sample_root();
    let mut lib = open(dir.path(), &root);
    let report = lib.rescan().unwrap();
    assert_eq!(report.added.len(), 2, "{report:?}");
    assert!(report.updated.is_empty() && report.removed.is_empty());
    assert!(!report.root_missing);

    let items = all(&lib);
    assert_eq!(items.len(), 2);
    let clip = items.iter().find(|i| i.name == "a.mp4").unwrap();
    assert_eq!(clip.kind, MediaKind::Clip);
    assert_eq!(clip.game, "Jeu A");
    assert_eq!(clip.path, root.join("Jeu A").join("a.mp4"));
    let ms = clip.duration_ms.unwrap();
    assert!((1900..=2100).contains(&ms), "{ms}");
    assert_eq!((clip.width, clip.height), (Some(320), Some(180)));
    assert!(!clip.hdr);
    assert_eq!(clip.upload_status, UploadStatus::None);
    assert_eq!(clip.share_url, None);
    assert_eq!(clip.bytes, std::fs::metadata(&clip.path).unwrap().len());
    // No date in the name: creation time, local.
    assert_eq!(clip.taken_at.len(), 19, "{}", clip.taken_at);

    let shot = items.iter().find(|i| i.name == "b.png").unwrap();
    assert_eq!(shot.kind, MediaKind::Screenshot);
    assert_eq!((shot.width, shot.height), (Some(64), Some(48)));
    assert_eq!(shot.duration_ms, None);
    assert_eq!(lib.get(shot.id).unwrap(), *shot);

    // Nothing changed on disk: nothing to report.
    let again = lib.rescan().unwrap();
    assert!(again.is_empty(), "{again:?}");
    assert_eq!(again.parts_deleted, 0);
}

#[test]
fn a_file_renamed_by_hand_keeps_its_row() {
    let (dir, root) = sample_root();
    let mut lib = open(dir.path(), &root);
    lib.rescan().unwrap();
    let before = all(&lib).into_iter().find(|i| i.name == "a.mp4").unwrap();
    std::fs::rename(
        root.join("Jeu A").join("a.mp4"),
        root.join("Jeu A").join("Jeu A 2026-03-07 09-04-05.mp4"),
    )
    .unwrap();
    let report = lib.rescan().unwrap();
    assert!(
        report.added.is_empty() && report.removed.is_empty(),
        "{report:?}"
    );
    assert_eq!(report.updated.len(), 1);
    let after = lib.get(before.id).unwrap();
    assert_eq!(after.name, "Jeu A 2026-03-07 09-04-05.mp4");
    assert_eq!(after.taken_at, "2026-03-07 09:04:05");
    assert_eq!(after.mtime_ms, before.mtime_ms);
    assert_eq!(after.duration_ms, before.duration_ms);
}

#[test]
fn a_renamed_game_folder_keeps_its_rows() {
    let (dir, root) = sample_root();
    let mut lib = open(dir.path(), &root);
    lib.rescan().unwrap();
    let mut ids: Vec<i64> = all(&lib).iter().map(|i| i.id).collect();
    std::fs::rename(root.join("Jeu A"), root.join("Jeu B")).unwrap();
    let report = lib.rescan().unwrap();
    assert!(
        report.added.is_empty() && report.removed.is_empty(),
        "{report:?}"
    );
    let items = all(&lib);
    let mut after: Vec<i64> = items.iter().map(|i| i.id).collect();
    ids.sort();
    after.sort();
    assert_eq!(ids, after);
    assert!(items.iter().all(|i| i.game == "Jeu B"), "{items:?}");
    assert!(items.iter().all(|i| i.path.starts_with(root.join("Jeu B"))));
}

#[test]
fn a_deleted_file_loses_its_row() {
    let (dir, root) = sample_root();
    let mut lib = open(dir.path(), &root);
    lib.rescan().unwrap();
    let png = all(&lib).into_iter().find(|i| i.name == "b.png").unwrap();
    std::fs::remove_file(&png.path).unwrap();
    let report = lib.rescan().unwrap();
    assert_eq!(report.removed, [png.id]);
    assert_eq!(all(&lib).len(), 1);
    assert!(matches!(lib.get(png.id), Err(LibraryError::NotFound(id)) if id == png.id));
}

#[test]
fn a_missing_root_never_empties_the_index() {
    let (dir, root) = sample_root();
    let mut lib = open(dir.path(), &root);
    lib.rescan().unwrap();
    std::fs::rename(&root, dir.path().join("Lib débranchée")).unwrap();
    let report = lib.rescan().unwrap();
    assert!(report.root_missing);
    assert!(report.is_empty(), "{report:?}");
    assert_eq!(all(&lib).len(), 2);
}

#[test]
fn rows_outside_a_new_root_stay_while_their_file_exists() {
    let (dir, root) = sample_root();
    let mut lib = open(dir.path(), &root);
    lib.rescan().unwrap();
    let other = dir.path().join("Autre");
    write_png(&other.join("Jeu").join("x.png"), 8, 8, [0, 0, 0]);
    lib.set_root(other.clone());
    assert_eq!(lib.root(), other);
    let report = lib.rescan().unwrap();
    assert!(report.removed.is_empty(), "{report:?}");
    assert_eq!(report.added.len(), 1);
    assert_eq!(all(&lib).len(), 3);
    assert!(lib.rescan().unwrap().is_empty());

    // An identical copy in the new folder does not take over the row of a
    // file still in the old one.
    let png = all(&lib).into_iter().find(|i| i.name == "b.png").unwrap();
    let copy = other.join("Jeu").join("b.png");
    std::fs::copy(&png.path, &copy).unwrap();
    set_mtime(
        &copy,
        std::fs::metadata(&png.path).unwrap().modified().unwrap(),
    );
    let report = lib.rescan().unwrap();
    assert_eq!(report.added.len(), 1, "{report:?}");
    assert!(report.updated.is_empty(), "{report:?}");
    assert_eq!(lib.get(png.id).unwrap().path, png.path);
    std::fs::remove_file(&copy).unwrap();
    lib.rescan().unwrap();

    // Gone from the old folder: removed.
    std::fs::remove_file(&png.path).unwrap();
    assert_eq!(lib.rescan().unwrap().removed, [png.id]);
    // Moved by hand from the old folder into the new one: reattached.
    let clip = all(&lib).into_iter().find(|i| i.name == "a.mp4").unwrap();
    std::fs::rename(&clip.path, other.join("Jeu").join("a.mp4")).unwrap();
    let report = lib.rescan().unwrap();
    assert!(
        report.removed.is_empty() && report.added.is_empty(),
        "{report:?}"
    );
    let after = lib.get(clip.id).unwrap();
    assert_eq!(after.path, other.join("Jeu").join("a.mp4"));
    assert_eq!(after.game, "Jeu");
}

#[test]
fn a_file_changed_after_the_probe_step_is_probed_again() {
    let (dir, root) = sample_root();
    let mut lib = open(dir.path(), &root);
    let png = root.join("Jeu A").join("b.png");
    let cache = lib.prepare_rescan().unwrap().probe();
    // Changed between the unlocked probe step and the last step.
    write_png(&png, 30, 20, [0, 0, 0]);
    let report = lib.rescan_with(cache).unwrap();
    let item = report.added.iter().find(|i| i.path == png).unwrap();
    assert_eq!((item.width, item.height), (Some(30), Some(20)));
    // A file added after the probe step is indexed too.
    write_png(&root.join("Jeu A").join("c.png"), 2, 2, [0, 0, 0]);
    let cache = lib.prepare_rescan().unwrap().probe();
    std::fs::remove_file(root.join("Jeu A").join("a.mp4")).unwrap();
    write_png(&root.join("Jeu A").join("d.png"), 3, 3, [0, 0, 0]);
    let report = lib.rescan_with(cache).unwrap();
    assert_eq!(report.added.len(), 2, "{report:?}");
    assert_eq!(report.removed.len(), 1, "{report:?}");
}

#[test]
fn old_part_files_of_the_app_are_deleted_recent_ones_kept() {
    let (dir, root) = sample_root();
    let game = root.join("Jeu A");
    let old = game.join("Jeu A 2026-03-07 09-04-05.mp4.part");
    let old_shot = game.join("Jeu A 2026-03-07 09-04-06 (2).PNG.part");
    let recent = game.join("Jeu A 2026-03-07 09-04-07.mp4.part");
    for part in [&old, &old_shot] {
        std::fs::write(part, b"crashed save").unwrap();
        set_mtime(part, SystemTime::now() - Duration::from_secs(11 * 60));
    }
    std::fs::write(&recent, b"save in progress").unwrap();
    let mut lib = open(dir.path(), &root);
    let report = lib.rescan().unwrap();
    assert_eq!(report.parts_deleted, 2);
    assert!(!old.exists() && !old_shot.exists());
    assert!(recent.exists());
    assert_eq!(all(&lib).len(), 2, "a .part is never indexed");
}

#[test]
fn part_files_of_other_programs_are_never_deleted() {
    let (dir, root) = sample_root();
    let game = root.join("Jeu A");
    // Downloads in progress (a browser, yt-dlp…) in a folder the user chose
    // as the library, and a dated name that is not a `.mp4` nor a `.png`.
    let foreign = [
        game.join("film.mkv.part"),
        game.join("video.mp4.part"),
        game.join("Jeu A 2026-03-07 09-04-05.mkv.part"),
        game.join("Jeu A 2026-03-07 09-04-05.part"),
    ];
    for part in &foreign {
        std::fs::write(part, b"someone else's download").unwrap();
        set_mtime(part, SystemTime::now() - Duration::from_secs(3600));
    }
    let mut lib = open(dir.path(), &root);
    for _ in 0..2 {
        let report = lib.rescan().unwrap();
        assert_eq!(report.parts_deleted, 0);
    }
    for part in &foreign {
        assert!(part.exists(), "{} was deleted", part.display());
    }
    assert_eq!(all(&lib).len(), 2, "a .part is never indexed");
}

#[test]
fn a_changed_file_is_read_again() {
    let (dir, root) = sample_root();
    let mut lib = open(dir.path(), &root);
    lib.rescan().unwrap();
    let png = all(&lib).into_iter().find(|i| i.name == "b.png").unwrap();
    write_png(&png.path, 100, 50, [1, 2, 3]);
    let report = lib.rescan().unwrap();
    assert_eq!(report.updated.len(), 1, "{report:?}");
    let after = lib.get(png.id).unwrap();
    assert_eq!((after.width, after.height), (Some(100), Some(50)));
    assert_eq!(after.taken_at, png.taken_at);
}

#[test]
fn an_unreadable_clip_is_indexed_without_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Lib");
    let clip = write_mp4(&root.join("Jeu").join("cassé.mp4"), 2.0, 320, 180, &[]);
    File::options()
        .write(true)
        .open(&clip)
        .unwrap()
        .set_len(100)
        .unwrap();
    let mut lib = open(dir.path(), &root);
    // FFmpeg would print "moov atom not found" (expected here).
    clipper_core::init().unwrap();
    clipper_core::ffmpeg_next::log::set_level(clipper_core::ffmpeg_next::log::Level::Quiet);
    let report = lib.rescan();
    clipper_core::ffmpeg_next::log::set_level(clipper_core::ffmpeg_next::log::Level::Warning);
    let report = report.unwrap();
    assert_eq!(report.added.len(), 1);
    let item = &report.added[0];
    assert_eq!(item.duration_ms, None);
    assert_eq!((item.width, item.height), (None, None));
    assert_eq!(item.bytes, 100);
}

/// Root with dated files of two games.
fn dated_root() -> (tempfile::TempDir, PathBuf, Library) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Lib");
    let sc = root.join("Star Citizen");
    write_mp4(
        &sc.join("Star Citizen 2026-03-07 09-04-05.mp4"),
        1.0,
        160,
        90,
        &[],
    );
    write_png(
        &sc.join("Star Citizen 2026-03-08 10-00-00.png"),
        8,
        8,
        [0, 0, 0],
    );
    let el = root.join("Elite");
    write_png(&el.join("Elite 2026-03-09 11-00-00.png"), 8, 8, [0, 0, 0]);
    write_png(
        &el.join("Remise 50% 2026-03-10 12-00-00.png"),
        8,
        8,
        [0, 0, 0],
    );
    let mut lib = open(dir.path(), &root);
    lib.rescan().unwrap();
    (dir, root, lib)
}

fn names(lib: &Library, query: LibraryQuery) -> Vec<String> {
    lib.list(&query)
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect()
}

#[test]
fn queries_filter_by_game_kind_dates_and_name() {
    let (_dir, _root, lib) = dated_root();
    assert_eq!(
        names(&lib, LibraryQuery::default()),
        [
            "Remise 50% 2026-03-10 12-00-00.png",
            "Elite 2026-03-09 11-00-00.png",
            "Star Citizen 2026-03-08 10-00-00.png",
            "Star Citizen 2026-03-07 09-04-05.mp4",
        ],
        "most recent first"
    );
    let game = |g: &str| LibraryQuery {
        game: Some(g.into()),
        ..Default::default()
    };
    assert_eq!(names(&lib, game("Star Citizen")).len(), 2);
    assert_eq!(names(&lib, game("Elite")).len(), 2);
    assert_eq!(
        names(
            &lib,
            LibraryQuery {
                kind: Some(MediaKind::Clip),
                ..Default::default()
            }
        ),
        ["Star Citizen 2026-03-07 09-04-05.mp4"]
    );
    assert_eq!(
        names(
            &lib,
            LibraryQuery {
                from: Some("2026-03-08".into()),
                to: Some("2026-03-09".into()),
                ..Default::default()
            }
        ),
        [
            "Elite 2026-03-09 11-00-00.png",
            "Star Citizen 2026-03-08 10-00-00.png"
        ],
        "both bounds included"
    );
    let search = |s: &str| LibraryQuery {
        search: Some(s.into()),
        ..Default::default()
    };
    assert_eq!(names(&lib, search("citizen")).len(), 2);
    assert_eq!(
        names(&lib, search("50%")),
        ["Remise 50% 2026-03-10 12-00-00.png"]
    );
    assert!(names(&lib, search("_")).is_empty());
    assert_eq!(
        names(
            &lib,
            LibraryQuery {
                game: Some("Star Citizen".into()),
                kind: Some(MediaKind::Screenshot),
                search: Some("CITIZEN".into()),
                ..Default::default()
            }
        ),
        ["Star Citizen 2026-03-08 10-00-00.png"]
    );
}

#[test]
fn games_are_counted_by_name() {
    let (_dir, _root, lib) = dated_root();
    let games: Vec<(String, u64)> = lib
        .games()
        .unwrap()
        .into_iter()
        .map(|g| (g.game, g.count))
        .collect();
    assert_eq!(
        games,
        [("Elite".to_string(), 2), ("Star Citizen".to_string(), 2)]
    );
}

#[test]
fn a_rename_keeps_the_id_and_the_extension() {
    let (_dir, root, mut lib) = dated_root();
    let clip = lib
        .list(&LibraryQuery {
            kind: Some(MediaKind::Clip),
            ..Default::default()
        })
        .unwrap()
        .remove(0);
    let renamed = lib.rename(clip.id, "Mon clip").unwrap();
    assert_eq!(renamed.id, clip.id);
    assert_eq!(renamed.name, "Mon clip.mp4");
    let new_path = root.join("Star Citizen").join("Mon clip.mp4");
    assert_eq!(renamed.path, new_path);
    assert!(new_path.exists() && !clip.path.exists());
    assert_eq!(lib.get(clip.id).unwrap(), renamed);
    assert_eq!(renamed.taken_at, clip.taken_at);

    // Same name: nothing to do; other case: renamed.
    assert_eq!(lib.rename(clip.id, "Mon clip").unwrap(), renamed);
    assert_eq!(
        lib.rename(clip.id, "MON CLIP").unwrap().name,
        "MON CLIP.mp4"
    );

    // A rescan sees nothing new.
    assert!(lib.rescan().unwrap().is_empty());
}

#[test]
fn a_rename_never_replaces_a_file_and_refuses_empty_names() {
    let (_dir, root, mut lib) = dated_root();
    let shots = lib
        .list(&LibraryQuery {
            game: Some("Star Citizen".into()),
            ..Default::default()
        })
        .unwrap();
    let png = shots
        .iter()
        .find(|i| i.kind == MediaKind::Screenshot)
        .unwrap();
    write_png(&root.join("Star Citizen").join("Pris.png"), 4, 4, [0, 0, 0]);
    assert!(matches!(
        lib.rename(png.id, "Pris"),
        Err(LibraryError::NameTaken(p)) if p == root.join("Star Citizen").join("Pris.png")
    ));
    assert!(matches!(
        lib.rename(png.id, "??"),
        Err(LibraryError::InvalidName)
    ));
    assert!(matches!(
        lib.rename(png.id, " . "),
        Err(LibraryError::InvalidName)
    ));
    assert!(matches!(
        lib.rename(9999, "x"),
        Err(LibraryError::NotFound(9999))
    ));
    assert!(png.path.exists());
    assert_eq!(lib.get(png.id).unwrap(), *png);
    // Forbidden characters are dropped.
    assert_eq!(lib.rename(png.id, "a:b").unwrap().name, "ab.png");
}

#[test]
fn add_file_indexes_one_saved_file() {
    let (dir, root, mut lib) = dated_root();
    assert!(
        lib.add_file(&dir.path().join("ailleurs.mp4"))
            .unwrap()
            .is_none()
    );
    assert!(lib.add_file(&root.join("c.png")).unwrap().is_none());
    let txt = root.join("Elite").join("notes.txt");
    std::fs::write(&txt, b"x").unwrap();
    assert!(lib.add_file(&txt).unwrap().is_none());

    let path = root.join("Elite").join("Elite 2026-04-01 08-00-00.png");
    write_png(&path, 16, 9, [0, 0, 0]);
    let item = lib.add_file(&path).unwrap().unwrap();
    assert_eq!(item.game, "Elite");
    assert_eq!(item.taken_at, "2026-04-01 08:00:00");
    assert_eq!((item.width, item.height), (Some(16), Some(9)));
    assert_eq!(lib.get(item.id).unwrap(), item);

    // Again: the same row, updated.
    write_png(&path, 32, 18, [0, 0, 0]);
    let again = lib.add_file(&path).unwrap().unwrap();
    assert_eq!(again.id, item.id);
    assert_eq!(again.width, Some(32));
    assert!(lib.rescan().unwrap().is_empty());
}

#[test]
fn forget_removes_rows_only() {
    let (_dir, _root, mut lib) = dated_root();
    let items = all(&lib);
    lib.forget(&[items[0].id, items[1].id]).unwrap();
    assert_eq!(all(&lib).len(), 2);
    assert!(items[0].path.exists());
}

#[test]
fn rows_survive_a_reopen() {
    let (dir, root, lib) = dated_root();
    let before = all(&lib);
    drop(lib);
    let lib = open(dir.path(), &root);
    assert_eq!(all(&lib), before);
}

#[test]
fn a_corrupt_index_is_set_aside_and_recreated() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("library.db");
    // Deterministic noise.
    let mut x: u32 = 0x1234_5678;
    let noise: Vec<u8> = (0..8192)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    std::fs::write(&db, &noise).unwrap();
    let lib = Library::open(&db, dir.path().join("Lib")).unwrap();
    assert!(all(&lib).is_empty());
    let aside: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("library.db.corrupt-"))
        .collect();
    assert_eq!(aside.len(), 1, "{aside:?}");
    // library.db.corrupt-YYYYMMDD-HHMMSS
    assert_eq!(
        aside[0].len(),
        "library.db.corrupt-".len() + 15,
        "{aside:?}"
    );
    assert_eq!(std::fs::read(dir.path().join(&aside[0])).unwrap(), noise);
}
