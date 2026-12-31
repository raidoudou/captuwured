mod common;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use clipper_library::{Library, LibraryError, LibraryQuery, MediaKind, ShareStage, UploadStatus};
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
    // The exported copies and pictures, in the other formats.
    let old_exports: Vec<_> = ["mkv", "webm", "gif", "m4a", "jpg", "webp"]
        .iter()
        .map(|ext| game.join(format!("Jeu A 2026-03-07 09-04-05 (édité).{ext}.part")))
        .collect();
    for part in old_exports.iter().chain([&old, &old_shot]) {
        std::fs::write(part, b"crashed save").unwrap();
        set_mtime(part, SystemTime::now() - Duration::from_secs(11 * 60));
    }
    std::fs::write(&recent, b"save in progress").unwrap();
    let mut lib = open(dir.path(), &root);
    let report = lib.rescan().unwrap();
    assert_eq!(report.parts_deleted as usize, 2 + old_exports.len());
    assert!(!old.exists() && !old_shot.exists());
    for part in &old_exports {
        assert!(!part.exists(), "{} was kept", part.display());
    }
    assert!(recent.exists());
    assert_eq!(all(&lib).len(), 2, "a .part is never indexed");
}

#[test]
fn part_files_of_other_programs_are_never_deleted() {
    let (dir, root) = sample_root();
    let game = root.join("Jeu A");
    // Downloads in progress (a browser, yt-dlp…) in a folder the user chose
    // as the library, and a dated name of a format the app never writes.
    let foreign = [
        game.join("film.mkv.part"),
        game.join("video.mp4.part"),
        game.join("Jeu A 2026-03-07 09-04-05.avi.part"),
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
    // The name of the game too, whatever the file is called.
    let game = lib.games().unwrap()[0].clone();
    assert_eq!(
        names(&lib, search(&game.game.to_uppercase())).len() as u64,
        game.count
    );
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
fn a_favourite_is_filtered_and_follows_its_file() {
    let (_dir, root, mut lib) = dated_root();
    let id_of = |lib: &Library, name: &str| {
        let all = lib.list(&LibraryQuery::default()).unwrap();
        all.iter().find(|i| i.name.starts_with(name)).unwrap().id
    };
    let only = LibraryQuery {
        favourites: true,
        ..Default::default()
    };
    assert!(names(&lib, only.clone()).is_empty());
    let (elite, remise) = (id_of(&lib, "Elite"), id_of(&lib, "Remise"));
    // Unknown media are left out, the others set.
    let set = lib.set_favourite(&[elite, 999, remise], true).unwrap();
    assert_eq!(
        set.iter().map(|i| i.id).collect::<Vec<_>>(),
        [elite, remise]
    );
    assert!(set.iter().all(|i| i.favourite));
    assert!(!lib.set_favourite(&[remise], false).unwrap()[0].favourite);
    assert_eq!(names(&lib, only.clone()), ["Elite 2026-03-09 11-00-00.png"]);

    // Renamed by the app, then moved by hand: still a favourite.
    let renamed = lib.rename(elite, "Victoire").unwrap();
    assert!(renamed.favourite);
    std::fs::create_dir_all(root.join("Ailleurs")).unwrap();
    std::fs::rename(&renamed.path, root.join("Ailleurs").join("Victoire.png")).unwrap();
    let report = lib.rescan().unwrap();
    assert!(report.updated.iter().any(|i| i.id == elite && i.favourite));
    assert_eq!(names(&lib, only), ["Victoire.png"]);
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

/// Root with two screenshots of `G1`, indexed: `(dir, root, lib, [a, b])`.
fn two_shots() -> (tempfile::TempDir, PathBuf, Library, [i64; 2]) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Lib");
    write_png(&root.join("G1").join("a.png"), 8, 8, [1, 2, 3]);
    write_png(&root.join("G1").join("b.png"), 16, 8, [4, 5, 6]);
    let mut lib = open(dir.path(), &root);
    lib.rescan().unwrap();
    let id = |name: &str| all(&lib).iter().find(|i| i.name == name).unwrap().id;
    let ids = [id("a.png"), id("b.png")];
    (dir, root, lib, ids)
}

#[test]
fn one_share_per_media_and_destination() {
    let (_dir, _root, mut lib, [a, b]) = two_shots();
    let first = lib.add_share(a, "fireshare", "{\"v\":1}", true).unwrap();
    assert_eq!(first.media_id, a);
    assert_eq!(first.destination, "fireshare");
    assert_eq!(first.settings, "{\"v\":1}");
    assert!(first.manual);
    assert_eq!(first.stage, ShareStage::Pending);
    assert_eq!(first.attempts, 0);
    assert_eq!(first.chunks_confirmed, 0);
    assert_eq!(first.chunk_key, None);
    assert!(first.created_ms > 0 && first.updated_ms == first.created_ms);
    assert_eq!(lib.share(first.id).unwrap(), first);

    // Open: refused, the existing one is given back.
    match lib.add_share(a, "fireshare", "{}", false) {
        Err(LibraryError::ShareExists(existing)) => assert_eq!(existing.id, first.id),
        other => panic!("{other:?}"),
    }
    // Another destination, another media: accepted.
    let discord = lib.add_share(a, "discord", "{}", false).unwrap();
    let other = lib.add_share(b, "fireshare", "{}", false).unwrap();
    assert_eq!(lib.shares_of(a).unwrap().len(), 2);
    assert_eq!(lib.shares_of(b).unwrap(), std::slice::from_ref(&other));

    // Every open stage refuses; done too.
    let mut share = first.clone();
    for stage in [
        ShareStage::Copying,
        ShareStage::Uploading,
        ShareStage::Linking,
        ShareStage::Publishing,
        ShareStage::Done,
    ] {
        share.stage = stage;
        lib.update_share(&share).unwrap();
        assert!(
            matches!(
                lib.add_share(a, "fireshare", "{}", false),
                Err(LibraryError::ShareExists(_))
            ),
            "{stage:?}"
        );
    }
    assert!(!ShareStage::Done.is_open());

    // Failed: a new share may start, or the failed one is reopened.
    share.stage = ShareStage::Failed;
    share.error = Some("HTTP 502".into());
    share.attempts = 4;
    share.next_try_ms = Some(123);
    share.chunks_confirmed = 3;
    share.chunk_key = Some("0123456789abcdef0123456789abcdef".into());
    share.copy_path = Some(PathBuf::from(r"C:\cache\1\a.mp4"));
    lib.update_share(&share).unwrap();
    let reopened = lib.reopen_share(share.id).unwrap();
    assert_eq!(reopened.stage, ShareStage::Pending);
    assert_eq!(reopened.attempts, 0);
    assert_eq!(reopened.error, None);
    assert_eq!(reopened.next_try_ms, None);
    assert_eq!(reopened.chunks_confirmed, 0);
    assert_eq!(reopened.chunk_key, None);
    assert_eq!(reopened.copy_path, share.copy_path);
    assert_eq!(lib.share(share.id).unwrap(), reopened);
    assert!(matches!(
        lib.add_share(a, "fireshare", "{}", false),
        Err(LibraryError::ShareExists(_))
    ));

    // Cancelled: a new share is accepted; the old one cannot be reopened
    // beside it.
    let mut cancelled = reopened;
    cancelled.stage = ShareStage::Cancelled;
    lib.update_share(&cancelled).unwrap();
    let again = lib.add_share(a, "fireshare", "{}", false).unwrap();
    match lib.reopen_share(cancelled.id) {
        Err(LibraryError::ShareExists(existing)) => assert_eq!(existing.id, again.id),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        lib.share(cancelled.id).unwrap().stage,
        ShareStage::Cancelled
    );

    // An open share reopened: unchanged.
    assert_eq!(lib.reopen_share(discord.id).unwrap(), discord);

    assert!(matches!(lib.share(9999), Err(LibraryError::NotFound(9999))));
    assert!(matches!(
        lib.add_share(9999, "fireshare", "{}", false),
        Err(LibraryError::NotFound(9999))
    ));
}

/// A worker may still hold the id of a share deleted with its media: that
/// id must never come to name another share.
#[test]
fn the_id_of_a_deleted_share_is_never_given_again() {
    let (_dir, _root, mut lib, [a, b]) = two_shots();
    let first = lib.add_share(a, "fireshare", "{}", true).unwrap();
    let last = lib.add_share(a, "discord", "{}", true).unwrap();
    lib.forget(&[a]).unwrap();
    let next = lib.add_share(b, "fireshare", "{}", true).unwrap();
    assert!(next.id > last.id && last.id > first.id);
    assert!(matches!(lib.share(last.id), Err(LibraryError::NotFound(_))));
}

#[test]
fn shares_are_deleted_with_their_media() {
    let (_dir, root, mut lib, [a, b]) = two_shots();
    let sa = lib.add_share(a, "fireshare", "{}", true).unwrap();
    let sb = lib.add_share(b, "discord", "{}", true).unwrap();
    lib.forget(&[a]).unwrap();
    assert!(matches!(lib.share(sa.id), Err(LibraryError::NotFound(_))));
    assert!(lib.shares_of(a).unwrap().is_empty());
    assert_eq!(lib.open_shares().unwrap(), std::slice::from_ref(&sb));
    // Updating a share deleted with its media: NotFound, nothing created.
    assert!(matches!(
        lib.update_share(&sa),
        Err(LibraryError::NotFound(_))
    ));
    assert_eq!(lib.recent_shares(10).unwrap(), std::slice::from_ref(&sb));

    // Removed by a rescan (file deleted): same.
    std::fs::remove_file(root.join("G1").join("b.png")).unwrap();
    assert_eq!(lib.rescan().unwrap().removed, [b]);
    assert!(lib.open_shares().unwrap().is_empty());
    assert!(lib.recent_shares(10).unwrap().is_empty());
}

#[test]
fn upload_state_survives_rescan_and_rename() {
    let (_dir, root, mut lib, [a, _b]) = two_shots();
    let url = "https://clips.example/w/abc";
    lib.set_upload_state(a, UploadStatus::Done, Some(url))
        .unwrap();
    let check = |lib: &Library| {
        let item = lib.get(a).unwrap();
        assert_eq!(item.upload_status, UploadStatus::Done);
        assert_eq!(item.share_url.as_deref(), Some(url));
    };
    check(&lib);

    // Renamed by the app.
    lib.rename(a, "renommé").unwrap();
    check(&lib);
    // Moved by hand to another folder: found again by the rescan.
    std::fs::create_dir_all(root.join("G2")).unwrap();
    std::fs::rename(
        root.join("G1").join("renommé.png"),
        root.join("G2").join("x.png"),
    )
    .unwrap();
    let report = lib.rescan().unwrap();
    assert_eq!(report.updated.len(), 1, "{report:?}");
    check(&lib);
    // Changed on disk: read again, state kept.
    let path = root.join("G2").join("x.png");
    write_png(&path, 32, 8, [9, 9, 9]);
    set_mtime(&path, SystemTime::now() + Duration::from_secs(5));
    lib.rescan().unwrap();
    assert_eq!(lib.get(a).unwrap().width, Some(32));
    check(&lib);
    // Indexed again by add_file (the same path): kept.
    lib.add_file(&path).unwrap();
    check(&lib);

    // Cleared.
    lib.set_upload_state(a, UploadStatus::Failed, None).unwrap();
    let item = lib.get(a).unwrap();
    assert_eq!(item.upload_status, UploadStatus::Failed);
    assert_eq!(item.share_url, None);
    assert!(matches!(
        lib.set_upload_state(9999, UploadStatus::Queued, None),
        Err(LibraryError::NotFound(9999))
    ));
}

#[test]
fn open_shares_round_trip_every_field() {
    let (dir, root, mut lib, [a, b]) = two_shots();
    let first = lib
        .add_share(b, "sxcu:catbox.moe", "{\"x\":1}", false)
        .unwrap();
    std::thread::sleep(Duration::from_millis(5));
    let mut share = lib
        .add_share(a, "fireshare", "{\"web\":true}", true)
        .unwrap();
    share.stage = ShareStage::Uploading;
    share.progress = 0.625;
    share.error = Some("timeout".into());
    share.attempts = 2;
    share.next_try_ms = Some(1_800_000_000_000);
    share.chunks_confirmed = 7;
    share.chunk_key = Some("ffeeddccbbaa99887766554433221100".into());
    share.copy_path = Some(PathBuf::from(
        r"C:\Users\x\AppData\Local\Captuwured\shares\2\a.mp4",
    ));
    share.remote_id = Some("99aa06d3014798d86001c324468d497f".into());
    share.url = Some("https://clips.example/w/99aa".into());
    share.note = Some("restée privée".into());
    let before = share.updated_ms;
    std::thread::sleep(Duration::from_millis(5));
    lib.update_share(&share).unwrap();
    let stored = lib.share(share.id).unwrap();
    assert!(stored.updated_ms > before, "{stored:?}");
    assert_eq!(stored.created_ms, share.created_ms);
    share.updated_ms = stored.updated_ms;
    assert_eq!(stored, share);

    // Done shares are not open; open ones come by creation time.
    std::thread::sleep(Duration::from_millis(5));
    let mut done = lib.add_share(a, "discord", "{}", true).unwrap();
    done.stage = ShareStage::Done;
    lib.update_share(&done).unwrap();
    drop(lib);
    let lib = open(dir.path(), &root);
    assert_eq!(lib.open_shares().unwrap(), [first.clone(), share.clone()]);
    // Most recently updated first, at most `limit`.
    let recent: Vec<i64> = lib.recent_shares(2).unwrap().iter().map(|s| s.id).collect();
    assert_eq!(recent, [done.id, share.id]);
    assert_eq!(lib.recent_shares(10).unwrap().len(), 3);
}

#[test]
fn share_stages_are_snake_case() {
    assert_eq!(ShareStage::Publishing.as_str(), "publishing");
    assert_eq!(ShareStage::Cancelled.as_str(), "cancelled");
    for stage in [
        ShareStage::Pending,
        ShareStage::Copying,
        ShareStage::Uploading,
        ShareStage::Linking,
        ShareStage::Publishing,
    ] {
        assert!(stage.is_open(), "{stage:?}");
    }
    for stage in [ShareStage::Done, ShareStage::Failed, ShareStage::Cancelled] {
        assert!(!stage.is_open(), "{stage:?}");
    }
}

/// A media deleted, its file kept aside with its dates, as in the bin.
fn set_aside(path: &Path) -> PathBuf {
    let aside = path.ancestors().nth(3).unwrap().join("aside");
    std::fs::rename(path, &aside).unwrap();
    aside
}

#[test]
fn a_media_that_comes_back_finds_what_it_had() {
    let (dir, root, mut lib, [id, other]) = two_shots();
    lib.set_favourite(&[id], true).unwrap();
    lib.set_edit(id, Some("{\"a\":1}")).unwrap();
    let mut done = lib.add_share(id, "catbox", "{}", true).unwrap();
    done.stage = ShareStage::Done;
    done.url = Some("https://example.invalid/x".into());
    lib.update_share(&done).unwrap();
    let done = lib.share(done.id).unwrap();
    lib.add_share(id, "discord", "{}", true).unwrap();
    lib.set_upload_state(id, UploadStatus::Done, Some("https://example.invalid/x"))
        .unwrap();
    let before = lib.get(id).unwrap();
    let aside = set_aside(&before.path);
    lib.forget(&[id]).unwrap();
    assert_eq!(lib.edit(id).unwrap(), None);
    assert!(lib.shares_of(id).unwrap().is_empty());

    // The index is opened again meanwhile.
    drop(lib);
    let mut lib = open(dir.path(), &root);
    std::fs::rename(&aside, &before.path).unwrap();
    let back = lib.add_file(&before.path).unwrap().unwrap();
    assert_eq!(back, before);
    assert_eq!(lib.get(id).unwrap(), before);
    assert_eq!(lib.edit(id).unwrap().as_deref(), Some("{\"a\":1}"));
    // The share that was under way ended with the media.
    assert_eq!(lib.shares_of(id).unwrap(), [done]);
    assert!(!lib.get(other).unwrap().favourite);
}

#[test]
fn a_file_restored_by_hand_finds_what_it_had_at_the_next_rescan() {
    let (_dir, root, mut lib, [id, _]) = two_shots();
    lib.set_favourite(&[id], true).unwrap();
    let path = lib.get(id).unwrap().path;
    let aside = set_aside(&path);
    assert_eq!(lib.rescan().unwrap().removed, [id]);

    // Back under another name, in another game.
    let elsewhere = root.join("Ailleurs").join("retour.png");
    std::fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
    std::fs::rename(&aside, &elsewhere).unwrap();
    let report = lib.rescan().unwrap();
    assert_eq!(report.added.len(), 1);
    assert!(report.removed.is_empty());
    let back = lib.get(id).unwrap();
    assert!(back.favourite);
    assert_eq!((back.path, back.game.as_str()), (elsewhere, "Ailleurs"));
}

#[test]
fn a_media_that_comes_back_leaves_its_id_to_the_one_that_took_it() {
    let (_dir, root, mut lib, [a, b]) = two_shots();
    let last = a.max(b);
    lib.set_favourite(&[last], true).unwrap();
    lib.set_edit(last, Some("{}")).unwrap();
    let path = lib.get(last).unwrap().path;
    let aside = set_aside(&path);
    lib.forget(&[last]).unwrap();
    let new = root.join("G1").join("nouveau.png");
    write_png(&new, 7, 7, [9, 9, 9]);
    let taken = lib.add_file(&new).unwrap().unwrap();
    assert_eq!(taken.id, last, "SQLite gives the last id again");
    assert!(!taken.favourite);

    std::fs::rename(&aside, &path).unwrap();
    let back = lib.add_file(&path).unwrap().unwrap();
    assert_ne!(back.id, last);
    assert!(back.favourite);
    assert_eq!(lib.edit(back.id).unwrap().as_deref(), Some("{}"));
    assert_eq!(lib.edit(last).unwrap(), None);
}
