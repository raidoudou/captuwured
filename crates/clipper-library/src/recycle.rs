//! Sends files to the Windows recycle bin, and never deletes one for good.
//!
//! The shell's `IFileOperation` does the work, on a thread of its own: it needs
//! a single-threaded apartment, which must not leak onto the caller's thread
//! (the engine's audio capture refuses such threads). Without any UI
//! (`FOF_NO_UI`), the shell answers its own questions: a file that does not fit
//! in the recycle bin, or that lives on a volume without one, would be deleted
//! for good. Each delete is therefore vetoed in `PreDeleteItem` unless the
//! shell announces a recycling (`TSF_DELETE_RECYCLE_IF_POSSIBLE`), and a file
//! is only reported as recycled once it has left its folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{E_ABORT, S_OK};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    COPYENGINE_E_ACCESS_DENIED_SRC, COPYENGINE_E_PATH_NOT_FOUND_SRC,
    COPYENGINE_E_RECYCLE_BIN_NOT_FOUND, COPYENGINE_E_RECYCLE_FORCE_NUKE,
    COPYENGINE_E_RECYCLE_PATH_TOO_LONG, COPYENGINE_E_RECYCLE_SIZE_TOO_BIG,
    COPYENGINE_E_RECYCLE_UNKNOWN_ERROR, COPYENGINE_E_REQUIRES_ELEVATION,
    COPYENGINE_E_SHARING_VIOLATION_SRC, COPYENGINE_E_USER_CANCELLED, FOF_ALLOWUNDO, FOF_NO_UI,
    FOFX_RECYCLEONDELETE, FileOperation, IFileOperation, IFileOperationProgressSink,
    IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
    TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{HRESULT, HSTRING, PCWSTR, Ref, implement};

use crate::LibraryError;
use crate::relocate::rename_no_replace;

/// Reason given for a file that left its folder without reaching the recycle bin.
const NOT_IN_BIN: &str = "deleted without going to the recycle bin";

/// Reason given for a file the shell would have deleted for good.
const NO_RECYCLE_BIN: &str = "the recycle bin cannot take this file; it was not deleted";

/// What [`move_to_recycle_bin`] did, path by path.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RecycleReport {
    /// Files now in the recycle bin, in the order they were given.
    pub recycled: Vec<PathBuf>,
    /// Where the recycle bin keeps them: `(path it had, path in the bin)`,
    /// for [`bring_back`]. One the shell does not tell is left out.
    pub places: Vec<(PathBuf, PathBuf)>,
    /// Files still in place, each with the reason, in the order they were given.
    pub kept: Vec<(PathBuf, String)>,
}

/// Sends `paths` (absolute paths of files) to the recycle bin; nothing is ever
/// deleted for good, and no window is shown.
///
/// A path that cannot go (missing, open in another program, on a volume
/// without recycle bin, too large for it, a folder…) stays where it is and
/// comes back in `kept` with the reason; the others still go. A path given
/// twice (whatever the case of its letters) is handled once. `Err` only when
/// COM or the shell operation itself cannot be set up, and no file was touched
/// then; or when the thread of the operation panicked, and files may already
/// be in the recycle bin then.
///
/// Blocks until the shell is done; callable from any thread, whose COM state
/// is left alone.
pub fn move_to_recycle_bin(paths: &[PathBuf]) -> Result<RecycleReport, LibraryError> {
    let mut seen = HashSet::new();
    let mut fates: Vec<(PathBuf, Fate)> = Vec::with_capacity(paths.len());
    for path in paths {
        // Windows paths: the same file whatever the case.
        if seen.insert(path.to_string_lossy().to_lowercase()) {
            let fate = match refusal(path) {
                Some(why) => Fate::Kept(why.into()),
                None => Fate::Undecided,
            };
            fates.push((path.clone(), fate));
        }
    }

    if fates
        .iter()
        .any(|(_, fate)| matches!(fate, Fate::Undecided))
    {
        let worker = std::thread::Builder::new()
            .name("clipper-recycle".into())
            .spawn(move || recycle_on_this_thread(&mut fates).map(|()| fates))?;
        fates = worker
            .join()
            .map_err(|_| LibraryError::Recycle("the recycle bin thread panicked".into()))??;
    }

    let mut report = RecycleReport::default();
    for (path, fate) in fates {
        match fate {
            Fate::Recycled(place) => {
                if let Some(place) = place {
                    report.places.push((path.clone(), place));
                }
                report.recycled.push(path);
            }
            Fate::Kept(why) => report.kept.push((path, why)),
            Fate::Undecided => report.kept.push((path, "not handled by the shell".into())),
        }
    }
    Ok(report)
}

