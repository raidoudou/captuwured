//! The icon of the app's shortcuts, in the theme of the app.
//!
//! The icon inside the .exe is fixed at build time (the Rose poudre mark on
//! its tile). Windows shows it through shortcuts almost everywhere, though:
//! the Start menu, the desktop, the taskbar pin. A shortcut can take its
//! icon from any file: the app keeps the bare mark of each theme as
//! `%LOCALAPPDATA%\Captuwured\icons\<theme>.ico` ([`crate::icons::ICO`]) and
//! points the shortcuts to the one of its theme. Only the shortcuts of the
//! user (those of a `currentUser` install) that start this very executable
//! are changed. Explorer keeps icons in a cache: it is told of each change,
//! but may show the new icon only later.
//!
//! Left as they are: the .exe in its folder, the installer and the list of
//! installed apps, which read the icon of the .exe.

use std::path::{Path, PathBuf};

use clipper_core::config::Theme;
use windows::Win32::Foundation::MAX_PATH;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READWRITE,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHCNE_ASSOCCHANGED,
    SHCNE_UPDATEITEM, SHCNF_IDLIST, SHCNF_PATHW, SHChangeNotify, SHGetKnownFolderPath, ShellLink,
};
use windows::core::{GUID, HSTRING, Interface};

/// The folder of the icons, beside the editor's in `%LOCALAPPDATA%\Captuwured`.
pub const ICONS_DIR: &str = "icons";

/// How deep the Start menu is searched: its own folder and one below (the
/// installer may put the shortcut in a folder of the app).
const PROGRAMS_DEPTH: usize = 2;

/// Points the shortcuts of the app to the icon of `theme`, kept in `dir`.
/// On a thread of its own (COM, files): the caller does not wait. A failure
/// is logged and leaves the shortcuts as they were.
pub fn follow(theme: Theme, dir: PathBuf) {
    let spawned = std::thread::Builder::new()
        .name("shortcut-icons".into())
        .spawn(move || {
            if let Err(e) = follow_now(theme, &dir) {
                tracing::warn!("shortcut icons not changed: {e}");
            }
        });
    if let Err(e) = spawned {
        tracing::warn!("shortcut icons not changed: {e}");
    }
}

fn follow_now(theme: Theme, dir: &Path) -> Result<(), String> {
    let (name, bytes) = crate::icons::ICO[crate::icons::slot(&theme)];
    let icon = write_icon(dir, name, bytes)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let shortcuts = find_shortcuts();
    // SAFETY: COM is started on this thread and stopped at its end; nothing
    // of it outlives the call.
    let initialised = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if initialised.is_err() {
        return Err(format!("COM: {initialised:?}"));
    }
    let mut changed = 0;
    for shortcut in &shortcuts {
        match point(shortcut, &exe, &icon) {
            Ok(true) => changed += 1,
            Ok(false) => {}
            Err(e) => tracing::warn!("shortcut {} not changed: {e}", shortcut.display()),
        }
    }
    if changed > 0 {
        // SAFETY: no item: Explorer drops its cached icons and reads them again.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
        tracing::info!("{changed} shortcut(s) in the icon {name}");
    }
    // SAFETY: matches the successful CoInitializeEx above.
    unsafe { CoUninitialize() };
    Ok(())
}

/// Writes the icon to `dir` unless it is already there as it is, and
/// returns its path.
fn write_icon(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let file = dir.join(name);
    if std::fs::read(&file).is_ok_and(|kept| kept == bytes) {
        return Ok(file);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = dir.join(format!("{name}.part"));
    std::fs::write(&part, bytes).map_err(|e| format!("{}: {e}", part.display()))?;
    std::fs::rename(&part, &file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

/// The shortcuts that may start the app: the user's Start menu, desktop and
/// taskbar pins.
fn find_shortcuts() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(programs) = known_folder(&FOLDERID_Programs) {
        collect(&programs, PROGRAMS_DEPTH, &mut found);
    }
    if let Some(desktop) = known_folder(&FOLDERID_Desktop) {
        collect(&desktop, 1, &mut found);
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let pins = Path::new(&appdata)
            .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
        collect(&pins, 1, &mut found);
    }
    found
}

/// The `.lnk` files of `dir`, and of its folders down to `depth` levels in
/// all. Links to folders (junctions) are not entered.
fn collect(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            if depth > 1 {
                collect(&path, depth - 1, found);
            }
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            found.push(path);
        }
    }
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: the returned string is read once, then freed with CoTaskMemFree.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast_const().cast()));
        text.map(PathBuf::from)
    }
}

