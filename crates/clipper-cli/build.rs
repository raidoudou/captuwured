//! Copies the FFmpeg DLLs next to the clipper-cli executable (target/<profile>/)
//! so the binary starts without extra PATH setup.

include!("../../scripts/build/copy_ffmpeg_dlls.rs");

fn main() {
    copy_ffmpeg_dlls();
}