/// What became of one path.
#[derive(Debug)]
enum Fate {
    Undecided,
    /// With its place in the recycle bin, when known.
    Recycled(Option<PathBuf>),
    Kept(String),
}

/// Paths refused before the shell sees them: a relative path would be read
/// against the shell's own idea of the current folder, and a folder would take
/// all its content with it.
fn refusal(path: &Path) -> Option<&'static str> {
    if !path.is_absolute() {
        return Some("not an absolute path");
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => Some("not a file"),
        // A missing or unreadable file: the shell gives the reason.
        _ => None,
    }
}

/// COM as a single-threaded apartment on the current thread, until dropped.
struct Apartment;

impl Apartment {
    fn enter() -> Result<Self, LibraryError> {
        // SAFETY: plain call; paired with the `CoUninitialize` of `drop` on the same thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }
            .ok()
            .map_err(|e| LibraryError::Recycle(format!("cannot initialize COM: {e}")))?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: `enter` succeeded on this thread, and every COM object of
        // `recycle_on_this_thread` is released before its `Apartment`.
        unsafe { CoUninitialize() };
    }
}

/// Decides every `Undecided` fate. To call on a thread without COM.
fn recycle_on_this_thread(fates: &mut [(PathBuf, Fate)]) -> Result<(), LibraryError> {
    // Declared first: dropped last, after every COM object below.
    let _apartment = Apartment::enter()?;

    let mut pending: Vec<(usize, IShellItem)> = Vec::new();
    for (index, (path, fate)) in fates.iter_mut().enumerate() {
        if !matches!(fate, Fate::Undecided) {
            continue;
        }
        // SAFETY: the `HSTRING` is a valid NUL-terminated wide string for the call.
        match unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None) } {
            Ok(item) => pending.push((index, item)),
            Err(e) => *fate = Fate::Kept(reason(e.code())),
        }
    }

    if pending.is_empty() {
        return Ok(());
    }

    // One operation for everything. The shell decides for the operation as a
    // whole: a single item that cannot be recycled (a volume without recycle
    // bin among others) makes it announce a plain delete for every item, and
    // the veto of the first one ends the operation. The items left unsettled
    // then get an operation each, which tells the ones that can go from the
    // ones that cannot.
    let (outcomes, result) = run_operation(&pending)?;
    let alone = pending.len() == 1;
    let mut again = Vec::new();
    for ((index, item), outcome) in pending.into_iter().zip(outcomes) {
        match outcome {
            Outcome::Vetoed | Outcome::NotReached if !alone => again.push((index, item)),
            _ => fates[index].1 = settle(&fates[index].0, outcome, result),
        }
    }
    for one in again {
        let index = one.0;
        fates[index].1 = match run_operation(std::slice::from_ref(&one)) {
            Ok((outcomes, result)) => {
                let outcome = outcomes.into_iter().next().unwrap_or(Outcome::NotReached);
                settle(&fates[index].0, outcome, result)
            }
            Err(e) => Fate::Kept(e.to_string()),
        };
    }
    Ok(())
}

/// The fate of `path` after the operation that held it; `result` is the result
/// of that operation as a whole.
fn settle(path: &Path, outcome: Outcome, result: HRESULT) -> Fate {
    match outcome {
        Outcome::Vetoed => Fate::Kept(NO_RECYCLE_BIN.into()),
        Outcome::NotReached if result.is_err() => Fate::Kept(reason(result)),
        Outcome::NotReached => Fate::Kept("not handled by the shell".into()),
        Outcome::Done { result, .. } if result.is_err() => Fate::Kept(reason(result)),
        // Reported as recycled only once it has left its folder for the recycle bin.
        Outcome::Done { in_bin, place, .. } => match std::fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && in_bin => Fate::Recycled(place),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::error!(
                    "{} was deleted without going to the recycle bin",
                    path.display()
                );
                Fate::Kept(NOT_IN_BIN.into())
            }
            _ => Fate::Kept("still in place after the operation".into()),
        },
    }
}

/// What the shell did with one item of an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    /// No delete was attempted (the operation ended before this item).
    NotReached,
    /// The shell was about to delete it for good: refused by [`Sink`].
    Vetoed,
    /// The result of the delete, and whether the shell handed back the item
    /// that now stands for the file in the recycle bin, with its path.
    Done {
        result: HRESULT,
        in_bin: bool,
        place: Option<PathBuf>,
    },
}

/// What the sinks of one operation saw.
struct Seen {
    /// One outcome per item, in the order of the operation.
    items: Vec<Outcome>,
    /// The operation-wide sink refused a delete.
    guard_vetoed: bool,
}

type Shared = Arc<Mutex<Seen>>;

