//! Copies the FFmpeg DLLs next to the clipper-cli executable (target/<profile>/)
//! so the binary starts without extra PATH setup.

use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    let Some(ffmpeg_dir) = env::var_os("FFMPEG_DIR") else {
        println!("cargo:warning=FFMPEG_DIR not set; FFmpeg DLLs not copied");
        return;
    };
    let dll_dir = Path::new(&ffmpeg_dir).join("bin");
    println!("cargo:rerun-if-changed={}", dll_dir.display());

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set by cargo"));
    // OUT_DIR is <target>/<profile>/build/<pkg...>/out; the exe lives in <target>/<profile>.
    let Some(artifact_dir) = out_dir
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "build"))
        .and_then(Path::parent)
    else {
        println!(
            "cargo:warning=cannot locate the artifact dir from OUT_DIR; FFmpeg DLLs not copied"
        );
        return;
    };

    let entries = match fs::read_dir(&dll_dir) {
        Ok(entries) => entries,
        Err(err) => {
            println!(
                "cargo:warning=cannot read {} ({err}); run scripts/setup-ffmpeg.ps1",
                dll_dir.display()
            );
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
        {
            let dest = artifact_dir.join(entry.file_name());
            if let Err(err) = fs::copy(&path, &dest) {
                println!("cargo:warning=failed to copy {}: {err}", path.display());
            }
        }
    }
}
