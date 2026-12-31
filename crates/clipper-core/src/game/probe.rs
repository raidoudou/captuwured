//! What Windows says of the foreground window and of GPU activity. Detection
//! never opens a handle on another process: window facts come from USER and
//! DWM, executable names from the process snapshot, GPU activity from the
//! system's "GPU Engine" performance counters. Only [`process_path`] opens
//! one, with the least right there is: for an icon, a name, and to know the
//! store of a program in front that no list names.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE,
    PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery,
    PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClientRect, GetForegroundWindow, GetWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextW, IsIconic, IsWindow, IsWindowVisible,
    WINDOW_EX_STYLE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};
use windows::core::{BOOL, PCWSTR, PWSTR, w};

use super::classify::{WindowFacts, covers};
use crate::CoreError;
use crate::audio::process::{ProcessEntry, snapshot, window_process_id};

fn handle(hwnd: isize) -> HWND {
    HWND(hwnd as *mut c_void)
}

/// The facts of the foreground window. `None` when there is none (locked
/// session, focus changing) or its process cannot be named.
pub fn foreground_facts() -> Option<WindowFacts> {
    foreground_facts_in(&snapshot())
}

/// [`foreground_facts`] with the process snapshot the caller already has.
pub(crate) fn foreground_facts_in(processes: &[ProcessEntry]) -> Option<WindowFacts> {
    // SAFETY: no precondition.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return None;
    }
    window_facts_in(hwnd.0 as isize, processes)
}

/// The facts of the window `hwnd`, in the foreground or not. `None` if it
/// is not a window or its process cannot be named.
pub fn window_facts(hwnd: isize) -> Option<WindowFacts> {
    window_facts_in(hwnd, &snapshot())
}

fn window_facts_in(hwnd: isize, processes: &[ProcessEntry]) -> Option<WindowFacts> {
    let pid = window_process_id(hwnd)?;
    let exe = processes.iter().find(|p| p.pid == pid)?.exe.clone();
    let covers_monitor = match (client_rect_on_screen(hwnd), monitor_rect_of_window(hwnd)) {
        (Some(client), Some(monitor)) => covers(client, monitor),
        _ => false,
    };
    Some(WindowFacts {
        hwnd,
        pid,
        exe,
        covers_monitor,
        cloaked: is_cloaked(hwnd),
        // SAFETY: accepts any window handle.
        minimized: unsafe { IsIconic(handle(hwnd)) }.as_bool(),
        own_process: pid == std::process::id(),
        overlay: is_overlay(hwnd),
    })
}

/// Whether `hwnd` shows itself as an overlay ([`WindowFacts::overlay`]).
fn is_overlay(hwnd: isize) -> bool {
    // SAFETY: accepts any window handle.
    let style = WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(handle(hwnd), GWL_EXSTYLE) } as u32);
    // SAFETY: both accept any window handle; without an owner, an error.
    let hidden_owner = unsafe { GetWindow(handle(hwnd), GW_OWNER) }
        .is_ok_and(|owner| !owner.0.is_null() && !unsafe { IsWindowVisible(owner) }.as_bool());
    overlay_style(style, hidden_owner)
}

/// Lets the clicks through, or see-through and over everything, or not in
/// the taskbar (`hidden_owner`: how a program leaves a window out of it).
fn overlay_style(style: WINDOW_EX_STYLE, hidden_owner: bool) -> bool {
    style.contains(WS_EX_TRANSPARENT)
        || style.contains(WS_EX_TOPMOST | WS_EX_LAYERED)
        || (!style.contains(WS_EX_APPWINDOW)
            && (hidden_owner
                || style.contains(WS_EX_TOOLWINDOW)
                || style.contains(WS_EX_NOACTIVATE)))
}

/// The client area of `hwnd` in screen coordinates (physical pixels in a
/// per-monitor DPI aware process). `None` if `hwnd` is not a window.
pub fn client_rect_on_screen(hwnd: isize) -> Option<RECT> {
    let hwnd = handle(hwnd);
    let mut client = RECT::default();
    // SAFETY: `client` is a valid out pointer; an invalid handle is an error.
    unsafe { GetClientRect(hwnd, &mut client) }.ok()?;
    let mut origin = POINT::default();
    // SAFETY: `origin` is a valid in/out pointer.
    if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
        return None;
    }
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + (client.right - client.left),
        bottom: origin.y + (client.bottom - client.top),
    })
}

