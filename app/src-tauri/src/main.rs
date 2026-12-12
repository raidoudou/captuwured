// No console window in release builds: the app lives in the notification area.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    clipper_app::run();
}
