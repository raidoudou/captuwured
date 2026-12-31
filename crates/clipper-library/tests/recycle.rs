//! Tests of the recycle bin. They go through the desktop shell and leave their
//! own files (`clipper-test-*.txt`, created in a temporary folder) in the
//! recycle bin: run them on demand with
//! `cargo test -p clipper-library --test recycle -- --ignored --test-threads=1`.

use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use clipper_library::{bring_back, move_to_recycle_bin};
use windows::Win32::System::Com::{
    APTTYPE, APTTYPE_MAINSTA, APTTYPE_STA, APTTYPEQUALIFIER, COINIT_APARTMENTTHREADED,
    CoGetApartmentType, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_RecycleBinFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN_NORMALDISPLAY,
};

/// A name no other file has: `clipper-test-<pid>-<nanoseconds>-<n>`.
fn unique_stem() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!(
        "clipper-test-{}-{nanos}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// Creates `<dir>\<unique stem>.txt` and returns its path and its stem.
fn test_file(dir: &Path) -> (PathBuf, String) {
    let stem = unique_stem();
    let path = dir.join(format!("{stem}.txt"));
    std::fs::write(&path, b"Captuwured recycle bin test").unwrap();
    (path, stem)
}

/// Number of items of the recycle bin whose display name contains `stem`: the
/// name is the original file name or its full path, with or without the
/// extension, depending on the item and on the Explorer settings.
fn in_recycle_bin(stem: &str) -> usize {
    /// Leaves COM when dropped, a failed `unwrap` included.
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
        let _com = Com;
        {
            let bin: IShellItem =
                SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None).unwrap();
            let items: IEnumShellItems = bin.BindToHandler(None, &BHID_EnumItems).unwrap();
            let mut count = 0;
            loop {
                let mut one = [None];
                let mut fetched = 0;
                items.Next(&mut one, Some(&mut fetched)).unwrap();
                let Some(item) = one[0].take() else { break };
                let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).unwrap();
                if name.to_string().unwrap().contains(stem) {
                    count += 1;
                }
                CoTaskMemFree(Some(name.0 as *const _));
            }
            count
        }
    }
}

/// Whether the calling thread is in a single-threaded apartment.
fn on_sta_thread() -> bool {
    let (mut kind, mut qualifier) = (APTTYPE(0), APTTYPEQUALIFIER(0));
    unsafe { CoGetApartmentType(&mut kind, &mut qualifier) }.is_ok()
        && (kind == APTTYPE_STA || kind == APTTYPE_MAINSTA)
}

#[test]
#[ignore = "needs desktop shell; leaves files in the recycle bin"]
fn a_file_goes_to_the_recycle_bin() {
    let dir = tempfile::tempdir().unwrap();
    let (path, stem) = test_file(dir.path());
    assert_eq!(in_recycle_bin(&stem), 0);

    let report = move_to_recycle_bin(std::slice::from_ref(&path)).unwrap();
    assert!(
        !on_sta_thread(),
        "the calling thread must not be left in a single-threaded apartment"
    );

    assert_eq!(report.recycled, vec![path.clone()], "{report:?}");
    assert!(report.kept.is_empty(), "{report:?}");
    assert!(!path.exists());
    assert_eq!(in_recycle_bin(&stem), 1);
}

#[test]
#[ignore = "needs desktop shell; leaves files in the recycle bin"]
fn a_missing_path_is_kept_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join(format!("{}.txt", unique_stem()));

    let report = move_to_recycle_bin(std::slice::from_ref(&missing)).unwrap();

    assert!(report.recycled.is_empty(), "{report:?}");
    assert_eq!(report.kept.len(), 1, "{report:?}");
    assert_eq!(report.kept[0].0, missing);
    assert!(!report.kept[0].1.trim().is_empty());
}

