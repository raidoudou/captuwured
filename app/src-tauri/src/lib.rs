//! Raidtech Clipper app: Tauri process that will own the capture engine, the
//! notification-area icon and the library and settings windows.

/// Runs the app until it exits. No window is created at startup.
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running the Tauri application");
}