fn seen(shared: &Shared) -> std::sync::MutexGuard<'_, Seen> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs one shell operation that recycles `items`, and returns the outcome of
/// each one (same order) with the result of the operation as a whole.
/// `Err` when the operation cannot be set up: nothing was touched.
fn run_operation(items: &[(usize, IShellItem)]) -> Result<(Vec<Outcome>, HRESULT), LibraryError> {
    let setup = |e: windows::core::Error| {
        LibraryError::Recycle(format!("cannot set up the shell file operation: {e}"))
    };
    let shared: Shared = Arc::new(Mutex::new(Seen {
        items: vec![Outcome::NotReached; items.len()],
        guard_vetoed: false,
    }));

    // SAFETY: COM calls on the apartment thread, with live interface pointers.
    let result = unsafe {
        let operation: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_ALL).map_err(setup)?;
        // FOF_NO_UI: no progress, no question, no error window. Without
        // FOFX_EARLYFAILURE, an item that fails does not stop the others.
        operation
            .SetOperationFlags(FOF_ALLOWUNDO | FOF_NO_UI | FOFX_RECYCLEONDELETE)
            .map_err(setup)?;
        // Two guards against a delete for good: a sink for the operation as a
        // whole, and one per item. Either veto is enough, whichever sinks the
        // shell (or a shell extension) chooses to notify.
        let guard: IFileOperationProgressSink = Sink {
            slot: None,
            shared: shared.clone(),
        }
        .into();
        let cookie = operation.Advise(&guard).map_err(setup)?;

        let mut queued = 0;
        for (slot, (_, item)) in items.iter().enumerate() {
            let sink: IFileOperationProgressSink = Sink {
                slot: Some(slot),
                shared: shared.clone(),
            }
            .into();
            match operation.DeleteItem(item, &sink) {
                Ok(()) => queued += 1,
                Err(e) => {
                    seen(&shared).items[slot] = Outcome::Done {
                        result: e.code(),
                        in_bin: false,
                        place: None,
                    }
                }
            }
        }
        let result = if queued == 0 {
            S_OK
        } else {
            match operation.PerformOperations() {
                Ok(()) => S_OK,
                Err(e) => e.code(),
            }
        };
        if let Err(e) = operation.Unadvise(cookie) {
            tracing::warn!("cannot detach the sink of the shell file operation: {e}");
        }
        result
    };

    let mut seen = seen(&shared);
    if seen.guard_vetoed {
        // The veto of the operation-wide sink ends the operation before the
        // sink of the item hears of it.
        for outcome in &mut seen.items {
            if *outcome == Outcome::NotReached {
                *outcome = Outcome::Vetoed;
            }
        }
    }
    Ok((seen.items.clone(), result))
}

/// The path of a file of the shell.
fn path_of(item: &IShellItem) -> Option<PathBuf> {
    // SAFETY: a live item; the string it gives is freed once copied.
    unsafe {
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(name.0 as *const _));
        path.filter(|path| path.is_absolute())
    }
}

/// Takes a file back out of the recycle bin: from `place` (one of
/// [`RecycleReport::places`]) to `path`, where it was. A file at `path` now
/// is never replaced (`AlreadyExists`); one no longer in the bin (emptied,
/// restored by hand) is `NotFound`. The folder is made again when it is gone.
pub fn bring_back(place: &Path, path: &Path) -> std::io::Result<()> {
    std::fs::symlink_metadata(place)?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    rename_no_replace(place, path)?;
    // The bin keeps, beside each file `$Rxxx`, a note `$Ixxx` of where it
    // was: without its file, it stands for nothing.
    if let Some(rest) = place
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("$R"))
        && let Err(e) = std::fs::remove_file(place.with_file_name(format!("$I{rest}")))
    {
        tracing::debug!("note of the recycle bin left behind: {e}");
    }
    Ok(())
}

/// Vetoes every delete the shell does not announce as a recycling. With a
/// `slot`, it follows that item of the operation and notes its result; without
/// one, it watches the operation as a whole (`IFileOperation::Advise`).
/// (`#[implement]` declares the object agile: its state is behind a mutex,
/// although the shell only calls it on the apartment thread.)
#[implement(IFileOperationProgressSink)]
struct Sink {
    slot: Option<usize>,
    shared: Shared,
}

impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, dwflags: u32, _item: Ref<IShellItem>) -> windows::core::Result<()> {
        if dwflags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            // The shell is about to delete for good: never.
            let mut seen = seen(&self.shared);
            match self.slot {
                Some(slot) => seen.items[slot] = Outcome::Vetoed,
                None => seen.guard_vetoed = true,
            }
            return Err(E_ABORT.into());
        }
        Ok(())
    }

    fn PostDeleteItem(
        &self,
        _flags: u32,
        _item: Ref<IShellItem>,
        hrdelete: HRESULT,
        in_recycle_bin: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        let Some(slot) = self.slot else {
            return Ok(());
        };
        let mut seen = seen(&self.shared);
        if seen.items[slot] == Outcome::Vetoed {
            return Ok(());
        }
        seen.items[slot] = if seen.guard_vetoed && hrdelete.is_err() {
            // The failure is the veto of the operation-wide sink.
            Outcome::Vetoed
        } else {
            Outcome::Done {
                result: hrdelete,
                in_bin: in_recycle_bin.is_some(),
                place: in_recycle_bin.as_ref().and_then(path_of),
            }
        };
        Ok(())
    }

    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn FinishOperations(&self, _result: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn UpdateProgress(&self, _total: u32, _so_far: u32) -> windows::core::Result<()> {
        Ok(())
    }

    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Texts for the shell's own error codes, which Windows has no message for.
const SHELL_ERRORS: [(HRESULT, &str); 10] = [
    (COPYENGINE_E_USER_CANCELLED, "the operation was cancelled"),
    (
        COPYENGINE_E_REQUIRES_ELEVATION,
        "administrator rights are required",
    ),
    (COPYENGINE_E_ACCESS_DENIED_SRC, "access denied"),
    (COPYENGINE_E_PATH_NOT_FOUND_SRC, "file not found"),
    (
        COPYENGINE_E_SHARING_VIOLATION_SRC,
        "the file is open in another program",
    ),
    (COPYENGINE_E_RECYCLE_UNKNOWN_ERROR, "the recycle bin failed"),
    (COPYENGINE_E_RECYCLE_FORCE_NUKE, NO_RECYCLE_BIN),
    (COPYENGINE_E_RECYCLE_BIN_NOT_FOUND, NO_RECYCLE_BIN),
    (
        COPYENGINE_E_RECYCLE_SIZE_TOO_BIG,
        "the file is too large for the recycle bin",
    ),
    (
        COPYENGINE_E_RECYCLE_PATH_TOO_LONG,
        "the path is too long for the recycle bin",
    ),
];

/// Text of an `HRESULT`, never empty: the shell's meaning or the message of
/// Windows, then the code.
fn reason(hr: HRESULT) -> String {
    let text = match SHELL_ERRORS.iter().find(|(code, _)| *code == hr) {
        Some((_, text)) => (*text).to_owned(),
        None => hr.message(),
    };
    match text.trim() {
        "" => format!("error 0x{:08X}", hr.0),
        text => format!("{text} (0x{:08X})", hr.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_to_recycle_is_an_empty_report() {
        assert_eq!(move_to_recycle_bin(&[]).unwrap(), RecycleReport::default());
    }

    #[test]
    fn a_relative_path_is_kept() {
        let path = PathBuf::from("clipper-test-relative.txt");
        let report = move_to_recycle_bin(std::slice::from_ref(&path)).unwrap();
        assert!(report.recycled.is_empty());
        assert_eq!(report.kept, [(path, "not an absolute path".to_owned())]);
    }

    #[test]
    fn a_path_given_twice_is_handled_once_whatever_the_case() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("clipper-test-folder");
        std::fs::create_dir(&folder).unwrap();
        let upper = PathBuf::from(folder.to_str().unwrap().to_uppercase());

        let report = move_to_recycle_bin(&[folder.clone(), upper, folder.clone()]).unwrap();

        assert_eq!(report.kept, [(folder, "not a file".to_owned())]);
    }

    #[test]
    fn a_folder_is_kept_with_its_content() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("clipper-test-folder");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("clipper-test-inside.txt"), b"x").unwrap();

        let report = move_to_recycle_bin(std::slice::from_ref(&folder)).unwrap();

        assert!(report.recycled.is_empty());
        assert_eq!(report.kept, [(folder.clone(), "not a file".to_owned())]);
        assert!(folder.join("clipper-test-inside.txt").exists());
    }

    #[test]
    fn every_reason_has_a_text_and_its_code() {
        assert_eq!(
            reason(COPYENGINE_E_SHARING_VIOLATION_SRC),
            "the file is open in another program (0x80270027)"
        );
        // A code Windows has no message for.
        assert_eq!(reason(HRESULT(0x8027_FFFFu32 as i32)), "error 0x8027FFFF");
        // A code of Windows: its message (in the system's language), then the code.
        let missing = reason(HRESULT(0x8007_0002u32 as i32));
        assert!(
            missing.ends_with(" (0x80070002)") && missing.len() > 13,
            "{missing}"
        );
    }
}