/// The whole rectangle (taskbar included) of the monitor most of `hwnd` is
/// on, in screen coordinates. `None` if `hwnd` is not a window.
pub fn monitor_rect_of_window(hwnd: isize) -> Option<RECT> {
    let hwnd = handle(hwnd);
    // SAFETY: IsWindow accepts any value.
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return None;
    }
    // SAFETY: no precondition; a window destroyed meanwhile gives a null
    // handle, which GetMonitorInfoW refuses.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` is a valid MONITORINFO with its size set.
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info.rcMonitor)
}

/// Whether the system hides the window (`DWMWA_CLOAKED`).
fn is_cloaked(hwnd: isize) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: the out pointer is a valid u32 and the size given is its size.
    let read = unsafe {
        DwmGetWindowAttribute(
            handle(hwnd),
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    read.is_ok() && cloaked != 0
}

/// The main window of process `pid`: its largest visible top-level window
/// that the system does not hide. `None` if it has none.
pub fn main_window_of(pid: u32) -> Option<isize> {
    struct Search {
        pid: u32,
        /// Window and area.
        best: Option<(isize, i64)>,
    }

    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the `Search` that `main_window_of` lends for
        // the duration of EnumWindows, which calls us on its thread.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        let window = hwnd.0 as isize;
        if window_process_id(window) != Some(search.pid)
            // SAFETY: accepts any window handle.
            || !unsafe { IsWindowVisible(hwnd) }.as_bool()
            || is_cloaked(window)
        {
            return true.into();
        }
        let mut rect = RECT::default();
        // SAFETY: `rect` is a valid out pointer.
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
            let area = i64::from(rect.right - rect.left) * i64::from(rect.bottom - rect.top);
            if search.best.is_none_or(|(_, best)| area > best) {
                search.best = Some((window, area));
            }
        }
        true.into()
    }

    let mut search = Search { pid, best: None };
    // SAFETY: `visit` only uses `search` during the call, on this thread.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
    search.best.map(|(window, _)| window)
}

/// The window to follow for the game `pid`, whose window was `known`: the
/// same one while it exists, still belongs to the process and is not
/// hidden by the game; else the process's main window, if it has one.
pub(crate) fn window_to_follow(pid: u32, known: isize) -> Option<isize> {
    // SAFETY: both calls accept any value.
    let usable = unsafe { IsWindow(Some(handle(known))) }.as_bool()
        && window_process_id(known) == Some(pid)
        && unsafe { IsWindowVisible(handle(known)) }.as_bool();
    if usable {
        Some(known)
    } else {
        main_window_of(pid)
    }
}

/// Full path of the executable of process `pid`. `None` when the process
/// cannot be opened (ended, protected, run as administrator by an
/// anti-cheat) or does not say.
pub fn process_path(pid: u32) -> Option<PathBuf> {
    if pid == 0 {
        return None;
    }
    // SAFETY: no precondition; a refusal is an error.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = vec![0u16; 32 * 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: the handle is open; `buffer` holds `len` u16.
    let read = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    };
    // SAFETY: the handle is open and not used afterwards.
    let _ = unsafe { CloseHandle(process) };
    read.ok()?;
    let path = String::from_utf16_lossy(&buffer[..len as usize]);
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Title of window `hwnd`, trimmed; empty when it has none or is gone.
/// Never waits on the window's thread (a hung game does not block it).
pub fn window_title(hwnd: isize) -> String {
    let mut title = [0u16; 512];
    // SAFETY: any handle is accepted; `title` is a valid buffer of its length.
    let len = unsafe { GetWindowTextW(HWND(hwnd as *mut c_void), &mut title) };
    let len = usize::try_from(len).unwrap_or(0).min(title.len());
    String::from_utf16_lossy(&title[..len]).trim().to_string()
}