#[test]
#[ignore = "needs desktop shell; leaves files in the recycle bin"]
fn a_locked_file_is_kept_and_the_others_still_go() {
    let dir = tempfile::tempdir().unwrap();
    let (first, first_stem) = test_file(dir.path());
    let (locked, locked_stem) = test_file(dir.path());
    let (last, last_stem) = test_file(dir.path());
    // Opened without sharing: nothing else can read, write or delete it.
    let handle = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&locked)
        .unwrap();

    let report = move_to_recycle_bin(&[first.clone(), locked.clone(), last.clone()]).unwrap();

    assert_eq!(
        report.recycled,
        vec![first.clone(), last.clone()],
        "{report:?}"
    );
    assert_eq!(report.kept.len(), 1, "{report:?}");
    assert_eq!(report.kept[0].0, locked);
    assert!(!report.kept[0].1.trim().is_empty());
    assert!(!first.exists() && !last.exists());
    assert!(locked.exists());
    drop(handle);
    assert_eq!(
        std::fs::read(&locked).unwrap(),
        b"Captuwured recycle bin test"
    );
    assert_eq!(in_recycle_bin(&first_stem), 1);
    assert_eq!(in_recycle_bin(&locked_stem), 0);
    assert_eq!(in_recycle_bin(&last_stem), 1);
}

/// Manual check: set `CLIPPER_TEST_NO_BIN_DIR` to a folder of a volume without
/// recycle bin (a `subst` drive, a FAT32 USB key, a network share). The test
/// only touches the files it creates there.
#[test]
#[ignore = "needs desktop shell and CLIPPER_TEST_NO_BIN_DIR (a volume without recycle bin)"]
fn a_volume_without_recycle_bin_keeps_the_file() {
    let Some(no_bin) = std::env::var_os("CLIPPER_TEST_NO_BIN_DIR") else {
        eprintln!("CLIPPER_TEST_NO_BIN_DIR is not set: nothing checked");
        return;
    };
    let with_bin = tempfile::tempdir().unwrap();
    let (first, first_stem) = test_file(with_bin.path());
    let (no_bin_a, stem_a) = test_file(Path::new(&no_bin));
    let (no_bin_b, stem_b) = test_file(Path::new(&no_bin));
    let (last, last_stem) = test_file(with_bin.path());

    let report = move_to_recycle_bin(&[
        first.clone(),
        no_bin_a.clone(),
        no_bin_b.clone(),
        last.clone(),
    ]);
    // The files of the volume without recycle bin are still there, whatever was answered.
    let still_there = no_bin_a.exists() && no_bin_b.exists();
    let _ = std::fs::remove_file(&no_bin_a);
    let _ = std::fs::remove_file(&no_bin_b);
    assert!(still_there, "a file was deleted for good: {report:?}");

    let report = report.unwrap();
    eprintln!("{report:#?}");
    assert_eq!(
        report.recycled,
        vec![first.clone(), last.clone()],
        "{report:?}"
    );
    let kept: Vec<&PathBuf> = report.kept.iter().map(|(path, _)| path).collect();
    assert_eq!(kept, [&no_bin_a, &no_bin_b], "{report:?}");
    assert!(report.kept.iter().all(|(_, why)| !why.trim().is_empty()));
    assert_eq!(in_recycle_bin(&first_stem), 1);
    assert_eq!(in_recycle_bin(&last_stem), 1);
    assert_eq!(in_recycle_bin(&stem_a), 0);
    assert_eq!(in_recycle_bin(&stem_b), 0);
}

#[test]
#[ignore = "needs desktop shell; leaves files in the recycle bin"]
fn a_file_is_brought_back_from_the_recycle_bin() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("game");
    std::fs::create_dir(&folder).unwrap();
    let (path, stem) = test_file(&folder);
    let before = std::fs::metadata(&path).unwrap().modified().unwrap();
    let report = move_to_recycle_bin(std::slice::from_ref(&path)).unwrap();
    let [(from, place)] = report.places.as_slice() else {
        panic!("{report:?}");
    };
    assert_eq!(from, &path);
    assert!(place.is_file(), "{place:?}");

    // Another file took its name: neither is touched.
    std::fs::write(&path, b"other").unwrap();
    let taken = bring_back(place, &path).unwrap_err();
    assert_eq!(taken.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(&path).unwrap(), b"other");
    std::fs::remove_file(&path).unwrap();
    // Its folder went too.
    std::fs::remove_dir(&folder).unwrap();

    bring_back(place, &path).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"Captuwured recycle bin test"
    );
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        before
    );
    assert_eq!(in_recycle_bin(&stem), 0);
    let gone = bring_back(place, &path).unwrap_err();
    assert_eq!(gone.kind(), std::io::ErrorKind::NotFound);
}
