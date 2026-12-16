mod common;

use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;

use clipper_library::{Library, LibraryError, LibraryQuery, MediaItem, UploadStatus};
use common::{write_mp4, write_png};

/// A library with `Bureau\Bureau 2026-12-14 10-00-00.mp4`,
/// `Bureau\Mon ace.png` and `ARC Raiders\ARC Raiders 2026-12-13 09-00-00.png`.
fn library() -> (tempfile::TempDir, PathBuf, Library) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("lib");
    write_mp4(
        &root.join("Bureau").join("Bureau 2026-12-14 10-00-00.mp4"),
        1.0,
        160,
        90,
        &[],
    );
    write_png(&root.join("Bureau").join("Mon ace.png"), 8, 8, [0, 0, 0]);
    write_png(
        &root
            .join("ARC Raiders")
            .join("ARC Raiders 2026-12-13 09-00-00.png"),
        8,
        8,
        [1, 1, 1],
    );
    let mut lib = Library::open(&dir.path().join("library.db"), root.clone()).unwrap();
    assert_eq!(lib.rescan().unwrap().added.len(), 3);
    (dir, root, lib)
}

fn by_name(lib: &Library, name: &str) -> MediaItem {
    lib.list(&LibraryQuery::default())
        .unwrap()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap()
}

#[test]
fn moves_into_a_new_folder_and_renames_default_names_only() {
    let (_dir, root, mut lib) = library();
    let clip = by_name(&lib, "Bureau 2026-12-14 10-00-00.mp4");
    let shot = by_name(&lib, "Mon ace.png");
    let report = lib
        .assign_game(&[clip.id, shot.id], "Helldivers 2")
        .unwrap();
    assert!(report.kept.is_empty(), "{report:?}");
    assert_eq!(report.moved.len(), 2);

    let clip = lib.get(clip.id).unwrap();
    assert_eq!(
        clip.path,
        root.join("Helldivers 2")
            .join("Helldivers 2 2026-12-14 10-00-00.mp4")
    );
    assert_eq!(clip.game, "Helldivers 2");
    let shot = lib.get(shot.id).unwrap();
    assert_eq!(shot.path, root.join("Helldivers 2").join("Mon ace.png"));
    assert!(!root.join("Bureau").exists(), "empty folder removed");
    assert!(
        lib.rescan().unwrap().is_empty(),
        "the index matches the disk"
    );
}

#[test]
fn keeps_the_share_link() {
    let (_dir, _root, mut lib) = library();
    let shot = by_name(&lib, "Mon ace.png");
    lib.set_upload_state(
        shot.id,
        UploadStatus::Done,
        Some("https://clips.example/v/1"),
    )
    .unwrap();
    lib.assign_game(&[shot.id], "Jeu").unwrap();
    let after = lib.get(shot.id).unwrap();
    assert_eq!(after.upload_status, UploadStatus::Done);
    assert_eq!(
        after.share_url.as_deref(),
        Some("https://clips.example/v/1")
    );
    assert_eq!(after.mtime_ms, shot.mtime_ms);
}

#[test]
fn reuses_a_folder_whatever_its_case() {
    let (_dir, root, mut lib) = library();
    let clip = by_name(&lib, "Bureau 2026-12-14 10-00-00.mp4");
    lib.assign_game(&[clip.id], "arc raiders").unwrap();
    let after = lib.get(clip.id).unwrap();
    assert_eq!(after.game, "ARC Raiders");
    assert_eq!(
        after.path,
        root.join("ARC Raiders")
            .join("ARC Raiders 2026-12-14 10-00-00.mp4")
    );
}

#[test]
fn same_game_moves_nothing() {
    let (_dir, _root, mut lib) = library();
    let clip = by_name(&lib, "Bureau 2026-12-14 10-00-00.mp4");
    let report = lib.assign_game(&[clip.id], "BUREAU").unwrap();
    assert_eq!(report.moved, vec![clip.clone()]);
    assert_eq!(lib.get(clip.id).unwrap(), clip);
}

#[test]
fn a_taken_name_gets_a_number() {
    let (_dir, root, mut lib) = library();
    write_png(&root.join("Jeu").join("Mon ace.png"), 4, 4, [9, 9, 9]);
    let shot = by_name(&lib, "Mon ace.png");
    lib.assign_game(&[shot.id], "Jeu").unwrap();
    assert_eq!(lib.get(shot.id).unwrap().name, "Mon ace (2).png");
}

#[test]
fn a_locked_file_stays() {
    let (_dir, root, mut lib) = library();
    let clip = by_name(&lib, "Bureau 2026-12-14 10-00-00.mp4");
    let shot = by_name(&lib, "Mon ace.png");
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&clip.path)
        .unwrap();
    let report = lib.assign_game(&[clip.id, shot.id], "Jeu").unwrap();
    drop(lock);
    assert_eq!(report.kept.len(), 1, "{report:?}");
    assert_eq!(report.kept[0].0, clip.id);
    assert_eq!(report.moved.len(), 1);
    assert_eq!(lib.get(clip.id).unwrap(), clip);
    assert!(root.join("Bureau").exists(), "not empty: kept");
}

#[test]
fn refuses_an_invalid_game() {
    let (_dir, _root, mut lib) = library();
    let clip = by_name(&lib, "Bureau 2026-12-14 10-00-00.mp4");
    assert!(matches!(
        lib.assign_game(&[clip.id], "  "),
        Err(LibraryError::InvalidName)
    ));
    assert_eq!(lib.get(clip.id).unwrap(), clip);
}

#[test]
fn an_unknown_id_is_kept() {
    let (_dir, _root, mut lib) = library();
    let report = lib.assign_game(&[9999], "Jeu").unwrap();
    assert!(report.moved.is_empty());
    assert_eq!(
        report.kept,
        vec![(9999, clipper_library::AssignKept::NotFound)]
    );
}