/// The product name written in the version resource of the executable at
/// `path` (« STAR WARS™ Battlefront™ »), else its file description; `None`
/// when it has no version resource or neither. Reads the file only.
pub fn product_name(path: &Path) -> Option<String> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let file = PCWSTR(wide.as_ptr());
    // SAFETY: `file` is a null-terminated path.
    let size = unsafe { GetFileVersionInfoSizeW(file, None) };
    if size == 0 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    // SAFETY: `data` holds `size` bytes.
    unsafe { GetFileVersionInfoW(file, None, size, data.as_mut_ptr().cast()) }.ok()?;
    let query = |sub: &str| -> Option<(*const c_void, u32)> {
        let sub: Vec<u16> = sub.encode_utf16().chain([0]).collect();
        let mut value: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        // SAFETY: `data` is the block read above, alive for the call; the
        // pointer given back points into it.
        let found = unsafe {
            VerQueryValueW(
                data.as_ptr().cast(),
                PCWSTR(sub.as_ptr()),
                &mut value,
                &mut len,
            )
        };
        (found.as_bool() && !value.is_null() && len > 0).then_some((value.cast_const(), len))
    };
    // The languages of the strings: pairs (language, code page).
    let mut tables = Vec::new();
    if let Some((value, len)) = query("\\VarFileInfo\\Translation") {
        // SAFETY: `len` bytes of u16 pairs, inside `data`.
        let pairs = unsafe { std::slice::from_raw_parts(value.cast::<u16>(), len as usize / 2) };
        tables.extend(
            pairs
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[language, code_page]| format!("{language:04x}{code_page:04x}")),
        );
    }
    // English (US), Unicode and the old code page: when no table is listed.
    tables.extend(["040904b0".to_string(), "040904e4".to_string()]);
    ["ProductName", "FileDescription"].iter().find_map(|key| {
        tables.iter().find_map(|table| {
            let (value, len) = query(&format!("\\StringFileInfo\\{table}\\{key}"))?;
            // Some executables count this length in bytes, not in u16: twice
            // too long, it must not go past the end of `data`.
            let rest = (data.as_ptr() as usize + data.len()).saturating_sub(value as usize);
            let len = (len as usize).min(rest / size_of::<u16>());
            // SAFETY: `value` points into `data`, which holds `len` u16 from
            // there.
            version_text(unsafe { std::slice::from_raw_parts(value.cast::<u16>(), len) })
        })
    })
}

/// The string at the start of `units`, a value of a version resource: up to
/// its first NUL, trimmed; `None` when that is empty. What follows the NUL
/// belongs to the next entries of the resource (Space Marine 2 announces its
/// product name twice too long).
fn version_text(units: &[u16]) -> Option<String> {
    let text = units.split(|&unit| unit == 0).next()?;
    let text = String::from_utf16_lossy(text);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// A program with a window on the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramWindow {
    pub pid: u32,
    /// Executable file name, without its path.
    pub exe: String,
    /// Full path of the executable; `None` if the process cannot be opened.
    pub path: Option<PathBuf>,
    /// Title of its window.
    pub title: String,
}

/// The programs that have a window the user sees: visible, not hidden by
/// the system, not a tool window, with a title. One per executable (its
/// first window in Z order), this process left out, sorted by executable
/// name without case.
pub fn visible_programs() -> Vec<ProgramWindow> {
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the Vec lent by `visible_programs` for the
        // duration of EnumWindows, which calls us on its thread.
        let windows = unsafe { &mut *(lparam.0 as *mut Vec<(isize, String)>) };
        let window = hwnd.0 as isize;
        // SAFETY: both accept any window handle.
        let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
        let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        if !visible || is_cloaked(window) || ex_style & WS_EX_TOOLWINDOW.0 != 0 {
            return true.into();
        }
        let title = window_title(window);
        if !title.is_empty() {
            windows.push((window, title));
        }
        true.into()
    }

    let mut windows: Vec<(isize, String)> = Vec::new();
    // SAFETY: `visit` only uses `windows` during the call, on this thread.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut windows as isize)) };
    let processes = snapshot();
    let own = std::process::id();
    let mut seen = HashSet::new();
    let mut programs: Vec<ProgramWindow> = windows
        .into_iter()
        .filter_map(|(window, title)| {
            let pid = window_process_id(window)?;
            if pid == own {
                return None;
            }
            let exe = processes.iter().find(|p| p.pid == pid)?.exe.clone();
            if !seen.insert(exe.to_lowercase()) {
                return None;
            }
            Some(ProgramWindow {
                pid,
                exe,
                path: process_path(pid),
                title,
            })
        })
        .collect();
    programs.sort_by_key(|p| p.exe.to_lowercase());
    programs
}

