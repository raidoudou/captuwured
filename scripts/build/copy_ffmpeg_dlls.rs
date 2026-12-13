// Build helper shared by the build.rs of clipper-cli and of the app (raidtech-clipper),
// pulled in with `include!`. Copies the FFmpeg DLLs next to the executable
// (target/<profile>/) so the binary starts without extra PATH setup.

use std::path::{Path, PathBuf};
use std::{env, fs};

/// The directory holding the executables, `<target>/<profile>`, from a build script's
/// `OUT_DIR`: `<target>/<profile>/build/<pkg>/<hash>/out` (build-dir layout of current
/// cargo) or `<target>/<profile>/build/<pkg-hash>/out` (older layout). `None` when
/// `OUT_DIR` has neither shape: a `build` directory higher up in the target path is not
/// taken for it. This assumes the build dir is the target dir (cargo's default): with a
/// separate `build.build-dir`, the result is a directory of the build dir, not the one
/// holding the executables, and the DLLs land in the wrong place.
fn artifact_dir(out_dir: &Path) -> Option<PathBuf> {
    let is_build = |p: &Path| p.file_name().is_some_and(|n| n == "build");
    let mut ancestors = out_dir.ancestors().skip(2);
    let (nth2, nth3) = (ancestors.next()?, ancestors.next()?);
    if is_build(nth3) {
        return nth3.parent().map(Path::to_path_buf);
    }
    if is_build(nth2) {
        return Some(nth3.to_path_buf());
    }
    None
}

/// The pinned FFmpeg builds: one line per version, `version release archive sha256`.
const FFMPEG_PINS: &str = include_str!("../ffmpeg-pins.txt");

/// What is wrong with an FFmpeg install whose `PIN` file (written by
/// `scripts/setup-ffmpeg.ps1`: the SHA-256 of the archive) holds `pin`, given the pinned
/// builds `pins`; `None` when it is one of them.
fn pin_problem(pin: Option<&str>, pins: &str) -> Option<String> {
    let Some(pin) = pin.map(str::trim) else {
        return Some(
            "no PIN file: not installed by scripts/setup-ffmpeg.ps1, the build is not verified"
                .into(),
        );
    };
    let pinned = pins
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_whitespace().nth(3))
        .any(|sha256| sha256.eq_ignore_ascii_case(pin));
    (!pinned).then(|| {
        format!("PIN {pin} is not a pinned build; run scripts/setup-ffmpeg.ps1 -Force")
    })
}

/// Copies every DLL of `$FFMPEG_DIR/bin` into the artifact directory, after a warning if
/// `$FFMPEG_DIR` is not a pinned build. Failures are reported as cargo warnings and never
/// fail the build.
fn copy_ffmpeg_dlls() {
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    let Some(ffmpeg_dir) = env::var_os("FFMPEG_DIR") else {
        println!("cargo:warning=FFMPEG_DIR not set; FFmpeg DLLs not copied");
        return;
    };
    let pin_file = Path::new(&ffmpeg_dir).join("PIN");
    println!("cargo:rerun-if-changed={}", pin_file.display());
    let pin = fs::read_to_string(&pin_file).ok();
    if let Some(problem) = pin_problem(pin.as_deref(), FFMPEG_PINS) {
        println!(
            "cargo:warning=FFmpeg in {}: {problem}",
            Path::new(&ffmpeg_dir).display()
        );
    }
    let dll_dir = Path::new(&ffmpeg_dir).join("bin");
    println!("cargo:rerun-if-changed={}", dll_dir.display());
    println!("cargo:rerun-if-env-changed=CARGO_BUILD_BUILD_DIR");
    if env::var_os("CARGO_BUILD_BUILD_DIR").is_some() {
        println!(
            "cargo:warning=CARGO_BUILD_BUILD_DIR is set; FFmpeg DLLs are copied under the build dir, not next to the executable"
        );
    }

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let Some(artifact_dir) = artifact_dir(&out_dir) else {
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
    // Several packages (clipper-cli, the app) copy into the same directory, possibly at
    // the same time: an up-to-date DLL is skipped, and a copy goes through a temporary
    // file renamed into place, so a concurrent copy of the same DLL is not an error.
    let tmp_suffix = env::var("CARGO_PKG_NAME").unwrap_or_default();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("dll"))
        {
            continue;
        }
        let dest = artifact_dir.join(entry.file_name());
        if is_same_dll(&path, &dest) {
            continue;
        }
        let mut tmp_name = entry.file_name();
        tmp_name.push(format!(".{tmp_suffix}.tmp"));
        let tmp = artifact_dir.join(tmp_name);
        let copied = fs::copy(&path, &tmp).and_then(|_| fs::rename(&tmp, &dest));
        if let Err(err) = copied {
            let _ = fs::remove_file(&tmp);
            if !is_same_dll(&path, &dest) {
                println!("cargo:warning=failed to copy {}: {err}", path.display());
            }
        }
    }
}

/// Same size and modification time (a copy keeps the source's modification time).
fn is_same_dll(src: &Path, dest: &Path) -> bool {
    match (fs::metadata(src), fs::metadata(dest)) {
        (Ok(s), Ok(d)) => {
            s.len() == d.len()
                && s.modified().ok().is_some()
                && s.modified().ok() == d.modified().ok()
        }
        _ => false,
    }
}
