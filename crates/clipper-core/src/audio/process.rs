//! Process lookups for the audio sources: which process tree a loopback
//! capture should follow.

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

/// First Windows build with per-process loopback capture (Windows 10 2004).
const PROCESS_LOOPBACK_MIN_BUILD: u32 = 19041;

/// One running process, as the system snapshot lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProcessEntry {
    pub(crate) pid: u32,
    pub(crate) parent_pid: u32,
    /// Executable file name, without its path (`Discord.exe`).
    pub(crate) exe: String,
}

/// The root process of an application made of several processes with the
/// same executable (Discord, browsers…): the first process named like one of
/// `exe_names` (case-insensitive) whose parent does not have the same
/// executable name. `None` when no such process is running.
pub fn find_root_process(exe_names: &[&str]) -> Option<u32> {
    root_process(&snapshot(), exe_names)
}

/// The process that owns the window `hwnd`.
pub fn window_process_id(hwnd: isize) -> Option<u32> {
    let mut pid = 0;
    // SAFETY: the out pointer is valid for the call; an invalid window
    // handle makes the call return 0 and leaves `pid` untouched.
    let thread = unsafe { GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid)) };
    (thread != 0 && pid != 0).then_some(pid)
}

/// The first running process whose executable is `name` (case-insensitive,
/// file name only: `game.exe`).
pub fn process_id_by_exe(name: &str) -> Option<u32> {
    snapshot()
        .iter()
        .find(|p| p.exe.eq_ignore_ascii_case(name))
        .map(|p| p.pid)
}

/// Whether this Windows can capture the audio of a process tree
/// (build 19041 and later).
pub fn process_loopback_supported() -> bool {
    windows::core::link!("ntdll.dll" "system" fn RtlGetVersion(info: *mut OSVERSIONINFOW) -> i32);
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid OSVERSIONINFOW with its size set.
    // RtlGetVersion reports the real version, whatever the manifest of the
    // executable (GetVersionEx does not).
    let status = unsafe { RtlGetVersion(&mut info) };
    status >= 0 && info.dwBuildNumber >= PROCESS_LOOPBACK_MIN_BUILD
}

fn root_process(processes: &[ProcessEntry], exe_names: &[&str]) -> Option<u32> {
    let wanted = |exe: &str| exe_names.iter().any(|n| n.eq_ignore_ascii_case(exe));
    processes
        .iter()
        .filter(|p| wanted(&p.exe))
        .find(|p| {
            let parent = processes
                .iter()
                .find(|q| q.pid == p.parent_pid && q.pid != p.pid);
            !parent.is_some_and(|q| q.exe.eq_ignore_ascii_case(&p.exe))
        })
        .map(|p| p.pid)
}

/// Every running process. Empty if the snapshot cannot be taken.
pub(crate) fn snapshot() -> Vec<ProcessEntry> {
    let mut processes = Vec::new();
    // SAFETY: plain call; the handle is closed below.
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return processes;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `snapshot` is a valid snapshot handle and `entry` a valid
    // PROCESSENTRY32W with its size set, for both calls.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        processes.push(ProcessEntry {
            pid: entry.th32ProcessID,
            parent_pid: entry.th32ParentProcessID,
            exe: String::from_utf16_lossy(&entry.szExeFile[..len]),
        });
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    // SAFETY: the handle is valid and not used afterwards.
    let _ = unsafe { CloseHandle(snapshot) };
    processes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent_pid: u32, exe: &str) -> ProcessEntry {
        ProcessEntry {
            pid,
            parent_pid,
            exe: exe.to_string(),
        }
    }

    const DISCORD: &[&str] = &["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"];

    #[test]
    fn the_root_is_the_process_whose_parent_has_another_name() {
        let tree = [
            p(4, 0, "System"),
            p(900, 4, "explorer.exe"),
            // Children listed before their root: the order must not matter.
            p(1210, 1200, "Discord.exe"),
            p(1220, 1210, "Discord.exe"),
            p(1200, 900, "Discord.exe"),
            p(1300, 900, "game.exe"),
        ];
        assert_eq!(root_process(&tree, DISCORD), Some(1200));
    }

    #[test]
    fn names_are_compared_without_case() {
        let tree = [
            p(900, 4, "explorer.exe"),
            p(1200, 900, "DISCORD.EXE"),
            p(1210, 1200, "discord.exe"),
        ];
        assert_eq!(root_process(&tree, DISCORD), Some(1200));
    }

    #[test]
    fn a_root_whose_parent_has_exited_is_still_the_root() {
        let tree = [p(1210, 1200, "Discord.exe"), p(1200, 777, "Discord.exe")];
        assert_eq!(root_process(&tree, DISCORD), Some(1200));
    }

    #[test]
    fn any_of_the_names_matches() {
        let tree = [
            p(900, 4, "explorer.exe"),
            p(1500, 900, "DiscordCanary.exe"),
            p(1510, 1500, "DiscordCanary.exe"),
        ];
        assert_eq!(root_process(&tree, DISCORD), Some(1500));
    }

    #[test]
    fn the_first_of_several_roots_is_chosen() {
        // An updater named differently sits between two matching processes:
        // both are roots.
        let tree = [
            p(1200, 900, "Discord.exe"),
            p(1250, 1200, "Update.exe"),
            p(1260, 1250, "Discord.exe"),
        ];
        assert_eq!(root_process(&tree, DISCORD), Some(1200));
    }

    #[test]
    fn no_matching_process_gives_none() {
        let tree = [p(900, 4, "explorer.exe"), p(1300, 900, "game.exe")];
        assert_eq!(root_process(&tree, DISCORD), None);
        assert_eq!(root_process(&[], DISCORD), None);
    }

    #[test]
    fn a_process_listed_as_its_own_parent_is_a_root() {
        let tree = [p(0, 0, "Discord.exe")];
        assert_eq!(root_process(&tree, DISCORD), Some(0));
    }

    #[test]
    fn the_running_system_is_visible() {
        let me = std::process::id();
        let processes = snapshot();
        let mine = processes.iter().find(|p| p.pid == me).expect("own process");
        assert!(process_id_by_exe(&mine.exe.to_uppercase()).is_some());
        assert_eq!(process_id_by_exe("no-such-process-raidtech.exe"), None);
        assert_eq!(window_process_id(0), None);
        // The project requires Windows 10 2004 or later to build and run.
        assert!(process_loopback_supported());
    }
}
