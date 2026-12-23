//! Copies the FFmpeg DLLs next to the app executable (target/<profile>/), then runs
//! the Tauri build steps (config, capabilities, Windows resources).

include!("../../scripts/build/copy_ffmpeg_dlls.rs");

/// The variable that names the JSON file of the key of the app at Google
/// (a "Desktop app" client). Without it, the app is built without YouTube.
const YOUTUBE_CLIENT: &str = "CAPTUWURED_YOUTUBE_CLIENT";

/// Builds the key of YouTube in. Set but unusable: the build fails, rather
/// than give an app without YouTube by mistake.
fn youtube_client() {
    println!("cargo:rerun-if-env-changed={YOUTUBE_CLIENT}");
    let Some(path) = std::env::var_os(YOUTUBE_CLIENT).filter(|path| !path.is_empty()) else {
        return;
    };
    let path = std::path::PathBuf::from(path);
    println!("cargo:rerun-if-changed={}", path.display());
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{YOUTUBE_CLIENT}: {} not read: {e}", path.display()));
    let json: serde_json::Value = serde_json::from_str(&text)
        .unwrap_or_else(|_| panic!("{YOUTUBE_CLIENT}: {} is not JSON", path.display()));
    for (field, name) in [
        ("client_id", "YOUTUBE_CLIENT_ID"),
        ("client_secret", "YOUTUBE_CLIENT_SECRET"),
    ] {
        let value = json["installed"][field]
            .as_str()
            .filter(|value| !value.is_empty() && !value.contains(char::is_whitespace))
            .unwrap_or_else(|| {
                panic!(
                    "{YOUTUBE_CLIENT}: {} is not the key of a desktop app (no installed.{field})",
                    path.display()
                )
            });
        println!("cargo:rustc-env={name}={value}");
    }
}

fn main() {
    copy_ffmpeg_dlls();
    youtube_client();
    tauri_build::build();
}
