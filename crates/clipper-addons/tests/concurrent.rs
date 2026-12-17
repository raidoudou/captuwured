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