/// The counter read by [`GpuUsage`]: one instance per process and 3D
/// engine. Added by its English name, which works on any Windows language.
const GPU_3D_COUNTER: PCWSTR = w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage");

/// Use of the GPUs' 3D engines by each process, from the performance
/// counters Windows keeps itself (those of the Task Manager): no handle on
/// the processes measured.
pub struct GpuUsage {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

// SAFETY: a PDH query is not tied to the thread that opened it, and
// `GpuUsage` is only used through `&mut self`.
unsafe impl Send for GpuUsage {}

impl GpuUsage {
    pub fn new() -> Result<Self, CoreError> {
        let error = |what: &str, status: u32| {
            CoreError::Detection(format!("{what}: PDH error {status:#010X}"))
        };
        let mut query = PDH_HQUERY::default();
        // SAFETY: the out pointer is valid; a null data source is the live
        // system.
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        if status != ERROR_SUCCESS.0 {
            return Err(error("PdhOpenQueryW", status));
        }
        // From here the query is closed on drop.
        let mut usage = GpuUsage {
            query,
            counter: PDH_HCOUNTER::default(),
        };
        // SAFETY: the query is open, the path is a static string and the out
        // pointer is valid.
        let status =
            unsafe { PdhAddEnglishCounterW(usage.query, GPU_3D_COUNTER, 0, &mut usage.counter) };
        if status != ERROR_SUCCESS.0 {
            return Err(error("PdhAddEnglishCounterW(GPU Engine)", status));
        }
        Ok(usage)
    }

    /// Percentage of 3D engine time used by each process since the previous
    /// call, summed over its engines (a process missing from the map used
    /// none). Call it about once per second. The first call only sets the
    /// starting point and can return an empty map; likewise a process that
    /// was not on the GPU at the previous call is only measured from the
    /// next one.
    pub fn sample(&mut self) -> HashMap<u32, f64> {
        let mut usage = HashMap::new();
        // SAFETY: the query is open.
        let status = unsafe { PdhCollectQueryData(self.query) };
        if status != ERROR_SUCCESS.0 {
            // PDH_NO_DATA: no process uses a 3D engine yet.
            return usage;
        }
        // The size of the array (items, then their names) changes with the
        // processes running: ask, allocate, read.
        let mut buffer: Vec<u64> = Vec::new();
        let count = loop {
            let mut size = (buffer.len() * size_of::<u64>()) as u32;
            let mut count = 0u32;
            let items = (!buffer.is_empty())
                .then(|| buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>());
            // SAFETY: the counter belongs to the open query; `items` is
            // either absent with a size of 0, or `size` writable bytes
            // aligned for the items (u64 storage).
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    items,
                )
            };
            if status == ERROR_SUCCESS.0 {
                break count as usize;
            }
            if status != PDH_MORE_DATA {
                // No value yet: a rate needs two collections.
                return usage;
            }
            buffer = vec![0; (size as usize).div_ceil(size_of::<u64>())];
        };
        let items = buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        for i in 0..count {
            // SAFETY: PDH wrote `count` items at the start of the buffer;
            // each name points to a NUL-terminated string inside it.
            let item = unsafe { &*items.add(i) };
            let status = item.FmtValue.CStatus;
            if status != PDH_CSTATUS_VALID_DATA && status != PDH_CSTATUS_NEW_DATA {
                continue;
            }
            // SAFETY: as above for the name; the value was asked as a double.
            let (name, value) = unsafe {
                (
                    String::from_utf16_lossy(item.szName.as_wide()),
                    item.FmtValue.Anonymous.doubleValue,
                )
            };
            if let Some(pid) = pid_of_instance(&name) {
                *usage.entry(pid).or_insert(0.0) += value;
            }
        }
        usage
    }
}

impl Drop for GpuUsage {
    fn drop(&mut self) {
        // SAFETY: the query is open and not used afterwards; closing it
        // also removes its counter.
        let _ = unsafe { PdhCloseQuery(self.query) };
    }
}

