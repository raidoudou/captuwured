//! Installs and removes at once, from several threads: none is lost.

use clipper_addons::theme_tokens::REQUIRED_TOKENS;
use clipper_addons::{AddonStore, Origin, read_package, write_package};

fn theme(id: &str) -> Vec<u8> {
    let tokens: serde_json::Map<String, serde_json::Value> = REQUIRED_TOKENS
        .iter()
        .map(|t| ((*t).to_owned(), serde_json::json!("#336699")))
        .collect();
    let manifest = serde_json::json!({
        "id": id, "name": id, "type": "theme", "version": "1.0.0", "min_app": "0.1.0",
        "author": "raid", "description": "A theme", "theme": {"modes": {"dark": tokens}}
    });
    write_package(&manifest.to_string(), &[]).unwrap()
}

#[test]
fn installs_at_once_are_all_kept() {
    let temp = tempfile::tempdir().unwrap();
    let store = AddonStore::new(temp.path().join("addons"));
    std::thread::scope(|s| {
        for n in 0..12 {
            let store = &store;
            s.spawn(move || {
                let package = read_package(&theme(&format!("theme-{n:02}"))).unwrap();
                store.install(&package, Origin::Store).unwrap();
            });
        }
    });
    assert_eq!(store.list().len(), 12);
}

#[test]
fn an_unreadable_index_is_kept_aside_not_overwritten() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("addons");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("installed.json"), b"{ broken").unwrap();
    let store = AddonStore::new(root.clone());
    assert!(store.list().is_empty());
    let package = read_package(&theme("theme-new")).unwrap();
    store.install(&package, Origin::Store).unwrap();
    let kept: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("installed.json.unreadable")
        })
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(std::fs::read(kept[0].path()).unwrap(), b"{ broken");
}
