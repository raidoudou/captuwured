//! Copies the FFmpeg DLLs next to the app executable (target/<profile>/), then runs
//! the Tauri build steps (config, capabilities, Windows resources).

include!("../../scripts/build/copy_ffmpeg_dlls.rs");

fn main() {
    copy_ffmpeg_dlls();
    tauri_build::build();
}