/// The process of a "GPU Engine" counter instance, named
/// `pid_<pid>_luid_<adapter>_phys_<n>_eng_<n>_engtype_<type>`.
pub fn pid_of_instance(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("pid_")?;
    rest.split('_').next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pid_is_read_from_the_instance_name() {
        assert_eq!(
            pid_of_instance("pid_1234_luid_0x00000000_0x0000D1E2_phys_0_eng_0_engtype_3D"),
            Some(1234)
        );
        assert_eq!(
            pid_of_instance("pid_0_luid_0x0_0x1_phys_0_eng_0_engtype_3D"),
            Some(0)
        );
        assert_eq!(pid_of_instance("luid_0x00000000_0x0000D1E2_phys_0"), None);
        assert_eq!(pid_of_instance("pid_abc_luid_0x0"), None);
        assert_eq!(pid_of_instance("pid_"), None);
        assert_eq!(pid_of_instance(""), None);
    }

    #[test]
    fn something_that_is_not_a_window_has_no_facts() {
        assert_eq!(window_facts(0), None);
        assert_eq!(client_rect_on_screen(0), None);
        assert_eq!(monitor_rect_of_window(0), None);
        // No process has this id (ids are multiples of 4).
        assert_eq!(main_window_of(u32::MAX), None);
    }

    #[test]
    fn the_path_of_this_process() {
        let path = process_path(std::process::id()).unwrap();
        assert_eq!(path, std::env::current_exe().unwrap());
        assert_eq!(process_path(0), None);
        assert_eq!(process_path(u32::MAX), None);
    }

    #[test]
    fn an_overlay_is_told_by_its_style() {
        let none = WINDOW_EX_STYLE(0);
        // A borderless game, kept over the taskbar or not.
        assert!(!overlay_style(none, false));
        assert!(!overlay_style(WS_EX_TOPMOST, false));
        assert!(!overlay_style(WS_EX_APPWINDOW, true));
        assert!(!overlay_style(WS_EX_LAYERED, false));
        assert!(overlay_style(WS_EX_TOPMOST | WS_EX_LAYERED, false));
        assert!(overlay_style(WS_EX_TRANSPARENT, false));
        assert!(overlay_style(WS_EX_TOOLWINDOW, false));
        assert!(overlay_style(none, true));
    }

    #[test]
    fn the_product_name_of_an_executable() {
        let windir = std::env::var_os("WINDIR").unwrap();
        let notepad = Path::new(&windir).join("System32").join("notepad.exe");
        let name = product_name(&notepad).unwrap();
        assert!(name.contains("Windows"), "{name}");
        assert_eq!(product_name(Path::new("C:\\nope\\missing.exe")), None);
        // The test binary has no version resource.
        assert_eq!(product_name(&std::env::current_exe().unwrap()), None);
        assert_eq!(window_title(0), "");
    }

    #[test]
    fn a_version_text_stops_at_its_first_nul() {
        let text = |raw: &str| version_text(&raw.encode_utf16().collect::<Vec<_>>());
        // As read from Space Marine 2 (2026-12-23), its length in bytes.
        assert_eq!(
            text(
                "Warhammer 40,000: Space Marine 2\0\0(\u{2}\u{1}ProductVersion\0\0\0D\0\0VarFileIn"
            )
            .as_deref(),
            Some("Warhammer 40,000: Space Marine 2")
        );
        assert_eq!(text("  Elden Ring \0").as_deref(), Some("Elden Ring"));
        assert_eq!(text("No terminator").as_deref(), Some("No terminator"));
        for empty in ["", "\0", "  \0", "\0ProductVersion\0"] {
            assert_eq!(text(empty), None, "{empty:?}");
        }
    }

    #[test]
    #[ignore = "needs a desktop with windows"]
    fn lists_this_desktop() {
        let programs = visible_programs();
        assert!(!programs.is_empty());
        // Sorted: a duplicate would be next to its twin.
        let mut exes: Vec<String> = programs.iter().map(|p| p.exe.to_lowercase()).collect();
        exes.dedup();
        assert_eq!(exes.len(), programs.len(), "{programs:#?}");
        assert!(programs.iter().all(|p| p.pid != std::process::id()));
        println!("{programs:#?}");
    }
}