/// Points `shortcut` to `icon` when it starts `exe` and does not already.
/// Returns whether it was changed.
fn point(shortcut: &Path, exe: &Path, icon: &Path) -> windows::core::Result<bool> {
    let name = HSTRING::from(shortcut.as_os_str());
    // SAFETY: COM is started on this thread (follow_now); the buffers are
    // sized and the strings outlive the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(&name, STGM_READWRITE)?;
        let mut target = [0u16; MAX_PATH as usize];
        link.GetPath(&mut target, std::ptr::null_mut(), 0)?;
        if !same_file(&from_wide(&target), exe) {
            return Ok(false);
        }
        let mut current = [0u16; MAX_PATH as usize];
        let mut index = 0;
        link.GetIconLocation(&mut current, &mut index)?;
        if same_file(&from_wide(&current), icon) && index == 0 {
            return Ok(false);
        }
        link.SetIconLocation(&HSTRING::from(icon.as_os_str()), 0)?;
        file.Save(&name, true)?;
        SHChangeNotify(
            SHCNE_UPDATEITEM,
            SHCNF_PATHW,
            Some(name.as_ptr().cast()),
            None,
        );
    }
    Ok(true)
}

fn from_wide(buffer: &[u16]) -> PathBuf {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    PathBuf::from(String::from_utf16_lossy(&buffer[..end]))
}

/// Whether two paths name the same file: compared as Windows does, case
/// ignored, after resolving what can be resolved (`..`, short names).
fn same_file(a: &Path, b: &Path) -> bool {
    let full = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (a, b) = (full(a), full(b));
    a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_written_once_and_kept() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("icons");
        let file = write_icon(&dir, "a.ico", b"one").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"one");
        let before = std::fs::metadata(&file).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        write_icon(&dir, "a.ico", b"one").unwrap();
        assert_eq!(
            std::fs::metadata(&file).unwrap().modified().unwrap(),
            before,
            "same bytes: not written again"
        );
        write_icon(&dir, "a.ico", b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert!(!dir.join("a.ico.part").exists());
    }

    #[test]
    fn only_shortcuts_are_collected_down_to_the_depth() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(root.join("Captuwured.lnk"), b"").unwrap();
        std::fs::write(root.join("notes.txt"), b"").unwrap();
        std::fs::create_dir_all(root.join("Folder").join("Deeper")).unwrap();
        std::fs::write(root.join("Folder").join("Other.LNK"), b"").unwrap();
        std::fs::write(root.join("Folder").join("Deeper").join("Far.lnk"), b"").unwrap();
        let mut found = Vec::new();
        collect(root, 2, &mut found);
        found.sort();
        assert_eq!(
            found,
            vec![
                root.join("Captuwured.lnk"),
                root.join("Folder").join("Other.LNK")
            ]
        );
    }

    #[test]
    fn paths_compare_as_windows_does() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("App.exe");
        std::fs::write(&file, b"").unwrap();
        let upper = PathBuf::from(file.to_string_lossy().to_uppercase());
        assert!(same_file(&file, &upper));
        assert!(same_file(
            &file,
            &temp.path().join("x").join("..").join("app.exe")
        ));
        assert!(!same_file(&file, &temp.path().join("other.exe")));
    }

    #[test]
    fn a_shortcut_to_the_app_takes_the_icon_and_others_do_not() {
        let temp = tempfile::tempdir().unwrap();
        let exe = temp.path().join("Captuwured.exe");
        let other = temp.path().join("Other.exe");
        let icon = temp.path().join("captuwured-dark.ico");
        for file in [&exe, &other, &icon] {
            std::fs::write(file, b"").unwrap();
        }
        // SAFETY: COM started for this test thread, stopped at its end.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
        let make = |name: &str, target: &Path| {
            let path = temp.path().join(name);
            // SAFETY: COM is started on this thread.
            unsafe {
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.SetPath(&HSTRING::from(target.as_os_str())).unwrap();
                link.cast::<IPersistFile>()
                    .unwrap()
                    .Save(&HSTRING::from(path.as_os_str()), true)
                    .unwrap();
            }
            path
        };
        let mine = make("Captuwured.lnk", &exe);
        let theirs = make("Other.lnk", &other);
        assert!(point(&mine, &exe, &icon).unwrap(), "changed");
        assert!(
            !point(&mine, &exe, &icon).unwrap(),
            "already pointed: left as it is"
        );
        assert!(
            !point(&theirs, &exe, &icon).unwrap(),
            "another program's shortcut"
        );
        // Read back: the icon is the theme's.
        // SAFETY: COM is started on this thread.
        let location = unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.cast::<IPersistFile>()
                .unwrap()
                .Load(&HSTRING::from(mine.as_os_str()), STGM_READWRITE)
                .unwrap();
            let mut buffer = [0u16; MAX_PATH as usize];
            let mut index = -1;
            link.GetIconLocation(&mut buffer, &mut index).unwrap();
            (from_wide(&buffer), index)
        };
        assert!(
            same_file(&location.0, &icon) && location.1 == 0,
            "{location:?}"
        );
        // SAFETY: matches the CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
}
