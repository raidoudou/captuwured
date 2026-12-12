mod common;

use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use clipper_library::{Library, LibraryQuery, MediaItem, MoveProgress, move_files};
use common::{write_mp4, write_png};

/// Library A with `Jeu\a.mp4` and `Jeu\b.png`, indexed; and an empty folder B.
fn library_a() -> (tempfile::TempDir, PathBuf, PathBuf, Library) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("A"), dir.path().join("B"));
    write_mp4(&a.join("Jeu").join("a.mp4"), 1.0, 160, 90, &[]);
    write_png(&a.join("Jeu").join("b.png"), 8, 8, [0, 0, 0]);
    let mut lib = Library::open(&dir.path().join("library.db"), a.clone()).unwrap();
    assert_eq!(lib.rescan().unwrap().added.len(), 2);
    (dir, a, b, lib)
}

fn by_name(lib: &Library, name: &str) -> MediaItem {
    lib.list(&LibraryQuery::default())
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
}

#[test]
fn moving_the_library_keeps_ids_and_modification_times() {
    let (_dir, a, b, mut lib) = library_a();
    let (clip, shot) = (by_name(&lib, "a.mp4"), by_name(&lib, "b.png"));
    let moves = lib.plan_move(&b).unwrap();
    assert_eq!(moves.len(), 2);

    let mut calls: Vec<MoveProgress> = Vec::new();
    let report = move_files(moves, &mut |p| calls.push(p));
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|p| p.total == 2));
    assert_eq!(calls.last().unwrap().done, 2);
    assert!(calls.iter().all(|p| p.moved.is_some()));
    assert_eq!(report.moved.len(), 2, "{report:?}");
    assert!(report.failed.is_empty() && report.source_kept.is_empty());

    lib.apply_moves(&report).unwrap();
    for (before, name) in [(clip, "a.mp4"), (shot, "b.png")] {
        let to = b.join("Jeu").join(name);
        assert!(to.exists());
        assert!(!before.path.exists());
        let after = lib.get(before.id).unwrap();
        assert_eq!(after.path, to);
        assert_eq!(after.game, "Jeu");
        assert_eq!(after.mtime_ms, before.mtime_ms);
        assert_eq!(after.bytes, before.bytes);
        assert_eq!(after.taken_at, before.taken_at);
    }
    assert!(!a.join("Jeu").exists(), "empty game folder removed");
    assert!(a.exists(), "the old root itself stays");

    // The new root then holds exactly the index.
    lib.set_root(b.clone());
    assert!(lib.rescan().unwrap().is_empty());
}

#[test]
fn a_move_interrupted_halfway_loses_no_row() {
    let (dir, a, b, mut lib) = library_a();
    let (clip, shot) = (by_name(&lib, "a.mp4"), by_name(&lib, "b.png"));
    let mut moves = lib.plan_move(&b).unwrap();
    moves.retain(|m| m.id == shot.id);
    // Each moved file recorded at once; the app then dies before the rest.
    let mut recorded = 0;
    move_files(moves, &mut |p| {
        if let Some(mv) = &p.moved {
            lib.apply_move(mv).unwrap();
            recorded += 1;
        }
    });
    assert_eq!(recorded, 1);
    drop(lib);

    // Restart: the root is still A.
    let mut lib = Library::open(&dir.path().join("library.db"), a.clone()).unwrap();
    let report = lib.rescan().unwrap();
    assert!(report.is_empty(), "{report:?}");
    assert_eq!(lib.get(clip.id).unwrap(), clip);
    let moved = lib.get(shot.id).unwrap();
    assert_eq!(moved.path, b.join("Jeu").join("b.png"));
    assert_eq!(moved.mtime_ms, shot.mtime_ms);

    // The move can be taken up again: only what is left in A.
    let rest = lib.plan_move(&b).unwrap();
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].id, clip.id);
}

#[test]
fn a_file_that_cannot_be_moved_stays_with_its_row() {
    let (_dir, a, b, mut lib) = library_a();
    let (clip, shot) = (by_name(&lib, "a.mp4"), by_name(&lib, "b.png"));
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&clip.path)
        .unwrap();
    let report = move_files(lib.plan_move(&b).unwrap(), &mut |_| {});
    drop(lock);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].0, clip.path);
    assert!(!report.failed[0].1.is_empty());
    assert_eq!(report.moved.len(), 1);
    lib.apply_moves(&report).unwrap();

    assert!(clip.path.exists());
    assert_eq!(lib.get(clip.id).unwrap(), clip);
    assert_eq!(lib.get(shot.id).unwrap().path, b.join("Jeu").join("b.png"));
    assert!(a.join("Jeu").exists(), "not empty: kept");
}

#[test]
fn a_taken_target_name_gets_a_number() {
    let (_dir, _a, b, mut lib) = library_a();
    let shot = by_name(&lib, "b.png");
    write_png(&b.join("Jeu").join("b.png"), 4, 4, [9, 9, 9]);
    let report = move_files(lib.plan_move(&b).unwrap(), &mut |_| {});
    lib.apply_moves(&report).unwrap();
    let after = lib.get(shot.id).unwrap();
    assert_eq!(after.path, b.join("Jeu").join("b (2).png"));
    assert_eq!(after.name, "b (2).png");
}

#[test]
fn moving_to_the_same_root_plans_nothing() {
    let (_dir, a, _b, lib) = library_a();
    assert!(lib.plan_move(&a).unwrap().is_empty());
    let upper = PathBuf::from(a.to_string_lossy().to_uppercase());
    assert!(lib.plan_move(&upper).unwrap().is_empty());
    assert!(Path::new(&a).join("Jeu").join("a.mp4").exists());
}
